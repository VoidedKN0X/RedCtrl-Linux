// SPDX-License-Identifier: GPL-3.0-only
//! Home, Communities and Inbox on the floating tab bar, and the top bar with the wordmark, create,
//! search and your profile (You).

use adw::prelude::*;

use crate::i18n::t;
use crate::ui::window::Window;

/// Your profile picture (or a plain one) top right on every main screen; opens You.
pub fn avatar_button(win: &Window) -> gtk::Widget {
    let b = gtk::Button::builder().tooltip_text(t("You")).css_classes(["square-button", "avatar-button"]).valign(gtk::Align::Center).build();
    match crate::reddit::auth::cached_account() {
        Some(a) => b.set_child(Some(&crate::ui::images::avatar(if a.icon.is_empty() { None } else { Some(a.icon.as_str()) }, &a.username, 30))),
        None => b.set_icon_name("avatar-default-symbolic"),
    }
    let w = win.clone();
    b.connect_clicked(move |_| crate::ui::you::open(&w));
    b.upcast()
}

/// A header with the wordmark, create, search and You.
pub fn top_bar(win: &Window) -> adw::HeaderBar {
    let h = adw::HeaderBar::builder().css_classes(["tab-top"]).build();
    h.set_show_title(false);
    let mark = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    mark.set_margin_start(4);
    mark.append(&gtk::Image::builder().icon_name("app-logo-symbolic").pixel_size(22).css_classes(["wordmark-logo"]).build());
    mark.append(&gtk::Label::builder().label(crate::APP_NAME).css_classes(["ctrl-wordmark"]).build());
    // Five taps on the wordmark: the easter egg.
    let taps = std::rc::Rc::new(std::cell::Cell::new((0u32, 0i64)));
    let click = gtk::GestureClick::new();
    click.connect_released(move |_, _, _, _| {
        let now = gtk::glib::monotonic_time();
        let (n, at) = taps.get();
        let n = if now - at < 600_000 { n + 1 } else { 1 };
        taps.set((n, now));
        if n == 5 {
            taps.set((0, 0));
            crate::ui::egg::fire(t("Upvoted with love ♥"));
        }
    });
    mark.add_controller(click);
    h.pack_start(&mark);
    h.pack_end(&avatar_button(win));
    let search = gtk::Button::builder().icon_name("system-search-symbolic").tooltip_text(t("Search")).css_classes(["square-button"]).valign(gtk::Align::Center).build();
    let w = win.clone();
    search.connect_clicked(move |_| crate::ui::search::open(&w, None, None));
    h.pack_end(&search);
    let create = gtk::Button::builder().icon_name("list-add-symbolic").tooltip_text(t("Create a post")).css_classes(["square-button"]).valign(gtk::Align::Center).build();
    let w = win.clone();
    create.connect_clicked(move |_| crate::ui::submit::open(&w, None));
    h.pack_end(&create);
    h
}

/// The floating tab bar (CtrlBottomBar): a pill only as wide as its tabs, centred, in the see-through
/// bar tone. The selected tab is a soft pill with its icon and name; the others show just their
/// icon (Inbox with the unread count). Tapping the shown tab again goes back to the top.
fn tab_bar(stack: &adw::ViewStack, tabs: &[(&'static str, &'static str, &'static str)]) -> gtk::Box {
    let bar = gtk::Box::new(gtk::Orientation::Horizontal, 2);
    bar.add_css_class("ctrl-tabbar");
    bar.set_halign(gtk::Align::Center);
    let mut parts: Vec<(&'static str, gtk::Button, gtk::Label)> = vec![];
    for (name, title, icon_name) in tabs {
        let img = gtk::Image::builder().icon_name(*icon_name).pixel_size(20).build();
        let icon: gtk::Widget = if *name == "inbox" {
            let o = gtk::Overlay::new();
            o.set_child(Some(&img));
            let badge = gtk::Label::builder().css_classes(["tab-badge"]).halign(gtk::Align::End).valign(gtk::Align::Start).visible(false).build();
            badge.set_can_target(false);
            o.add_overlay(&badge);
            crate::ui::inbox::set_badge(&badge);
            o.upcast()
        } else {
            img.upcast()
        };
        // The selected tab's name shortens (…) before the floating bar gets wider than the screen
        // (large text, long translations such as "Communautés").
        let label = gtk::Label::builder().label(*title).ellipsize(gtk::pango::EllipsizeMode::End).css_classes(["ctrl-tab-label"]).build();
        let inner = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        inner.set_halign(gtk::Align::Center);
        inner.append(&icon);
        inner.append(&label);
        let b = gtk::Button::builder().child(&inner).css_classes(["ctrl-tab"]).tooltip_text(*title).build();
        b.update_property(&[gtk::accessible::Property::Label(title)]);
        let (st, n) = (stack.clone(), *name);
        b.connect_clicked(move |_| {
            if st.visible_child_name().as_deref() != Some(n) {
                crate::ui::widgets::haptic("button-pressed");
            } else if n == "home" {
                crate::ui::feed::home_to_top();
            }
            st.set_visible_child_name(n);
        });
        bar.append(&b);
        parts.push((name, b, label));
    }
    let update = move |st: &adw::ViewStack| {
        let cur = st.visible_child_name();
        for (name, b, label) in &parts {
            let sel = cur.as_deref() == Some(*name);
            if sel {
                b.add_css_class("selected");
            } else {
                b.remove_css_class("selected");
            }
            label.set_visible(sel);
            b.set_has_tooltip(!sel);
        }
    };
    update(stack);
    stack.connect_visible_child_name_notify(update);
    bar
}

pub fn page(win: &Window) -> adw::NavigationPage {
    let stack = adw::ViewStack::new();
    let tabs: [(&'static str, &'static str, &'static str); 3] = [("home", t("Home"), "go-home-symbolic"), ("communities", t("Communities"), "app-communities-symbolic"), ("inbox", t("Inbox"), "mail-inbox-symbolic")];
    let mut headers = vec![];
    for (name, title, icon) in tabs.iter().copied() {
        let h = top_bar(win);
        let content: gtk::Widget = match name {
            "home" => crate::ui::feed::tab(win),
            "communities" => crate::ui::communities::tab(win),
            _ => crate::ui::inbox::tab(win),
        };
        let tv = adw::ToolbarView::new();
        tv.add_top_bar(&h);
        tv.set_content(Some(&content));
        stack.add_titled_with_icon(&tv, Some(name), title, icon);
        headers.push(h);
    }
    let bar = tab_bar(&stack, &tabs);
    bar.set_valign(gtk::Align::End);
    let overlay = gtk::Overlay::new();
    overlay.set_child(Some(&stack));
    // The page scrolls on under the bar, blurred (blurbar.rs, like Android's blur behind CtrlBottomBar).
    let bar_blur = crate::ui::blurbar::BlurBar::new(&bar, &stack, 999.0, false);
    bar_blur.set_halign(gtk::Align::Center);
    bar_blur.set_valign(gtk::Align::End);
    overlay.add_overlay(&bar_blur);
    // REDCTRL_TEST_FRAMES=<s> (test builds): measures scrolling under the bar.
    #[cfg(feature = "testhooks")]
    crate::ui::frametest::schedule(&stack, "REDCTRL_TEST_FRAMES");
    // Tablets and foldables: the tabs move to the header, the floating bar goes.
    let wide = adw::Breakpoint::new(adw::BreakpointCondition::new_length(adw::BreakpointConditionLengthType::MinWidth, 700.0, adw::LengthUnit::Sp));
    wide.add_setter(&bar, "visible", Some(&false.to_value()));
    for h in &headers {
        let top = adw::ViewSwitcher::builder().stack(&stack).policy(adw::ViewSwitcherPolicy::Wide).visible(false).build();
        h.set_title_widget(Some(&top));
        h.set_show_title(true);
        wide.add_setter(&top, "visible", Some(&true.to_value()));
    }
    win.widget().add_breakpoint(wide);
    win.set_tabs(Some(stack.clone()));
    crate::ui::inbox::refresh_badge();
    // For checking screens on a device: REDCTRL_TAB=communities, REDCTRL_PAGE=settings|post/<id>|…
    if let Some(t) = crate::env("TAB") {
        stack.set_visible_child_name(&t);
    }
    // Once per run (signing in builds the tabs again).
    static PAGE_DONE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if let Some(p) = crate::env("PAGE").filter(|_| !PAGE_DONE.swap(true, std::sync::atomic::Ordering::SeqCst)) {
        let w = win.clone();
        gtk::glib::timeout_add_local_once(std::time::Duration::from_millis(300), move || crate::ui::open_target(&w, &p));
    }
    adw::NavigationPage::builder().title(crate::APP_NAME).tag("home").child(&overlay).build()
}
