// SPDX-License-Identifier: GPL-3.0-only
//! You: your Reddit account (or signing in), your profile, saved, upvoted and hidden posts, the
//! history on this phone, settings and About.

use adw::prelude::*;

use crate::i18n::{f, p, t};
use crate::reddit::api::{Feed, Sort};
use crate::ui::feed::{self, FeedView};
use crate::ui::postcard::Ctx;
use crate::ui::widgets::{self, Group};
use crate::ui::window::Window;

const SPONSOR_URL: &str = "https://github.com/sponsors/VoidedKN0X";

const REPO: &str = "github.com/VoidedKN0X/RedCtrl-Linux";
const LICENCE_URL: &str = "https://www.gnu.org/licenses/gpl-3.0.html";

fn stat(value: &str, label: &str) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Vertical, 2);
    b.set_hexpand(true);
    b.append(&gtk::Label::builder().label(value).xalign(0.0).wrap(true).wrap_mode(gtk::pango::WrapMode::WordChar).css_classes(["stat-value", "numeric"]).build());
    b.append(&gtk::Label::builder().label(label).xalign(0.0).wrap(true).css_classes(["dim-label", "caption"]).build());
    b
}

pub fn open(win: &Window) {
    let body = widgets::column();
    let account = crate::reddit::auth::cached_account();
    // The hero: who you are.
    let hero = gtk::Box::new(gtk::Orientation::Horizontal, 14);
    hero.add_css_class("hero");
    hero.set_margin_start(20);
    hero.set_margin_end(20);
    hero.set_margin_top(6);
    let stats = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    stats.add_css_class("ctrl-card");
    stats.set_margin_start(20);
    stats.set_margin_end(20);
    stats.set_margin_top(14);
    match &account {
        Some(a) => {
            hero.append(&crate::ui::images::avatar(if a.icon.is_empty() { None } else { Some(a.icon.as_str()) }, &a.username, 64));
            let col = gtk::Box::new(gtk::Orientation::Vertical, 2);
            col.set_valign(gtk::Align::Center);
            col.append(&gtk::Label::builder().label(format!("u/{}", a.username)).xalign(0.0).css_classes(["title-2"]).build());
            col.append(&gtk::Label::builder().label(t("Signed in")).xalign(0.0).css_classes(["hero-sub"]).build());
            hero.append(&col);
            let karma = stat("…", t("Karma"));
            let since = stat("…", t("On Reddit since"));
            stats.append(&karma);
            stats.append(&since);
            stats.append(&stat(&crate::data::history::get().posts.len().to_string(), t("Posts opened")));
            crate::rt::spawn_local(async move {
                if let Ok(u) = crate::rt::run(crate::reddit::api::me_about()).await {
                    if let Some(l) = karma.first_child().and_downcast::<gtk::Label>() {
                        l.set_label(&crate::ui::fmt::compact(u.link_karma + u.comment_karma));
                    }
                    if let Some(l) = since.first_child().and_downcast::<gtk::Label>() {
                        l.set_label(&crate::ui::fmt::date(u.created));
                    }
                    if let Some(i) = &u.icon {
                        crate::reddit::auth::set_icon(i);
                    }
                }
            });
        }
        None => {
            hero.append(&adw::Avatar::new(64, None, false));
            let col = gtk::Box::new(gtk::Orientation::Vertical, 2);
            col.set_valign(gtk::Align::Center);
            col.append(&gtk::Label::builder().label(t("Not signed in")).xalign(0.0).css_classes(["title-2"]).build());
            col.append(&gtk::Label::builder().label(t("Reading without an account")).xalign(0.0).css_classes(["hero-sub"]).build());
            hero.append(&col);
            stats.append(&stat(&crate::data::history::get().posts.len().to_string(), t("Posts opened")));
            stats.append(&stat(&crate::data::history::get().searches.len().to_string(), t("Searches")));
        }
    }
    body.append(&hero);
    body.append(&stats);
    let g = Group::new(Some(t("Reddit account")));
    match &account {
        Some(a) => {
            let (w, n) = (win.clone(), a.username.clone());
            g.add(&widgets::nav_row(t("Your profile"), Some(&format!("u/{}", a.username)), Some("avatar-default-symbolic"), move || crate::ui::user::open(&w, &n)));
            let w = win.clone();
            g.add(&widgets::button_row(t("Sign out"), Some(t("Reddit forgets this phone's access; your app id stays")), Some("system-log-out-symbolic"), move || {
                let w2 = w.clone();
                widgets::confirm(&w, t("Sign out?"), None, t("Sign out"), true, move || {
                    let w3 = w2.clone();
                    crate::rt::spawn_local(async move {
                        crate::rt::run(crate::reddit::auth::sign_out()).await;
                        crate::data::notifier::apply();
                        w3.toast(t("Signed out"));
                        w3.show_main();
                    });
                });
            }));
        }
        None => {
            let w = win.clone();
            g.add(&widgets::nav_row(t("Sign in with Reddit"), Some(t("Vote, comment, post, join communities and get your inbox")), Some("avatar-default-symbolic"), move || crate::ui::setup::sign_in(&w)));
        }
    }
    let w = win.clone();
    g.add(&widgets::nav_row(t("Your Reddit app"), Some(&crate::reddit::auth::client_id()), Some("dialog-password-symbolic"), move || w.push(&crate::ui::setup::page(&w))));
    body.append(&g.root);

    let g = Group::new(Some(t("Your stuff"))).with_footer(t("History stays on this phone; Reddit isn't asked for it and isn't told."));
    if account.is_some() {
        for (what, label, icon) in [("saved", t("Saved"), "starred-symbolic"), ("upvoted", t("Upvoted"), "app-upvote-symbolic"), ("hidden", t("Hidden"), "view-conceal-symbolic")] {
            let w = win.clone();
            g.add(&widgets::nav_row(label, None, Some(icon), move || open_list(&w, what)));
        }
    }
    let w = win.clone();
    g.add(&widgets::nav_row(t("History"), Some(&p("{n} post", "{n} posts", crate::data::history::get().posts.len() as i64, &[])), Some("document-open-recent-symbolic"), move || open_history(&w)));
    body.append(&g.root);

    let g = Group::new(None);
    let w = win.clone();
    g.add(&widgets::nav_row(t("Settings"), None, Some("emblem-system-symbolic"), move || crate::ui::settings::open(&w)));
    body.append(&g.root);

    let g = Group::new(Some(t("About")));
    for (title, sub, icon, url) in [
        (t("Report a bug"), t("Found a problem or have an idea? Open an issue on GitHub"), "dialog-warning-symbolic", format!("https://{REPO}/issues")),
        (t("Source code"), REPO, "text-x-generic-symbolic", format!("https://{REPO}")),
        (t("Licence"), t("GNU General Public License v3.0"), "text-editor-symbolic", LICENCE_URL.to_string()),
    ] {
        let w = win.clone();
        g.add(&widgets::nav_row(title, Some(sub), Some(icon), move || widgets::open_url(&w, &url)));
    }
    g.add(&widgets::row(t("Unofficial, not affiliated with Reddit Inc."), Some(t("Uses Reddit's official API with your own app id. Reddit is a trademark of Reddit Inc.")), Some("dialog-information-symbolic")));
    body.append(&g.root);

    let w = win.clone();
    let support = widgets::cta(&f("Support {app}", &[("app", &crate::APP_NAME)]), Some("emblem-favorite-symbolic"), move |_| widgets::open_url(&w, SPONSOR_URL));
    support.set_margin_start(20);
    support.set_margin_end(20);
    support.set_margin_top(16);
    body.append(&support);
    let sub = widgets::text(&f("{app} is free and open source. Sponsor development on GitHub", &[("app", &crate::APP_NAME)]), &["dim-label", "caption"]);
    sub.set_justify(gtk::Justification::Center);
    sub.set_xalign(0.5);
    sub.set_margin_top(8);
    body.append(&sub);
    for s in [format!("{} {} · VKNXWorks", crate::APP_NAME, env!("CARGO_PKG_VERSION")).to_uppercase(), "AD-FREE · TRACKER-FREE · AARCH64".to_string()] {
        body.append(&gtk::Label::builder().label(s).wrap(true).justify(gtk::Justification::Center).css_classes(["ctrl-label"]).margin_top(10).build());
    }
    let (page, _) = widgets::page(t("You"), &widgets::scroll(&body));
    win.push(&page);
}

/// Saved, upvoted or hidden posts (and saved comments).
pub fn open_list(win: &Window, what: &str) {
    if crate::ui::postcard::need_account(win) {
        return;
    }
    let (feed_kind, title) = match what {
        "upvoted" => (Feed::Upvoted, t("Upvoted")),
        "hidden" => (Feed::Hidden, t("Hidden")),
        _ => (Feed::Saved, t("Saved")),
    };
    let view = FeedView::new(win, None, Ctx::default(), 24, feed::feed_fn(feed_kind, Sort::default()));
    view.set_empty(t("Nothing here"), "");
    view.reload();
    let (page, _) = widgets::page(title, &view.root);
    win.push(&page);
}

/// Posts you opened, newest first, on this phone only.
pub fn open_history(win: &Window) {
    let body = widgets::column();
    let h = crate::data::history::get();
    if h.posts.is_empty() {
        body.append(&widgets::empty("document-open-recent-symbolic", t("No history yet"), Some(t("Posts you open show up here."))));
    }
    let g = Group::new(None);
    let show_nsfw = crate::data::prefs::load().show_nsfw;
    for s in h.posts.iter().take(300) {
        if s.nsfw && !show_nsfw {
            continue;
        }
        let (w, id) = (win.clone(), s.id.clone());
        let r = widgets::nav_row(&s.title, Some(&format!("r/{} · {}", s.subreddit, crate::ui::fmt::short_ago(s.at))), None, move || crate::ui::post::open_id(&w, &id, None, None));
        r.set_title_lines(2);
        if let Some(th) = &s.thumbnail {
            r.add_prefix(&crate::ui::images::art(Some(th), 48, 48, None, "thumb"));
        }
        g.add(&r);
    }
    body.append(&g.root);
    let (page, hb) = widgets::page(t("History"), &widgets::scroll(&body));
    let clear = gtk::Button::builder().icon_name("edit-clear-all-symbolic").tooltip_text(t("Clear history")).css_classes(["square-button"]).valign(gtk::Align::Center).build();
    let w = win.clone();
    clear.connect_clicked(move |_| {
        let w2 = w.clone();
        widgets::confirm(&w, t("Clear history?"), Some(t("Removes every post from the history on this phone.")), t("Clear"), true, move || {
            crate::data::history::clear_posts();
            w2.pop();
            w2.toast(t("Done"));
        });
    });
    hb.pack_end(&clear);
    win.push(&page);
}
