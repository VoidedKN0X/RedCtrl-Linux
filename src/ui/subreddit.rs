// SPDX-License-Identifier: GPL-3.0-only
//! A community: its banner, picture, name, members and online count, Join, its posts in the
//! chosen order, search within it, posting to it, and About (description, sidebar, rules and
//! post flairs).

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;

use crate::i18n::{f, t};
use crate::reddit::api::{self, Feed, Sort};
use crate::reddit::models::Subreddit;
use crate::ui::feed::{self, FeedView};
use crate::ui::postcard::{need_account, Ctx};
use crate::ui::widgets::{self, Group};
use crate::ui::window::Window;

/// Join / Joined, sent at once.
pub fn join_button(win: &Window, name: &str, joined: bool) -> gtk::Button {
    let b = gtk::Button::builder().css_classes(["join-button"]).valign(gtk::Align::Center).build();
    let st = Rc::new(std::cell::Cell::new(joined));
    let paint = {
        let b = b.clone();
        move |on: bool| {
            b.set_label(if on { t("Joined") } else { t("Join") });
            if on {
                b.remove_css_class("suggested-action");
            } else {
                b.add_css_class("suggested-action");
            }
        }
    };
    let paint = Rc::new(paint);
    paint(joined);
    let (w, n) = (win.clone(), name.to_string());
    b.connect_clicked(move |_| {
        if need_account(&w) {
            return;
        }
        let now = !st.get();
        let go = {
            let (w, n, st, paint) = (w.clone(), n.clone(), st.clone(), paint.clone());
            move || {
                st.set(now);
                paint(now);
                let (w, n, st, paint) = (w.clone(), n.clone(), st.clone(), paint.clone());
                crate::rt::spawn_local(async move {
                    let n2 = n.clone();
                    match crate::rt::run(async move { api::subscribe(&n2, now).await }).await {
                        Ok(()) => {
                            w.toast(&if now { f("Joined r/{a0}", &[("a0", &n)]) } else { f("Left r/{a0}", &[("a0", &n)]) });
                            crate::ui::communities::changed();
                        }
                        Err(e) => {
                            st.set(!now);
                            paint(!now);
                            w.toast(&crate::ui::util::humanize(&e));
                        }
                    }
                });
            }
        };
        if now {
            go();
        } else {
            widgets::confirm(&w, &f("Leave r/{a0}?", &[("a0", &n)]), None, t("Leave"), true, go);
        }
    });
    b
}

fn header(win: &Window, s: &Subreddit) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Vertical, 8);
    b.add_css_class("sub-header");
    if let Some(banner) = &s.banner {
        let a = crate::ui::images::art(Some(banner), -1, 96, None, "banner");
        a.set_hexpand(true);
        b.append(&a);
    }
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    row.add_css_class("sub-title-row");
    row.append(&crate::ui::images::avatar(s.icon.as_deref(), &s.name, 56));
    let col = gtk::Box::new(gtk::Orientation::Vertical, 2);
    col.set_hexpand(true);
    col.set_valign(gtk::Align::Center);
    col.append(&gtk::Label::builder().label(format!("r/{}", s.name)).xalign(0.0).ellipsize(gtk::pango::EllipsizeMode::End).css_classes(["title-3"]).build());
    let mut meta = crate::ui::fmt::members(s.subscribers);
    if s.active > 0 {
        meta.push_str(" · ");
        meta.push_str(&f("{a0} online", &[("a0", &crate::ui::fmt::compact(s.active))]));
    }
    col.append(&gtk::Label::builder().label(meta).xalign(0.0).css_classes(["dim-label", "caption"]).build());
    row.append(&col);
    row.append(&join_button(win, &s.name, s.subscribed));
    b.append(&row);
    if !s.description.is_empty() {
        let l = gtk::Label::builder().label(&s.description).wrap(true).xalign(0.0).lines(3).ellipsize(gtk::pango::EllipsizeMode::End).css_classes(["sub-desc"]).build();
        b.append(&l);
    }
    let about = gtk::Button::builder().css_classes(["flat", "accent"]).halign(gtk::Align::Start).build();
    about.set_child(Some(&adw::ButtonContent::builder().icon_name("dialog-information-symbolic").label(t("About, rules and flairs")).build()));
    let (w, n) = (win.clone(), s.name.clone());
    about.connect_clicked(move |_| about_sheet(&w, &n));
    b.append(&about);
    b
}

/// A community's page (also r/popular, r/all and joined ones like r/a+b).
pub fn open(win: &Window, name: &str, sort: Option<&str>) {
    let name = name.trim_start_matches("r/").to_string();
    let special = name.eq_ignore_ascii_case("popular") || name.eq_ignore_ascii_case("all") || name.contains('+');
    let p = crate::data::prefs::load();
    let sort = Rc::new(RefCell::new(Sort { by: sort.map(str::to_string).unwrap_or_else(|| if p.sort == "best" { "hot".into() } else { p.sort.clone() }), t: p.sort_time.clone() }));
    let top = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let bar = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    bar.add_css_class("feed-header");
    let sb = feed::sort_button(&sort.borrow());
    let spacer = gtk::Box::builder().hexpand(true).build();
    bar.append(&spacer);
    bar.append(&sb);
    let head_slot = gtk::Box::new(gtk::Orientation::Vertical, 0);
    top.append(&head_slot);
    top.append(&bar);
    let feed_kind = match name.to_lowercase().as_str() {
        "popular" => Feed::Popular,
        "all" => Feed::All,
        _ => Feed::Subreddit(name.clone()),
    };
    let view = FeedView::new(win, Some(top.upcast_ref()), Ctx { in_subreddit: !special, on_profile: false }, 24, feed::feed_fn(feed_kind.clone(), sort.borrow().clone()));
    view.reload();
    let (w, s2, v2, fk) = (win.clone(), sort.clone(), view.clone(), feed_kind.clone());
    sb.connect_clicked(move |b| {
        let cur = s2.borrow().clone();
        let (b, s2, v2, fk) = (b.clone(), s2.clone(), v2.clone(), fk.clone());
        feed::choose_sort(&w, &cur, false, move |s| {
            feed::set_sort_label(&b, &s);
            s2.replace(s.clone());
            v2.reload_with(Some(feed::feed_fn(fk.clone(), s)));
        });
    });
    let (page, hb) = widgets::page(&format!("r/{name}"), &view.root);
    page.set_tag(Some("subreddit"));
    let more = gtk::Button::builder().icon_name("view-more-symbolic").tooltip_text(t("More")).css_classes(["square-button"]).valign(gtk::Align::Center).build();
    let post_b = gtk::Button::builder().icon_name("list-add-symbolic").tooltip_text(t("Create a post")).css_classes(["square-button"]).valign(gtk::Align::Center).build();
    let search_b = gtk::Button::builder().icon_name("system-search-symbolic").tooltip_text(t("Search this community")).css_classes(["square-button"]).valign(gtk::Align::Center).build();
    hb.pack_end(&more);
    if !special {
        hb.pack_end(&post_b);
        hb.pack_end(&search_b);
    }
    let (w, n) = (win.clone(), name.clone());
    post_b.connect_clicked(move |_| crate::ui::submit::open(&w, Some(&n)));
    let (w, n) = (win.clone(), name.clone());
    search_b.connect_clicked(move |_| crate::ui::search::open(&w, None, Some(&n)));
    let (w, n) = (win.clone(), name.clone());
    more.connect_clicked(move |_| menu(&w, &n, special));
    if !special {
        let (w, n, slot) = (win.clone(), name.clone(), head_slot.clone());
        crate::rt::spawn_local(async move {
            let n2 = n.clone();
            match crate::rt::run(async move { api::about(&n2).await }).await {
                Ok(s) => {
                    if s.nsfw && !crate::data::prefs::load().show_nsfw {
                        slot.append(&widgets::empty("app-nsfw-symbolic", t("This community is NSFW"), Some(t("Turn on \"Show NSFW content\" in Settings to see it."))));
                    }
                    slot.append(&header(&w, &s));
                }
                Err(e) => slot.append(&widgets::text(&crate::ui::util::humanize(&e), &["dim-label", "sub-error"])),
            }
        });
    }
    win.push(&page);
}

fn menu(win: &Window, name: &str, special: bool) {
    let mut a: Vec<crate::ui::menus::Action> = vec![];
    if !special {
        let (w, n) = (win.clone(), name.to_string());
        a.push(("dialog-information-symbolic", t("About, rules and flairs").into(), Box::new(move || about_sheet(&w, &n))));
        let (w, n) = (win.clone(), name.to_string());
        a.push(("view-list-symbolic", t("Add to a custom feed").into(), Box::new(move || crate::ui::communities::add_to_multi(&w, &n))));
        let (w, n) = (win.clone(), name.to_string());
        a.push(("mail-message-new-symbolic", t("Message the moderators").into(), Box::new(move || crate::ui::compose::message(&w, Some(&format!("r/{n}"))))));
        let (w, n) = (win.clone(), name.to_lowercase());
        a.push((
            "funnel-symbolic",
            t("Don't show in Popular and All").into(),
            Box::new(move || {
                crate::data::prefs::update(|p| {
                    if !p.filtered_subs.contains(&n) {
                        p.filtered_subs.push(n.clone());
                    }
                });
                w.toast(t("Filtered; undo in Settings → Filters"));
            }),
        ));
    }
    let (w, l) = (win.clone(), format!("https://www.reddit.com/r/{name}/"));
    a.push(("send-to-symbolic", t("Share").into(), Box::new(move || crate::ui::menus::share_link(&w, &l))));
    crate::ui::menus::sheet(win, &format!("r/{name}"), a);
}

/// About a community: description, sidebar, rules (tap to read), post flairs, when it began.
pub fn about_sheet(win: &Window, name: &str) {
    let name = name.to_string();
    let n2 = name.clone();
    let w = win.clone();
    let loader = widgets::Loader::new(
        move || {
            let n = n2.clone();
            async move {
                let about = api::about(&n).await?;
                let rules = api::rules(&n).await.unwrap_or_default();
                let flairs = if crate::reddit::auth::signed_in() { api::link_flairs(&n).await.unwrap_or_default() } else { vec![] };
                Ok((about, rules, flairs))
            }
        },
        move |(s, (rules, _site), flairs): (Subreddit, (Vec<crate::reddit::models::Rule>, Vec<String>), Vec<crate::reddit::models::Flair>)| {
            let body = widgets::column();
            body.append(&header(&w, &s));
            if !s.title.is_empty() {
                let g = Group::new(Some(t("About")));
                g.add(&widgets::row(&s.title, Some(&f("Created {a0}", &[("a0", &crate::ui::fmt::date(s.created))])), Some("dialog-information-symbolic")));
                body.append(&g.root);
            }
            if !s.sidebar_html.is_empty() {
                body.append(&widgets::label(t("Sidebar")).tap(|l| l.add_css_class("group-title")));
                let md = crate::ui::md::from_html(&w, &s.sidebar_html, "");
                md.add_css_class("ctrl-card");
                md.set_margin_start(20);
                md.set_margin_end(20);
                body.append(&md);
            }
            let g = Group::new(Some(t("Rules")));
            if rules.is_empty() {
                g.add(&widgets::row(t("This community lists no rules"), None, None));
            }
            for (i, r) in rules.iter().enumerate() {
                let exp = adw::ExpanderRow::builder().title(gtk::glib::markup_escape_text(&format!("{}. {}", i + 1, r.name))).build();
                if !r.description.is_empty() {
                    let l = gtk::Label::builder().label(&r.description).wrap(true).xalign(0.0).margin_start(16).margin_end(16).margin_top(8).margin_bottom(12).build();
                    exp.add_row(&l);
                }
                g.add(&exp);
            }
            body.append(&g.root);
            if !flairs.is_empty() {
                let g = Group::new(Some(t("Post flairs")));
                let fb = gtk::FlowBox::builder().selection_mode(gtk::SelectionMode::None).column_spacing(6).row_spacing(6).margin_start(12).margin_end(12).margin_top(10).margin_bottom(10).build();
                for fl in &flairs {
                    fb.append(&crate::ui::postcard::chip(&fl.text, "chip-flair"));
                }
                g.add(&fb);
                body.append(&g.root);
            }
            widgets::scroll(&body).upcast()
        },
    );
    let (page, _) = widgets::page(&format!("r/{name}"), &loader.stack);
    page.set_tag(Some("about"));
    win.push(&page);
}

trait Tap: Sized {
    fn tap(self, f: impl FnOnce(&Self)) -> Self {
        f(&self);
        self
    }
}
impl Tap for gtk::Label {}
