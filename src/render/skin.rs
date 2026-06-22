//! Loading and validation of skin textures (64×64 modern, 64×32 legacy),
//! plus the slim/classic auto-heuristic.

use anyhow::{bail, Result};
use image::RgbaImage;
use std::path::Path;

use crate::config::ModelType;

pub struct SkinImage {
    pub rgba: RgbaImage,
    pub width: u32,
    pub height: u32,
    /// True for the 64×32 legacy format. Kept for callers/inspection.
    #[allow(dead_code)]
    pub legacy: bool,
}

impl SkinImage {
    pub fn load(path: &Path) -> Result<SkinImage> {
        let img = image::open(path)?;
        let rgba = img.to_rgba8();
        Self::from_rgba(rgba)
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<SkinImage> {
        let rgba = image::load_from_memory(bytes)?.to_rgba8();
        Self::from_rgba(rgba)
    }

    fn from_rgba(rgba: RgbaImage) -> Result<SkinImage> {
        let (width, height) = rgba.dimensions();
        if width != 64 || (height != 64 && height != 32) {
            bail!("unexpected skin dimensions {width}x{height}, expected 64x64 or 64x32");
        }
        Ok(SkinImage { rgba, width, height, legacy: height == 32 })
    }

    /// Resolve the concrete model variant, applying the auto-heuristic when
    /// requested. The heuristic inspects the slim-arm overlap column on the
    /// right arm: in a slim skin those pixels are fully transparent.
    pub fn resolve_model(&self, requested: ModelType) -> ModelType {
        match requested {
            ModelType::Classic => ModelType::Classic,
            ModelType::Slim => ModelType::Slim,
            ModelType::Auto => {
                if self.is_slim_heuristic() {
                    ModelType::Slim
                } else {
                    ModelType::Classic
                }
            }
        }
    }

    /// A classic arm occupies a 4px-wide front face at uv (44,20). The 4th
    /// column (x=47) only exists for classic; on slim skins it's transparent.
    fn is_slim_heuristic(&self) -> bool {
        // Sample a vertical strip of the "extra" column of the right arm front
        // face. If every pixel there is transparent, treat as slim.
        let x = 46; // 0-based last column of the classic front face region
        let mut any_opaque = false;
        for y in 20..32 {
            if let Some(p) = self.rgba.get_pixel_checked(x, y) {
                if p[3] > 16 {
                    any_opaque = true;
                    break;
                }
            }
        }
        !any_opaque
    }

    /// Raw RGBA bytes for GL upload (top row first).
    pub fn bytes(&self) -> &[u8] {
        &self.rgba
    }
}
