// SPDX-License-Identifier: GPL-3.0-only
//! Reddit text on screen: the blocks of reddit::html as GTK widgets. Links to Reddit open in the
//! app, others in the browser; spoilers stay covered until tapped; code and tables scroll
//! sideways; a paragraph that is only a picture link (pictures in comments) shows the picture.

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;

use crate::reddit::html::{self, Block};
use crate::ui::window::Window;

const HIDDEN: &str = "bgcolor=\"#6B6470\" fgcolor=\"#6B6470\"";

/// A label for Reddit markup, with working links and spoilers.
pub fn label(win: &Window, markup: &str, css: &[&str]) -> gtk::Label {
    let l = gtk::Label::builder().wrap(true).wrap_mode(gtk::pango::WrapMode::WordChar).xalign(0.0).selectable(false).build();
    for c in css {
        l.add_css_class(c);
    }
    let src = Rc::new(markup.to_string());
    let revealed: Rc<RefCell<Vec<u32>>> = Rc::new(RefCell::new(vec![]));
    let set = {
        let (l, src, revealed) = (l.clone(), src.clone(), revealed.clone());
        move || {
            let m = html::spoilers(&src, &revealed.borrow(), HIDDEN);
            // Bad markup never shows as nothing: fall back to the plain text.
            if html::valid_markup(&m) {
                l.set_markup(&m);
            } else {
                l.set_text(&html::plain(&src));
            }
        }
    };
    set();
    let w = win.clone();
    l.connect_activate_link(move |_, uri| {
        if let Some(n) = uri.strip_prefix("spoiler:").and_then(|n| n.parse::<u32>().ok()) {
            revealed.borrow_mut().push(n);
            set();
            return gtk::glib::Propagation::Stop;
        }
        open(&w, uri);
        gtk::glib::Propagation::Stop
    });
    l
}

/// A link from a post or comment.
pub fn open(win: &Window, uri: &str) {
    if uri.starts_with("mailto:") {
        crate::ui::widgets::open_url(win, uri);
        return;
    }
    crate::ui::open_link(win, uri)
}

/// Picture links worth showing as the picture.
fn image_link(markup: &str) -> Option<String> {
    let m = markup.trim();
    let rest = m.strip_prefix("<a href=\"")?;
    let (href, after) = rest.split_once('"')?;
    let close = after.find("</a>")?;
    if !after[close + 4..].trim().is_empty() {
        return None;
    }
    let href = html::unescape(href);
    let host_ok = href.starts_with("https://preview.redd.it/") || href.starts_with("https://i.redd.it/") || href.starts_with("https://i.imgur.com/");
    let ext_ok = [".jpg", ".jpeg", ".png", ".webp"].iter().any(|e| href.split('?').next().unwrap_or("").to_lowercase().ends_with(e));
    (host_ok && ext_ok).then_some(href)
}

/// The blocks as a column of widgets.
pub fn view(win: &Window, blocks: &[Block]) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Vertical, 8);
    b.add_css_class("md");
    for blk in blocks {
        b.append(&block(win, blk));
    }
    b
}

/// Reddit's HTML straight to widgets.
pub fn from_html(win: &Window, html_src: &str, fallback_md: &str) -> gtk::Box {
    let blocks = if html_src.trim().is_empty() { html::from_plain(fallback_md) } else { html::parse(html_src) };
    view(win, &blocks)
}

fn block(win: &Window, blk: &Block) -> gtk::Widget {
    match blk {
        Block::Para(m) => {
            if let Some(src) = image_link(m) {
                return inline_image(win, &src);
            }
            label(win, m, &["md-p"]).upcast()
        }
        Block::Heading(level, m) => label(win, m, &[if *level <= 2 { "md-h1" } else { "md-h3" }]).upcast(),
        Block::Quote(inner) => {
            let v = view(win, inner);
            v.add_css_class("md-quote");
            v.upcast()
        }
        Block::List { ordered, start, items } => {
            let col = gtk::Box::new(gtk::Orientation::Vertical, 4);
            for (i, item) in items.iter().enumerate() {
                let row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
                let mark = if *ordered { format!("{}.", *start as usize + i) } else { "•".to_string() };
                row.append(&gtk::Label::builder().label(mark).valign(gtk::Align::Start).css_classes(["md-bullet"]).build());
                let v = view(win, item);
                v.set_hexpand(true);
                row.append(&v);
                col.append(&row);
            }
            col.upcast()
        }
        Block::Code(code) => {
            let l = gtk::Label::builder().label(code).xalign(0.0).selectable(true).css_classes(["md-code"]).build();
            let sc = gtk::ScrolledWindow::builder().vscrollbar_policy(gtk::PolicyType::Never).hscrollbar_policy(gtk::PolicyType::Automatic).child(&l).css_classes(["md-code-box"]).build();
            sc.upcast()
        }
        Block::Table(rows) => {
            let g = gtk::Grid::builder().column_spacing(14).row_spacing(6).css_classes(["md-table"]).build();
            for (r, row) in rows.iter().enumerate() {
                for (c, cell) in row.iter().enumerate() {
                    let l = label(win, cell, &[]);
                    l.set_wrap(false);
                    g.attach(&l, c as i32, r as i32, 1, 1);
                }
            }
            gtk::ScrolledWindow::builder().vscrollbar_policy(gtk::PolicyType::Never).hscrollbar_policy(gtk::PolicyType::Automatic).child(&g).build().upcast()
        }
        Block::Rule => gtk::Separator::new(gtk::Orientation::Horizontal).upcast(),
    }
}

fn inline_image(win: &Window, src: &str) -> gtk::Widget {
    let pic = gtk::Picture::builder().content_fit(gtk::ContentFit::Contain).can_shrink(true).height_request(180).css_classes(["md-image"]).halign(gtk::Align::Start).build();
    crate::ui::images::load(&pic, src, crate::ui::images::Fit::of(-1, 180, false));
    let b = gtk::Button::builder().child(&pic).css_classes(["flat", "md-image-button"]).halign(gtk::Align::Start).build();
    let (w, s) = (win.clone(), src.to_string());
    b.connect_clicked(move |_| crate::ui::media::view_images(&w, vec![crate::reddit::models::Image { url: s.clone(), ..Default::default() }], 0));
    b.upcast()
}
