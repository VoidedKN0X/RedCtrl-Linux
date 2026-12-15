// SPDX-License-Identifier: GPL-3.0-only
//! Posting: pick a community, a title, then text (Markdown), a link or a picture (uploaded
//! through Reddit's own media upload), a flair when the community has them, NSFW and spoiler
//! marks, and whether replies reach your inbox. The community's posting rules show on top.

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;

use crate::i18n::t;
use crate::reddit::api::{self, Submission};
use crate::reddit::models::Flair;
use crate::ui::widgets::{self, Group};
use crate::ui::window::Window;

struct Form {
    sub: RefCell<String>,
    kind: RefCell<String>,
    image: RefCell<Option<(String, String, Vec<u8>)>>,
    flairs: RefCell<Vec<Flair>>,
    flair: RefCell<Option<Flair>>,
}

fn mime_for(name: &str) -> Option<&'static str> {
    let n = name.to_lowercase();
    if n.ends_with(".jpg") || n.ends_with(".jpeg") {
        Some("image/jpeg")
    } else if n.ends_with(".png") {
        Some("image/png")
    } else if n.ends_with(".gif") {
        Some("image/gif")
    } else if n.ends_with(".webp") {
        Some("image/webp")
    } else {
        None
    }
}

pub fn open(win: &Window, sub: Option<&str>) {
    if crate::ui::postcard::need_account(win) {
        return;
    }
    let form = Rc::new(Form { sub: RefCell::new(sub.unwrap_or("").trim_start_matches("r/").to_string()), kind: RefCell::new("self".into()), image: RefCell::new(None), flairs: RefCell::new(vec![]), flair: RefCell::new(None) });
    let body = gtk::Box::new(gtk::Orientation::Vertical, 12);
    body.add_css_class("compose");
    // Community.
    let sub_b = gtk::Button::builder().css_classes(["community-picker"]).build();
    let set_sub_label = {
        let b = sub_b.clone();
        move |s: &str| {
            b.set_child(Some(&adw::ButtonContent::builder().icon_name("app-communities-symbolic").label(if s.is_empty() { t("Choose a community").to_string() } else { format!("r/{s}") }).can_shrink(true).build()));
        }
    };
    set_sub_label(&form.sub.borrow());
    body.append(&sub_b);
    let rules = gtk::Label::builder().wrap(true).xalign(0.0).css_classes(["dim-label", "caption"]).visible(false).build();
    body.append(&rules);
    let title = gtk::Entry::builder().placeholder_text(t("Title")).max_length(300).css_classes(["title-entry"]).build();
    body.append(&title);
    let stack = gtk::Stack::builder().vhomogeneous(false).build();
    let (ed, buf) = crate::ui::compose::editor("", t("Text (optional)"));
    stack.add_named(&ed, Some("self"));
    let url = gtk::Entry::builder().placeholder_text("https://").input_purpose(gtk::InputPurpose::Url).build();
    stack.add_named(&url, Some("link"));
    let img_box = gtk::Box::new(gtk::Orientation::Vertical, 8);
    let img_pic = gtk::Picture::builder().height_request(200).content_fit(gtk::ContentFit::Contain).visible(false).build();
    let img_b = gtk::Button::builder().css_classes(["pill-button"]).halign(gtk::Align::Start).build();
    img_b.set_child(Some(&adw::ButtonContent::builder().icon_name("insert-image-symbolic").label(t("Choose a picture")).can_shrink(true).build()));
    img_box.append(&img_pic);
    img_box.append(&img_b);
    stack.add_named(&img_box, Some("image"));
    let kinds = widgets::chips(vec![("self".to_string(), t("Text").to_string()), ("link".into(), t("Link").into()), ("image".into(), t("Picture").into())], Some("self".to_string()), {
        let (form, stack) = (form.clone(), stack.clone());
        move |k: String| {
            stack.set_visible_child_name(&k);
            form.kind.replace(k);
        }
    });
    body.append(&kinds);
    body.append(&stack);
    // Options.
    let g = Group::new(None);
    let flair_row = widgets::row(t("Flair"), Some(t("None")), Some("app-award-symbolic"));
    flair_row.set_activatable(true);
    flair_row.add_suffix(&gtk::Image::from_icon_name("pan-down-symbolic"));
    flair_row.set_visible(false);
    g.add(&flair_row);
    let nsfw = adw::SwitchRow::builder().title(t("NSFW")).build();
    nsfw.add_prefix(&widgets::row_tile("app-nsfw-symbolic"));
    g.add(&nsfw);
    let spoiler = adw::SwitchRow::builder().title(t("Spoiler")).build();
    spoiler.add_prefix(&widgets::row_tile("view-conceal-symbolic"));
    g.add(&spoiler);
    let replies = adw::SwitchRow::builder().title(t("Replies in your inbox")).active(true).build();
    replies.add_prefix(&widgets::row_tile("mail-inbox-symbolic"));
    g.add(&replies);
    g.root.set_margin_start(0);
    g.root.set_margin_end(0);
    body.append(&g.root);

    // Community chosen: its rules and flairs.
    let load_sub = {
        let (form, rules, flair_row) = (form.clone(), rules.clone(), flair_row.clone());
        Rc::new(move |s: String| {
            form.flair.replace(None);
            form.flairs.replace(vec![]);
            flair_row.set_visible(false);
            flair_row.set_subtitle(t("None"));
            rules.set_visible(false);
            if s.is_empty() {
                return;
            }
            let (form, rules, flair_row) = (form.clone(), rules.clone(), flair_row.clone());
            crate::rt::spawn_local(async move {
                let s2 = s.clone();
                let (about, flairs) = crate::rt::run(async move { (api::about(&s2).await, api::link_flairs(&s2).await.unwrap_or_default()) }).await;
                if let Ok(a) = about {
                    if !a.submit_text.trim().is_empty() {
                        rules.set_label(a.submit_text.trim());
                        rules.set_visible(true);
                    }
                }
                flair_row.set_visible(!flairs.is_empty());
                form.flairs.replace(flairs);
            });
        })
    };
    load_sub(form.sub.borrow().clone());
    let (w, form2, ls, ssl) = (win.clone(), form.clone(), load_sub.clone(), Rc::new(set_sub_label));
    sub_b.connect_clicked(move |_| {
        let (form3, ls2, ssl2) = (form2.clone(), ls.clone(), ssl.clone());
        pick_community(&w, move |s| {
            ssl2(&s);
            form3.sub.replace(s.clone());
            ls2(s);
        });
    });
    let (w, form2) = (win.clone(), form.clone());
    flair_row.connect_activated(move |r| {
        let mut opts: Vec<(String, String)> = vec![(String::new(), t("None").to_string())];
        opts.extend(form2.flairs.borrow().iter().map(|f| (f.id.clone(), f.text.clone())));
        let (form3, r2) = (form2.clone(), r.clone());
        let cur = form2.flair.borrow().as_ref().map(|f| f.id.clone()).unwrap_or_default();
        widgets::choose(&w, t("Flair"), None, opts, Some(cur), move |id| {
            let fl = form3.flairs.borrow().iter().find(|f| f.id == id).cloned();
            r2.set_subtitle(&fl.as_ref().map(|f| f.text.clone()).unwrap_or_else(|| t("None").to_string()));
            form3.flair.replace(fl);
        });
    });
    let (w, form2, pic) = (win.clone(), form.clone(), img_pic.clone());
    img_b.connect_clicked(move |_| {
        let filter = gtk::FileFilter::new();
        filter.add_mime_type("image/jpeg");
        filter.add_mime_type("image/png");
        filter.add_mime_type("image/gif");
        filter.add_mime_type("image/webp");
        filter.set_name(Some(t("Pictures")));
        let filters = gtk::gio::ListStore::new::<gtk::FileFilter>();
        filters.append(&filter);
        let d = gtk::FileDialog::builder().title(t("Choose a picture")).filters(&filters).modal(true).build();
        let (w2, form3, pic2) = (w.clone(), form2.clone(), pic.clone());
        crate::ui::lock::expect_return();
        d.open(Some(w.widget()), gtk::gio::Cancellable::NONE, move |r| {
            let Ok(file) = r else { return };
            let name = file.basename().map(|p| p.to_string_lossy().to_string()).unwrap_or_else(|| "picture.jpg".into());
            let Some(mime) = mime_for(&name) else {
                w2.toast(t("Reddit takes JPEG, PNG, GIF and WebP pictures"));
                return;
            };
            match file.load_contents(gtk::gio::Cancellable::NONE) {
                Ok((bytes, _)) => {
                    if bytes.len() > 20 * 1024 * 1024 {
                        w2.toast(t("That picture is larger than Reddit's 20 MB"));
                        return;
                    }
                    if let Ok(tex) = gtk::gdk::Texture::from_bytes(&gtk::glib::Bytes::from(&bytes[..])) {
                        pic2.set_paintable(Some(&tex));
                        pic2.set_visible(true);
                    }
                    form3.image.replace(Some((name, mime.to_string(), bytes.to_vec())));
                }
                Err(e) => w2.toast(&e.to_string()),
            }
        });
    });

    let clamp = adw::Clamp::builder().maximum_size(720).child(&body).build();
    let (page, header) = widgets::page(t("Create a post"), &widgets::scroll(&clamp));
    let post_b = gtk::Button::builder().label(t("Post")).css_classes(["suggested-action", "pill-button"]).valign(gtk::Align::Center).build();
    header.pack_end(&post_b);
    let w = win.clone();
    post_b.connect_clicked(move |b| {
        let s = Submission {
            subreddit: form.sub.borrow().clone(),
            title: title.text().trim().to_string(),
            kind: form.kind.borrow().clone(),
            text: crate::ui::compose::text_of(&buf),
            url: url.text().trim().to_string(),
            nsfw: nsfw.is_active(),
            spoiler: spoiler.is_active(),
            flair_id: form.flair.borrow().as_ref().map(|f| f.id.clone()).unwrap_or_default(),
            flair_text: form.flair.borrow().as_ref().map(|f| f.text.clone()).unwrap_or_default(),
            replies: replies.is_active(),
        };
        let problem = if s.subreddit.is_empty() {
            Some(t("Choose a community first"))
        } else if s.title.is_empty() {
            Some(t("Give your post a title"))
        } else if s.kind == "link" && !(s.url.starts_with("http://") || s.url.starts_with("https://")) {
            Some(t("Enter a web address starting with https://"))
        } else if s.kind == "image" && form.image.borrow().is_none() {
            Some(t("Choose a picture"))
        } else {
            None
        };
        if let Some(pb) = problem {
            w.toast(pb);
            return;
        }
        b.set_sensitive(false);
        b.set_label(t("Posting…"));
        let image = form.image.borrow().clone();
        let (w, b) = (w.clone(), b.clone());
        crate::rt::spawn_local(async move {
            let r = crate::rt::run(async move {
                let mut s = s;
                if s.kind == "image" {
                    if let Some((name, mime, bytes)) = image {
                        s.url = api::upload_image(&name, &mime, bytes).await?;
                    }
                }
                api::submit(&s).await
            })
            .await;
            match r {
                Ok(link) => {
                    w.pop();
                    w.toast(t("Posted"));
                    if let Some(l) = link.filter(|l| crate::reddit::links::parse(l).is_some_and(|t| matches!(t, crate::reddit::links::Target::Post { .. }))) {
                        crate::ui::open_link(&w, &l);
                    }
                }
                Err(e) => {
                    b.set_sensitive(true);
                    b.set_label(t("Post"));
                    w.toast(&crate::ui::util::humanize(&e));
                }
            }
        });
    });
    win.push(&page);
}

/// Picks a community: yours first, or search by name.
pub fn pick_community(win: &Window, on: impl Fn(String) + 'static) {
    let d = adw::Dialog::builder().title(t("Choose a community")).content_width(420).content_height(600).build();
    let entry = gtk::SearchEntry::builder().placeholder_text(t("Community name")).build();
    let list = gtk::ListBox::builder().selection_mode(gtk::SelectionMode::None).css_classes(["boxed-list"]).build();
    let body = gtk::Box::new(gtk::Orientation::Vertical, 10);
    body.set_margin_start(12);
    body.set_margin_end(12);
    body.set_margin_bottom(12);
    body.append(&entry);
    let sc = gtk::ScrolledWindow::builder().child(&list).vexpand(true).hscrollbar_policy(gtk::PolicyType::Never).build();
    body.append(&sc);
    let tv = adw::ToolbarView::new();
    tv.add_top_bar(&adw::HeaderBar::new());
    tv.set_content(Some(&body));
    d.set_child(Some(&tv));
    let on = Rc::new(on);
    let fill = {
        let (list, d, on) = (list.clone(), d.clone(), on.clone());
        Rc::new(move |subs: Vec<(String, Option<String>, String)>| {
            while let Some(c) = list.first_child() {
                list.remove(&c);
            }
            for (name, icon, sub) in subs {
                let r = adw::ActionRow::builder().title(gtk::glib::markup_escape_text(&format!("r/{name}"))).subtitle(gtk::glib::markup_escape_text(&sub)).activatable(true).build();
                r.add_prefix(&crate::ui::images::avatar(icon.as_deref(), &name, 32));
                let (d, on) = (d.clone(), on.clone());
                r.connect_activated(move |_| {
                    d.close();
                    on(name.clone());
                });
                list.append(&r);
            }
        })
    };
    let mine = crate::ui::communities::cached();
    fill(mine.iter().map(|s| (s.name.clone(), s.icon.clone(), crate::ui::fmt::members(s.subscribers))).collect());
    let (f2, on2, d2) = (fill.clone(), on.clone(), d.clone());
    let generation = Rc::new(std::cell::Cell::new(0u32));
    entry.connect_search_changed(move |e| {
        let q = e.text().trim().trim_start_matches("r/").to_string();
        if q.len() < 2 {
            return;
        }
        let g = generation.get() + 1;
        generation.set(g);
        let (f3, gen2) = (f2.clone(), generation.clone());
        let nsfw = crate::data::prefs::load().show_nsfw;
        crate::rt::spawn_local(async move {
            let r = crate::rt::run(async move { api::autocomplete(&q, nsfw).await }).await;
            if gen2.get() != g {
                return;
            }
            if let Ok(subs) = r {
                f3(subs.into_iter().map(|s| (s.name.clone(), s.icon.clone(), crate::ui::fmt::members(s.subscribers))).collect());
            }
        });
    });
    entry.connect_activate(move |e| {
        let q = e.text().trim().trim_start_matches("r/").to_string();
        if !q.is_empty() {
            d2.close();
            on2(q);
        }
    });
    d.present(Some(win.widget()));
}
