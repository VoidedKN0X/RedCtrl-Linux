// SPDX-License-Identifier: GPL-3.0-only
//! Settings backup: the settings as a small JSON file. Never the app lock or its PIN, never your
//! sign-in (that stays in the keyring), never the device id or the remembered browser.

use adw::prelude::*;
use serde_json::{Value, json};

use crate::data::prefs::{self, Prefs};
use crate::i18n::{f, t};
use crate::ui::widgets::{self, Group};
use crate::ui::window::Window;

/// The file's "format" (a technical name: never the display name, it may hold a "/").
pub fn format_name() -> String {
    format!("{}-settings", crate::BINARY)
}
pub const VERSION: i64 = 1;
pub const MAX_BYTES: u64 = 128 * 1024;

const LOCAL_ONLY: [&str; 3] = ["lock_timeout", "browser_id", "device_id"];

/// The settings file's text.
pub fn write(p: &Prefs, created_at: &str) -> String {
    let mut v = serde_json::to_value(p).unwrap_or(Value::Null);
    if let Some(o) = v.as_object_mut() {
        for k in LOCAL_ONLY {
            o.remove(k);
        }
    }
    serde_json::to_string_pretty(&json!({"format": format_name(), "version": VERSION, "appVersion": env!("CARGO_PKG_VERSION"), "createdAt": created_at, "settings": v})).unwrap_or_default()
}

#[derive(Debug, PartialEq)]
pub enum ReadError {
    NotValid,
    TooNew,
}

/// `current` with the file's settings (unknown or odd values are left as they are).
pub fn read(text: &str, current: &Prefs) -> Result<Prefs, ReadError> {
    let root: Value = serde_json::from_str(text).map_err(|_| ReadError::NotValid)?;
    if root.get("format").and_then(Value::as_str) != Some(format_name().as_str()) {
        return Err(ReadError::NotValid);
    }
    match root.get("version").and_then(Value::as_i64) {
        Some(v) if v > VERSION => return Err(ReadError::TooNew),
        Some(v) if v >= 1 => {}
        _ => return Err(ReadError::NotValid),
    }
    let Some(settings) = root.get("settings").and_then(Value::as_object) else { return Err(ReadError::NotValid) };
    let mut merged = serde_json::to_value(current).map_err(|_| ReadError::NotValid)?;
    for (k, v) in settings {
        if LOCAL_ONLY.contains(&k.as_str()) {
            continue;
        }
        if let Some(cur) = merged.get(k) {
            if std::mem::discriminant(cur) == std::mem::discriminant(v) {
                merged[k] = v.clone();
            }
        }
    }
    let mut p: Prefs = serde_json::from_value(merged).map_err(|_| ReadError::NotValid)?;
    // Values the screens don't offer go back to what they were.
    let keep_if = |ok: bool, cur: &String, new: &mut String| {
        if !ok {
            *new = cur.clone();
        }
    };
    keep_if(["system", "light", "dark", "black"].contains(&p.theme.as_str()), &current.theme, &mut p.theme);
    keep_if(["home", "popular", "all"].contains(&p.start_feed.as_str()), &current.start_feed, &mut p.start_feed);
    keep_if(crate::reddit::api::SORTS.contains(&p.sort.as_str()), &current.sort, &mut p.sort);
    keep_if(crate::reddit::api::TIMES.contains(&p.sort_time.as_str()), &current.sort_time, &mut p.sort_time);
    keep_if(crate::reddit::api::COMMENT_SORTS.contains(&p.comment_sort.as_str()), &current.comment_sort, &mut p.comment_sort);
    keep_if(["card", "compact"].contains(&p.layout.as_str()), &current.layout, &mut p.layout);
    keep_if(["mobile", "always", "off"].contains(&p.data_saver.as_str()), &current.data_saver, &mut p.data_saver);
    keep_if(p.client_id.is_empty() || crate::reddit::auth::valid_client_id(&p.client_id), &current.client_id, &mut p.client_id);
    if ![15, 30, 60, 180].contains(&p.check_minutes) {
        p.check_minutes = current.check_minutes;
    }
    for k in LOCAL_ONLY {
        match k {
            "lock_timeout" => p.lock_timeout = current.lock_timeout.clone(),
            "browser_id" => p.browser_id = current.browser_id.clone(),
            _ => p.device_id = current.device_id.clone(),
        }
    }
    Ok(p)
}

fn now_iso() -> String {
    gtk::glib::DateTime::now_local().ok().and_then(|d| d.format_iso8601().ok()).map(|s| s.to_string()).unwrap_or_default()
}

fn today() -> String {
    gtk::glib::DateTime::now_local().ok().and_then(|d| d.format("%Y-%m-%d").ok()).map(|s| s.to_string()).unwrap_or_default()
}

pub fn save(win: &Window) {
    let d = gtk::FileDialog::builder().title(t("Save settings to a file")).modal(true).build();
    d.set_initial_name(Some(&format!("{}-settings-{}.json", crate::BINARY, today())));
    crate::ui::lock::expect_return();
    let w = win.clone();
    let text = write(&prefs::load(), &now_iso());
    d.save(Some(win.widget()), gtk::gio::Cancellable::NONE, move |r| {
        let Ok(file) = r else { return };
        let ok = file.path().is_some_and(|path| std::fs::write(path, &text).is_ok());
        w.toast(if ok { t("Settings saved") } else { t("Couldn't save the file") });
    });
}

pub fn restore(win: &Window) {
    let d = gtk::FileDialog::builder().title(t("Restore settings from a file")).modal(true).build();
    let filter = gtk::FileFilter::new();
    filter.add_mime_type("application/json");
    filter.add_pattern("*.json");
    filter.set_name(Some("JSON"));
    let filters = gtk::gio::ListStore::new::<gtk::FileFilter>();
    filters.append(&filter);
    d.set_filters(Some(&filters));
    crate::ui::lock::expect_return();
    let w = win.clone();
    d.open(Some(win.widget()), gtk::gio::Cancellable::NONE, move |r| {
        let Ok(file) = r else { return };
        let Some(path) = file.path() else { return };
        if std::fs::metadata(&path).map(|m| m.len() > MAX_BYTES).unwrap_or(true) {
            w.toast(t("That file is too big"));
            return;
        }
        let Ok(text) = std::fs::read_to_string(&path) else {
            w.toast(t("Couldn't read that file"));
            return;
        };
        apply_text(&w, &text);
    });
}

fn apply_text(w: &Window, text: &str) {
    match read(text, &prefs::load()) {
        Err(e) => w.toast(&if e == ReadError::TooNew { f("That settings file was made by a newer {app}. Update the app first.", &[("app", &crate::APP_NAME)]) } else { f("That isn't a {app} settings file", &[("app", &crate::APP_NAME)]) }),
        Ok(p) => {
            if p == prefs::load() {
                w.toast(t("Your settings are already the same as in that file"));
                return;
            }
            let w2 = w.clone();
            widgets::confirm(w, t("Replace your settings?"), Some(t("Your settings will be replaced by the ones in the file. Your sign-in, history and the app lock stay as they are.")), t("Replace"), true, move || {
                prefs::save(&p);
                crate::theme::apply(&p.theme);
                crate::theme::set_options(p.wallpaper_colour, p.reduce_transparency);
                crate::reddit::auth::client_changed();
                crate::data::notifier::apply();
                w2.toast(t("Settings restored"));
                w2.pop();
                crate::ui::settings::open(&w2);
            });
        }
    }
}

/// The "Back up and restore" group on the settings page.
pub fn group(win: &Window) -> gtk::Widget {
    let g = Group::new(Some(t("Back up and restore"))).with_footer(t("A settings file never holds your sign-in, the app lock or its PIN."));
    let w = win.clone();
    g.add(&widgets::button_row(t("Save settings to a file"), Some(t("Pick where to keep it, such as a cloud folder")), Some("document-save-symbolic"), move || save(&w)));
    let w = win.clone();
    g.add(&widgets::button_row(t("Restore settings from a file"), Some(t("Asks first")), Some("folder-open-symbolic"), move || restore(&w)));
    g.root.upcast()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_and_rules() {
        let p = Prefs { layout: "compact".into(), lock_timeout: "MINUTE_1".into(), device_id: "secretish".into(), filtered_subs: vec!["x".into()], ..Default::default() };
        let text = write(&p, "2026-12-13T10:00:00+01:00");
        assert!(!text.contains("lock_timeout"));
        assert!(!text.contains("secretish"));
        let cur = Prefs { lock_timeout: "HOUR_1".into(), device_id: "mine".into(), ..Default::default() };
        let after = read(&text, &cur).unwrap();
        assert_eq!(after.layout, "compact");
        assert_eq!(after.filtered_subs, vec!["x".to_string()]);
        assert_eq!(after.lock_timeout, "HOUR_1");
        assert_eq!(after.device_id, "mine");
        let bad = read(&format!(r#"{{"format":"{}","version":1,"settings":{{"layout":"weird","check_minutes":7,"client_id":"no spaces allowed here"}}}}"#, format_name()), &cur).unwrap();
        assert_eq!(bad.layout, "card");
        assert_eq!(bad.check_minutes, 30);
        assert_eq!(bad.client_id, "");
        assert_eq!(read(&format!(r#"{{"format":"{}","version":9,"settings":{{}}}}"#, format_name()), &cur), Err(ReadError::TooNew));
        assert_eq!(read("{}", &cur), Err(ReadError::NotValid));
    }
}
