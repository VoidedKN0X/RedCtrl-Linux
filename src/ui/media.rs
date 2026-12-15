// SPDX-License-Identifier: GPL-3.0-only
//! Pictures and galleries in posts, and the full-screen viewer: pinch to zoom (up to 8×), double-tap
//! to zoom in or out, swipe between a gallery's pictures, captions, save a copy, copy the link.
//! NSFW and spoiler pictures are blurred until tapped (when the settings say so).

use std::rc::Rc;

use adw::prelude::*;
use gtk::glib;
use gtk::subclass::prelude::*;

use crate::i18n::{f, t};
use crate::reddit::models::Image;
use crate::ui::widgets;
use crate::ui::window::Window;
use crate::ui::zoom::ZoomView;

/// How wide pictures are asked for: smaller copies with the data saver.
pub fn wanted_width() -> i32 {
    if crate::data::prefs::load().saving_data() { 480 } else { 1080 }
}

/// `content` at a fixed width:height `ratio` (as wide as it may be, as tall as that makes it): a
/// blank picture of that shape sets the size, `content` lies over it.
pub fn sized(content: &impl IsA<gtk::Widget>, ratio: f64) -> gtk::Overlay {
    let ratio = ratio.clamp(0.3, 4.0);
    let sizer = gtk::Picture::builder().paintable(&gtk::gdk::Paintable::new_empty(1000, (1000.0 / ratio) as i32)).content_fit(gtk::ContentFit::Fill).can_shrink(true).hexpand(true).build();
    let o = gtk::Overlay::builder().overflow(gtk::Overflow::Hidden).hexpand(true).build();
    o.set_child(Some(&sizer));
    o.add_overlay(content);
    o.set_measure_overlay(content, false);
    o
}

/// A cover over something sensitive: the content blurred with a label; a tap takes it away.
pub fn cover(content: &impl IsA<gtk::Widget>, label: &str) -> gtk::Overlay {
    let o = gtk::Overlay::new();
    let bin = BlurBin::new(content.as_ref());
    o.set_child(Some(&bin));
    let b = gtk::Button::builder().css_classes(["cover"]).hexpand(true).vexpand(true).build();
    let inner = gtk::Box::new(gtk::Orientation::Vertical, 6);
    inner.set_valign(gtk::Align::Center);
    inner.append(&gtk::Image::builder().icon_name("view-conceal-symbolic").pixel_size(28).build());
    inner.append(&gtk::Label::builder().label(label).css_classes(["cover-label"]).build());
    inner.append(&gtk::Label::builder().label(t("Tap to show")).css_classes(["caption"]).build());
    b.set_child(Some(&inner));
    o.add_overlay(&b);
    let bin2 = bin.downgrade();
    b.connect_clicked(move |b| {
        if let Some(bin) = bin2.upgrade() {
            bin.unblur();
        }
        b.set_visible(false);
    });
    o
}

glib::wrapper! {
    /// Its child blurred (as CSS `filter: blur(28px)` would), drawn once into a picture and reused
    /// for every frame after: a blur filter in the feed was worked out anew on every frame while it
    /// scrolled (60-90 ms frames on the phone). Drawn again only when the child changes or resizes.
    pub struct BlurBin(ObjectSubclass<imp::BlurBin>) @extends gtk::Widget, @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl BlurBin {
    pub fn new(child: &gtk::Widget) -> Self {
        let b: Self = glib::Object::new();
        b.set_overflow(gtk::Overflow::Hidden);
        child.set_parent(&b);
        b
    }
    pub fn unblur(&self) {
        let imp = self.imp();
        imp.sharp.set(true);
        imp.cache.take();
        self.queue_draw();
    }
}

mod imp {
    use std::cell::{Cell, RefCell};

    use gtk::subclass::prelude::*;
    use gtk::{gdk, glib, graphene, gsk, prelude::*};

    /// CSS blur(28px) is a standard deviation of 28; GSK's radius is twice that.
    const RADIUS: f32 = 56.0;

    #[derive(Default)]
    pub struct BlurBin {
        pub sharp: Cell<bool>,
        /// The child's drawing it was made from, its size, the blurred picture.
        pub cache: RefCell<Option<(gsk::RenderNode, i32, i32, gdk::Texture)>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for BlurBin {
        const NAME: &'static str = "RedCtrlBlurBin";
        type Type = super::BlurBin;
        type ParentType = gtk::Widget;
        fn class_init(klass: &mut Self::Class) {
            klass.set_layout_manager_type::<gtk::BinLayout>();
        }
    }

    impl ObjectImpl for BlurBin {
        fn dispose(&self) {
            self.cache.take();
            while let Some(c) = self.obj().first_child() {
                c.unparent();
            }
        }
    }

    impl WidgetImpl for BlurBin {
        fn snapshot(&self, s: &gtk::Snapshot) {
            let obj = self.obj();
            let Some(child) = obj.first_child() else { return };
            if self.sharp.get() {
                obj.snapshot_child(&child, s);
                return;
            }
            let (w, h) = (obj.width(), obj.height());
            let inner = gtk::Snapshot::new();
            obj.snapshot_child(&child, &inner);
            let Some(node) = inner.to_node() else { return };
            let bounds = graphene::Rect::new(0.0, 0.0, w as f32, h as f32);
            // The same drawing as last time (GTK hands back the child's kept drawing while it
            // hasn't changed): the same picture.
            if let Some((n, cw, ch, tex)) = self.cache.borrow().as_ref()
                && (n.as_ptr(), *cw, *ch) == (node.as_ptr(), w, h)
            {
                s.append_texture(tex, &bounds);
                return;
            }
            let blurred = gsk::BlurNode::new(node.clone(), RADIUS);
            match obj.native().and_then(|n| n.renderer()) {
                Some(r) if w > 0 && h > 0 => {
                    let tex = r.render_texture(&blurred, Some(&bounds));
                    s.append_texture(&tex, &bounds);
                    self.cache.replace(Some((node, w, h, tex)));
                }
                _ => s.append_node(&blurred),
            }
        }
    }
}

/// One picture in a post, as wide as the card, in its own proportions (very tall ones cut).
pub fn picture(win: &Window, img: &Image, all: Vec<Image>, index: usize) -> gtk::Widget {
    let pic = gtk::Picture::builder().content_fit(gtk::ContentFit::Cover).hexpand(true).build();
    let ratio = img.aspect().clamp(0.75, 2.4);
    crate::ui::images::load(&pic, &img.for_width(wanted_width()), crate::ui::images::Fit::content(ratio, true));
    let frame = sized(&pic, ratio);
    frame.add_css_class("post-media");
    let b = gtk::Button::builder().child(&frame).css_classes(["flat", "media-button"]).build();
    let w = win.clone();
    b.connect_clicked(move |_| view_images(&w, all.clone(), index));
    b.upcast()
}

/// A gallery: swipe through, "2 / 7" on top, tap for the viewer.
pub fn gallery(win: &Window, images: &[Image]) -> gtk::Widget {
    let car = adw::Carousel::builder().allow_long_swipes(false).spacing(8).hexpand(true).build();
    let ratio = images.iter().map(|i| i.aspect()).fold(f64::MAX, f64::min).clamp(0.75, 2.4);
    for (i, img) in images.iter().enumerate() {
        let pic = gtk::Picture::builder().content_fit(gtk::ContentFit::Contain).hexpand(true).vexpand(true).build();
        crate::ui::images::load(&pic, &img.for_width(wanted_width()), crate::ui::images::Fit::content(ratio, false));
        let b = gtk::Button::builder().child(&pic).css_classes(["flat", "media-button"]).hexpand(true).build();
        let (w, all) = (win.clone(), images.to_vec());
        b.connect_clicked(move |_| view_images(&w, all.clone(), i));
        car.append(&b);
    }
    let frame = sized(&car, ratio);
    frame.add_css_class("post-media");
    frame.add_css_class("gallery");
    let o = gtk::Overlay::new();
    o.set_child(Some(&frame));
    let count = gtk::Label::builder().label(format!("1 / {}", images.len())).css_classes(["video-badge"]).halign(gtk::Align::End).valign(gtk::Align::Start).margin_top(10).margin_end(10).build();
    o.add_overlay(&count);
    let dots = adw::CarouselIndicatorDots::builder().carousel(&car).halign(gtk::Align::Center).valign(gtk::Align::End).build();
    // The dots follow the carousel through handlers on it: let go of them while the carousel still
    // has its handlers when a closed page is released (no GLib warnings about missing handlers).
    {
        let dots = dots.downgrade();
        crate::ui::release::on_close(&car, move || {
            if let Some(d) = dots.upgrade() {
                d.set_carousel(None::<&adw::Carousel>);
            }
        });
    }
    o.add_overlay(&dots);
    let n = images.len();
    car.connect_page_changed(move |_, i| count.set_label(&format!("{} / {n}", i + 1)));
    o.upcast()
}

/// The full-screen viewer for `images`, starting at `start`.
pub fn view_images(win: &Window, images: Vec<Image>, start: usize) {
    if images.is_empty() {
        return;
    }
    let root = gtk::Overlay::new();
    root.add_css_class("viewer");
    let car = adw::Carousel::builder().allow_long_swipes(false).spacing(12).hexpand(true).vexpand(true).build();
    let mut zooms: Vec<ZoomView> = vec![];
    for img in &images {
        let z = ZoomView::new();
        // The full picture (the viewer is for looking closely); the data saver takes a smaller one.
        let url = if crate::data::prefs::load().saving_data() { img.for_width(1080) } else if img.url.is_empty() { img.for_width(4000) } else { img.url.clone() };
        let zw = z.downgrade();
        crate::rt::spawn_local(async move {
            if let (Some(tex), Some(z)) = (crate::ui::images::texture(url).await, zw.upgrade()) {
                z.set_paintable(Some(&tex));
            }
        });
        let c = car.clone();
        z.connect_zoom(move |s| c.set_interactive(s <= 1.01));
        // Pinching out past the whole picture: the easter egg.
        z.connect_egg(|| crate::ui::egg::fire(t("Can't get any smaller than the whole picture")));
        car.append(&z);
        zooms.push(z);
    }
    root.set_child(Some(&car));
    // Top: close, counter, menu.
    let top = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    top.set_valign(gtk::Align::Start);
    top.set_margin_start(12);
    top.set_margin_end(12);
    top.set_margin_top(12);
    let close = gtk::Button::builder().icon_name("window-close-symbolic").css_classes(["circular", "viewer-button"]).tooltip_text(t("Close")).build();
    top.append(&close);
    let count = gtk::Label::builder().label(if images.len() > 1 { format!("{} / {}", start + 1, images.len()) } else { String::new() }).hexpand(true).css_classes(["viewer-count"]).build();
    top.append(&count);
    let save = gtk::Button::builder().icon_name("document-save-symbolic").css_classes(["circular", "viewer-button"]).tooltip_text(t("Save a copy")).build();
    let copy = gtk::Button::builder().icon_name("edit-copy-symbolic").css_classes(["circular", "viewer-button"]).tooltip_text(t("Copy link")).build();
    let open = gtk::Button::builder().icon_name("web-browser-symbolic").css_classes(["circular", "viewer-button"]).tooltip_text(t("Open in browser")).build();
    top.append(&copy);
    top.append(&open);
    top.append(&save);
    root.add_overlay(&top);
    let caption = gtk::Label::builder().wrap(true).xalign(0.0).css_classes(["viewer-caption"]).valign(gtk::Align::End).margin_start(16).margin_end(16).margin_bottom(24).build();
    root.add_overlay(&caption);
    // A tap shows or hides the buttons and the caption.
    for z in &zooms {
        let (top, caption) = (top.clone(), caption.clone());
        z.connect_tap(move || {
            let show = !top.is_visible();
            top.set_visible(show);
            caption.set_opacity(if show { 1.0 } else { 0.0 });
        });
    }
    let images = Rc::new(images);
    let set_caption = {
        let (caption, images) = (caption.clone(), images.clone());
        move |i: usize| {
            let c = images.get(i).map(|x| x.caption.clone()).unwrap_or_default();
            caption.set_label(&c);
            caption.set_visible(!c.is_empty());
        }
    };
    set_caption(start);
    let n = images.len();
    let zs = zooms.clone();
    car.connect_page_changed(move |_, i| {
        if n > 1 {
            count.set_label(&format!("{} / {n}", i + 1));
        }
        set_caption(i as usize);
        for z in &zs {
            z.reset();
        }
    });
    let page = adw::NavigationPage::builder().title(t("Picture")).child(&root).build();
    let w = win.clone();
    close.connect_clicked(move |_| w.pop());
    let current = {
        let (car, images) = (car.clone(), images.clone());
        move || -> Image { images.get(car.position().round() as usize).cloned().unwrap_or_default() }
    };
    let (w, cur) = (win.clone(), current.clone());
    copy.connect_clicked(move |_| widgets::copy(&w, &cur().url));
    let (w, cur) = (win.clone(), current.clone());
    open.connect_clicked(move |_| widgets::open_url(&w, &cur().url));
    let (w, cur) = (win.clone(), current);
    save.connect_clicked(move |_| save_copy(&w, &cur().url));
    win.push(&page);
    if start > 0 {
        let car2 = car.clone();
        gtk::glib::timeout_add_local_once(std::time::Duration::from_millis(150), move || {
            if start < car2.n_pages() as usize {
                car2.scroll_to(&car2.nth_page(start as u32), false);
            }
        });
    }
}

/// Saves the picture where you choose (a file dialog; nothing is written without you).
pub fn save_copy(win: &Window, url: &str) {
    let name = url.split('?').next().unwrap_or(url).rsplit('/').next().filter(|n| n.contains('.')).unwrap_or("picture.jpg").to_string();
    let d = gtk::FileDialog::builder().title(t("Save a copy")).initial_name(&name).modal(true).build();
    let (w, url) = (win.clone(), url.to_string());
    d.save(Some(win.widget()), gtk::gio::Cancellable::NONE, move |r| {
        let Ok(file) = r else { return };
        let Some(path) = file.path() else { return };
        let w = w.clone();
        let url = url.clone();
        crate::rt::spawn_local(async move {
            let r = crate::rt::run(async move {
                let b = crate::reddit::http().get(&url).header(reqwest::header::USER_AGENT, crate::reddit::user_agent()).send().await?.error_for_status()?.bytes().await?;
                std::fs::write(&path, &b)?;
                anyhow::Ok(())
            })
            .await;
            match r {
                Ok(()) => w.toast(t("Saved")),
                Err(e) => w.toast(&f("Couldn't save: {a0}", &[("a0", &crate::ui::util::humanize(&e))])),
            }
        });
    });
}
