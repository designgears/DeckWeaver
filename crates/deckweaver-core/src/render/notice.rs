//! Full-image states for an action that has nothing to control, shared by every renderer.

use super::common::{pixmap_to_rgba, with_shadow};
use super::glyphs::Glyph;
use super::text::{Align, TextStyle, Weight};
use super::theme;

/// Why there is nothing to control.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Notice {
    /// A fault: PipeWeaver is not running, or the device is gone.
    Fault(&'static str),
    /// The normal resting state, e.g. of a key that follows the focused app while nothing plays.
    Idle(&'static str),
    /// Nothing chosen in the settings yet.
    Unset(&'static str),
}

impl Notice {
    pub fn render(self, width: u32, height: u32) -> Option<(Vec<u8>, u32, u32)> {
        let (text, glyph, glyph_color, text_color) = match self {
            Self::Fault(text) => (text, Glyph::Unplugged, theme::MUTE, theme::TEXT_PRIMARY),
            Self::Idle(text) => (
                text,
                Glyph::Idle,
                theme::TEXT_SECONDARY,
                theme::TEXT_SECONDARY,
            ),
            Self::Unset(text) => (
                text,
                Glyph::Pick,
                theme::TEXT_SECONDARY,
                theme::TEXT_SECONDARY,
            ),
        };
        let (w, h) = (width as f32, height as f32);
        // The strip is short and wide, so it is measured by its height.
        let unit = w.min(h * 1.3) / 144.0;
        let mut style = TextStyle::new(19.0 * unit, Weight::SemiBold, text_color, Align::Center);
        style.size = style.size.max(10.0);
        let glyph_size = (44.0 * unit).round();
        let gap = 14.0 * unit;
        let line_height = style.size * 1.25;

        let pixmap = with_shadow(width, height, |pixmap| {
            let max_width = w - 12.0 * unit;
            let lines = style.wrap(text, max_width);
            let total = glyph_size + gap + line_height * lines.len() as f32;
            let top = ((h - total) * 0.5).round();
            glyph.draw(
                pixmap,
                (w * 0.5, top + glyph_size * 0.5),
                glyph_size,
                glyph_color,
            );
            for (i, line) in lines.iter().enumerate() {
                let cy = top + glyph_size + gap + line_height * (i as f32 + 0.5);
                style.draw(pixmap, &style.truncate(line, max_width), w * 0.5, cy);
            }
        })?;
        Some(pixmap_to_rgba(pixmap))
    }
}
