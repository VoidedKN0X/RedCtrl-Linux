// SPDX-License-Identifier: GPL-3.0-only
//! A scrolling list of a Reddit listing (posts, and on profiles, saved and search also comments,
//! communities and people) that loads the next page as you near the end; and the Home tab with
//! Home / Popular / All and the sort.

use std::cell::{Cell, RefCell};
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;

use adw::prelude::*;

use crate::i18n::t;
use crate::reddit::api::{self, Feed, Sort};
use crate::reddit::models::{Comment, Listing, Subreddit, Thing, User};
use crate::ui::postcard::{self, Ctx};
use crate::ui::widgets;
use crate::ui::window::Window;

pub type PageFn = Rc<dyn Fn(Option<String>) -> Pin<Box<dyn Future<Output = anyhow::Result<Listing>> + Send>>>;

pub struct FeedView {
    pub root: gtk::Stack,
    pub scroller: gtk::ScrolledWindow,
    list: gtk::Box,
    footer: gtk::Box,
    win: Window,
    ctx: Ctx,
    load: RefCell<PageFn>,
    after: RefCell<Option<String>>,
    loading: Cell<bool>,
    done: Cell<bool>,
    generation: Cell<u32>,
    empty_text: RefCell<(String, String)>,
    shown: Cell<usize>,
}

impl FeedView {
    pub fn new(win: &Window, header: Option<&gtk::Widget>, ctx: Ctx, bottom_space: i32, load: PageFn) -> Rc<FeedView> {
        let list = gtk::Box::new(gtk::Orientation::Vertical, 10);
        list.add_css_class("feed-list");
        let col = gtk::Box::new(gtk::Orientation::Vertical, 0);
        if let Some(h) = header {
            col.append(h);
        }
        col.append(&list);
        let footer = gtk::Box::new(gtk::Orientation::Vertical, 0);
        footer.set_margin_bottom(bottom_space);
        col.append(&footer);
        let scroller = widgets::scroll(&col);
        let root = gtk::Stack::builder().vexpand(true).transition_type(gtk::StackTransitionType::Crossfade).build();
        root.add_named(&scroller, Some("list"));
        let me = Rc::new(FeedView {
            root,
            scroller: scroller.clone(),
            list,
            footer,
            win: win.clone(),
            ctx,
            load: RefCell::new(load),
            after: RefCell::new(None),
            loading: Cell::new(false),
            done: Cell::new(false),
            generation: Cell::new(0),
            empty_text: RefCell::new((t("Nothing here").to_string(), String::new())),
            shown: Cell::new(0),
        });
        let w = Rc::downgrade(&me);
        scroller.vadjustment().connect_value_changed(move |adj| {
            if adj.value() + adj.page_size() * 4.0 >= adj.upper() {
                if let Some(me) = w.upgrade() {
                    me.more();
                }
            }
        });
        me
    }

    pub fn set_empty(&self, title: &str, body: &str) {
        self.empty_text.replace((title.to_string(), body.to_string()));
    }

    /// Loads from the start (with a new source when given).
    pub fn reload_with(self: &Rc<Self>, load: Option<PageFn>) {
        if let Some(l) = load {
            self.load.replace(l);
        }
        self.generation.set(self.generation.get() + 1);
        // The old cards go for good (their buttons' handlers hold them otherwise: every reload kept
        // the whole previous feed, pictures and all).
        while let Some(c) = self.list.first_child() {
            self.list.remove(&c);
            crate::ui::release::removed(&c);
        }
        self.after.replace(None);
        self.done.set(false);
        self.loading.set(false);
        self.shown.set(0);
        self.scroller.vadjustment().set_value(0.0);
        self.root.set_visible_child_name("list");
        self.more();
    }

    pub fn reload(self: &Rc<Self>) {
        self.reload_with(None);
    }

    fn set_footer(&self, w: Option<gtk::Widget>) {
        while let Some(c) = self.footer.first_child() {
            self.footer.remove(&c);
            crate::ui::release::removed(&c);
        }
        if let Some(w) = w {
            self.footer.append(&w);
        }
    }

    /// The next page.
    pub fn more(self: &Rc<Self>) {
        if self.loading.get() || self.done.get() {
            return;
        }
        self.loading.set(true);
        self.set_footer(Some(widgets::loading()));
        let fut = (self.load.borrow())(self.after.borrow().clone());
        let me = self.clone();
        let generation = self.generation.get();
        crate::rt::spawn_local(async move {
            let r = crate::rt::run(fut).await;
            if me.generation.get() != generation {
                return;
            }
            me.loading.set(false);
            match r {
                Ok(l) => {
                    me.done.set(l.after.is_none());
                    me.after.replace(l.after.clone());
                    me.loading.set(true);
                    me.add_gradually(l.items.into(), 0, generation);
                }
                Err(e) => {
                    let m2 = me.clone();
                    let v = widgets::error_view(&e, move || m2.more());
                    me.set_footer(Some(v.upcast()));
                }
            }
        });
    }

    /// Puts a page's items in a few at a time, between frames (a whole page built at once held
    /// up the screen for a third of a second while it scrolled), then what comes after the page.
    fn add_gradually(self: &Rc<Self>, items: std::collections::VecDeque<Thing>, added: usize, generation: u32) {
        let me = self.clone();
        let items = std::cell::RefCell::new(items);
        let added = Cell::new(added);
        gtk::glib::idle_add_local_full(gtk::glib::Priority::DEFAULT_IDLE, move || {
            if me.generation.get() != generation {
                return gtk::glib::ControlFlow::Break;
            }
            let start = gtk::glib::monotonic_time();
            while gtk::glib::monotonic_time() - start < 4_000 {
                let Some(item) = items.borrow_mut().pop_front() else { break };
                if let Some(w) = me.item(item) {
                    me.list.append(&w);
                    added.set(added.get() + 1);
                }
            }
            if !items.borrow().is_empty() {
                return gtk::glib::ControlFlow::Continue;
            }
            me.loading.set(false);
            let added = added.get();
            me.shown.set(me.shown.get() + added);
            me.set_footer(None);
            if me.shown.get() == 0 && me.done.get() {
                let (a, b) = me.empty_text.borrow().clone();
                me.set_footer(Some(widgets::empty("app-logo-symbolic", &a, if b.is_empty() { None } else { Some(&b) }).upcast()));
            } else if added < 5 && !me.done.get() {
                // Everything on this page was filtered out: the next one straight away.
                me.more();
            } else if !me.done.get() {
                // Still near the end (a short page, or scrolled on meanwhile): the next one too.
                let a = me.scroller.vadjustment();
                if a.value() + a.page_size() * 4.0 >= a.upper() {
                    me.more();
                }
            }
            gtk::glib::ControlFlow::Break
        });
    }

    fn item(self: &Rc<Self>, item: Thing) -> Option<gtk::Widget> {
        match item {
            Thing::Post(p) => {
                if !postcard::keep(&p) {
                    return None;
                }
                let holder = Rc::new(gtk::glib::WeakRef::<gtk::Widget>::new());
                let h2 = holder.clone();
                let gone: Rc<dyn Fn()> = Rc::new(move || {
                    if let Some(w) = h2.upgrade() {
                        w.set_visible(false);
                    }
                });
                let w = postcard::card(&self.win, &p, self.ctx, gone);
                holder.set(Some(&w));
                Some(w)
            }
            Thing::Comment(c) => Some(comment_row(&self.win, &c)),
            Thing::Subreddit(s) => {
                if s.nsfw && !crate::data::prefs::load().show_nsfw {
                    return None;
                }
                Some(subreddit_row(&self.win, &s))
            }
            Thing::User(u) => Some(user_row(&self.win, &u)),
            Thing::Message(_) => None,
        }
    }
}

/// A comment in a profile, saved or search list: where it was and what it says.
pub fn comment_row(win: &Window, c: &Comment) -> gtk::Widget {
    let b = gtk::Box::new(gtk::Orientation::Vertical, 6);
    b.add_css_class("post-card");
    let head = format!("r/{} · u/{} · {}", c.subreddit, c.author, crate::ui::fmt::short_ago(c.created));
    b.append(&gtk::Label::builder().label(head).xalign(0.0).ellipsize(gtk::pango::EllipsizeMode::End).css_classes(["dim-label", "caption"]).build());
    if !c.link_title.is_empty() {
        b.append(&gtk::Label::builder().label(&c.link_title).xalign(0.0).wrap(true).lines(2).ellipsize(gtk::pango::EllipsizeMode::End).css_classes(["comment-on"]).build());
    }
    let body = crate::ui::md::from_html(win, &c.body_html, &c.body);
    b.append(&body);
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    row.append(&postcard::vote_pill(win, &c.name, c.likes, c.score, c.score_hidden, false));
    let sp = gtk::Box::builder().hexpand(true).build();
    row.append(&sp);
    row.append(&postcard::save_button(win, &c.name, c.saved));
    b.append(&row);
    let tap = gtk::GestureClick::new();
    let (w, link) = (win.clone(), c.permalink.clone());
    tap.connect_released(move |g, n, _, _| {
        if n == 1 && g.current_button() <= 1 && !link.is_empty() {
            crate::ui::open_link(&w, &format!("https://www.reddit.com{link}?context=3"));
        }
    });
    b.add_controller(tap);
    b.upcast()
}

/// A community in a list: picture, name, members, join.
pub fn subreddit_row(win: &Window, s: &Subreddit) -> gtk::Widget {
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    b.add_css_class("list-card");
    b.append(&crate::ui::images::avatar(s.icon.as_deref(), &s.name, 40));
    let col = gtk::Box::new(gtk::Orientation::Vertical, 2);
    col.set_hexpand(true);
    col.append(&gtk::Label::builder().label(format!("r/{}", s.name)).xalign(0.0).ellipsize(gtk::pango::EllipsizeMode::End).css_classes(["heading"]).build());
    let mut sub = crate::ui::fmt::members(s.subscribers);
    if s.nsfw {
        sub.push_str(" · NSFW");
    }
    col.append(&gtk::Label::builder().label(sub).xalign(0.0).css_classes(["dim-label", "caption"]).build());
    if !s.description.is_empty() {
        col.append(&gtk::Label::builder().label(&s.description).xalign(0.0).wrap(true).lines(2).ellipsize(gtk::pango::EllipsizeMode::End).css_classes(["caption"]).build());
    }
    b.append(&col);
    b.append(&crate::ui::subreddit::join_button(win, &s.name, s.subscribed));
    let tap = gtk::GestureClick::new();
    let (w, n) = (win.clone(), s.name.clone());
    tap.connect_released(move |g, c, _, _| {
        if c == 1 && g.current_button() <= 1 {
            crate::ui::subreddit::open(&w, &n, None);
        }
    });
    b.add_controller(tap);
    b.upcast()
}

pub fn user_row(win: &Window, u: &User) -> gtk::Widget {
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    b.add_css_class("list-card");
    b.append(&crate::ui::images::avatar(u.icon.as_deref(), &u.name, 40));
    let col = gtk::Box::new(gtk::Orientation::Vertical, 2);
    col.set_hexpand(true);
    col.append(&gtk::Label::builder().label(format!("u/{}", u.name)).xalign(0.0).ellipsize(gtk::pango::EllipsizeMode::End).css_classes(["heading"]).build());
    col.append(&gtk::Label::builder().label(crate::i18n::f("{a0} karma", &[("a0", &crate::ui::fmt::compact(u.link_karma + u.comment_karma))])).xalign(0.0).css_classes(["dim-label", "caption"]).build());
    b.append(&col);
    b.append(&gtk::Image::from_icon_name("go-next-symbolic"));
    let tap = gtk::GestureClick::new();
    let (w, n) = (win.clone(), u.name.clone());
    tap.connect_released(move |_, _, _, _| crate::ui::user::open(&w, &n));
    b.add_controller(tap);
    b.upcast()
}

/// A page function for a feed with a sort.
pub fn feed_fn(feed: Feed, sort: Sort) -> PageFn {
    Rc::new(move |after| {
        let (f, s) = (feed.clone(), sort.clone());
        Box::pin(async move { api::feed(&f, &s, after).await })
    })
}

/// Sort names in your language.
pub fn sort_name(s: &str) -> &'static str {
    match s {
        "best" => t("Best"),
        "hot" => t("Hot"),
        "new" => t("New"),
        "top" => t("Top"),
        "rising" => t("Rising"),
        "controversial" => t("Controversial"),
        "confidence" => t("Best"),
        "old" => t("Old"),
        "qa" => t("Q&A"),
        "random" => t("Random"),
        "relevance" => t("Relevance"),
        "comments" => t("Most comments"),
        _ => t("Hot"),
    }
}

pub fn time_name(s: &str) -> &'static str {
    match s {
        "hour" => t("Past hour"),
        "day" => t("Today"),
        "week" => t("This week"),
        "month" => t("This month"),
        "year" => t("This year"),
        _ => t("All time"),
    }
}

pub fn sort_icon(s: &str) -> &'static str {
    match s {
        "new" => "appointment-soon-symbolic",
        "top" => "view-sort-descending-symbolic",
        "rising" => "go-up-symbolic",
        "controversial" => "dialog-question-symbolic",
        "hot" => "weather-clear-symbolic",
        _ => "starred-symbolic",
    }
}

/// Asks for a sort (then the time for Top and Controversial).
pub fn choose_sort(win: &Window, current: &Sort, with_best: bool, on: impl Fn(Sort) + 'static) {
    let opts: Vec<(String, String)> = api::SORTS.iter().filter(|s| with_best || **s != "best").map(|s| (s.to_string(), sort_name(s).to_string())).collect();
    let on = Rc::new(on);
    let (w, t0) = (win.clone(), current.t.clone());
    widgets::choose(win, t("Sort posts by"), None, opts, Some(current.by.clone()), move |by| {
        if by == "top" || by == "controversial" {
            let on = on.clone();
            let times: Vec<(String, String)> = api::TIMES.iter().map(|x| (x.to_string(), time_name(x).to_string())).collect();
            let by2 = by.clone();
            widgets::choose(&w, sort_name(&by), None, times, Some(t0.clone()), move |tt| on(Sort { by: by2.clone(), t: tt }));
        } else {
            on(Sort { by, t: t0.clone() });
        }
    });
}

/// The sort as a small button ("Best ▾", "Top · This week ▾").
pub fn sort_button(sort: &Sort) -> gtk::Button {
    let b = gtk::Button::builder().css_classes(["flat", "sort-button"]).build();
    set_sort_label(&b, sort);
    b
}

pub fn set_sort_label(b: &gtk::Button, sort: &Sort) {
    let text = if sort.by == "top" || sort.by == "controversial" { format!("{} · {}", sort_name(&sort.by), time_name(&sort.t)) } else { sort_name(&sort.by).to_string() };
    // Shortens (…) rather than push the row past the screen with large text or a long translation.
    let c = adw::ButtonContent::builder().icon_name(sort_icon(&sort.by)).label(text).can_shrink(true).build();
    b.set_child(Some(&c));
}

thread_local! {
    static HOME: RefCell<Option<Rc<FeedView>>> = const { RefCell::new(None) };
}

/// The Home tab: Home / Popular / All chips, the sort, and the posts.
pub fn tab(win: &Window) -> gtk::Widget {
    let p = crate::data::prefs::load();
    let start = match p.start_feed.as_str() {
        "popular" => Feed::Popular,
        "all" => Feed::All,
        _ => Feed::Home,
    };
    let state = Rc::new(RefCell::new((start.clone(), Sort { by: p.sort.clone(), t: p.sort_time.clone() })));
    let header = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    header.add_css_class("feed-header");
    let chips = widgets::chips(
        vec![(Feed::Home, t("Home").to_string()), (Feed::Popular, t("Popular").to_string()), (Feed::All, t("All").to_string())],
        Some(start.clone()),
        {
            let state = state.clone();
            move |f| {
                state.borrow_mut().0 = f;
                let (f, s) = state.borrow().clone();
                if let Some(v) = HOME.with(|h| h.borrow().clone()) {
                    v.reload_with(Some(feed_fn(f, s)));
                }
            }
        },
    );
    chips.set_hexpand(true);
    header.append(&chips);
    let sb = sort_button(&state.borrow().1);
    header.append(&sb);
    let (w, st) = (win.clone(), state.clone());
    sb.connect_clicked(move |b| {
        let cur = st.borrow().1.clone();
        let (b, st) = (b.clone(), st.clone());
        choose_sort(&w, &cur, true, move |s| {
            set_sort_label(&b, &s);
            crate::data::prefs::update(|p| {
                p.sort = s.by.clone();
                p.sort_time = s.t.clone();
            });
            st.borrow_mut().1 = s;
            let (f, s) = st.borrow().clone();
            if let Some(v) = HOME.with(|h| h.borrow().clone()) {
                v.reload_with(Some(feed_fn(f, s)));
            }
        });
    });
    let (f, s) = state.borrow().clone();
    let view = FeedView::new(win, Some(header.upcast_ref()), Ctx::default(), widgets::BOTTOM_CLEARANCE, feed_fn(f, s));
    if !crate::reddit::auth::signed_in() {
        view.set_empty(t("Nothing here"), t("Without an account, Home shows Reddit's front page."));
    }
    view.reload();
    HOME.with(|h| h.replace(Some(view.clone())));
    view.root.clone().upcast()
}

/// Reloads Home (after signing in or out, or a settings change).
pub fn reload_home() {
    if let Some(v) = HOME.with(|h| h.borrow().clone()) {
        v.reload();
    }
}

/// Scrolls Home back to the top (tapping its tab again).
pub fn home_to_top() {
    if let Some(v) = HOME.with(|h| h.borrow().clone()) {
        v.scroller.vadjustment().set_value(0.0);
    }
}
