//! Text for the renderers, drawn as vector outlines.
//!
//! Inter is embedded rather than loaded from the system, so text looks the same everywhere and is
//! never missing. Glyphs go through the same path rasteriser as everything else, at their exact
//! size, on a baseline that falls on a whole pixel: that is what keeps small text sharp on the LCD.

use std::sync::OnceLock;

use ab_glyph::{Font, FontArc, OutlineCurve, Point};
use tiny_skia::{FillRule, Paint, PathBuilder, Pixmap, Shader, Transform};

use super::common::Rgba;

const INTER_SEMIBOLD: &[u8] = include_bytes!("../../assets/fonts/Inter-SemiBold.ttf");
const INTER_BOLD: &[u8] = include_bytes!("../../assets/fonts/Inter-Bold.ttf");

/// Height of Inter's capitals and digits, in ems.
const CAP_HEIGHT: f32 = 0.727;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Weight {
    SemiBold,
    Bold,
}

impl Weight {
    fn font(self) -> &'static FontArc {
        static SEMIBOLD: OnceLock<FontArc> = OnceLock::new();
        static BOLD: OnceLock<FontArc> = OnceLock::new();
        let (cell, data) = match self {
            Weight::SemiBold => (&SEMIBOLD, INTER_SEMIBOLD),
            Weight::Bold => (&BOLD, INTER_BOLD),
        };
        cell.get_or_init(|| FontArc::try_from_slice(data).expect("bundled Inter"))
    }
}

/// Which part of the text the position given to [`TextStyle::draw`] refers to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone, Copy)]
pub struct TextStyle {
    /// Em size in pixels.
    pub size: f32,
    pub weight: Weight,
    pub color: Rgba,
    pub align: Align,
}

impl TextStyle {
    pub const fn new(size: f32, weight: Weight, color: Rgba, align: Align) -> Self {
        Self {
            size,
            weight,
            color,
            align,
        }
    }

    /// Each character with its offset, and the total width. Digits all take the same width, so a
    /// changing number does not shift around.
    fn layout(&self, text: &str) -> (Vec<(char, f32)>, f32) {
        let font = self.weight.font();
        let scale = self.scale();
        let digit = font.h_advance_unscaled(font.glyph_id('0'));
        let mut placed = Vec::with_capacity(text.len());
        let mut x = 0.0;
        for c in text.chars() {
            let own = font.h_advance_unscaled(font.glyph_id(c));
            let advance = if c.is_ascii_digit() { digit } else { own };
            placed.push((c, x + (advance - own) * 0.5 * scale));
            x += advance * scale;
        }
        (placed, x)
    }

    /// Pixels per font unit.
    fn scale(&self) -> f32 {
        self.size / self.weight.font().units_per_em().unwrap_or(2048.0)
    }

    pub fn width(&self, text: &str) -> f32 {
        self.layout(text).1
    }

    /// Draw one line, `x` being the edge or middle named by `align` and `cy` the middle of the
    /// capitals. The baseline depends only on `cy`, never on which letters are in the text.
    pub fn draw(&self, pixmap: &mut Pixmap, text: &str, x: f32, cy: f32) {
        let font = self.weight.font();
        let scale = self.scale();
        let (placed, width) = self.layout(text);
        let left = match self.align {
            Align::Left => x,
            Align::Center => x - width * 0.5,
            Align::Right => x - width,
        };
        let baseline = (cy + self.size * CAP_HEIGHT * 0.5).round();

        let mut path = PathBuilder::new();
        for (c, offset) in placed {
            let Some(outline) = font.outline(font.glyph_id(c)) else {
                continue;
            };
            let at = |p: Point| (left + offset + p.x * scale, baseline - p.y * scale);
            let mut pen: Option<Point> = None;
            for curve in outline.curves {
                let (start, end) = match &curve {
                    OutlineCurve::Line(a, b) => (*a, *b),
                    OutlineCurve::Quad(a, _, b) => (*a, *b),
                    OutlineCurve::Cubic(a, _, _, b) => (*a, *b),
                };
                if pen != Some(start) {
                    if pen.is_some() {
                        path.close();
                    }
                    let (x, y) = at(start);
                    path.move_to(x, y);
                }
                let (x, y) = at(end);
                match curve {
                    OutlineCurve::Line(..) => path.line_to(x, y),
                    OutlineCurve::Quad(_, c, _) => {
                        let (cx, cy) = at(c);
                        path.quad_to(cx, cy, x, y);
                    }
                    OutlineCurve::Cubic(_, c1, c2, _) => {
                        let ((ax, ay), (bx, by)) = (at(c1), at(c2));
                        path.cubic_to(ax, ay, bx, by, x, y);
                    }
                }
                pen = Some(end);
            }
            if pen.is_some() {
                path.close();
            }
        }
        if let Some(path) = path.finish() {
            let paint = Paint {
                shader: Shader::SolidColor(self.color.as_color()),
                ..Paint::default()
            };
            pixmap.fill_path(
                &path,
                &paint,
                FillRule::Winding,
                Transform::identity(),
                None,
            );
        }
    }

    /// Draw `text` in at most `max_width`: smaller down to `min_size` if that makes it fit, and
    /// shortened if even that does not.
    pub fn draw_fitted(
        mut self,
        pixmap: &mut Pixmap,
        text: &str,
        (x, cy): (f32, f32),
        max_width: f32,
        min_size: f32,
    ) {
        let width = self.width(text);
        if width > max_width {
            self.size = (self.size * max_width / width).max(min_size);
        }
        self.draw(pixmap, &self.truncate(text, max_width), x, cy);
    }

    /// Shorten `text` with a trailing ellipsis until it fits `max_width`.
    pub fn truncate(&self, text: &str, max_width: f32) -> String {
        // A hair of tolerance, for a size that was just computed to fit exactly.
        let max_width = max_width + 0.01;
        if self.width(text) <= max_width {
            return text.to_string();
        }
        let room = max_width - self.width("…");
        let mut width = 0.0;
        let kept: String = text
            .chars()
            .take_while(|c| {
                width += self.width(c.encode_utf8(&mut [0; 4]));
                width <= room
            })
            .collect();
        // Not "Headphones (…".
        format!("{}…", kept.trim_end_matches(|c: char| !c.is_alphanumeric()))
    }

    /// Break `text` between words into lines of at most `max_width`.
    pub fn wrap(&self, text: &str, max_width: f32) -> Vec<String> {
        let mut lines: Vec<String> = Vec::new();
        for word in text.split_whitespace() {
            if let Some(line) = lines.last_mut() {
                let longer = format!("{line} {word}");
                if self.width(&longer) <= max_width {
                    *line = longer;
                    continue;
                }
            }
            lines.push(word.to_string());
        }
        lines
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const STYLE: TextStyle =
        TextStyle::new(15.0, Weight::Bold, Rgba::rgb(255, 255, 255), Align::Left);

    /// First and last row with any ink.
    fn ink_rows(text: &str) -> (u32, u32) {
        let mut pixmap = Pixmap::new(200, 40).unwrap();
        STYLE.draw(&mut pixmap, text, 5.0, 20.0);
        let rows: Vec<u32> = pixmap
            .pixels()
            .iter()
            .enumerate()
            .filter(|(_, p)| p.alpha() > 127)
            .map(|(i, _)| i as u32 / 200)
            .collect();
        (rows[0], rows[rows.len() - 1])
    }

    #[test]
    fn the_baseline_does_not_depend_on_the_letters() {
        let (top, baseline) = ink_rows("HE");
        assert!(ink_rows("Hop").1 > baseline, "p hangs below the baseline");
        assert_eq!(ink_rows("Hop").0, top);
        assert_eq!(ink_rows("nm").1, baseline);
        let middle = (top + baseline + 1) as f32 / 2.0;
        assert!((middle - 20.0).abs() <= 0.5, "capitals centred on cy");
    }

    #[test]
    fn numbers_keep_their_width() {
        assert_eq!(STYLE.width("11"), STYLE.width("88"));
    }

    #[test]
    fn long_text_is_ellipsised_and_fits() {
        let name = "Headphones (USB Audio)";
        assert_eq!(STYLE.truncate(name, STYLE.width(name)), name);

        let truncated = STYLE.truncate(name, 96.0);
        assert!(truncated.ends_with('…'));
        assert!(truncated.chars().count() < name.chars().count());
        assert!(STYLE.width(&truncated) <= 96.0);
        assert_eq!(STYLE.truncate(name, 1.0), "…");
    }

    #[test]
    fn wrapping_breaks_between_words() {
        let width = STYLE.width("No sound");
        assert_eq!(
            STYLE.wrap("No sound playing", width),
            ["No sound", "playing"]
        );
        assert_eq!(STYLE.wrap("Offline", 1.0), ["Offline"]);
    }
}
