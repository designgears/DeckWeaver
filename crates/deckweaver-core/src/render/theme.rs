//! Colours shared by the encoder strip and the keys.
//!
//! Everything is drawn onto a transparent pixmap so the background the user configured in
//! OpenDeck / StreamController shows through. Nothing here may paint full-bleed; what keeps the
//! content readable on a light or busy background is the shadow under it, see
//! [`super::common::with_shadow`].

use super::common::Rgba;

pub const TEXT_PRIMARY: Rgba = Rgba::rgb(255, 255, 255);
/// Dimmed text. Any darker and it sinks into its own shadow on a light background.
pub const TEXT_SECONDARY: Rgba = Rgba::rgb(190, 198, 210);
/// Text on [`CONTROL_BG`] only, and glyphs that stand for something switched off.
pub const TEXT_TERTIARY: Rgba = Rgba::rgb(128, 137, 151);
/// Text on a bright fill.
pub const TEXT_ON_BRIGHT: Rgba = Rgba::rgb(14, 17, 22);

/// The empty part of a bar. Mid-dark rather than translucent black: it has to show how much range
/// is left, and black would vanish on a black background.
pub const TRACK: Rgba = Rgba::rgb(43, 48, 57);
/// Meter segments that are not lit.
pub const METER_OFF: Rgba = Rgba::rgb(37, 41, 49);
/// Backing of the small toggles.
pub const CONTROL_BG: Rgba = Rgba::rgb(36, 40, 48);

/// Fallback accents when PipeWeaver reports no device colour and the user set no override.
pub const SOURCE_ACCENT: Rgba = Rgba::rgb(74, 158, 255);
pub const TARGET_ACCENT: Rgba = Rgba::rgb(52, 211, 153);
/// Replaces the accent, and the meter colours, while muted.
pub const MUTED_ACCENT: Rgba = Rgba::rgb(101, 109, 122);

pub const MUTE: Rgba = Rgba::rgb(240, 68, 82);
/// The same red as text, where the fill colour would be too dark to read.
pub const MUTE_TEXT: Rgba = Rgba::rgb(255, 112, 122);
pub const MIX_A: Rgba = Rgba::rgb(64, 201, 224);
pub const MIX_B: Rgba = Rgba::rgb(255, 159, 67);

// Meter zones. PipeWeaver's meter curve is `100 * peak^(1/3.8)`, which puts -6 dBFS at 83 and
// -1.5 dBFS at 95.
pub const METER_GOOD: Rgba = Rgba::rgb(61, 220, 132);
pub const METER_HOT: Rgba = Rgba::rgb(255, 190, 61);
pub const METER_CLIP: Rgba = Rgba::rgb(255, 77, 79);
pub const METER_HOT_FROM: f32 = 0.83;
pub const METER_CLIP_FROM: f32 = 0.95;
