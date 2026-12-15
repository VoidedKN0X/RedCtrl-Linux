// SPDX-License-Identifier: GPL-3.0-only
//! Inbox notifications (new messages, comment and post replies, mentions) while the app is closed.
//!
//! With NtfyCtrl in use, its service keeps the time and wakes the app's own check every
//! `check_minutes` (a process without a window that ends right after). Without it, the app starts
//! itself at login without a window (an XDG autostart entry with --background, only there while
//! notifications are on and you're signed in) and checks on a timer, sleeping in between: one
//! request per check, nothing else. Reddit's API has no push for third-party apps.

use std::cell::{Cell, RefCell};

use gtk::gio;
use gtk::glib;
use gtk::prelude::*;

use crate::i18n::{f, t};
use crate::reddit::html;

thread_local! {
    static RUNNING: Cell<Option<u32>> = const { Cell::new(None) };
    static TIMER: RefCell<Option<glib::SourceId>> = const { RefCell::new(None) };
}

/// Notifications are on and there's an account to check.
pub fn wanted() -> bool {
    let p = crate::data::prefs::load();
    p.run_in_background && p.notify_inbox && crate::reddit::auth::account().is_some()
}

fn autostart_path() -> std::path::PathBuf {
    glib::user_config_dir().join("autostart").join(format!("{}.Background.desktop", crate::APP_ID))
}

fn set_autostart(on: bool) {
    // A test instance never touches the autostart folder (only with REDCTRL_TEST_AUTOSTART and a temporary HOME).
    if crate::test_mode() && crate::env("TEST_AUTOSTART").is_none() {
        return;
    }
    let p = autostart_path();
    if !on {
        let _ = std::fs::remove_file(&p);
        return;
    }
    let exe = crate::exe_path();
    let body = format!(
        "[Desktop Entry]\nType=Application\nName={} (background)\nComment=New messages, replies and mentions\nExec={exe} --background\nIcon={}\nNoDisplay=true\nX-GNOME-Autostart-enabled=true\n",
        crate::APP_NAME,
        crate::APP_ID
    );
    if let Some(d) = p.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let _ = std::fs::write(&p, body);
}

fn registration(on: bool, minutes: u32) -> crate::ntfyctrl::Registration {
    crate::ntfyctrl::Registration {
        name: crate::APP_NAME,
        enabled: on,
        topics: vec![],
        check_every_min: minutes,
        first_check_after_s: 60,
        push_min_gap_s: 0,
        extra_checks: vec![],
        resident: false,
        background_args: vec![],
        categories: vec![("inbox".into(), t("Messages, replies and mentions").into(), on)],
        settings_action: "app.open::settings".into(),
    }
}

/// Applies the settings: hands the checks to NtfyCtrl, or runs them here with an autostart entry.
pub fn apply() {
    let on = wanted();
    let minutes = crate::data::prefs::load().check_minutes.max(15);
    if crate::ntfyctrl::in_use() {
        set_autostart(false);
        stop_timer();
        crate::ntfyctrl::register(&registration(on, minutes));
        return;
    }
    crate::ntfyctrl::unregister();
    set_autostart(on);
    if on {
        start_timer(minutes);
    } else {
        stop_timer();
    }
}

fn stop_timer() {
    if let Some(id) = TIMER.with(|t| t.borrow_mut().take()) {
        id.remove();
    }
    RUNNING.with(|r| r.set(None));
}

fn start_timer(minutes: u32) {
    if RUNNING.with(|r| r.get()) == Some(minutes) {
        return;
    }
    stop_timer();
    RUNNING.with(|r| r.set(Some(minutes)));
    glib::timeout_add_seconds_local_once(60, || check(|| {}));
    let id = glib::timeout_add_seconds_local(minutes * 60, || {
        check(|| {});
        glib::ControlFlow::Continue
    });
    TIMER.with(|t| t.replace(Some(id)));
}

/// The running timer keeps the app alive in the background.
pub fn keeps_running() -> bool {
    RUNNING.with(|r| r.get()).is_some()
}

/// NtfyCtrl woke the app for its check.
pub fn on_wake(_trigger: crate::ntfyctrl::Trigger, work: crate::ntfyctrl::Work) {
    check(move || work.finish());
}

/// Fetches unread inbox items and notifies the ones not notified before. `done` runs afterwards.
pub fn check(done: impl FnOnce() + 'static) {
    if !wanted() {
        done();
        return;
    }
    crate::rt::spawn_local(async move {
        let r = crate::rt::run(crate::reddit::api::unread()).await;
        match r {
            Ok(items) => notify(items),
            Err(e) => tracing::info!("inbox check: {e}"),
        }
        done();
    });
}

fn notify(items: Vec<crate::reddit::models::Message>) {
    let Some(app) = gio::Application::default() else { return };
    let already = crate::data::history::get().notified;
    let fresh: Vec<_> = items.into_iter().filter(|m| !already.contains(&m.name)).collect();
    if fresh.is_empty() {
        return;
    }
    // The app open on the inbox: it shows them itself.
    let visible = crate::ui::window::Window::current().is_some_and(|w| w.widget().is_visible() && w.widget().is_active()) && !(crate::test_mode() && crate::env("NOTIFY_ALWAYS").is_some());
    for m in fresh.iter().take(5) {
        if visible {
            break;
        }
        let title = match m.kind.as_str() {
            "username_mention" => f("{a0} mentioned you", &[("a0", &format!("u/{}", m.author))]),
            "post_reply" => f("{a0} replied to your post", &[("a0", &format!("u/{}", m.author))]),
            "comment_reply" => f("{a0} replied to your comment", &[("a0", &format!("u/{}", m.author))]),
            _ => f("Message from {a0}", &[("a0", &format!("u/{}", m.author))]),
        };
        let body_src = if m.body_html.is_empty() { m.body.clone() } else { html::plain(&m.body_html) };
        let mut body: String = body_src.trim().chars().take(240).collect();
        if !m.was_comment && !m.subject.is_empty() {
            body = format!("{}\n{body}", m.subject);
        }
        let mut n = crate::ntfyctrl::Note::new(&title);
        n.set_body(Some(&body));
        n.set_category(Some("im.received"));
        let target = if m.was_comment && !m.context.is_empty() { format!("link/https://www.reddit.com{}", m.context) } else { "inbox".to_string() };
        n.set_default_action_and_target_value("app.open", Some(&target.to_variant()));
        n.add_button_with_target_value(t("Mark as read"), "app.mark-read", Some(&m.name.to_variant()));
        crate::ntfyctrl::send(&app, Some(&format!("inbox-{}", m.name)), &n);
    }
    if fresh.len() > 5 && !visible {
        let mut n = crate::ntfyctrl::Note::new(&crate::i18n::p("{n} more new item in your inbox", "{n} more new items in your inbox", fresh.len() as i64 - 5, &[]));
        n.set_default_action_and_target_value("app.open", Some(&"inbox".to_variant()));
        crate::ntfyctrl::send(&app, Some("inbox-more"), &n);
    }
    crate::data::history::update(|h| {
        for m in &fresh {
            h.notified.insert(0, m.name.clone());
        }
        h.notified.truncate(500);
    });
    crate::ui::inbox::refresh_badge();
}

/// Withdraws an item's notification (read in the app).
pub fn withdraw(fullname: &str) {
    if let Some(app) = gio::Application::default() {
        crate::ntfyctrl::withdraw(&app, &format!("inbox-{fullname}"));
    }
}

/// Takes back every inbox notification this app posted (testing; Delete all data).
pub fn withdraw_all() {
    let Some(app) = gio::Application::default() else { return };
    for name in crate::data::history::get().notified {
        crate::ntfyctrl::withdraw(&app, &format!("inbox-{name}"));
    }
    crate::ntfyctrl::withdraw(&app, "inbox-more");
}
