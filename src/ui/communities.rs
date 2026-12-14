// SPDX-License-Identifier: GPL-3.0-only
//! The Communities tab: your custom feeds (multireddits) and the communities you joined, with a
//! filter box; leave one with its ⋮; make and delete custom feeds and add communities to them.
//! Without an account: Reddit's popular communities.

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;

use crate::i18n::{f, p, t};
use crate::reddit::api::{self, Feed, Sort};
use crate::reddit::models::{Multi, Subreddit};
use crate::ui::feed::{self, FeedView};
use crate::ui::postcard::Ctx;
use crate::ui::widgets::{self, Group};
use crate::ui::window::Window;

thread_local! {
    static SUBS: RefCell<Vec<Subreddit>> = const { RefCell::new(Vec::new()) };
    static MULTIS: RefCell<Vec<Multi>> = const { RefCell::new(Vec::new()) };
    static RELOAD: RefCell<Option<Rc<dyn Fn()>>> = const { RefCell::new(None) };
}

/// Your communities as last loaded.
pub fn cached() -> Vec<Subreddit> {
    SUBS.with(|s| s.borrow().clone())
}

/// Something changed (joined, left, a feed made): load again.
pub fn changed() {
    if let Some(f) = RELOAD.with(|r| r.borrow().clone()) {
        f();
    }
}

pub fn tab(win: &Window) -> gtk::Widget {
    let body = widgets::column();
    body.set_margin_bottom(widgets::BOTTOM_CLEARANCE);
    let filter = gtk::SearchEntry::builder().placeholder_text(t("Filter your communities")).margin_start(20).margin_end(20).margin_top(6).build();
    body.append(&filter);
    let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
    body.append(&content);
    let scroll = widgets::scroll(&body);
    let render = {
        let (w, content, filter) = (win.clone(), content.clone(), filter.clone());
        Rc::new(move |subs: &[Subreddit], multis: &[Multi], signed_in: bool| {
            while let Some(c) = content.first_child() {
                content.remove(&c);
            }
            let q = filter.text().to_lowercase();
            // Quick feeds.
            let g = Group::new(Some(t("Feeds")));
            for (name, label, icon) in [("popular", t("Popular"), "starred-symbolic"), ("all", t("All"), "view-app-grid-symbolic")] {
                let w2 = w.clone();
                g.add(&widgets::nav_row(label, None, Some(icon), move || crate::ui::subreddit::open(&w2, name, None)));
            }
            if signed_in {
                for (what, label, icon) in [("saved", t("Saved"), "starred-symbolic"), ("history", t("History"), "document-open-recent-symbolic")] {
                    let w2 = w.clone();
                    g.add(&widgets::nav_row(label, None, Some(icon), move || crate::ui::open_target(&w2, what)));
                }
            }
            content.append(&g.root);
            if signed_in {
                let g = Group::new(Some(t("Custom feeds")));
                for m in multis.iter().filter(|m| q.is_empty() || m.display_name.to_lowercase().contains(&q)) {
                    let (w2, m2) = (w.clone(), m.clone());
                    let r = widgets::nav_row(&m.display_name, Some(&p("{n} community", "{n} communities", m.subreddits.len() as i64, &[])), Some("view-list-symbolic"), move || open_multi(&w2, &m2.path, &m2.display_name));
                    let del = gtk::Button::builder().icon_name("user-trash-symbolic").css_classes(["flat", "circular"]).valign(gtk::Align::Center).tooltip_text(t("Delete")).build();
                    let (w3, m3) = (w.clone(), m.clone());
                    del.connect_clicked(move |_| {
                        let (w4, path) = (w3.clone(), m3.path.clone());
                        widgets::confirm(&w3, &f("Delete {a0}?", &[("a0", &m3.display_name)]), Some(t("The communities in it stay joined.")), t("Delete"), true, move || {
                            let p2 = path.clone();
                            crate::ui::menus::act(&w4, t("Deleted"), async move { api::delete_multi(&p2).await }, changed);
                        });
                    });
                    r.add_suffix(&del);
                    g.add(&r);
                }
                let w2 = w.clone();
                g.add(&widgets::button_row(t("New custom feed"), None, Some("list-add-symbolic"), move || new_multi(&w2, None)));
                content.append(&g.root);
            }
            let title = if signed_in { t("Your communities") } else { t("Popular communities") };
            let g = Group::new(Some(title));
            let mut n = 0;
            for s in subs.iter().filter(|s| q.is_empty() || s.name.to_lowercase().contains(&q)) {
                if s.nsfw && !crate::data::prefs::load().show_nsfw {
                    continue;
                }
                n += 1;
                let (w2, name) = (w.clone(), s.name.clone());
                let r = widgets::nav_row(&format!("r/{}", s.name), Some(&crate::ui::fmt::members(s.subscribers)), None, move || crate::ui::subreddit::open(&w2, &name, None));
                r.add_prefix(&crate::ui::images::avatar(s.icon.as_deref(), &s.name, 36));
                g.add(&r);
            }
            if n == 0 {
                g.add(&widgets::row(if q.is_empty() { t("No communities yet") } else { t("No match") }, None, None));
            }
            if !signed_in {
                g.set_footer(Some(t("Sign in to see the communities you joined and your custom feeds.")));
            }
            content.append(&g.root);
        })
    };
    let state: Rc<RefCell<(Vec<Subreddit>, Vec<Multi>, bool)>> = Rc::new(RefCell::new((vec![], vec![], false)));
    let (r2, st) = (render.clone(), state.clone());
    filter.connect_search_changed(move |_| {
        let s = st.borrow();
        r2(&s.0, &s.1, s.2);
    });
    let reload: Rc<dyn Fn()> = {
        let (content, render, state) = (content.clone(), render.clone(), state.clone());
        Rc::new(move || {
            while let Some(c) = content.first_child() {
                content.remove(&c);
            }
            content.append(&widgets::loading());
            let (content, render, state) = (content.clone(), render.clone(), state.clone());
            crate::rt::spawn_local(async move {
                let signed = crate::reddit::auth::signed_in();
                let r = crate::rt::run(async move {
                    if signed {
                        let subs = api::subscriptions().await?;
                        let multis = api::multis().await.unwrap_or_default();
                        anyhow::Ok((subs, multis))
                    } else {
                        let l = crate::reddit::models::listing(&crate::reddit::get("/subreddits/popular", &[("limit", "50".into())]).await?);
                        let subs = l.items.into_iter().filter_map(|t| if let crate::reddit::models::Thing::Subreddit(s) = t { Some(*s) } else { None }).collect();
                        Ok((subs, vec![]))
                    }
                })
                .await;
                match r {
                    Ok((subs, multis)) => {
                        if signed {
                            SUBS.with(|s| s.replace(subs.clone()));
                            MULTIS.with(|m| m.replace(multis.clone()));
                        }
                        state.replace((subs.clone(), multis.clone(), signed));
                        render(&subs, &multis, signed);
                    }
                    Err(e) => {
                        while let Some(c) = content.first_child() {
                            content.remove(&c);
                        }
                        content.append(&widgets::error_view(&e, changed));
                    }
                }
            });
        })
    };
    RELOAD.with(|r| r.replace(Some(reload.clone())));
    reload();
    scroll.upcast()
}

/// A custom feed's posts.
pub fn open_multi(win: &Window, path: &str, name: &str) {
    let p = crate::data::prefs::load();
    let sort = Rc::new(RefCell::new(Sort { by: if p.sort == "best" { "hot".into() } else { p.sort.clone() }, t: p.sort_time.clone() }));
    let bar = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    bar.add_css_class("feed-header");
    let spacer = gtk::Box::builder().hexpand(true).build();
    bar.append(&spacer);
    let sb = feed::sort_button(&sort.borrow());
    bar.append(&sb);
    let fk = Feed::Multi(path.to_string());
    let view = FeedView::new(win, Some(bar.upcast_ref()), Ctx::default(), 24, feed::feed_fn(fk.clone(), sort.borrow().clone()));
    view.reload();
    let (w, s2, v2) = (win.clone(), sort.clone(), view.clone());
    sb.connect_clicked(move |b| {
        let cur = s2.borrow().clone();
        let (b, s2, v2, fk) = (b.clone(), s2.clone(), v2.clone(), fk.clone());
        feed::choose_sort(&w, &cur, false, move |s| {
            feed::set_sort_label(&b, &s);
            s2.replace(s.clone());
            v2.reload_with(Some(feed::feed_fn(fk.clone(), s)));
        });
    });
    let (page, _) = widgets::page(name, &view.root);
    page.set_tag(Some("multi"));
    win.push(&page);
}

/// Makes a custom feed (optionally with a first community).
pub fn new_multi(win: &Window, first: Option<String>) {
    let w = win.clone();
    widgets::prompt(win, t("New custom feed"), Some(t("A private feed of the communities you put in it.")), "", t("Name"), t("Create"), gtk::InputPurpose::FreeForm, move |name| {
        let name = name.trim().to_string();
        if name.is_empty() {
            return;
        }
        let subs: Vec<String> = first.iter().cloned().collect();
        crate::ui::menus::act(&w, t("Created"), async move { api::create_multi(&name, &subs).await }, changed);
    });
}

/// Adds a community to one of your custom feeds (or a new one).
pub fn add_to_multi(win: &Window, sub: &str) {
    if crate::ui::postcard::need_account(win) {
        return;
    }
    let multis = MULTIS.with(|m| m.borrow().clone());
    let mut opts: Vec<(String, String)> = multis.iter().map(|m| (m.path.clone(), m.display_name.clone())).collect();
    opts.push((String::new(), t("New custom feed").to_string()));
    let (w, s) = (win.clone(), sub.to_string());
    widgets::choose(win, t("Add to a custom feed"), None, opts, None, move |path| {
        if path.is_empty() {
            new_multi(&w, Some(s.clone()));
            return;
        }
        let s2 = s.clone();
        crate::ui::menus::act(&w, t("Added"), async move { api::multi_add(&path, &s2, true).await }, changed);
    });
}
