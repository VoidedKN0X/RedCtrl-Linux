// SPDX-License-Identifier: GPL-3.0-only
//! A post with its comments: the whole text (Reddit markdown with spoilers, tables and code),
//! pictures, galleries, video, link, poll results, the crosspost it shares, votes and actions, then
//! the comments in the chosen order. A link to one comment shows that thread with "View all".

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;

use crate::i18n::{f, p, t};
use crate::reddit::api;
use crate::reddit::models::{Node, Post};
use crate::ui::comments::{self, Thread};
use crate::ui::postcard::{self, Ctx};
use crate::ui::widgets;
use crate::ui::window::Window;

/// Opens a post known from a feed (shown at once, comments follow).
pub fn open(win: &Window, post: &Post) {
    crate::data::history::opened(post);
    show(win, &post.id, Some(post.clone()), None, None);
}

/// Opens a post by id (from a link), optionally one comment's thread.
pub fn open_id(win: &Window, id: &str, comment: Option<String>, context: Option<u32>) {
    show(win, id, None, comment, context);
}

fn show(win: &Window, id: &str, known: Option<Post>, focus: Option<String>, context: Option<u32>) {
    let body = widgets::column();
    body.add_css_class("post-page");
    let (page, header) = widgets::page(&known.as_ref().map(|p| format!("r/{}", p.subreddit)).unwrap_or_default(), &widgets::scroll(&body));
    let sort = Rc::new(RefCell::new(crate::data::prefs::load().comment_sort));
    let sort_b = gtk::Button::builder().icon_name("view-sort-descending-symbolic").tooltip_text(t("Sort comments")).css_classes(["square-button"]).valign(gtk::Align::Center).build();
    let menu_b = gtk::Button::builder().icon_name("view-more-symbolic").tooltip_text(t("More")).css_classes(["square-button"]).valign(gtk::Align::Center).build();
    header.pack_end(&menu_b);
    header.pack_end(&sort_b);
    let post_box = gtk::Box::new(gtk::Orientation::Vertical, 10);
    post_box.add_css_class("post-full");
    body.append(&post_box);
    let comments_head = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    comments_head.add_css_class("comments-head");
    let comments_label = gtk::Label::builder().label(t("Comments")).xalign(0.0).hexpand(true).css_classes(["heading"]).build();
    comments_head.append(&comments_label);
    let sort_label = gtk::Label::builder().label(crate::ui::feed::sort_name(&sort.borrow())).css_classes(["dim-label", "caption"]).build();
    comments_head.append(&sort_label);
    body.append(&comments_head);
    let focus_bar = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    focus_bar.add_css_class("focus-bar");
    focus_bar.set_visible(focus.is_some());
    focus_bar.append(&gtk::Label::builder().label(t("You're viewing one thread")).hexpand(true).xalign(0.0).css_classes(["caption"]).build());
    let all_b = gtk::Button::builder().label(t("View all comments")).css_classes(["flat", "accent"]).build();
    focus_bar.append(&all_b);
    body.append(&focus_bar);
    let tree = gtk::Box::new(gtk::Orientation::Vertical, 0);
    tree.add_css_class("comment-tree");
    body.append(&tree);
    let status = gtk::Box::new(gtk::Orientation::Vertical, 0);
    body.append(&status);

    let shown_post: Rc<RefCell<Option<Post>>> = Rc::new(RefCell::new(None));
    let w = win.clone();
    let render_post = {
        let (post_box, page, shown_post, comments_label) = (post_box.clone(), page.clone(), shown_post.clone(), comments_label.clone());
        let (tree, sort) = (tree.clone(), sort.clone());
        move |p: &Post| {
            while let Some(c) = post_box.first_child() {
                post_box.remove(&c);
            }
            page.set_title(&format!("r/{}", p.subreddit));
            shown_post.replace(Some(p.clone()));
            comments_label.set_label(&crate::ui::fmt::comments(p.num_comments));
            fill_post(&w, &post_box, p, {
                let (w, tree, sort, p2) = (w.clone(), tree.clone(), sort.clone(), p.clone());
                Rc::new(move || {
                    if postcard::need_account(&w) {
                        return;
                    }
                    let (w2, tree, sort, p3) = (w.clone(), tree.clone(), sort.clone(), p2.clone());
                    crate::ui::compose::reply(&w, &p2.name, move |c| {
                        let th = Thread { link_id: p3.name.clone(), post_id: p3.id.clone(), op: p3.author.clone(), sort: sort.clone(), locked: p3.locked };
                        tree.prepend(&comments::comment(&w2, &th, c, 0));
                    });
                })
            });
        }
    };
    let render_post = Rc::new(render_post);
    if let Some(p) = &known {
        render_post(p);
    } else {
        post_box.append(&widgets::loading());
    }

    // Loads the post (fresh: votes, counts) and its comments.
    let load: Rc<RefCell<Option<Rc<dyn Fn(Option<String>)>>>> = Rc::new(RefCell::new(None));
    let loader: Rc<dyn Fn(Option<String>)> = {
        let (w, id, tree, status, sort, render_post, focus_bar) = (win.clone(), id.to_string(), tree.clone(), status.clone(), sort.clone(), render_post.clone(), focus_bar.clone());
        let load2 = load.clone();
        Rc::new(move |focus: Option<String>| {
            while let Some(c) = tree.first_child() {
                tree.remove(&c);
            }
            while let Some(c) = status.first_child() {
                status.remove(&c);
            }
            status.append(&widgets::loading());
            focus_bar.set_visible(focus.is_some());
            let (w, id, tree, status, sort, render_post, load3) = (w.clone(), id.clone(), tree.clone(), status.clone(), sort.clone(), render_post.clone(), load2.clone());
            let s = sort.borrow().clone();
            let fc = focus.clone();
            crate::rt::spawn_local(async move {
                let id2 = id.clone();
                let r = crate::rt::run(async move { api::comments(&id2, &s, fc.as_deref(), context).await }).await;
                while let Some(c) = status.first_child() {
                    status.remove(&c);
                }
                match r {
                    Ok((post, nodes)) => {
                        crate::data::history::opened(&post);
                        render_post(&post);
                        let th = Thread { link_id: post.name.clone(), post_id: post.id.clone(), op: post.author.clone(), sort: sort.clone(), locked: post.locked };
                        if nodes.is_empty() {
                            status.append(&widgets::empty("app-comment-symbolic", t("No comments yet"), if post.locked { Some(t("Comments are locked")) } else { Some(t("Be the first to say something")) }));
                        }
                        comments::fill(&w, &th, &tree, nodes, 0);
                    }
                    Err(e) => {
                        let l = load3.clone();
                        let fc = focus.clone();
                        status.append(&widgets::error_view(&e, move || {
                            if let Some(f) = l.borrow().as_ref() {
                                f(fc.clone());
                            }
                        }));
                    }
                }
            });
        })
    };
    load.replace(Some(loader.clone()));
    // The loader holds itself (through `load`, for Retry): let go of it when the page closes.
    crate::ui::release::on_close(&page, move || {
        load.take();
    });
    let focus_now = Rc::new(RefCell::new(focus.clone()));
    loader(focus.clone());
    let (l, fnow) = (loader.clone(), focus_now.clone());
    all_b.connect_clicked(move |_| {
        fnow.replace(None);
        l(None);
    });
    // Sort.
    let (w, l, s2, fnow) = (win.clone(), loader.clone(), sort.clone(), focus_now.clone());
    sort_b.connect_clicked(move |_| {
        let opts: Vec<(String, String)> = api::COMMENT_SORTS.iter().map(|s| (s.to_string(), crate::ui::feed::sort_name(s).to_string())).collect();
        let (l, s2, fnow, sl) = (l.clone(), s2.clone(), fnow.clone(), sort_label.clone());
        let cur = s2.borrow().clone();
        widgets::choose(&w, t("Sort comments by"), None, opts, Some(cur), move |v| {
            sl.set_label(crate::ui::feed::sort_name(&v));
            s2.replace(v);
            l(fnow.borrow().clone());
        });
    });
    let (w, sp) = (win.clone(), shown_post.clone());
    menu_b.connect_clicked(move |_| {
        if let Some(p) = sp.borrow().clone() {
            let w2 = w.clone();
            crate::ui::menus::post(&w, &p, Rc::new(move || w2.pop()));
        }
    });
    win.push(&page);
}

/// The post itself on its page.
fn fill_post(win: &Window, b: &gtk::Box, p: &Post, on_reply: Rc<dyn Fn()>) {
    b.append(&postcard::byline(win, p, Ctx::default()));
    if !p.author_flair.is_empty() {
        b.append(&postcard::chip(&p.author_flair, "chip-flair"));
    }
    b.append(&gtk::Label::builder().label(&p.title).wrap(true).wrap_mode(gtk::pango::WrapMode::WordChar).xalign(0.0).selectable(true).css_classes(["post-title-big"]).build());
    if let Some(tg) = postcard::tags(p) {
        b.append(&tg);
    }
    if p.removed {
        b.append(&widgets::text(t("This post was removed."), &["dim-label"]));
    }
    if let Some(x) = &p.crosspost {
        b.append(&postcard::crosspost(win, x));
    } else if let Some(m) = postcard::media(win, p) {
        b.append(&m);
    }
    // Gallery captions and links.
    if !p.gallery.is_empty() && p.gallery.iter().any(|g| !g.caption.is_empty()) {
        let caps: Vec<String> = p.gallery.iter().enumerate().filter(|(_, g)| !g.caption.is_empty()).map(|(i, g)| format!("{}. {}", i + 1, g.caption)).collect();
        b.append(&widgets::text(&caps.join("\n"), &["caption", "dim-label"]));
    }
    if !p.selftext_html.trim().is_empty() || !p.selftext.trim().is_empty() {
        let text = crate::ui::md::from_html(win, &p.selftext_html, &p.selftext);
        if p.spoiler && crate::data::prefs::load().blur_spoilers {
            b.append(&crate::ui::media::cover(&text, t("Spoiler")));
        } else {
            b.append(&text);
        }
    }
    if let Some(poll) = &p.poll {
        b.append(&poll_view(poll));
    }
    b.append(&postcard::actions(win, p, None));
    if !p.locked && !p.archived {
        let reply = gtk::Button::builder().css_classes(["add-comment"]).build();
        reply.set_child(Some(&adw::ButtonContent::builder().icon_name("app-comment-symbolic").label(t("Add a comment")).can_shrink(true).build()));
        reply.connect_clicked(move |_| on_reply());
        b.append(&reply);
    } else {
        b.append(&widgets::text(if p.archived { t("This post is archived: no new comments or votes.") } else { t("Comments are locked") }, &["dim-label", "caption"]));
    }
}

/// A poll's options with their results (voting in polls isn't in Reddit's public API).
fn poll_view(poll: &crate::reddit::models::Poll) -> gtk::Widget {
    let b = gtk::Box::new(gtk::Orientation::Vertical, 8);
    b.add_css_class("poll");
    let open = poll.ends_at > crate::data::history::now();
    for o in &poll.options {
        let row = gtk::Box::new(gtk::Orientation::Vertical, 4);
        let line = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let mine = poll.voted.as_deref() == Some(o.id.as_str());
        line.append(&gtk::Label::builder().label(&o.text).wrap(true).xalign(0.0).hexpand(true).css_classes(if mine { vec!["heading"] } else { vec![] }).build());
        if let Some(v) = o.votes {
            let pct = if poll.total > 0 { v as f64 * 100.0 / poll.total as f64 } else { 0.0 };
            line.append(&gtk::Label::builder().label(format!("{pct:.0}%")).css_classes(["numeric", "caption"]).build());
            let bar = gtk::LevelBar::builder().min_value(0.0).max_value(100.0).value(pct).build();
            row.append(&line);
            row.append(&bar);
        } else {
            row.append(&line);
        }
        if mine {
            row.add_css_class("poll-mine");
        }
        b.append(&row);
    }
    let foot = if open {
        f("{a0} · voting ends {a1}", &[("a0", &p("{n} vote", "{n} votes", poll.total, &[])), ("a1", &crate::ui::fmt::date(poll.ends_at))])
    } else {
        f("{a0} · voting closed", &[("a0", &p("{n} vote", "{n} votes", poll.total, &[]))])
    };
    b.append(&gtk::Label::builder().label(foot).xalign(0.0).css_classes(["dim-label", "caption"]).build());
    if open && poll.options.iter().all(|o| o.votes.is_none()) {
        b.append(&gtk::Label::builder().label(t("Results show once you've voted on reddit.com or voting has ended.")).wrap(true).xalign(0.0).css_classes(["dim-label", "caption"]).build());
    }
    b.upcast()
}

#[allow(dead_code)]
fn _unused(_: Node) {}
