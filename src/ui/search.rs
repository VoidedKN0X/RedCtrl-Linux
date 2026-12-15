// SPDX-License-Identifier: GPL-3.0-only
//! Search: posts (with sort and time), communities and people; within one community when opened
//! from it. Your recent searches (on this phone, when the history is on) while the box is empty.

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;

use crate::i18n::{f, t};
use crate::reddit::api;
use crate::ui::feed::{self, FeedView, PageFn};
use crate::ui::postcard::Ctx;
use crate::ui::widgets;
use crate::ui::window::Window;

#[derive(Clone)]
struct State {
    q: String,
    kind: String,
    sort: String,
    time: String,
    within: Option<String>,
}

fn page_fn(s: &State) -> PageFn {
    let s = s.clone();
    let nsfw = crate::data::prefs::load().show_nsfw;
    Rc::new(move |after| {
        let s = s.clone();
        Box::pin(async move { api::search(&s.q, &s.kind, &s.sort, &s.time, s.within.as_deref(), after, nsfw).await })
    })
}

pub fn open(win: &Window, query: Option<&str>, within: Option<&str>) {
    let state = Rc::new(RefCell::new(State { q: query.unwrap_or("").to_string(), kind: "link".into(), sort: "relevance".into(), time: "all".into(), within: within.map(str::to_string) }));
    let entry = gtk::SearchEntry::builder().placeholder_text(match within {
        Some(s) => f("Search r/{a0}", &[("a0", &s)]),
        None => t("Search Reddit").to_string(),
    }).hexpand(true).text(query.unwrap_or("")).build();
    let top = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let bar = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    bar.add_css_class("feed-header");
    let mut kinds = vec![("link".to_string(), t("Posts").to_string())];
    if within.is_none() {
        kinds.push(("sr".into(), t("Communities").into()));
        kinds.push(("user".into(), t("People").into()));
    }
    let stack = gtk::Stack::builder().vexpand(true).build();
    let view = FeedView::new(win, Some(top.upcast_ref()), Ctx::default(), 24, page_fn(&state.borrow()));
    view.set_empty(t("No results"), t("Try other words, or another tab."));
    let sort_b = gtk::Button::builder().css_classes(["flat", "sort-button"]).build();
    let set_sort_label = {
        let b = sort_b.clone();
        move |s: &State| {
            let txt = if s.sort == "top" || s.sort == "comments" || s.sort == "relevance" { format!("{} · {}", feed::sort_name(&s.sort), feed::time_name(&s.time)) } else { feed::sort_name(&s.sort).to_string() };
            b.set_child(Some(&adw::ButtonContent::builder().icon_name("view-sort-descending-symbolic").label(txt.as_str()).can_shrink(true).build()));
            b.set_tooltip_text(Some(&txt));
        }
    };
    set_sort_label(&state.borrow());
    let (st, v, sb) = (state.clone(), view.clone(), sort_b.clone());
    let chips = widgets::chips(kinds, Some("link".to_string()), move |k| {
        st.borrow_mut().kind = k.clone();
        sb.set_visible(k == "link");
        if !st.borrow().q.trim().is_empty() {
            v.reload_with(Some(page_fn(&st.borrow())));
        }
    });
    // The chips get the whole width (all three readable in every language); the sort button has its
    // own line under them, lined up with the chips.
    chips.set_hexpand(true);
    bar.append(&chips);
    top.append(&bar);
    sort_b.set_halign(gtk::Align::Start);
    sort_b.set_margin_start(8);
    top.append(&sort_b);
    let (w, st, v) = (win.clone(), state.clone(), view.clone());
    let ssl = Rc::new(set_sort_label);
    sort_b.connect_clicked(move |_| {
        let sorts: Vec<(String, String)> = ["relevance", "hot", "top", "new", "comments"].iter().map(|s| (s.to_string(), feed::sort_name(s).to_string())).collect();
        let (w2, st2, v2, ssl2) = (w.clone(), st.clone(), v.clone(), ssl.clone());
        let cur = st.borrow().sort.clone();
        widgets::choose(&w, t("Sort results by"), None, sorts, Some(cur), move |s| {
            st2.borrow_mut().sort = s.clone();
            let (st3, v3, ssl3) = (st2.clone(), v2.clone(), ssl2.clone());
            if s == "new" || s == "hot" {
                ssl3(&st3.borrow());
                v3.reload_with(Some(page_fn(&st3.borrow())));
                return;
            }
            let times: Vec<(String, String)> = api::TIMES.iter().map(|x| (x.to_string(), feed::time_name(x).to_string())).collect();
            let cur_t = st3.borrow().time.clone();
            widgets::choose(&w2, feed::sort_name(&s), None, times, Some(cur_t), move |tt| {
                st3.borrow_mut().time = tt;
                ssl3(&st3.borrow());
                v3.reload_with(Some(page_fn(&st3.borrow())));
            });
        });
    });
    // Recent searches.
    let recent = widgets::column();
    let fill_recent = {
        let (recent, entry) = (recent.clone(), entry.clone());
        Rc::new(move || {
            while let Some(c) = recent.first_child() {
                recent.remove(&c);
            }
            let h = crate::data::history::get().searches;
            if h.is_empty() {
                recent.append(&widgets::empty("system-search-symbolic", t("Search Reddit"), Some(t("Posts, communities and people."))));
                return;
            }
            let g = widgets::Group::new(Some(t("Recent searches")));
            for q in h {
                let r = widgets::button_row(&q, None, Some("document-open-recent-symbolic"), {
                    let (e, q) = (entry.clone(), q.clone());
                    move || {
                        e.set_text(&q);
                        e.emit_by_name::<()>("activate", &[]);
                    }
                });
                let del = gtk::Button::builder().icon_name("window-close-symbolic").css_classes(["flat", "circular"]).valign(gtk::Align::Center).tooltip_text(t("Remove")).build();
                let (q2, rr) = (q.clone(), r.clone());
                del.connect_clicked(move |_| {
                    crate::data::history::remove_search(&q2);
                    rr.set_visible(false);
                });
                r.add_suffix(&del);
                g.add(&r);
            }
            recent.append(&g.root);
        })
    };
    fill_recent();
    stack.add_named(&widgets::scroll(&recent), Some("recent"));
    stack.add_named(&view.root, Some("results"));
    let (st, v, stk) = (state.clone(), view.clone(), stack.clone());
    entry.connect_activate(move |e| {
        let q = e.text().trim().to_string();
        if q.is_empty() {
            return;
        }
        // "r/name" or "u/name" goes straight there.
        if let Some(w) = crate::ui::window::Window::current() {
            if let Some(target @ (crate::reddit::links::Target::Subreddit(..) | crate::reddit::links::Target::User(_))) = (q.starts_with("r/") || q.starts_with("u/")).then(|| crate::reddit::links::parse(&q)).flatten() {
                let _ = target;
                crate::ui::open_link(&w, &q);
                return;
            }
        }
        crate::data::history::add_search(&q);
        st.borrow_mut().q = q;
        stk.set_visible_child_name("results");
        v.reload_with(Some(page_fn(&st.borrow())));
    });
    let (stk, fr) = (stack.clone(), fill_recent.clone());
    entry.connect_search_changed(move |e| {
        if e.text().is_empty() {
            fr();
            stk.set_visible_child_name("recent");
        }
    });
    // The search field beside the back button, out to the right gutter: in a header bar it stayed a
    // centred title (or its natural width) with an empty gap on the right.
    let bar = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    bar.add_css_class("ctrl-searchbar");
    let back = gtk::Button::builder().icon_name("go-previous-symbolic").tooltip_text(t("Back")).css_classes(["square-button"]).valign(gtk::Align::Center).action_name("navigation.pop").build();
    bar.append(&back);
    bar.append(&entry);
    let tv = adw::ToolbarView::new();
    tv.add_top_bar(&bar);
    tv.set_content(Some(&stack));
    let page = adw::NavigationPage::builder().title(t("Search")).child(&tv).build();
    if query.is_some_and(|q| !q.is_empty()) {
        stack.set_visible_child_name("results");
        view.reload();
    } else {
        stack.set_visible_child_name("recent");
    }
    win.push(&page);
    // The keyboard only for an empty search (not over results someone asked for).
    if query.is_none_or(|q| q.trim().is_empty()) {
        let e = entry.clone();
        gtk::glib::idle_add_local_once(move || {
            e.grab_focus();
        });
    }
}
