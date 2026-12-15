// SPDX-License-Identifier: GPL-3.0-only
// The shared blurbar.rs is identical in every Ctrl app; not every app uses all of it.
#[allow(dead_code)]
pub mod blurbar;
pub mod release;
#[cfg(feature = "testhooks")]
pub mod soak;
#[cfg(feature = "testhooks")]
pub mod frametest;
pub mod backup;
pub mod comments;
pub mod communities;
pub mod compose;
pub mod egg;
pub mod feed;
pub mod fmt;
pub mod home;
pub mod images;
pub mod inbox;
pub mod lock;
pub mod md;
pub mod media;
pub mod menus;
pub mod post;
pub mod postcard;
pub mod search;
pub mod settings;
pub mod setup;
pub mod subreddit;
pub mod submit;
pub mod user;
pub mod util;
pub mod widgets;
pub mod window;
pub mod you;
pub mod zoom;

use gtk::prelude::*;

use crate::i18n::t;
use crate::reddit::links::Target;
use window::Window;

/// Opens what a desktop action, notification or REDCTRL_PAGE points at: a tab ("home",
/// "communities", "inbox", "inbox/<filter>"), "search", "search/<query>", "r/<subreddit>",
/// "r/<subreddit>/about", "u/<user>", "post/<id>", "submit", "submit/<subreddit>", "compose",
/// "you", "settings", "saved", "history", "hidden", "upvoted", "signin", "setup", "app-lock",
/// "backup-save", "backup-restore", "multi/<path>", "image/<address>", "link/<address>",
/// "clipboard", "filters", "blocked". Several steps can be joined with ";".
pub fn open_target(win: &Window, target: &str) {
    if target.contains(';') {
        let mut delay = 0;
        for s in target.split(';').map(str::to_string) {
            let w = win.clone();
            gtk::glib::timeout_add_local_once(std::time::Duration::from_millis(delay), move || open_target(&w, &s));
            delay += 1500;
        }
        return;
    }
    let (head, arg) = target.split_once('/').unwrap_or((target, ""));
    match head {
        "home" | "communities" | "inbox" if arg.is_empty() => win.select_tab(head),
        "inbox" => {
            win.select_tab("inbox");
            inbox::show_filter(arg);
        }
        "search" => search::open(win, if arg.is_empty() { None } else { Some(arg) }, None),
        "r" if !arg.is_empty() => match arg.split_once('/') {
            Some((sub, "about")) => subreddit::about_sheet(win, sub),
            _ => subreddit::open(win, arg, None),
        },
        "u" if !arg.is_empty() => user::open(win, arg),
        "post" if !arg.is_empty() => post::open_id(win, arg, None, None),
        "submit" => submit::open(win, if arg.is_empty() { None } else { Some(arg) }),
        "compose" => compose::message(win, if arg.is_empty() { None } else { Some(arg) }),
        "you" => you::open(win),
        "settings" => settings::open(win),
        "filters" => settings::open_filters(win),
        "blocked" => settings::open_blocked(win),
        "saved" | "hidden" | "upvoted" => you::open_list(win, head),
        "history" => you::open_history(win),
        "signin" => setup::sign_in(win),
        "setup" => win.push(&setup::page(win)),
        "app-lock" => lock::pin_request(win, lock::Request::Enable, || {}),
        "backup-save" => backup::save(win),
        "backup-restore" => backup::restore(win),
        "multi" if !arg.is_empty() => communities::open_multi(win, &format!("/{arg}"), arg.rsplit('/').next().unwrap_or(arg)),
        "image" if !arg.is_empty() => media::view_images(win, vec![crate::reddit::models::Image { url: arg.to_string(), ..Default::default() }], 0),
        "link" => open_link(win, arg),
        // Testing notifications: a check now, and taking back what it posted.
        "check-inbox" if crate::test_mode() => crate::data::notifier::check(|| {}),
        "withdraw-notifications" if crate::test_mode() => crate::data::notifier::withdraw_all(),
        "clipboard" => {
            let w = win.clone();
            win.widget().clipboard().read_text_async(gtk::gio::Cancellable::NONE, move |r| match r {
                Ok(Some(text)) => open_link(&w, text.trim()),
                _ => w.toast(t("The clipboard has no link")),
            });
        }
        _ => {}
    }
}

/// Opens a Reddit link (from another app, a post, the command line or the clipboard); other links
/// go to the browser.
pub fn open_link(win: &Window, link: &str) {
    match crate::reddit::links::parse(link) {
        Some(Target::Home) => win.select_tab("home"),
        Some(Target::Subreddit(s, sort)) => subreddit::open(win, &s, sort.as_deref()),
        Some(Target::Post { id, comment, context }) => post::open_id(win, &id, comment, context),
        Some(Target::User(u)) => user::open(win, &u),
        Some(Target::Multi { user, name }) => communities::open_multi(win, &format!("/user/{user}/m/{name}"), &name),
        Some(Target::Search(q, within)) => search::open(win, Some(&q), within.as_deref()),
        Some(Target::Inbox) => win.select_tab("inbox"),
        Some(Target::Submit(sub)) => submit::open(win, sub.as_deref()),
        Some(Target::Media(u)) => {
            if u.contains(".gif") || u.contains(".mp4") {
                widgets::open_url(win, &u);
            } else {
                media::view_images(win, vec![crate::reddit::models::Image { url: u, ..Default::default() }], 0);
            }
        }
        Some(Target::Share(u)) => {
            let w = win.clone();
            crate::rt::spawn_local(async move {
                let u2 = u.clone();
                match crate::rt::run(async move { crate::reddit::links::resolve(&u2).await }).await {
                    Ok(to) if crate::reddit::links::parse(&to).is_some_and(|t| !matches!(t, Target::Share(_))) => open_link(&w, &to),
                    _ => widgets::open_url(&w, &u),
                }
            });
        }
        None if link.starts_with("http://") || link.starts_with("https://") => widgets::open_url(win, link),
        None => win.toast(t("That isn't a Reddit link")),
    }
}
