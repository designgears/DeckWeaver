//! The renderers' own icons, for when the user has not picked one.
//!
//! Paths from Lucide (https://lucide.dev, ISC licence), like `assets/icons/audio-lines.svg`.

use resvg::usvg;
use tiny_skia::{Pixmap, Transform};

use super::common::Rgba;
use crate::filters::FilterKind;

/// Side of the box the paths are drawn in.
const VIEW_BOX: f32 = 24.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Glyph {
    Speaker,
    SpeakerPlus,
    SpeakerMinus,
    SpeakerMuted,
    Plus,
    Minus,
    Link,
    Route,
    RouteOff,
    Switch,
    Unplugged,
    Idle,
    Pick,
    Send,
    Output,
    Input,
    GainUp,
    GainDown,
    Gain,
    Noise,
    Bleep,
    Shuffle,
    Play,
    Stop,
}

const SPEAKER_BODY: &str = r##"<path fill="#C" d="M11 4.702a.705.705 0 0 0-1.203-.498L6.413 7.587A1.4 1.4 0 0 1 5.416 8H3a1 1 0 0 0-1 1v6a1 1 0 0 0 1 1h2.416a1.4 1.4 0 0 1 .997.413l3.383 3.384A.705.705 0 0 0 11 19.298z"/>"##;

impl Glyph {
    /// Whether the speaker goes in front of the paths, and the paths.
    fn parts(self) -> (bool, &'static str) {
        match self {
            Self::Speaker => (
                true,
                r#"<path d="M16 9a5 5 0 0 1 0 6"/><path d="M19.364 18.364a9 9 0 0 0 0-12.728"/>"#,
            ),
            Self::SpeakerPlus => (true, r#"<path d="M15.5 12h7M19 8.5v7"/>"#),
            Self::SpeakerMinus => (true, r#"<path d="M15.5 12h7"/>"#),
            Self::SpeakerMuted => (true, r#"<path d="m16 9 6 6M22 9l-6 6"/>"#),
            Self::Plus => (false, r#"<path d="M5 12h14M12 5v14"/>"#),
            Self::Minus => (false, r#"<path d="M5 12h14"/>"#),
            Self::Link => (
                false,
                r#"<path d="M10 13a5 5 0 0 0 7.54.54l3-3a5 5 0 0 0-7.07-7.07l-1.72 1.71"/><path d="M14 11a5 5 0 0 0-7.54-.54l-3 3a5 5 0 0 0 7.07 7.07l1.71-1.71"/>"#,
            ),
            Self::Route => (false, r#"<path d="M3 12h18M14 5l7 7-7 7"/>"#),
            Self::RouteOff => (
                false,
                r#"<path stroke-dasharray="2.4 4" d="M3 12h15"/><path d="M14 5l7 7-7 7"/>"#,
            ),
            Self::Switch => (
                false,
                r#"<path d="m16 3 4 4-4 4M20 7H4M8 21l-4-4 4-4M4 17h16"/>"#,
            ),
            Self::Unplugged => (
                false,
                r#"<path d="m19 5 3-3M2 22l3-3M6.3 20.3a2.4 2.4 0 0 0 3.4 0L12 18l-6-6-2.3 2.3a2.4 2.4 0 0 0 0 3.4ZM7.5 13.5 10 11M10.5 16.5 13 14M12 6l6 6 2.3-2.3a2.4 2.4 0 0 0 0-3.4l-2.6-2.6a2.4 2.4 0 0 0-3.4 0Z"/>"#,
            ),
            Self::Idle => (
                false,
                r#"<path d="M9 18V5l12-2v13"/><circle cx="6" cy="18" r="3"/><circle cx="18" cy="16" r="3"/>"#,
            ),
            Self::Pick => (
                false,
                r#"<path d="M4 21v-7M4 10V3M12 21v-9M12 8V3M20 21v-5M20 12V3M2 14h4M10 8h4M18 16h4"/>"#,
            ),
            Self::Send => (
                false,
                r#"<path d="m10 17 5-5-5-5M15 12H3M15 3h4a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2h-4"/>"#,
            ),
            Self::Output => (
                false,
                r#"<path d="M3 14h3a2 2 0 0 1 2 2v3a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-7a9 9 0 0 1 18 0v7a2 2 0 0 1-2 2h-1a2 2 0 0 1-2-2v-3a2 2 0 0 1 2-2h3"/>"#,
            ),
            Self::Input => (
                false,
                r#"<path d="M12 19v3M19 10v2a7 7 0 0 1-14 0v-2"/><rect x="9" y="2" width="6" height="13" rx="3"/>"#,
            ),
            Self::GainUp => (false, r#"<path d="m17 11-5-5-5 5M17 18l-5-5-5 5"/>"#),
            Self::GainDown => (false, r#"<path d="m7 6 5 5 5-5M7 13l5 5 5-5"/>"#),
            Self::Gain => (
                false,
                r#"<path d="m12 14 4-4M3.34 19a10 10 0 1 1 17.32 0"/>"#,
            ),
            Self::Noise => (
                false,
                r#"<path d="M2 10v3M6 6v11M10 3v18M14 8v7M18 5v13M22 10v3"/>"#,
            ),
            Self::Shuffle => (
                false,
                r#"<path d="m18 14 4 4-4 4M18 2l4 4-4 4M2 18h1.973a4 4 0 0 0 3.3-1.7l5.454-8.6a4 4 0 0 1 3.3-1.7H22M2 6h1.972a4 4 0 0 1 3.6 2.2M22 18h-6.041a4 4 0 0 1-3.3-1.8l-.359-.45"/>"#,
            ),
            Self::Play => (
                false,
                r##"<path fill="#C" d="M5 5a2 2 0 0 1 3.008-1.728l11.997 6.998a2 2 0 0 1 .003 3.458l-12 7A2 2 0 0 1 5 19z"/>"##,
            ),
            Self::Stop => (
                false,
                r##"<rect fill="#C" x="5" y="5" width="14" height="14" rx="2"/>"##,
            ),
            Self::Bleep => (
                false,
                r#"<path d="M22 17a2 2 0 0 1-2 2H6.828a2 2 0 0 0-1.414.586l-2.202 2.202A.71.71 0 0 1 2 21.286V5a2 2 0 0 1 2-2h16a2 2 0 0 1 2 2zM14.5 8.5l-5 5M9.5 8.5l5 5"/>"#,
            ),
        }
    }

    pub fn of_filter(kind: FilterKind) -> Self {
        match kind {
            FilterKind::Gain => Self::Gain,
            FilterKind::Noise => Self::Noise,
            FilterKind::Bleep => Self::Bleep,
        }
    }

    /// Draw centred on a point, fitted to a `size` box.
    pub fn draw(self, pixmap: &mut Pixmap, (cx, cy): (f32, f32), size: f32, color: Rgba) {
        // Small glyphs need relatively heavier lines to hold up next to the text.
        let stroke = if size < 20.0 { 2.6 } else { 2.0 };
        let hex = format!("#{:02x}{:02x}{:02x}", color.r, color.g, color.b);
        let (speaker, paths) = self.parts();
        let body = if speaker { SPEAKER_BODY } else { "" }.replace("#C", &hex);
        let paths = paths.replace("#C", &hex);
        let svg = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="24" height="24" fill="none" stroke="{hex}" stroke-width="{stroke}" stroke-linecap="round" stroke-linejoin="round">{body}{paths}</svg>"#
        );
        match usvg::Tree::from_str(&svg, &Default::default(), &Default::default()) {
            Ok(tree) => {
                let scale = size / VIEW_BOX;
                let transform = Transform::from_translate(cx - size * 0.5, cy - size * 0.5)
                    .pre_scale(scale, scale);
                resvg::render(&tree, transform, &mut pixmap.as_mut());
            }
            Err(e) => tracing::error!("built-in glyph {self:?} is not valid SVG: {e}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_glyph_draws() {
        use Glyph::*;
        for glyph in [
            Speaker,
            SpeakerPlus,
            SpeakerMinus,
            SpeakerMuted,
            Plus,
            Minus,
            Link,
            Route,
            RouteOff,
            Switch,
            Unplugged,
            Idle,
            Pick,
            Send,
            Output,
            Input,
            GainUp,
            GainDown,
            Gain,
            Noise,
            Bleep,
            Shuffle,
            Play,
            Stop,
        ] {
            let mut pixmap = Pixmap::new(48, 48).unwrap();
            glyph.draw(&mut pixmap, (24.0, 24.0), 48.0, Rgba::rgb(255, 255, 255));
            assert!(
                pixmap.pixels().iter().any(|p| p.alpha() == 255),
                "{glyph:?}"
            );
        }
    }
}
