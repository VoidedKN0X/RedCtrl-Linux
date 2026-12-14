// SPDX-License-Identifier: GPL-3.0-only
//! Bottom sheets: a post's ⋮ menu (save, hide, share, open in the browser, go to the community or
//! author, edit, delete, NSFW/spoiler marks on your own posts, report, block, filter the
//! community), sharing (copy the link: Phosh has no share sheet), reporting and blocking.

use std::rc::Rc;

use adw::prelude::*;

use crate::i18n::{f, t};
use crate::reddit::api;
use crate::reddit::models::Post;
use crate::ui::postcard::need_account;
use crate::ui::widgets;
use crate::ui::window::Window;

pub type Action = (&'static str, String, Box<dyn Fn()>);

/// A bottom sheet of actions: (icon, label, action).
pub fn sheet(win: &Window, title: &str, actions: Vec<Action>) {
    let d = adw::Dialog::builder().title(title).content_width(420).build();
    let list = gtk::ListBox::builder().selection_mode(gtk::SelectionMode::None).css_classes(["boxed-list"]).build();
    for (icon, label, act) in actions {
        let r = adw::ActionRow::builder().title(gtk::glib::markup_escape_text(&label)).activatable(true).build();
        r.add_prefix(&widgets::row_tile(icon));
        let d2 = d.clone();
        r.connect_activated(move |_| {
            d2.close();
            act();
        });
        list.append(&r);
    }
    let body = gtk::Box::new(gtk::Orientation::Vertical, 12);
    body.set_margin_start(12);
    body.set_margin_end(12);
    body.set_margin_bottom(18);
    body.append(&list);
    let sc = gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).propagate_natural_height(true).max_content_height(560).child(&body).build();
    let tv = adw::ToolbarView::new();
    tv.add_top_bar(&adw::HeaderBar::new());
    tv.set_content(Some(&sc));
    d.set_child(Some(&tv));
    d.present(Some(win.widget()));
}

/// Runs an API call and toasts `ok` or the error; `then` runs on success.
pub fn act<F>(win: &Window, ok: &'static str, fut: F, then: impl FnOnce() + 'static)
where
    F: std::future::Future<Output = anyhow::Result<()>> + Send + 'static,
{
    let w = win.clone();
    crate::rt::spawn_local(async move {
        match crate::rt::run(fut).await {
            Ok(()) => {
                if !ok.is_empty() {
                    w.toast(ok);
                }
                then();
            }
            Err(e) => w.toast(&crate::ui::util::humanize(&e)),
        }
    });
}

pub fn post(win: &Window, p: &Post, on_gone: Rc<dyn Fn()>) {
    let mine = crate::reddit::auth::username().is_some_and(|u| u.eq_ignore_ascii_case(&p.author));
    let mut a: Vec<Action> = vec![];
    let (w, name, saved) = (win.clone(), p.name.clone(), p.saved);
    a.push((
        "starred-symbolic",
        if saved { t("Unsave") } else { t("Save") }.into(),
        Box::new(move || {
            if !need_account(&w) {
                let n = name.clone();
                act(&w, if saved { t("Removed from saved") } else { t("Saved") }, async move { api::save(&n, !saved).await }, || {});
            }
        }),
    ));
    let (w, name, gone) = (win.clone(), p.name.clone(), on_gone.clone());
    a.push((
        "view-conceal-symbolic",
        t("Hide").into(),
        Box::new(move || {
            if !need_account(&w) {
                let (n, g) = (name.clone(), gone.clone());
                act(&w, t("Hidden"), async move { api::hide(&n, true).await }, move || g());
            }
        }),
    ));
    let (w, pp) = (win.clone(), p.clone());
    a.push(("send-to-symbolic", t("Share").into(), Box::new(move || share_post(&w, &pp))));
    let (w, sub) = (win.clone(), p.subreddit.clone());
    a.push(("app-communities-symbolic", f("Go to r/{a0}", &[("a0", &p.subreddit)]), Box::new(move || crate::ui::subreddit::open(&w, &sub, None))));
    if p.author != "[deleted]" {
        let (w, au) = (win.clone(), p.author.clone());
        a.push(("avatar-default-symbolic", f("Go to u/{a0}", &[("a0", &p.author)]), Box::new(move || crate::ui::user::open(&w, &au))));
    }
    if mine {
        if p.is_self {
            let (w, name, md) = (win.clone(), p.name.clone(), p.selftext.clone());
            a.push((
                "document-edit-symbolic",
                t("Edit").into(),
                Box::new(move || {
                    let w2 = w.clone();
                    crate::ui::compose::edit(&w, &name, &md, move |_, _| w2.toast(t("Saved")));
                }),
            ));
        }
        for (on, path, label) in [(!p.nsfw, if p.nsfw { "/api/unmarknsfw" } else { "/api/marknsfw" }, if p.nsfw { t("Remove NSFW mark") } else { t("Mark as NSFW") }), (!p.spoiler, if p.spoiler { "/api/unspoiler" } else { "/api/spoiler" }, if p.spoiler { t("Remove spoiler mark") } else { t("Mark as spoiler") })] {
            let (w, name) = (win.clone(), p.name.clone());
            let _ = on;
            a.push((
                "app-nsfw-symbolic",
                label.into(),
                Box::new(move || {
                    let n = name.clone();
                    act(&w, t("Saved"), async move { crate::reddit::post(path, &[("id", &n)]).await.map(|_| ()) }, || {});
                }),
            ));
        }
        let (w, name, gone) = (win.clone(), p.name.clone(), on_gone.clone());
        a.push((
            "user-trash-symbolic",
            t("Delete").into(),
            Box::new(move || {
                let (w2, name, gone) = (w.clone(), name.clone(), gone.clone());
                widgets::confirm(&w, t("Delete this post?"), Some(t("It can't be brought back.")), t("Delete"), true, move || {
                    let (n, g) = (name.clone(), gone.clone());
                    act(&w2, t("Deleted"), async move { api::delete(&n).await }, move || g());
                });
            }),
        ));
    } else {
        let (w, name, sub) = (win.clone(), p.name.clone(), p.subreddit.clone());
        a.push(("dialog-warning-symbolic", t("Report").into(), Box::new(move || report(&w, &name, &sub))));
        if p.author != "[deleted]" {
            let (w, au, gone) = (win.clone(), p.author.clone(), on_gone.clone());
            a.push(("action-unavailable-symbolic", f("Block u/{a0}", &[("a0", &p.author)]), Box::new(move || block(&w, &au, Some(gone.clone())))));
        }
    }
    let (w, sub, gone) = (win.clone(), p.subreddit.to_lowercase(), on_gone);
    a.push((
        "funnel-symbolic",
        f("Don't show r/{a0} in Popular and All", &[("a0", &p.subreddit)]),
        Box::new(move || {
            crate::data::prefs::update(|p| {
                if !p.filtered_subs.contains(&sub) {
                    p.filtered_subs.push(sub.clone());
                }
            });
            gone();
            w.toast(t("Filtered; undo in Settings → Filters"));
        }),
    ));
    sheet(win, &p.title.chars().take(60).collect::<String>(), a);
}

/// Sharing a post: its link (to paste anywhere), with the title, or the picture's address.
pub fn share_post(win: &Window, p: &Post) {
    let mut a: Vec<Action> = vec![];
    let (w, l) = (win.clone(), p.web_url());
    a.push(("edit-copy-symbolic", t("Copy link").into(), Box::new(move || widgets::copy(&w, &l))));
    let (w, l) = (win.clone(), format!("{}\n{}", p.title, p.web_url()));
    a.push(("edit-copy-symbolic", t("Copy title and link").into(), Box::new(move || widgets::copy(&w, &l))));
    if !p.is_self && !p.url.is_empty() && !p.url.contains(&p.permalink) {
        let (w, u) = (win.clone(), p.url.clone());
        a.push(("insert-link-symbolic", t("Copy the post's link").into(), Box::new(move || widgets::copy(&w, &u))));
    }
    let (w, l) = (win.clone(), p.web_url());
    a.push(("web-browser-symbolic", t("Open in browser").into(), Box::new(move || widgets::open_url(&w, &l))));
    sheet(win, t("Share"), a);
}

pub fn share_link(win: &Window, link: &str) {
    let mut a: Vec<Action> = vec![];
    let (w, l) = (win.clone(), link.to_string());
    a.push(("edit-copy-symbolic", t("Copy link").into(), Box::new(move || widgets::copy(&w, &l))));
    let (w, l) = (win.clone(), link.to_string());
    a.push(("web-browser-symbolic", t("Open in browser").into(), Box::new(move || widgets::open_url(&w, &l))));
    sheet(win, t("Share"), a);
}

/// Report: the community's rules first, then Reddit's own.
pub fn report(win: &Window, fullname: &str, sub: &str) {
    if need_account(win) {
        return;
    }
    let (w, name, sub) = (win.clone(), fullname.to_string(), sub.to_string());
    crate::rt::spawn_local(async move {
        let s2 = sub.clone();
        let rules = crate::rt::run(async move { api::rules(&s2).await }).await;
        let (sub_rules, site) = rules.unwrap_or_default();
        let mut opts: Vec<((bool, String), String)> = sub_rules.iter().map(|r| ((true, r.reason.clone()), format!("r/{sub}: {}", r.name))).collect();
        opts.extend(site.iter().map(|s| ((false, s.clone()), s.clone())));
        if opts.is_empty() {
            opts.push(((false, "Spam".into()), t("Spam").into()));
        }
        let w2 = w.clone();
        widgets::choose(&w, t("Why are you reporting this?"), Some(t("Reports go to the community's moderators (their rules) or to Reddit (its rules). They're anonymous to the author.")), opts, None, move |(sub_rule, reason)| {
            let n = name.clone();
            act(&w2, t("Thanks, reported"), async move { api::report(&n, &reason, sub_rule).await }, || {});
        });
    });
}

/// Blocks someone after asking; `gone` hides what was on screen from them.
pub fn block(win: &Window, user: &str, gone: Option<Rc<dyn Fn()>>) {
    if need_account(win) {
        return;
    }
    let (w, u) = (win.clone(), user.to_string());
    widgets::confirm(win, &f("Block u/{a0}?", &[("a0", &user)]), Some(t("You won't see their posts and comments, and they can't message you. They aren't told.")), t("Block"), true, move || {
        let (u2, g) = (u.clone(), gone.clone());
        act(&w, t("Blocked"), async move { api::block_user(&u2).await }, move || {
            if let Some(g) = g {
                g();
            }
        });
    });
}
