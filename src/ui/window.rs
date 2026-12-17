// SPDX-License-Identifier: GPL-3.0-only
//! The one window: a navigation stack (tabs at the bottom, pushed screens on top), toasts, and
//! the app lock watching when you leave and come back.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::prelude::*;

#[derive(Clone)]
pub struct Window(Rc<Inner>);

struct Inner {
    win: adw::ApplicationWindow,
    nav: adw::NavigationView,
    toasts: adw::ToastOverlay,
    overlay: gtk::Overlay,
    tabs: RefCell<Option<adw::ViewStack>>,
    started: Cell<bool>,
}

thread_local! {
    static CURRENT: RefCell<Option<Window>> = const { RefCell::new(None) };
}

impl Window {
    pub fn new(app: &adw::Application) -> Self {
        let nav = adw::NavigationView::new();
        let toasts = adw::ToastOverlay::new();
        toasts.set_child(Some(&nav));
        let overlay = gtk::Overlay::new();
        overlay.set_child(Some(&toasts));
        let win = adw::ApplicationWindow::builder()
            .application(app)
            .title(crate::APP_NAME)
            .default_width(400)
            .default_height(800)
            .width_request(360)
            .height_request(294)
            .content(&overlay)
            .build();
        win.connect_close_request(|w| {
            crate::player::view::stop_all();
            if crate::background_busy() {
                // Inbox checks go on; the window comes back on the next start.
                w.set_visible(false);
                crate::ui::lock::on_background();
                gtk::glib::Propagation::Stop
            } else {
                if let Some(a) = w.application() {
                    a.quit();
                }
                gtk::glib::Propagation::Proceed
            }
        });
        win.connect_is_active_notify(|w| {
            crate::set_foreground(w.is_active() || w.is_visible());
            if w.is_active() {
                crate::ui::lock::on_foreground();
                crate::ui::inbox::refresh_badge();
            } else {
                crate::ui::lock::on_background();
            }
        });
        win.connect_visible_notify(|w| crate::set_foreground(w.is_visible()));
        crate::ui::release::watch(&win, &nav);
        let this = Self(Rc::new(Inner { win, nav, toasts, overlay, tabs: RefCell::new(None), started: Cell::new(false) }));
        CURRENT.with(|c| c.replace(Some(this.clone())));
        // Videos stop when their page goes.
        this.0.nav.connect_popped(|_, page| crate::player::view::stop_in(page.upcast_ref()));
        this
    }

    pub fn current() -> Option<Window> {
        CURRENT.with(|c| c.borrow().clone())
    }
    pub fn present(&self) {
        self.0.win.present();
    }
    pub fn widget(&self) -> &adw::ApplicationWindow {
        &self.0.win
    }
    pub fn nav(&self) -> &adw::NavigationView {
        &self.0.nav
    }
    /// The layer over everything (the easter egg and the picture viewer).
    pub fn overlay(&self) -> &gtk::Overlay {
        &self.0.overlay
    }
    pub fn push(&self, p: &adw::NavigationPage) {
        self.0.nav.push(p);
    }
    pub fn pop(&self) {
        self.0.nav.pop();
    }
    /// Messages sit above the floating tab bar while the tabs show, not on it.
    fn lift_toasts(&self) {
        if self.0.nav.visible_page().and_then(|p| p.tag()).is_some_and(|t| t == "home") {
            self.0.toasts.add_css_class("above-bar");
        } else {
            self.0.toasts.remove_css_class("above-bar");
        }
    }
    pub fn toast(&self, t: &str) {
        // A long text wraps (a toast wider than the phone would stick out of the window).
        let toast = adw::Toast::new("");
        let label = gtk::Label::builder().label(t).wrap(true).wrap_mode(gtk::pango::WrapMode::WordChar).max_width_chars(34).justify(gtk::Justification::Center).build();
        toast.set_custom_title(Some(&label));
        toast.set_timeout(4);
        self.lift_toasts();
        self.0.toasts.add_toast(toast);
    }
    pub fn set_tabs(&self, s: Option<adw::ViewStack>) {
        self.0.tabs.replace(s);
    }
    /// Shows a main tab ("home", "communities", "inbox"), closing pushed screens.
    pub fn select_tab(&self, name: &str) {
        self.0.nav.pop_to_tag("home");
        // Not borrowed while switching: the tab's notify handlers run at once.
        let tabs = self.0.tabs.borrow().clone();
        if let Some(s) = tabs {
            s.set_visible_child_name(name);
        }
    }

    pub fn started(&self) -> bool {
        self.0.started.get()
    }

    /// Builds the main screen: the first-run setup without a client id, the lock screen over it
    /// when the app lock is on and closed.
    pub fn start(&self) {
        self.0.started.set(true);
        // Long runs and large text (REDCTRL_TEST_SOAK, REDCTRL_TEST_FONT / CTRL_FONT_SCALE).
        #[cfg(feature = "testhooks")]
        {
            let mut steps: Vec<crate::ui::soak::Step> = vec![];
            for t in ["home", "post/p1", "communities", "r/gtkdev", "inbox", "post/p2", "you", "r/pinephones", "settings", "post/p3", "saved", "u/alex_test", "history", "search/gtk", "post/p7", "submit", "r/gtkdev/about", "compose", "filters", "image/http://127.0.0.1:47967/img/mountain.png"] {
                let w = self.clone();
                steps.push((t, Rc::new(move || crate::ui::open_target(&w, t))));
            }
            crate::ui::soak::start(&self.0.win, "REDCTRL_TEST_SOAK", "REDCTRL_TEST_FONT", steps);
        }
        if crate::data::lock::enabled() && !crate::data::lock::is_open() {
            self.0.nav.replace(&[blank()]);
            crate::ui::lock::lock_screen(self);
            return;
        }
        self.show_main();
    }

    /// After the lock screen: the tabs again.
    pub fn unlocked(&self) {
        if self.0.nav.find_page("home").is_some() {
            self.0.nav.pop_to_tag("home");
        } else {
            self.show_main();
        }
    }

    pub fn show_main(&self) {
        self.set_tabs(None);
        if crate::reddit::auth::client_id().is_empty() {
            self.0.nav.replace(&[crate::ui::setup::page(self)]);
            return;
        }
        self.0.nav.replace(&[crate::ui::home::page(self)]);
    }
}

fn blank() -> adw::NavigationPage {
    adw::NavigationPage::builder().title(crate::APP_NAME).child(&gtk::Box::new(gtk::Orientation::Vertical, 0)).build()
}
