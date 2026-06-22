//! Application-wide constants and settings helpers.

use gtk::gdk;

/// GApplication / GSettings ID. Note: per the GLib rules an ID element cannot
/// begin with a digit, so the spec's `42skins` becomes `Skins42` here.
pub const APP_ID: &str = "org.nullnomads.Skins42";
pub const APP_NAME: &str = "42skins";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const REPOSITORY: &str = "https://github.com/nullnomads/42skins";
pub const DEVELOPERS: &[&str] = &["Claude", "wioletowa"];

/// Player model variant. Mirrors the `ModelType` GSettings enum.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelType {
    Auto,
    Classic,
    Slim,
}

/// Sort order for the skin grid. Mirrors the `SortMode` GSettings enum.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortMode {
    NameAsc,
    NameDesc,
    DateNew,
    DateOld,
}

impl SortMode {
    pub fn nick(self) -> &'static str {
        match self {
            SortMode::NameAsc => "name-asc",
            SortMode::NameDesc => "name-desc",
            SortMode::DateNew => "date-new",
            SortMode::DateOld => "date-old",
        }
    }
}

/// Parse an `#rrggbbaa` (or `#rrggbb`) hex string into a `gdk::RGBA`.
pub fn parse_rgba(hex: &str) -> gdk::RGBA {
    let s = hex.trim_start_matches('#');
    let parse = |i: usize| -> f32 {
        u8::from_str_radix(s.get(i..i + 2).unwrap_or("ff"), 16).unwrap_or(255) as f32 / 255.0
    };
    if s.len() >= 8 {
        gdk::RGBA::new(parse(0), parse(2), parse(4), parse(6))
    } else if s.len() >= 6 {
        gdk::RGBA::new(parse(0), parse(2), parse(4), 1.0)
    } else {
        gdk::RGBA::new(0.23, 0.23, 0.23, 1.0)
    }
}

/// Serialize a `gdk::RGBA` to an `#rrggbbaa` hex string.
pub fn rgba_to_hex(c: &gdk::RGBA) -> String {
    let b = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    format!("#{:02x}{:02x}{:02x}{:02x}", b(c.red()), b(c.green()), b(c.blue()), b(c.alpha()))
}
