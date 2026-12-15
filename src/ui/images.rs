// SPDX-License-Identifier: GPL-3.0-only
//! Pictures (previews, galleries, subreddit and profile pictures), kept in memory and in
//! ~/.cache/redctrl/images (named by a hash of the address, not by title) for a week.

use std::cell::RefCell;
use std::collections::HashMap;

use adw::prelude::*;
use gtk::{gdk, glib};
use sha2::Digest;

use crate::rt;

thread_local! {
    static MEMORY: RefCell<HashMap<String, gdk::Texture>> = RefCell::new(HashMap::new());
    static ORDER: RefCell<std::collections::VecDeque<String>> = const { RefCell::new(std::collections::VecDeque::new()) };
}

/// What the memory cache may hold (pictures are kept at the size they're shown, 4 bytes a pixel):
/// about a feed's worth, so scrolling back up never decodes again.
const MEMORY_BYTES: usize = 96 << 20;

fn cache_dir() -> std::path::PathBuf {
    glib::user_cache_dir().join(if crate::test_mode() { "redctrl-test" } else { "redctrl" }).join("images")
}

fn cache_file(url: &str) -> std::path::PathBuf {
    cache_dir().join(hex::encode(sha2::Sha256::digest(url.as_bytes())))
}

fn bytes_of(t: &gdk::Texture) -> usize {
    t.width() as usize * t.height() as usize * 4
}

fn remember(key: &str, tex: &gdk::Texture) {
    if MEMORY.with(|m| m.borrow_mut().insert(key.to_string(), tex.clone())).is_some() {
        return;
    }
    ORDER.with(|o| o.borrow_mut().push_back(key.to_string()));
    let mut total: usize = MEMORY.with(|m| m.borrow().values().map(bytes_of).sum());
    while total > MEMORY_BYTES {
        let Some(old) = ORDER.with(|o| o.borrow_mut().pop_front()) else { break };
        if let Some(t) = MEMORY.with(|m| m.borrow_mut().remove(&old)) {
            total -= bytes_of(&t);
        }
    }
}

/// The file at `url`, from the disk cache (a week at most: subreddit and profile pictures change)
/// or the internet. On Tokio.
async fn fetch(url: String) -> Option<Vec<u8>> {
    let file = cache_file(&url);
    if let Ok(meta) = std::fs::metadata(&file) {
        if meta.modified().ok().and_then(|m| m.elapsed().ok()).is_some_and(|age| age.as_secs() < 7 * 86_400) {
            if let Ok(b) = std::fs::read(&file) {
                return Some(b);
            }
        }
    }
    let r = crate::reddit::http().get(&url).header(reqwest::header::USER_AGENT, crate::reddit::user_agent()).send().await.ok()?;
    if !r.status().is_success() {
        return None;
    }
    let b = r.bytes().await.ok()?.to_vec();
    let _ = std::fs::create_dir_all(cache_dir());
    let _ = crate::data::write_private(&file, &b);
    Some(b)
}

/// How a picture is shown: `w`×`h` device pixels, covering that box (cut to it) or fitting in it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Fit {
    pub w: i32,
    pub h: i32,
    pub cover: bool,
}

impl Fit {
    /// `w`×`h` in the window's (logical) pixels; -1 for "as wide as the content".
    pub fn of(w: i32, h: i32, cover: bool) -> Fit {
        let (scale, content) = screen();
        let w = if w > 0 { w } else { content };
        let h = if h > 0 { h } else { content * 2 };
        Fit { w: (w as f64 * scale).ceil() as i32, h: (h as f64 * scale).ceil() as i32, cover }
    }
    /// As wide as the content, `ratio` (width:height) high: a post's picture.
    pub fn content(ratio: f64, cover: bool) -> Fit {
        let (_, content) = screen();
        Fit::of(content, (content as f64 / ratio.max(0.1)).ceil() as i32, cover)
    }
}

/// Device pixels per window pixel and how wide the content column is (the window less its 20 px
/// gutters; the widest a picture is shown, anything else is smaller).
fn screen() -> (f64, i32) {
    let Some(w) = crate::ui::window::Window::current() else { return (1.0, 372) };
    let win = w.widget();
    // Before the window is on screen: the largest scale of the screens there are.
    let monitors = || {
        let m = gdk::Display::default().map(|d| d.monitors());
        m.map(|m| (0..m.n_items()).filter_map(|i| m.item(i).and_downcast::<gdk::Monitor>()).map(|m| m.scale()).fold(1.0, f64::max)).unwrap_or(1.0)
    };
    let scale = win.surface().map(|s| s.scale()).filter(|s| *s > 0.0).unwrap_or_else(monitors);
    let width = if win.width() > 0 { win.width() } else { win.default_width() };
    (scale, (width - 40).max(100))
}

/// `tex` as premultiplied RGBA at the size `fit` shows it (never larger than it is): the GPU then
/// takes it as it is, once, and draws it without scaling a big picture down every frame. Off the
/// main thread.
fn to_fit(tex: gdk::Texture, fit: Option<Fit>) -> gdk::Texture {
    let (sw, sh) = (tex.width().max(1) as usize, tex.height().max(1) as usize);
    let s = fit.map_or(1.0, |f| {
        let (x, y) = (f.w.max(1) as f64 / sw as f64, f.h.max(1) as f64 / sh as f64);
        if f.cover { x.max(y) } else { x.min(y) }
    });
    let mut d = gdk::TextureDownloader::new(&tex);
    d.set_format(gdk::MemoryFormat::R8g8b8a8Premultiplied);
    let (bytes, stride) = d.download_bytes();
    let fmt = gdk::MemoryFormat::R8g8b8a8Premultiplied;
    if s >= 0.95 {
        return gdk::MemoryTexture::new(sw as i32, sh as i32, fmt, &bytes, stride).upcast();
    }
    let (dw, dh) = (((sw as f64 * s).round() as usize).max(1), ((sh as f64 * s).round() as usize).max(1));
    let out = shrink(&bytes, sw, sh, stride, dw, dh);
    gdk::MemoryTexture::new(dw as i32, dh as i32, fmt, &glib::Bytes::from_owned(out), dw * 4).upcast()
}

/// For each output pixel along one side: the first source pixel it covers and how much of each.
fn taps(src: usize, dst: usize) -> Vec<(usize, Vec<f32>)> {
    let r = src as f64 / dst as f64;
    (0..dst)
        .map(|o| {
            let (a, b) = (o as f64 * r, ((o + 1) as f64 * r).min(src as f64));
            let first = (a.floor() as usize).min(src - 1);
            let last = (b.ceil() as usize).clamp(first + 1, src);
            let w = (first..last).map(|i| ((b.min(i as f64 + 1.0) - a.max(i as f64)).max(0.0) / (b - a).max(1e-9)) as f32).collect();
            (first, w)
        })
        .collect()
}

/// Shrinks premultiplied RGBA `src` (`sw`×`sh`, rows `stride` bytes apart) to `dw`×`dh`, each output
/// pixel the average of the source pixels it covers (no jagged edges or shimmer at any ratio).
fn shrink(src: &[u8], sw: usize, sh: usize, stride: usize, dw: usize, dh: usize) -> Vec<u8> {
    let (tx, ty) = (taps(sw, dw), taps(sh, dh));
    let mut tmp = vec![0f32; sh * dw * 4];
    for y in 0..sh {
        let row = &src[y * stride..y * stride + sw * 4];
        let out = &mut tmp[y * dw * 4..(y + 1) * dw * 4];
        for (x, (first, w)) in tx.iter().enumerate() {
            let mut acc = [0f32; 4];
            for (k, wk) in w.iter().enumerate() {
                let p = &row[(first + k) * 4..(first + k) * 4 + 4];
                for c in 0..4 {
                    acc[c] += p[c] as f32 * wk;
                }
            }
            out[x * 4..x * 4 + 4].copy_from_slice(&acc);
        }
    }
    let mut dst = vec![0u8; dw * dh * 4];
    let mut line = vec![0f32; dw * 4];
    for (y, (first, w)) in ty.iter().enumerate() {
        line.iter_mut().for_each(|v| *v = 0.0);
        for (k, wk) in w.iter().enumerate() {
            let row = &tmp[(first + k) * dw * 4..(first + k + 1) * dw * 4];
            for (l, v) in line.iter_mut().zip(row) {
                *l += v * wk;
            }
        }
        for (d, l) in dst[y * dw * 4..(y + 1) * dw * 4].iter_mut().zip(&line) {
            *d = (l + 0.5).clamp(0.0, 255.0) as u8;
        }
    }
    dst
}

fn key(url: &str, fit: Option<Fit>) -> String {
    match fit {
        Some(f) => format!("{}x{}{} {url}", f.w, f.h, if f.cover { "c" } else { "f" }),
        None => url.to_string(),
    }
}

/// The picture at `url` (from memory, the disk cache or the internet), decoded and brought to the
/// size `fit` shows it off the main thread; `None` = as it is (the viewer zooms into it).
pub async fn texture_fit(url: String, fit: Option<Fit>) -> Option<gdk::Texture> {
    let k = key(&url, fit);
    if let Some(t) = MEMORY.with(|m| m.borrow().get(&k).cloned()) {
        return Some(t);
    }
    let tex = rt::run(async move {
        let b = fetch(url).await?;
        tokio::task::spawn_blocking(move || gdk::Texture::from_bytes(&glib::Bytes::from_owned(b)).ok().map(|t| to_fit(t, fit))).await.ok().flatten()
    })
    .await?;
    remember(&k, &tex);
    Some(tex)
}

/// The whole picture at `url` (the viewer).
pub async fn texture(url: String) -> Option<gdk::Texture> {
    texture_fit(url, None).await
}

/// Loads `url` into `pic`, sized for `fit` (keeps whatever is there when it can't be loaded). A
/// picture reused for another item before this one arrives isn't overwritten.
pub fn load(pic: &gtk::Picture, url: &str, fit: Fit) {
    unsafe { pic.set_data("redctrl-url", url.to_string()) };
    if let Some(t) = MEMORY.with(|m| m.borrow().get(&key(url, Some(fit))).cloned()) {
        pic.set_paintable(Some(&t));
        return;
    }
    let weak = pic.downgrade();
    let url = url.to_string();
    rt::spawn_local(async move {
        let Some(tex) = texture_fit(url.clone(), Some(fit)).await else {
            if let Some(p) = weak.upgrade() {
                p.add_css_class("art-failed");
            }
            return;
        };
        if let Some(p) = weak.upgrade() {
            let current = unsafe { p.data::<String>("redctrl-url").map(|u| u.as_ref().clone()) };
            if current.as_deref() == Some(url.as_str()) {
                p.set_paintable(Some(&tex));
            }
        }
    });
}

/// Artwork of a fixed size: the picture over a plain placeholder with the item's name (ArtImage).
pub fn art(url: Option<&str>, width: i32, height: i32, placeholder: Option<&str>, css: &str) -> gtk::Overlay {
    let o = gtk::Overlay::builder().css_classes(["art", css]).overflow(gtk::Overflow::Hidden).build();
    if width > 0 || height > 0 {
        o.set_size_request(width, height);
    }
    let ph = gtk::Box::builder().css_classes(["art-placeholder"]).hexpand(true).vexpand(true).build();
    match placeholder {
        Some(text) if !text.is_empty() => {
            let l = gtk::Label::builder().label(text).wrap(true).lines(3).ellipsize(gtk::pango::EllipsizeMode::End).justify(gtk::Justification::Center).css_classes(["art-placeholder-text"]).hexpand(true).valign(gtk::Align::Center).build();
            l.set_max_width_chars(12);
            ph.append(&l);
        }
        _ => {
            let i = gtk::Image::builder().icon_name("video-x-generic-symbolic").pixel_size(24).css_classes(["dim-label"]).hexpand(true).valign(gtk::Align::Center).build();
            ph.append(&i);
        }
    }
    o.set_child(Some(&ph));
    if let Some(u) = url {
        let pic = gtk::Picture::builder().content_fit(gtk::ContentFit::Cover).hexpand(true).vexpand(true).build();
        load(&pic, u, Fit::of(width, height, true));
        o.add_overlay(&pic);
    }
    o
}

/// A round profile picture with initials while it loads (or when there is none).
pub fn avatar(url: Option<&str>, name: &str, size: i32) -> adw::Avatar {
    let a = adw::Avatar::new(size, Some(name), true);
    if let Some(u) = url {
        let a2 = a.downgrade();
        let u = u.to_string();
        rt::spawn_local(async move {
            if let (Some(t), Some(a)) = (texture_fit(u, Some(Fit::of(size, size, true))).await, a2.upgrade()) {
                a.set_custom_image(Some(&t));
            }
        });
    }
    a
}

/// Clears the disk and memory cache (Forgot PIN, Delete all data).
pub fn clear_cache() {
    let _ = std::fs::remove_dir_all(cache_dir());
    let _ = MEMORY.try_with(|m| m.borrow_mut().clear());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shrink_averages_what_each_pixel_covers() {
        // 4×2 → 2×1: each output pixel is the mean of a 2×2 block.
        let mut src = vec![];
        for v in [0u8, 100, 200, 255, 50, 150, 250, 255] {
            src.extend_from_slice(&[v, v, v, 255]);
        }
        let out = shrink(&src, 4, 2, 16, 2, 1);
        assert_eq!(out, vec![75, 75, 75, 255, 240, 240, 240, 255]);
        // Odd ratios keep a flat colour flat and stay in range.
        let flat = vec![77u8; 7 * 5 * 4];
        assert!(shrink(&flat, 7, 5, 28, 3, 2).iter().all(|v| *v == 77));
        for (n, d) in [(1200, 996), (1080, 216), (5, 5), (3, 1)] {
            let t = taps(n, d);
            assert_eq!(t.len(), d);
            assert!(t.iter().all(|(f, w)| f + w.len() <= n && (w.iter().sum::<f32>() - 1.0).abs() < 1e-3));
        }
    }
}
