// SPDX-License-Identifier: GPL-3.0-only
//! Writing: replies, edits and private messages in Reddit markdown, with buttons for bold,
//! italics, strike-through, code, spoiler, link, quote and list around the selection.

use std::rc::Rc;

use adw::prelude::*;

use crate::i18n::t;
use crate::reddit::api;
use crate::reddit::models::Comment;
use crate::ui::widgets;
use crate::ui::window::Window;

/// The editor: a text view with a markdown toolbar. Returns (widget, buffer).
pub fn editor(initial: &str, placeholder: &str) -> (gtk::Box, gtk::TextBuffer) {
    let b = gtk::Box::new(gtk::Orientation::Vertical, 8);
    let buf = gtk::TextBuffer::new(None);
    buf.set_text(initial);
    let view = gtk::TextView::builder().buffer(&buf).wrap_mode(gtk::WrapMode::WordChar).vexpand(true).top_margin(12).bottom_margin(12).left_margin(12).right_margin(12).css_classes(["editor"]).accepts_tab(false).build();
    view.update_property(&[gtk::accessible::Property::Placeholder(placeholder)]);
    let sc = gtk::ScrolledWindow::builder().child(&view).vexpand(true).min_content_height(200).hscrollbar_policy(gtk::PolicyType::Never).css_classes(["editor-box"]).build();
    let bar = gtk::Box::new(gtk::Orientation::Horizontal, 2);
    bar.add_css_class("md-toolbar");
    let wraps: [(&str, &str, &str, &str); 6] = [
        ("format-text-bold-symbolic", t("Bold"), "**", "**"),
        ("format-text-italic-symbolic", t("Italics"), "*", "*"),
        ("format-text-strikethrough-symbolic", t("Strike-through"), "~~", "~~"),
        ("text-x-generic-symbolic", t("Code"), "`", "`"),
        ("view-conceal-symbolic", t("Spoiler"), ">!", "!<"),
        ("insert-link-symbolic", t("Link"), "[", "](https://)"),
    ];
    for (icon, tip, before, after) in wraps {
        let btn = gtk::Button::builder().icon_name(icon).tooltip_text(tip).css_classes(["flat"]).build();
        let (buf, v) = (buf.clone(), view.clone());
        btn.connect_clicked(move |_| {
            wrap(&buf, before, after);
            v.grab_focus();
        });
        bar.append(&btn);
    }
    for (icon, tip, prefix) in [("format-indent-more-symbolic", t("Quote"), "> "), ("view-list-bullet-symbolic", t("List"), "* ")] {
        let btn = gtk::Button::builder().icon_name(icon).tooltip_text(tip).css_classes(["flat"]).build();
        let (buf, v) = (buf.clone(), view.clone());
        btn.connect_clicked(move |_| {
            let mut it = buf.iter_at_mark(&buf.get_insert());
            it.set_line_offset(0);
            buf.insert(&mut it, prefix);
            v.grab_focus();
        });
        bar.append(&btn);
    }
    let bar_sc = gtk::ScrolledWindow::builder().child(&bar).vscrollbar_policy(gtk::PolicyType::Never).hscrollbar_policy(gtk::PolicyType::External).build();
    b.append(&bar_sc);
    b.append(&sc);
    let v = view.clone();
    gtk::glib::idle_add_local_once(move || {
        v.grab_focus();
    });
    (b, buf)
}

fn wrap(buf: &gtk::TextBuffer, before: &str, after: &str) {
    if let Some((mut s, mut e)) = buf.selection_bounds() {
        let text = buf.text(&s, &e, false).to_string();
        buf.delete(&mut s, &mut e);
        buf.insert(&mut s, &format!("{before}{text}{after}"));
    } else {
        let mut it = buf.iter_at_mark(&buf.get_insert());
        buf.insert(&mut it, &format!("{before}{after}"));
        let mut it = buf.iter_at_mark(&buf.get_insert());
        it.backward_chars(after.chars().count() as i32);
        buf.place_cursor(&it);
    }
}

pub fn text_of(buf: &gtk::TextBuffer) -> String {
    buf.text(&buf.start_iter(), &buf.end_iter(), false).to_string()
}

/// A page with the editor and a Send button; `send` gets the text and says whether to close.
fn page(win: &Window, title: &str, top: Option<gtk::Widget>, initial: &str, send_label: &str, send: impl Fn(String, gtk::Button) + 'static) {
    let body = gtk::Box::new(gtk::Orientation::Vertical, 10);
    body.add_css_class("compose");
    if let Some(t) = top {
        body.append(&t);
    }
    let (ed, buf) = editor(initial, t("Write in Markdown"));
    body.append(&ed);
    let clamp = adw::Clamp::builder().maximum_size(720).child(&body).vexpand(true).build();
    let (page, header) = widgets::page(title, &clamp);
    page.set_tag(Some("compose"));
    let sendb = gtk::Button::builder().label(send_label).css_classes(["suggested-action", "pill-button"]).valign(gtk::Align::Center).build();
    header.pack_end(&sendb);
    let send = Rc::new(send);
    sendb.connect_clicked(move |b| {
        let text = text_of(&buf);
        if text.trim().is_empty() {
            return;
        }
        b.set_sensitive(false);
        send(text, b.clone());
    });
    win.push(&page);
}

/// Replies to a post, comment or message; `done` gets the new comment.
pub fn reply(win: &Window, parent: &str, done: impl Fn(Comment) + 'static) {
    let (w, parent) = (win.clone(), parent.to_string());
    let done = Rc::new(done);
    page(win, t("Reply"), None, "", t("Send"), move |text, b| {
        let (w, parent, done) = (w.clone(), parent.clone(), done.clone());
        crate::rt::spawn_local(async move {
            let t2 = text.clone();
            match crate::rt::run(async move { api::reply(&parent, &t2).await }).await {
                Ok(c) => {
                    w.pop();
                    w.toast(t("Sent"));
                    let c = c.unwrap_or_else(|| Comment { body: text, author: crate::reddit::auth::username().unwrap_or_default(), created: crate::data::history::now(), likes: Some(true), score: 1, ..Default::default() });
                    done(c);
                }
                Err(e) => {
                    b.set_sensitive(true);
                    w.toast(&crate::ui::util::humanize(&e));
                }
            }
        });
    });
}

/// Edits your post or comment; `done` gets the new markdown and HTML.
pub fn edit(win: &Window, fullname: &str, current: &str, done: impl Fn(String, String) + 'static) {
    let (w, name) = (win.clone(), fullname.to_string());
    let done = Rc::new(done);
    page(win, t("Edit"), None, current, t("Save"), move |text, b| {
        let (w, name, done) = (w.clone(), name.clone(), done.clone());
        crate::rt::spawn_local(async move {
            let t2 = text.clone();
            match crate::rt::run(async move { api::edit(&name, &t2).await }).await {
                Ok(v) => {
                    w.pop();
                    let html = v.get("body_html").or_else(|| v.get("selftext_html")).and_then(|x| x.as_str()).unwrap_or_default().to_string();
                    done(text, html);
                }
                Err(e) => {
                    b.set_sensitive(true);
                    w.toast(&crate::ui::util::humanize(&e));
                }
            }
        });
    });
}

/// A new private message (to someone, with a subject).
pub fn message(win: &Window, to: Option<&str>) {
    if crate::ui::postcard::need_account(win) {
        return;
    }
    let top = gtk::Box::new(gtk::Orientation::Vertical, 8);
    let to_e = gtk::Entry::builder().placeholder_text(t("To (username, or r/community for its moderators)")).text(to.unwrap_or("")).build();
    let subj = gtk::Entry::builder().placeholder_text(t("Subject")).build();
    top.append(&to_e);
    top.append(&subj);
    let w = win.clone();
    page(win, t("New message"), Some(top.upcast()), "", t("Send"), move |text, b| {
        let to = to_e.text().trim().trim_start_matches("u/").trim_start_matches("/u/").to_string();
        let to = if let Some(s) = to.strip_prefix("r/") { format!("/r/{s}") } else { to };
        let subject = subj.text().trim().to_string();
        if to.is_empty() || subject.is_empty() {
            w.toast(t("Fill in who it's for and a subject"));
            b.set_sensitive(true);
            return;
        }
        let w = w.clone();
        crate::rt::spawn_local(async move {
            match crate::rt::run(async move { api::compose(&to, &subject, &text).await }).await {
                Ok(()) => {
                    w.pop();
                    w.toast(t("Sent"));
                }
                Err(e) => {
                    b.set_sensitive(true);
                    w.toast(&crate::ui::util::humanize(&e));
                }
            }
        });
    });
}
