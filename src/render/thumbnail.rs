//! Offscreen thumbnail rendering and the on-disk thumbnail cache.
//!
//! Thumbnails are keyed by a hash of the skin file's contents (plus a render
//! version tag), so they're regenerated only when a file actually changes.

use std::hash::{Hash, Hasher};
use std::path::PathBuf;

use anyhow::Result;
use gtk::gdk;
use gtk::glib;
use gtk::prelude::*;
use image::RgbaImage;

use super::gl_area::{Camera, Renderer};
use super::skin::SkinImage;
use crate::config::ModelType;

/// Bump when the renderer/geometry changes so stale thumbnails are invalidated.
const RENDER_VERSION: u32 = 1;

/// Final thumbnail side length in pixels.
pub const THUMB_SIZE: u32 = 160;

pub fn cache_dir() -> PathBuf {
    let base = directories::ProjectDirs::from("org", "nullnomads", "Skins42")
        .map(|d| d.cache_dir().to_path_buf())
        .unwrap_or_else(|| glib::user_cache_dir().join("Skins42"));
    base.join("thumbnails")
}

fn hash_of(bytes: &[u8], model: ModelType, overlay: bool) -> String {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    RENDER_VERSION.hash(&mut h);
    (model as u8).hash(&mut h);
    overlay.hash(&mut h);
    bytes.hash(&mut h);
    format!("{:016x}", h.finish())
}

fn cache_path(hash: &str) -> PathBuf {
    cache_dir().join(format!("{hash}.png"))
}

/// A static 3/4 view, à la NameMC.
fn thumb_camera() -> Camera {
    Camera { yaw: 0.6, pitch: -0.18, distance: 58.0 }
}

pub fn texture_from_image(img: &RgbaImage) -> gdk::Texture {
    let (w, h) = img.dimensions();
    let bytes = glib::Bytes::from(img.as_raw());
    gdk::MemoryTexture::new(
        w as i32,
        h as i32,
        gdk::MemoryFormat::R8g8b8a8,
        &bytes,
        (w * 4) as usize,
    )
    .upcast()
}

/// Try to load a cached thumbnail texture for the given file contents.
pub fn load_cached(bytes: &[u8], model: ModelType, overlay: bool) -> Option<gdk::Texture> {
    let path = cache_path(&hash_of(bytes, model, overlay));
    if !path.exists() {
        return None;
    }
    let img = image::open(&path).ok()?.to_rgba8();
    Some(texture_from_image(&img))
}

/// Render a thumbnail for `bytes` using `renderer` (whose GL context must be
/// current), cache it to disk, and return the texture.
pub fn render_and_cache(
    renderer: &mut Renderer,
    bytes: &[u8],
    model: ModelType,
    overlay: bool,
) -> Result<gdk::Texture> {
    let skin = SkinImage::from_bytes(bytes)?;
    renderer.set_skin(&skin, model);

    // Rendering directly at the display size avoids a 4x larger framebuffer,
    // a blocking 4x readback and a CPU Lanczos pass on the GTK main thread.
    let image = renderer.render_to_image(
        THUMB_SIZE as i32,
        THUMB_SIZE as i32,
        &thumb_camera(),
        &neutral_pose(),
        None,
        overlay,
    )?;

    let hash = hash_of(bytes, model, overlay);
    let dir = cache_dir();
    let path = cache_path(&hash);
    let cache_image = image.clone();
    // PNG compression and filesystem writes do not require the GL context and
    // should not consume the frame budget.
    std::thread::spawn(move || {
        let _ = std::fs::create_dir_all(&dir);
        let _ = cache_image.save(path);
    });

    Ok(texture_from_image(&image))
}

fn neutral_pose() -> [[f32; 16]; super::model::JOINT_COUNT] {
    super::skeleton::Pose::default().matrices()
}
