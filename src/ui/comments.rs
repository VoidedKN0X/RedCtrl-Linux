// SPDX-License-Identifier: GPL-3.0-only
//! The comment tree: each comment with its author (OP, moderator), flair, score and age, the
//! text, and votes, reply and ⋮ (save, share, copy, edit, delete, report, block); tap the header
//! to fold a comment with its replies; "load more" and "continue this thread" fetch the rest.
//! Long trees are built in small steps so the page shows at once.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;

use adw::prelude::*;

use crate::i18n::{f, p, t};
use crate::reddit::models::{Comment, More, Node};
use crate::ui::postcard;
use crate::ui::window::Window;

/// What the tree needs to know about its post.
#[derive(Clone)]
pub struct Thread {
    pub link_id: String,
    pub post_id: String,
    pub op: String,
    pub sort: Rc<RefCell<String>>,
    pub locked: bool,
}

/// Counts a node with all its replies.
fn count(nodes: &[Node]) -> i64 {
    nodes
        .iter()
        .map(|n| match n {
            Node::Comment(c) => 1 + count(&c.replies),
            Node::More(m) => m.count,
        })
        .sum()
}

/// Fills `into` with `nodes`, a few at a time.
pub fn fill(win: &Window, th: &Thread, into: &gtk::Box, nodes: Vec<Node>, depth: i32) {
    let queue = Rc::new(RefCell::new(nodes.into_iter().collect::<VecDeque<_>>()));
    let (w, th, into) = (win.clone(), th.clone(), into.clone());
    // The first ones right away, then a batch per frame.
    let mut first = 8;
    loop {
        let next = queue.borrow_mut().pop_front();
        let Some(n) = next else { return };
        into.append(&node(&w, &th, n, depth));
        first -= 1;
        if first == 0 {
            break;
        }
    }
    gtk::glib::idle_add_local(move || {
        for _ in 0..4 {
            let next = queue.borrow_mut().pop_front();
            let Some(n) = next else { return gtk::glib::ControlFlow::Break };
            if into.root().is_none() {
                return gtk::glib::ControlFlow::Break;
            }
            into.append(&node(&w, &th, n, depth));
        }
        gtk::glib::ControlFlow::Continue
    });
}

fn node(win: &Window, th: &Thread, n: Node, depth: i32) -> gtk::Widget {
    match n {
        Node::Comment(c) => comment(win, th, *c, depth),
        Node::More(m) => more(win, th, m, depth),
    }
}

/// "Load 12 more replies" / "Continue this thread".
fn more(win: &Window, th: &Thread, m: More, depth: i32) -> gtk::Widget {
    let cont = m.children.is_empty() || m.id == "_" || m.count == 0;
    let label = if cont { t("Continue this thread").to_string() } else { p("Load {n} more reply", "Load {n} more replies", m.count.max(m.children.len() as i64), &[]) };
    let b = gtk::Button::builder().label(label).css_classes(["flat", "more-comments"]).halign(gtk::Align::Start).build();
    let holder = gtk::Box::new(gtk::Orientation::Vertical, 0);
    holder.append(&b);
    let (w, th) = (win.clone(), th.clone());
    let h2 = holder.clone();
    b.connect_clicked(move |b| {
        if cont {
            let parent = m.parent.trim_start_matches("t1_").to_string();
            crate::ui::post::open_id(&w, &th.post_id, Some(parent), None);
            return;
        }
        b.set_sensitive(false);
        b.set_label(t("Loading…"));
        let (w, th, h2, b, kids) = (w.clone(), th.clone(), h2.clone(), b.clone(), m.children.clone());
        let sort = th.sort.borrow().clone();
        let link = th.link_id.clone();
        crate::rt::spawn_local(async move {
            match crate::rt::run(async move { crate::reddit::api::more_children(&link, &kids, &sort).await }).await {
                Ok(nodes) => {
                    h2.remove(&b);
                    fill(&w, &th, &h2, nodes, depth);
                }
                Err(e) => {
                    b.set_sensitive(true);
                    b.set_label(t("Retry"));
                    w.toast(&crate::ui::util::humanize(&e));
                }
            }
        });
    });
    holder.upcast()
}

/// One comment with its replies.
pub fn comment(win: &Window, th: &Thread, c: Comment, depth: i32) -> gtk::Widget {
    let root = gtk::Box::new(gtk::Orientation::Vertical, 4);
    root.add_css_class("comment");
    // Indented up to 5 levels (a phone is narrow); deeper replies keep the rail but not the step.
    if depth > 0 && depth <= 5 {
        root.add_css_class("reply");
        root.add_css_class(&format!("depth-{}", (depth - 1) % 6));
    }
    // Header: author, badges, score, age; tap folds.
    let head = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    head.add_css_class("comment-head");
    let author = gtk::Label::builder().label(if c.deleted() { "[deleted]".to_string() } else { format!("u/{}", c.author) }).css_classes(["comment-author"]).ellipsize(gtk::pango::EllipsizeMode::End).build();
    if c.is_op || (!th.op.is_empty() && c.author == th.op) {
        author.add_css_class("op");
    }
    if c.distinguished == "moderator" {
        author.add_css_class("mod");
    }
    head.append(&author);
    if c.is_op {
        head.append(&postcard::chip("OP", "chip-op"));
    }
    if c.distinguished == "moderator" {
        head.append(&postcard::chip("MOD", "chip-mod"));
    }
    if !c.author_flair.is_empty() {
        head.append(&postcard::chip(&c.author_flair, "chip-flair"));
    }
    if c.stickied {
        head.append(&gtk::Image::builder().icon_name("view-pin-symbolic").pixel_size(12).css_classes(["pinned"]).build());
    }
    let mut meta = crate::ui::fmt::short_ago(c.created);
    if c.edited {
        meta.push_str(" · ");
        meta.push_str(t("edited"));
    }
    head.append(&gtk::Label::builder().label(format!("· {meta}")).css_classes(["dim-label", "caption"]).build());
    let folded_note = gtk::Label::builder().css_classes(["dim-label", "caption"]).hexpand(true).xalign(1.0).visible(false).build();
    head.append(&folded_note);
    root.append(&head);
    let body = gtk::Box::new(gtk::Orientation::Vertical, 4);
    let text = crate::ui::md::from_html(win, &c.body_html, &c.body);
    body.append(&text);
    // Pictures put in the comment that aren't links in the text.
    if !c.images.is_empty() && !c.body_html.contains("preview.redd.it") {
        let imgs = c.images.clone();
        for (i, im) in c.images.iter().enumerate() {
            let pic = gtk::Picture::builder().content_fit(gtk::ContentFit::Contain).height_request(160).halign(gtk::Align::Start).build();
            crate::ui::images::load(&pic, &im.for_width(480), crate::ui::images::Fit::of(-1, 160, false));
            let b = gtk::Button::builder().child(&pic).css_classes(["flat", "media-button"]).halign(gtk::Align::Start).build();
            let (w, all) = (win.clone(), imgs.clone());
            b.connect_clicked(move |_| crate::ui::media::view_images(&w, all.clone(), i));
            body.append(&b);
        }
    }
    // Actions.
    let acts = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    acts.add_css_class("comment-actions");
    acts.append(&postcard::vote_pill(win, &c.name, c.likes, c.score, c.score_hidden, c.locked));
    let reply = gtk::Button::builder().css_classes(["flat", "action-button"]).tooltip_text(t("Reply")).build();
    if depth < 3 {
        reply.set_child(Some(&adw::ButtonContent::builder().icon_name("mail-reply-sender-symbolic").label(t("Reply")).can_shrink(true).build()));
    } else {
        reply.set_icon_name("mail-reply-sender-symbolic");
    }
    reply.set_sensitive(!c.locked && !th.locked && !c.deleted());
    acts.append(&reply);
    let sp = gtk::Box::builder().hexpand(true).build();
    acts.append(&sp);
    let more_b = gtk::Button::builder().icon_name("view-more-symbolic").css_classes(["flat", "circular"]).tooltip_text(t("More")).build();
    acts.append(&more_b);
    body.append(&acts);
    root.append(&body);
    let children = gtk::Box::new(gtk::Orientation::Vertical, 0);
    children.add_css_class("comment-children");
    root.append(&children);
    let n_replies = count(&c.replies);
    let replies = c.replies.clone();
    fill(win, th, &children, replies, depth + 1);
    // Fold.
    let fold = {
        let (body, children, note) = (body.clone(), children.clone(), folded_note.clone());
        move || {
            let open = !body.is_visible();
            body.set_visible(open);
            children.set_visible(open);
            note.set_visible(!open);
            note.set_label(&if n_replies > 0 { p("+{n} reply", "+{n} replies", n_replies, &[]) } else { t("folded").to_string() });
        }
    };
    let fold = Rc::new(fold);
    if c.collapsed {
        fold();
    }
    let tap = gtk::GestureClick::new();
    let f2 = fold.clone();
    tap.connect_released(move |_, _, _, _| f2());
    head.add_controller(tap);
    // Reply: the new comment goes on top of the replies.
    let (w, th2, ch, name) = (win.clone(), th.clone(), children.clone(), c.name.clone());
    reply.connect_clicked(move |_| {
        if postcard::need_account(&w) {
            return;
        }
        let (w2, th2, ch) = (w.clone(), th2.clone(), ch.clone());
        crate::ui::compose::reply(&w, &name, move |new| {
            let wdg = comment(&w2, &th2, new, depth + 1);
            ch.prepend(&wdg);
        });
    });
    let cell = Rc::new(RefCell::new(c));
    let (w, body2, text_holder, root2) = (win.clone(), body.clone(), Rc::new(RefCell::new(text)), root.clone());
    let fold3 = fold.clone();
    more_b.connect_clicked(move |_| {
        comment_menu(&w, &cell, &body2, &text_holder, &root2, fold3.clone());
    });
    root.upcast()
}

fn comment_menu(win: &Window, cell: &Rc<RefCell<Comment>>, body: &gtk::Box, text: &Rc<RefCell<gtk::Box>>, root: &gtk::Box, fold: Rc<dyn Fn()>) {
    let c = cell.borrow().clone();
    let mine = crate::reddit::auth::username().is_some_and(|u| u.eq_ignore_ascii_case(&c.author));
    let link = format!("https://www.reddit.com{}", c.permalink);
    let mut a: Vec<(&'static str, String, Box<dyn Fn()>)> = vec![];
    a.push(("go-up-symbolic", t("Fold").into(), Box::new(move || fold())));
    let (w, l) = (win.clone(), link.clone());
    a.push(("send-to-symbolic", t("Share").into(), Box::new(move || crate::ui::menus::share_link(&w, &l))));
    let (w, body_md) = (win.clone(), c.body.clone());
    a.push(("edit-copy-symbolic", t("Copy text").into(), Box::new(move || crate::ui::widgets::copy(&w, &body_md))));
    if mine {
        let (w, cell2, body2, text2) = (win.clone(), cell.clone(), body.clone(), text.clone());
        a.push((
            "document-edit-symbolic",
            t("Edit").into(),
            Box::new(move || {
                let cur = cell2.borrow().clone();
                let (w2, cell3, body3, text3) = (w.clone(), cell2.clone(), body2.clone(), text2.clone());
                crate::ui::compose::edit(&w, &cur.name, &cur.body, move |md, html| {
                    let new = crate::ui::md::from_html(&w2, &html, &md);
                    let old = text3.replace(new.clone());
                    body3.remove(&old);
                    body3.prepend(&new);
                    let mut c = cell3.borrow_mut();
                    c.body = md;
                    c.body_html = html;
                });
            }),
        ));
        let (w, name, root2) = (win.clone(), c.name.clone(), root.clone());
        a.push((
            "user-trash-symbolic",
            t("Delete").into(),
            Box::new(move || {
                let (w2, name, root2) = (w.clone(), name.clone(), root2.clone());
                crate::ui::widgets::confirm(&w, t("Delete this comment?"), None, t("Delete"), true, move || {
                    let (w3, name, root3) = (w2.clone(), name.clone(), root2.clone());
                    crate::rt::spawn_local(async move {
                        match crate::rt::run(async move { crate::reddit::api::delete(&name).await }).await {
                            Ok(()) => {
                                root3.set_sensitive(false);
                                root3.set_opacity(0.5);
                                w3.toast(t("Deleted"));
                            }
                            Err(e) => w3.toast(&crate::ui::util::humanize(&e)),
                        }
                    });
                });
            }),
        ));
    } else if !c.deleted() {
        let (w, name, sub) = (win.clone(), c.name.clone(), c.subreddit.clone());
        a.push(("dialog-warning-symbolic", t("Report").into(), Box::new(move || crate::ui::menus::report(&w, &name, &sub))));
        let (w, who) = (win.clone(), c.author.clone());
        a.push(("action-unavailable-symbolic", f("Block u/{a0}", &[("a0", &c.author)]), Box::new(move || crate::ui::menus::block(&w, &who, None))));
    }
    let save_label = if c.saved { t("Unsave") } else { t("Save") };
    let (w, cell2) = (win.clone(), cell.clone());
    a.insert(
        1,
        (
            "starred-symbolic",
            save_label.into(),
            Box::new(move || {
                if postcard::need_account(&w) {
                    return;
                }
                let (name, on) = { let c = cell2.borrow(); (c.name.clone(), !c.saved) };
                let (w2, cell3) = (w.clone(), cell2.clone());
                crate::rt::spawn_local(async move {
                    match crate::rt::run(async move { crate::reddit::api::save(&name, on).await }).await {
                        Ok(()) => {
                            cell3.borrow_mut().saved = on;
                            w2.toast(if on { t("Saved") } else { t("Removed from saved") });
                        }
                        Err(e) => w2.toast(&crate::ui::util::humanize(&e)),
                    }
                });
            }),
        ),
    );
    crate::ui::menus::sheet(win, &format!("u/{}", c.author), a);
}
