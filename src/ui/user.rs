// SPDX-License-Identifier: GPL-3.0-only
//! Someone's profile: picture, name, karma, Reddit birthday and description, then their posts and
//! comments (Overview, Posts, Comments) in the chosen order; message or block them.

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;

use crate::i18n::{f, t};
use crate::reddit::api::{self, Feed, Sort};
use crate::ui::feed::{self, FeedView};
use crate::ui::postcard::Ctx;
use crate::ui::widgets;
use crate::ui::window::Window;

pub fn open(win: &Window, name: &str) {
    let name = name.trim_start_matches("u/").trim_start_matches("/u/").to_string();
    let me = crate::reddit::auth::username().is_some_and(|u| u.eq_ignore_ascii_case(&name));
    let state = Rc::new(RefCell::new(("overview".to_string(), Sort { by: "new".into(), t: "all".into() })));
    let top = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let head_slot = gtk::Box::new(gtk::Orientation::Vertical, 0);
    top.append(&head_slot);
    let bar = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    bar.add_css_class("feed-header");
    let mut kinds = vec![("overview".to_string(), t("Overview").to_string()), ("submitted".into(), t("Posts").into()), ("comments".into(), t("Comments").into())];
    if me {
        kinds.push(("saved".into(), t("Saved").into()));
        kinds.push(("upvoted".into(), t("Upvoted").into()));
    }
    let view_slot: Rc<RefCell<Option<Rc<FeedView>>>> = Rc::new(RefCell::new(None));
    let make = {
        let n = name.clone();
        move |what: &str, s: &Sort| feed::feed_fn(Feed::User { name: n.clone(), what: what.to_string() }, s.clone())
    };
    let make = Rc::new(make);
    let (st, vs, mk) = (state.clone(), view_slot.clone(), make.clone());
    let chips = widgets::chips(kinds, Some("overview".to_string()), move |k| {
        st.borrow_mut().0 = k.clone();
        let s = st.borrow().1.clone();
        if let Some(v) = vs.borrow().as_ref() {
            v.reload_with(Some(mk(&k, &s)));
        }
    });
    chips.set_hexpand(true);
    bar.append(&chips);
    let sb = feed::sort_button(&state.borrow().1);
    bar.append(&sb);
    top.append(&bar);
    let view = FeedView::new(win, Some(top.upcast_ref()), Ctx { in_subreddit: false, on_profile: true }, 24, make("overview", &state.borrow().1));
    view.reload();
    view_slot.replace(Some(view.clone()));
    let (w, st, v2, mk) = (win.clone(), state.clone(), view.clone(), make.clone());
    sb.connect_clicked(move |b| {
        let cur = st.borrow().1.clone();
        let (b, st, v2, mk) = (b.clone(), st.clone(), v2.clone(), mk.clone());
        // Profiles sort by new, hot, top and controversial.
        feed::choose_sort(&w, &cur, false, move |s| {
            let s = if s.by == "rising" { Sort { by: "new".into(), t: s.t } } else { s };
            feed::set_sort_label(&b, &s);
            st.borrow_mut().1 = s.clone();
            let k = st.borrow().0.clone();
            v2.reload_with(Some(mk(&k, &s)));
        });
    });
    let (page, hb) = widgets::page(&format!("u/{name}"), &view.root);
    page.set_tag(Some("user"));
    let more = gtk::Button::builder().icon_name("view-more-symbolic").tooltip_text(t("More")).css_classes(["square-button"]).valign(gtk::Align::Center).build();
    hb.pack_end(&more);
    let (w, n) = (win.clone(), name.clone());
    more.connect_clicked(move |_| {
        let mut a: Vec<crate::ui::menus::Action> = vec![];
        if !me {
            let (w2, n2) = (w.clone(), n.clone());
            a.push(("mail-message-new-symbolic", t("Send a message").into(), Box::new(move || crate::ui::compose::message(&w2, Some(&n2)))));
            let (w2, n2) = (w.clone(), n.clone());
            a.push(("action-unavailable-symbolic", f("Block u/{a0}", &[("a0", &n)]), Box::new(move || crate::ui::menus::block(&w2, &n2, None))));
        }
        let (w2, l) = (w.clone(), format!("https://www.reddit.com/user/{n}/"));
        a.push(("send-to-symbolic", t("Share").into(), Box::new(move || crate::ui::menus::share_link(&w2, &l))));
        crate::ui::menus::sheet(&w, &format!("u/{n}"), a);
    });
    let (n, slot) = (name.clone(), head_slot.clone());
    crate::rt::spawn_local(async move {
        let n2 = n.clone();
        match crate::rt::run(async move { api::user(&n2).await }).await {
            Ok(u) => {
                let b = gtk::Box::new(gtk::Orientation::Vertical, 6);
                b.add_css_class("sub-header");
                let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
                row.add_css_class("sub-title-row");
                row.append(&crate::ui::images::avatar(u.icon.as_deref(), &u.name, 64));
                let col = gtk::Box::new(gtk::Orientation::Vertical, 2);
                col.set_valign(gtk::Align::Center);
                col.append(&gtk::Label::builder().label(format!("u/{}", u.name)).xalign(0.0).css_classes(["title-3"]).build());
                col.append(&gtk::Label::builder().label(f("{a0} post karma · {a1} comment karma", &[("a0", &crate::ui::fmt::compact(u.link_karma)), ("a1", &crate::ui::fmt::compact(u.comment_karma))])).xalign(0.0).wrap(true).css_classes(["dim-label", "caption"]).build());
                if u.created > 0 {
                    col.append(&gtk::Label::builder().label(f("On Reddit since {a0}", &[("a0", &crate::ui::fmt::date(u.created))])).xalign(0.0).css_classes(["dim-label", "caption"]).build());
                }
                row.append(&col);
                b.append(&row);
                if !u.description.is_empty() {
                    b.append(&gtk::Label::builder().label(&u.description).wrap(true).xalign(0.0).css_classes(["sub-desc"]).build());
                }
                if u.suspended {
                    b.append(&widgets::text(t("This account is suspended."), &["dim-label"]));
                }
                slot.append(&b);
            }
            Err(e) => slot.append(&widgets::text(&crate::ui::util::humanize(&e), &["dim-label", "sub-error"])),
        }
    });
    win.push(&page);
}
