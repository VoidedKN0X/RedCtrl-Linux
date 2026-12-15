// SPDX-License-Identifier: GPL-3.0-only
//! The Inbox tab: everything, unread, messages, comment replies, post replies, mentions and sent,
//! with reply, mark read/unread, open the conversation in its post, new message and "mark all
//! read". The tab shows how many are unread.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::prelude::*;

use crate::i18n::{f, t};
use crate::reddit::api;
use crate::reddit::models::{Message, Thing};
use crate::ui::widgets;
use crate::ui::window::Window;

thread_local! {
    static BADGE: RefCell<Option<gtk::Label>> = const { RefCell::new(None) };
    static LAST: Cell<i64> = const { Cell::new(0) };
    static FILTER: RefCell<Option<Rc<dyn Fn(String)>>> = const { RefCell::new(None) };
}

/// The label on the Inbox tab showing the unread count.
pub fn set_badge(l: &gtk::Label) {
    BADGE.with(|b| b.replace(Some(l.clone())));
}

fn show_count(n: usize) {
    BADGE.with(|b| {
        if let Some(l) = b.borrow().as_ref() {
            l.set_label(&if n > 99 { "99+".to_string() } else { n.to_string() });
            l.set_visible(n > 0);
        }
    });
}

/// Updates the unread count (at most once a minute).
pub fn refresh_badge() {
    if !crate::reddit::auth::signed_in() {
        show_count(0);
        return;
    }
    let now = crate::data::history::now();
    if now - LAST.with(|l| l.get()) < 60 {
        return;
    }
    LAST.with(|l| l.set(now));
    crate::rt::spawn_local(async {
        if let Ok(items) = crate::rt::run(api::unread()).await {
            show_count(items.len());
        }
    });
}

/// Shows one filter ("unread", "messages", "comments", "selfreply", "mentions", "sent").
pub fn show_filter(which: &str) {
    if let Some(f) = FILTER.with(|f| f.borrow().clone()) {
        f(which.to_string());
    }
}

const FILTERS: [&str; 7] = ["inbox", "unread", "messages", "comments", "selfreply", "mentions", "sent"];

fn filter_name(f: &str) -> &'static str {
    match f {
        "unread" => t("Unread"),
        "messages" => t("Messages"),
        "comments" => t("Comment replies"),
        "selfreply" => t("Post replies"),
        "mentions" => t("Mentions"),
        "sent" => t("Sent"),
        _ => t("All"),
    }
}

pub fn tab(win: &Window) -> gtk::Widget {
    let stack = gtk::Stack::new();
    if !crate::reddit::auth::signed_in() {
        let w = win.clone();
        let e = widgets::empty_with_button("mail-inbox-symbolic", t("Your inbox"), Some(t("Sign in to read and send messages, and get replies and mentions.")), t("Sign in"), move || crate::ui::setup::sign_in(&w));
        return e.upcast();
    }
    let which = Rc::new(RefCell::new("inbox".to_string()));
    let top = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let bar = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    bar.add_css_class("feed-header");
    let list = gtk::Box::new(gtk::Orientation::Vertical, 10);
    list.add_css_class("feed-list");
    let footer = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let after: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(None));
    let loading = Rc::new(Cell::new(false));
    let generation = Rc::new(Cell::new(0u32));
    let load: Rc<RefCell<Option<Rc<dyn Fn(bool)>>>> = Rc::new(RefCell::new(None));
    let loader: Rc<dyn Fn(bool)> = {
        let (w, list, footer, which, after, loading, generation, load2) = (win.clone(), list.clone(), footer.clone(), which.clone(), after.clone(), loading.clone(), generation.clone(), load.clone());
        Rc::new(move |fresh: bool| {
            if fresh {
                generation.set(generation.get() + 1);
                while let Some(c) = list.first_child() {
                    list.remove(&c);
                }
                after.replace(None);
                loading.set(false);
            } else if after.borrow().is_none() {
                return;
            }
            if loading.replace(true) {
                return;
            }
            while let Some(c) = footer.first_child() {
                footer.remove(&c);
            }
            footer.append(&widgets::loading());
            let g = generation.get();
            let (w, list, footer, which, after, loading, generation, load3) = (w.clone(), list.clone(), footer.clone(), which.borrow().clone(), after.clone(), loading.clone(), generation.clone(), load2.clone());
            let a = after.borrow().clone();
            crate::rt::spawn_local(async move {
                let wh = which.clone();
                let r = crate::rt::run(async move { api::inbox(&wh, a).await }).await;
                if generation.get() != g {
                    return;
                }
                loading.set(false);
                while let Some(c) = footer.first_child() {
                    footer.remove(&c);
                }
                match r {
                    Ok(l) => {
                        after.replace(l.after.clone());
                        let mut n = 0;
                        for it in l.items {
                            let m = match it {
                                Thing::Message(m) => *m,
                                Thing::Comment(c) => Message { id: c.id.clone(), name: c.name.clone(), author: c.author.clone(), body: c.body.clone(), body_html: c.body_html.clone(), created: c.created, was_comment: true, kind: "comment_reply".into(), context: c.permalink.clone(), link_title: c.link_title.clone(), subreddit: c.subreddit.clone(), ..Default::default() },
                                _ => continue,
                            };
                            list.append(&item(&w, &m, which == "sent"));
                            n += 1;
                        }
                        if n == 0 && list.first_child().is_none() {
                            footer.append(&widgets::empty("mail-inbox-symbolic", t("Nothing here"), None));
                        }
                    }
                    Err(e) => {
                        let l = load3.clone();
                        footer.append(&widgets::error_view(&e, move || {
                            if let Some(f) = l.borrow().as_ref() {
                                f(true);
                            }
                        }));
                    }
                }
            });
        })
    };
    load.replace(Some(loader.clone()));
    let opts: Vec<(String, String)> = FILTERS.iter().map(|f| (f.to_string(), filter_name(f).to_string())).collect();
    let (wh, l) = (which.clone(), loader.clone());
    let chips = widgets::chips(opts, Some("inbox".to_string()), move |f| {
        wh.replace(f);
        l(true);
    });
    chips.set_hexpand(true);
    bar.append(&chips);
    top.append(&bar);
    let actions = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    actions.set_margin_start(20);
    actions.set_margin_end(20);
    let new_b = gtk::Button::builder().css_classes(["pill-button"]).build();
    new_b.set_child(Some(&adw::ButtonContent::builder().icon_name("mail-message-new-symbolic").label(t("New message")).can_shrink(true).build()));
    let w = win.clone();
    new_b.connect_clicked(move |_| crate::ui::compose::message(&w, None));
    let all_b = gtk::Button::builder().css_classes(["flat"]).build();
    all_b.set_child(Some(&adw::ButtonContent::builder().icon_name("mail-read-symbolic").label(t("Mark all read")).can_shrink(true).build()));
    let (w, l) = (win.clone(), loader.clone());
    all_b.connect_clicked(move |_| {
        let l = l.clone();
        crate::ui::menus::act(&w, t("All read"), api::mark_all_read(), move || {
            show_count(0);
            l(true);
        });
    });
    actions.append(&new_b);
    actions.append(&all_b);
    top.append(&actions);
    let col = gtk::Box::new(gtk::Orientation::Vertical, 0);
    col.append(&top);
    col.append(&list);
    footer.set_margin_bottom(widgets::BOTTOM_CLEARANCE);
    col.append(&footer);
    let sc = widgets::scroll(&col);
    let l = loader.clone();
    sc.vadjustment().connect_value_changed(move |adj| {
        if adj.value() + adj.page_size() * 2.0 >= adj.upper() {
            l(false);
        }
    });
    stack.add_named(&sc, Some("list"));
    loader(true);
    let (wh, l, ch) = (which.clone(), loader.clone(), chips.clone());
    FILTER.with(|f| {
        f.replace(Some(Rc::new(move |x: String| {
            if FILTERS.contains(&x.as_str()) {
                // Press the chip (which loads it).
                let bx = ch.child().and_then(|v| v.first_child()).and_downcast::<gtk::Box>().or_else(|| ch.child().and_downcast::<gtk::Box>());
                let mut c = bx.and_then(|b| b.first_child());
                let mut i = 0;
                while let Some(w) = c {
                    if FILTERS.get(i) == Some(&x.as_str()) {
                        if let Ok(tb) = w.clone().downcast::<gtk::ToggleButton>() {
                            tb.set_active(true);
                        }
                    }
                    c = w.next_sibling();
                    i += 1;
                }
                if *wh.borrow() != x {
                    wh.replace(x);
                    l(true);
                }
            }
        })))
    });
    stack.upcast()
}

/// One inbox item.
fn item(win: &Window, m: &Message, sent: bool) -> gtk::Widget {
    let b = gtk::Box::new(gtk::Orientation::Vertical, 6);
    b.add_css_class("post-card");
    b.add_css_class("inbox-item");
    if m.unread {
        b.add_css_class("unread");
    }
    let head = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let icon = match m.kind.as_str() {
        "username_mention" => "user-info-symbolic",
        "post_reply" | "comment_reply" => "app-comment-symbolic",
        _ => "mail-unread-symbolic",
    };
    head.append(&widgets::row_tile(icon));
    let col = gtk::Box::new(gtk::Orientation::Vertical, 2);
    col.set_hexpand(true);
    let who = if sent { f("To u/{a0}", &[("a0", &m.dest)]) } else { format!("u/{}", m.author) };
    col.append(&gtk::Label::builder().label(&who).xalign(0.0).ellipsize(gtk::pango::EllipsizeMode::End).css_classes(["heading"]).build());
    let what = match m.kind.as_str() {
        "username_mention" => f("mentioned you in r/{a0}", &[("a0", &m.subreddit)]),
        "post_reply" => f("replied to your post in r/{a0}", &[("a0", &m.subreddit)]),
        "comment_reply" => f("replied to your comment in r/{a0}", &[("a0", &m.subreddit)]),
        _ => m.subject.clone(),
    };
    col.append(&gtk::Label::builder().label(format!("{what} · {}", crate::ui::fmt::short_ago(m.created))).xalign(0.0).wrap(true).css_classes(["dim-label", "caption"]).build());
    head.append(&col);
    b.append(&head);
    if !m.link_title.is_empty() {
        b.append(&gtk::Label::builder().label(&m.link_title).xalign(0.0).wrap(true).lines(2).ellipsize(gtk::pango::EllipsizeMode::End).css_classes(["comment-on"]).build());
    }
    b.append(&crate::ui::md::from_html(win, &m.body_html, &m.body));
    for r in &m.replies {
        let rb = gtk::Box::new(gtk::Orientation::Vertical, 4);
        rb.add_css_class("reply");
        rb.append(&gtk::Label::builder().label(format!("u/{} · {}", r.author, crate::ui::fmt::short_ago(r.created))).xalign(0.0).css_classes(["dim-label", "caption"]).build());
        rb.append(&crate::ui::md::from_html(win, &r.body_html, &r.body));
        b.append(&rb);
    }
    let acts = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    if !sent {
        let reply = gtk::Button::builder().css_classes(["flat", "action-button"]).build();
        reply.set_child(Some(&adw::ButtonContent::builder().icon_name("mail-reply-sender-symbolic").label(t("Reply")).can_shrink(true).build()));
        let (w, name, bb) = (win.clone(), m.name.clone(), b.clone());
        reply.connect_clicked(move |_| {
            let bb = bb.clone();
            crate::ui::compose::reply(&w, &name, move |c| {
                let rb = gtk::Label::builder().label(format!("{}: {}", t("You"), c.body)).xalign(0.0).wrap(true).css_classes(["reply"]).build();
                bb.append(&rb);
            });
        });
        acts.append(&reply);
    }
    if m.was_comment && !m.context.is_empty() {
        let ctx = gtk::Button::builder().css_classes(["flat", "action-button"]).build();
        ctx.set_child(Some(&adw::ButtonContent::builder().icon_name("go-jump-symbolic").label(t("Context")).can_shrink(true).build()));
        let (w, c) = (win.clone(), m.context.clone());
        ctx.connect_clicked(move |_| crate::ui::open_link(&w, &format!("https://www.reddit.com{c}")));
        acts.append(&ctx);
    }
    let sp = gtk::Box::builder().hexpand(true).build();
    acts.append(&sp);
    if !sent {
        let unread = Rc::new(Cell::new(m.unread));
        let rb = gtk::Button::builder().css_classes(["flat", "circular"]).build();
        let paint = {
            let rb = rb.clone();
            move |u: bool| {
                rb.set_icon_name(if u { "mail-read-symbolic" } else { "mail-unread-symbolic" });
                rb.set_tooltip_text(Some(if u { t("Mark as read") } else { t("Mark as unread") }));
            }
        };
        paint(m.unread);
        let (w, name, bb, paint) = (win.clone(), m.name.clone(), b.clone(), Rc::new(paint));
        rb.connect_clicked(move |_| {
            let now_unread = !unread.get();
            unread.set(now_unread);
            paint(now_unread);
            if now_unread { bb.add_css_class("unread") } else { bb.remove_css_class("unread") }
            if !now_unread {
                crate::data::notifier::withdraw(&name);
            }
            let n = name.clone();
            LAST.with(|l| l.set(0));
            crate::ui::menus::act(&w, "", async move { api::mark_read(&[n], !now_unread).await }, refresh_badge);
        });
        acts.append(&rb);
        if !m.author.is_empty() && m.author != "[deleted]" {
            let more = gtk::Button::builder().icon_name("view-more-symbolic").css_classes(["flat", "circular"]).tooltip_text(t("More")).build();
            let (w, au) = (win.clone(), m.author.clone());
            more.connect_clicked(move |_| {
                let mut a: Vec<crate::ui::menus::Action> = vec![];
                let (w2, au2) = (w.clone(), au.clone());
                a.push(("avatar-default-symbolic", f("Go to u/{a0}", &[("a0", &au)]), Box::new(move || crate::ui::user::open(&w2, &au2))));
                let (w2, au2) = (w.clone(), au.clone());
                a.push(("action-unavailable-symbolic", f("Block u/{a0}", &[("a0", &au)]), Box::new(move || crate::ui::menus::block(&w2, &au2, None))));
                crate::ui::menus::sheet(&w, &format!("u/{au}"), a);
            });
            acts.append(&more);
        }
    }
    b.append(&acts);
    b.upcast()
}
