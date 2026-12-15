// SPDX-License-Identifier: GPL-3.0-only
//! A post in a feed: where and who, the title and flair, its picture, gallery, video, link or text,
//! and the vote pill, comments, save and share. Two layouts: cards with big pictures, or compact
//! rows with the picture small on the side. NSFW and spoilers are covered when the settings say so.

use std::cell::Cell;
use std::rc::Rc;

use adw::prelude::*;

use crate::i18n::t;
use crate::reddit::models::{Kind, Post};
use crate::ui::fmt;
use crate::ui::window::Window;

/// Where a card is shown (what it leaves out).
#[derive(Clone, Copy, Default)]
pub struct Ctx {
    /// Inside a subreddit: no "r/name" on each card.
    pub in_subreddit: bool,
    /// On a profile: no "u/name".
    pub on_profile: bool,
}

/// Asks to sign in first (votes, saves, replies need an account).
pub fn need_account(win: &Window) -> bool {
    if crate::reddit::auth::signed_in() {
        return false;
    }
    let w = win.clone();
    crate::ui::widgets::confirm(win, t("Sign in first"), Some(t("Voting, saving, commenting and posting need your Reddit account.")), t("Sign in"), false, move || crate::ui::setup::sign_in(&w));
    true
}

/// Up, score, down: a vote sent at once (and undone when Reddit says no).
pub fn vote_pill(win: &Window, fullname: &str, likes: Option<bool>, score: i64, hidden_score: bool, closed: bool) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    b.add_css_class("vote-pill");
    let up = gtk::Button::builder().css_classes(["flat", "vote-up"]).tooltip_text(t("Upvote")).build();
    let down = gtk::Button::builder().css_classes(["flat", "vote-down"]).tooltip_text(t("Downvote")).build();
    let label = gtk::Label::builder().css_classes(["vote-score", "numeric"]).build();
    b.append(&up);
    b.append(&label);
    b.append(&down);
    let state = Rc::new(Cell::new(likes));
    let base = score - match likes {
        Some(true) => 1,
        Some(false) => -1,
        None => 0,
    };
    let paint = {
        let (up, down, label, b) = (up.clone(), down.clone(), label.clone(), b.clone());
        move |l: Option<bool>| {
            up.set_icon_name(if l == Some(true) { "app-upvote-filled-symbolic" } else { "app-upvote-symbolic" });
            down.set_icon_name(if l == Some(false) { "app-downvote-filled-symbolic" } else { "app-downvote-symbolic" });
            for c in ["voted-up", "voted-down"] {
                b.remove_css_class(c);
            }
            match l {
                Some(true) => b.add_css_class("voted-up"),
                Some(false) => b.add_css_class("voted-down"),
                None => {}
            }
            let s = base + match l {
                Some(true) => 1,
                Some(false) => -1,
                None => 0,
            };
            label.set_label(&if hidden_score { "•".to_string() } else { fmt::compact(s) });
            label.set_tooltip_text(Some(&fmt::points(s)));
        }
    };
    let paint = Rc::new(paint);
    paint(likes);
    for (btn, dir) in [(up.clone(), true), (down.clone(), false)] {
        let (w, st, paint, name) = (win.clone(), state.clone(), paint.clone(), fullname.to_string());
        btn.set_sensitive(!closed);
        btn.connect_clicked(move |_| {
            if need_account(&w) {
                return;
            }
            let before = st.get();
            let now = if before == Some(dir) { None } else { Some(dir) };
            st.set(now);
            paint(now);
            crate::ui::widgets::haptic("button-pressed");
            let (w, st, paint, name) = (w.clone(), st.clone(), paint.clone(), name.clone());
            crate::rt::spawn_local(async move {
                let d = match now {
                    Some(true) => 1,
                    Some(false) => -1,
                    None => 0,
                };
                if let Err(e) = crate::rt::run(async move { crate::reddit::api::vote(&name, d).await }).await {
                    st.set(before);
                    paint(before);
                    w.toast(&crate::ui::util::humanize(&e));
                }
            });
        });
    }
    b
}

/// A small coloured chip (flair, NSFW, spoiler).
pub fn chip(text: &str, css: &str) -> gtk::Label {
    gtk::Label::builder().label(text).css_classes(["chip", css]).ellipsize(gtk::pango::EllipsizeMode::End).max_width_chars(24).valign(gtk::Align::Center).build()
}

/// "r/sub · u/author · 3h" with the subreddit's picture.
pub fn byline(win: &Window, p: &Post, ctx: Ctx) -> gtk::Box {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    row.add_css_class("byline");
    if !ctx.in_subreddit {
        row.append(&crate::ui::images::avatar(p.subreddit_icon.as_deref(), &p.subreddit, 22));
        // Long names shorten (…) instead of widening the card past the screen.
        let sub = gtk::Button::builder().child(&gtk::Label::builder().label(format!("r/{}", p.subreddit)).ellipsize(gtk::pango::EllipsizeMode::End).build()).css_classes(["flat", "link-button", "byline-sub"]).build();
        let (w, s) = (win.clone(), p.subreddit.clone());
        sub.connect_clicked(move |_| crate::ui::subreddit::open(&w, &s, None));
        row.append(&sub);
    }
    if !ctx.on_profile {
        let a = gtk::Button::builder().child(&gtk::Label::builder().label(format!("u/{}", p.author)).ellipsize(gtk::pango::EllipsizeMode::End).build()).css_classes(["flat", "link-button", "byline-user"]).build();
        let (w, u) = (win.clone(), p.author.clone());
        a.set_sensitive(p.author != "[deleted]");
        a.connect_clicked(move |_| crate::ui::user::open(&w, &u));
        row.append(&a);
    }
    let mut tail = fmt::short_ago(p.created);
    if p.edited {
        tail.push_str(" · ");
        tail.push_str(t("edited"));
    }
    row.append(&gtk::Label::builder().label(format!("· {tail}")).css_classes(["dim-label", "caption"]).build());
    if p.stickied {
        row.append(&gtk::Image::builder().icon_name("view-pin-symbolic").pixel_size(14).tooltip_text(t("Pinned")).css_classes(["pinned"]).build());
    }
    if p.locked {
        row.append(&gtk::Image::builder().icon_name("system-lock-screen-symbolic").pixel_size(14).tooltip_text(t("Locked")).css_classes(["dim-label"]).build());
    }
    row
}

/// Flair and tags under the title.
pub fn tags(p: &Post) -> Option<gtk::Box> {
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    if p.nsfw {
        b.append(&chip("NSFW", "chip-nsfw"));
    }
    if p.spoiler {
        b.append(&chip(t("Spoiler"), "chip-spoiler"));
    }
    if !p.flair.is_empty() {
        b.append(&chip(&p.flair, "chip-flair"));
    }
    if p.poll.is_some() {
        b.append(&chip(t("Poll"), "chip-flair"));
    }
    (b.first_child().is_some()).then_some(b)
}

fn should_cover(p: &Post) -> Option<&'static str> {
    let prefs = crate::data::prefs::load();
    if p.nsfw && prefs.blur_nsfw {
        Some("NSFW")
    } else if p.spoiler && prefs.blur_spoilers {
        Some(t("Spoiler"))
    } else {
        None
    }
}

/// The post's media in full width (cards and the post page).
pub fn media(win: &Window, p: &Post) -> Option<gtk::Widget> {
    let w: gtk::Widget = match p.kind {
        Kind::Image => {
            let img = p.preview.clone()?;
            crate::ui::media::picture(win, &img, vec![img.clone()], 0)
        }
        Kind::Gallery => crate::ui::media::gallery(win, &p.gallery),
        Kind::Video => {
            let v = p.video.clone()?;
            let poster = p.preview.as_ref().map(|i| i.for_width(crate::ui::media::wanted_width()));
            let aspect = if v.height > 0 { v.width as f64 / v.height as f64 } else { p.preview.as_ref().map(|i| i.aspect()).unwrap_or(16.0 / 9.0) };
            crate::player::view::Player::new(win, &v, poster.as_deref(), aspect).widget()
        }
        Kind::Link | Kind::Embed => link_preview(win, p),
        Kind::Text => return None,
    };
    Some(match should_cover(p) {
        Some(label) => crate::ui::media::cover(&w, label).upcast(),
        None => w,
    })
}

/// A link post: its picture (when there is one) and the site, tap opens it.
pub fn link_preview(win: &Window, p: &Post) -> gtk::Widget {
    let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
    b.add_css_class("link-card");
    if let Some(img) = &p.preview {
        let pic = gtk::Picture::builder().content_fit(gtk::ContentFit::Cover).hexpand(true).build();
        let ratio = img.aspect().clamp(1.3, 2.4);
        crate::ui::images::load(&pic, &img.for_width(crate::ui::media::wanted_width()), crate::ui::images::Fit::content(ratio, true));
        let frame = crate::ui::media::sized(&pic, ratio);
        b.append(&frame);
    }
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    row.add_css_class("link-row");
    row.append(&gtk::Image::from_icon_name(if p.kind == Kind::Embed { "video-x-generic-symbolic" } else { "web-browser-symbolic" }));
    row.append(&gtk::Label::builder().label(if p.domain.is_empty() { p.url.clone() } else { p.domain.clone() }).ellipsize(gtk::pango::EllipsizeMode::End).hexpand(true).xalign(0.0).css_classes(["caption"]).build());
    row.append(&gtk::Image::from_icon_name("go-jump-symbolic"));
    b.append(&row);
    let btn = gtk::Button::builder().child(&b).css_classes(["flat", "media-button"]).build();
    let (w, u) = (win.clone(), p.url.clone());
    btn.connect_clicked(move |_| crate::ui::md::open(&w, &u));
    btn.upcast()
}

/// "Crossposted from r/x": the original post as a small card inside.
pub fn crosspost(win: &Window, orig: &Post) -> gtk::Widget {
    let b = gtk::Box::new(gtk::Orientation::Vertical, 6);
    b.add_css_class("crosspost");
    b.append(&byline(win, orig, Ctx::default()));
    b.append(&gtk::Label::builder().label(&orig.title).wrap(true).xalign(0.0).css_classes(["crosspost-title"]).build());
    if let Some(m) = media(win, orig) {
        b.append(&m);
    }
    let btn = gtk::Button::builder().child(&b).css_classes(["flat", "media-button"]).build();
    let (w, o) = (win.clone(), orig.clone());
    btn.connect_clicked(move |_| crate::ui::post::open(&w, &o));
    btn.upcast()
}

/// Save on/off (sent at once).
pub fn save_button(win: &Window, fullname: &str, saved: bool) -> gtk::Button {
    let b = gtk::Button::builder().css_classes(["flat", "action-button"]).build();
    let st = Rc::new(Cell::new(saved));
    let paint = {
        let b = b.clone();
        move |on: bool| {
            b.set_icon_name(if on { "starred-symbolic" } else { "non-starred-symbolic" });
            b.set_tooltip_text(Some(if on { t("Unsave") } else { t("Save") }));
            if on { b.add_css_class("accent") } else { b.remove_css_class("accent") }
        }
    };
    let paint = Rc::new(paint);
    paint(saved);
    let (w, name) = (win.clone(), fullname.to_string());
    b.connect_clicked(move |_| {
        if need_account(&w) {
            return;
        }
        let now = !st.get();
        st.set(now);
        paint(now);
        let (w, st, paint, name) = (w.clone(), st.clone(), paint.clone(), name.clone());
        crate::rt::spawn_local(async move {
            match crate::rt::run(async move { crate::reddit::api::save(&name, now).await }).await {
                Ok(()) => w.toast(if now { t("Saved") } else { t("Removed from saved") }),
                Err(e) => {
                    st.set(!now);
                    paint(!now);
                    w.toast(&crate::ui::util::humanize(&e));
                }
            }
        });
    });
    b
}

/// The row under a post: vote pill, comments, save, share.
pub fn actions(win: &Window, p: &Post, on_comments: Option<Rc<dyn Fn()>>) -> gtk::Box {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    row.add_css_class("post-actions");
    row.append(&vote_pill(win, &p.name, p.likes, p.score, false, p.archived));
    let c = gtk::Button::builder().css_classes(["flat", "action-button", "comments-button"]).tooltip_text(t("Comments")).build();
    let inner = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    inner.append(&gtk::Image::from_icon_name("app-comment-symbolic"));
    inner.append(&gtk::Label::builder().label(fmt::compact(p.num_comments)).css_classes(["numeric"]).build());
    c.set_child(Some(&inner));
    match on_comments {
        Some(f) => {
            c.connect_clicked(move |_| f());
        }
        None => {
            let (w, pp) = (win.clone(), p.clone());
            c.connect_clicked(move |_| crate::ui::post::open(&w, &pp));
        }
    }
    row.append(&c);
    let spacer = gtk::Box::builder().hexpand(true).build();
    row.append(&spacer);
    row.append(&save_button(win, &p.name, p.saved));
    let share = gtk::Button::builder().icon_name("send-to-symbolic").css_classes(["flat", "action-button"]).tooltip_text(t("Share")).build();
    let (w, pp) = (win.clone(), p.clone());
    share.connect_clicked(move |_| crate::ui::menus::share_post(&w, &pp));
    row.append(&share);
    row
}

/// One post as a card (or compact row) in a feed. `on_gone` removes it (hidden, blocked).
pub fn card(win: &Window, p: &Post, ctx: Ctx, on_gone: Rc<dyn Fn()>) -> gtk::Widget {
    let prefs = crate::data::prefs::load();
    let compact = prefs.layout == "compact";
    let b = gtk::Box::new(gtk::Orientation::Vertical, 8);
    b.add_css_class("post-card");
    if prefs.dim_read && crate::data::history::was_opened(&p.id) {
        b.add_css_class("read");
    }
    // Byline with the ⋮ menu.
    let head = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    let by = byline(win, p, ctx);
    by.set_hexpand(true);
    head.append(&by);
    let more = gtk::Button::builder().icon_name("view-more-symbolic").css_classes(["flat", "circular", "more-button"]).tooltip_text(t("More")).valign(gtk::Align::Center).build();
    let (w, pp, gone) = (win.clone(), p.clone(), on_gone.clone());
    more.connect_clicked(move |_| crate::ui::menus::post(&w, &pp, gone.clone()));
    head.append(&more);
    b.append(&head);
    let title = gtk::Label::builder().label(&p.title).wrap(true).wrap_mode(gtk::pango::WrapMode::WordChar).xalign(0.0).css_classes(["post-title"]).build();
    if compact {
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        let col = gtk::Box::new(gtk::Orientation::Vertical, 6);
        col.set_hexpand(true);
        col.append(&title);
        if let Some(tg) = tags(p) {
            col.append(&tg);
        }
        row.append(&col);
        if let Some(th) = p.preview.as_ref().map(|i| i.for_width(216)).or_else(|| p.thumbnail.clone()).or_else(|| p.gallery.first().map(|i| i.for_width(216))) {
            let a = crate::ui::images::art(Some(&th), 72, 72, None, "thumb");
            a.set_valign(gtk::Align::Start);
            let w: gtk::Widget = match should_cover(p) {
                Some(l) => crate::ui::media::cover(&a, l).upcast(),
                None => a.upcast(),
            };
            row.append(&w);
        }
        b.append(&row);
    } else {
        b.append(&title);
        if let Some(tg) = tags(p) {
            b.append(&tg);
        }
        if let Some(x) = &p.crosspost {
            b.append(&crosspost(win, x));
        } else if let Some(m) = media(win, p) {
            b.append(&m);
        } else if p.kind == Kind::Text && !p.selftext.trim().is_empty() {
            let excerpt: String = p.selftext.chars().take(400).collect();
            let l = gtk::Label::builder().label(excerpt.replace('\n', " ")).wrap(true).lines(3).ellipsize(gtk::pango::EllipsizeMode::End).xalign(0.0).css_classes(["post-excerpt"]).build();
            let cover_it = p.spoiler && prefs.blur_spoilers;
            if cover_it {
                b.append(&crate::ui::media::cover(&l, t("Spoiler")));
            } else {
                b.append(&l);
            }
        }
    }
    b.append(&actions(win, p, None));
    // Tapping the card (not a button: those take their own taps) opens the post.
    let tap = gtk::GestureClick::new();
    let (w, pp, bb) = (win.clone(), p.clone(), b.clone());
    tap.connect_released(move |g, n, _, _| {
        if n == 1 && g.current_button() <= 1 {
            bb.add_css_class("read");
            crate::ui::post::open(&w, &pp);
        }
    });
    b.add_controller(tap);
    b.upcast()
}

/// Posts kept from a page (never ads; filtered subreddits and words; NSFW only when allowed).
pub fn keep(p: &Post) -> bool {
    let prefs = crate::data::prefs::load();
    if p.promoted || p.hidden {
        return false;
    }
    if p.nsfw && !prefs.show_nsfw {
        return false;
    }
    let sub = p.subreddit.to_lowercase();
    if prefs.filtered_subs.iter().any(|s| *s == sub) {
        return false;
    }
    let title = p.title.to_lowercase();
    !prefs.filtered_words.iter().any(|w| !w.is_empty() && title.contains(w.as_str()))
}
