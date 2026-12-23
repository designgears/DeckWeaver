//! Single keys: volume up/down, mute, route toggle and device switch.

use super::common::*;
use super::glyphs::Glyph;
use super::text::{Align, TextStyle, Weight};
use super::theme;
use crate::action::CachedIcon;
use tiny_skia::Pixmap;

/// Box a key's icon is fitted into, as a fraction of the key.
pub const ICON_RATIO: f32 = 0.36;
/// Below this a key has no room for a name (a key action on a 72px encoder slot).
const MIN_SIZE_FOR_NAME: u32 = 100;

/// What pressing the key does, which decides what it shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyKind {
    VolumeUp,
    VolumeDown,
    Mute,
    /// Turns the route from one source into one target on and off.
    Route,
    /// Moves a PipeWeaver device to other hardware.
    Switch,
}

pub struct ButtonRenderer {
    size: u32,
}

impl ButtonRenderer {
    pub fn new(size: u32) -> Self {
        Self { size }
    }

    pub fn render(
        &self,
        kind: KeyKind,
        params: &RenderParams,
        icon: Option<&CachedIcon>,
    ) -> Option<(Vec<u8>, u32, u32)> {
        let pixmap = with_shadow(self.size, self.size, |pixmap| {
            if params.show_name {
                self.draw_name(pixmap, params);
            }
            self.draw_symbol(pixmap, kind, params, icon);
            match kind {
                KeyKind::VolumeUp | KeyKind::VolumeDown => self.draw_level(pixmap, params),
                KeyKind::Mute if params.muted => self.draw_pill(pixmap, "Muted", theme::MUTE),
                KeyKind::Mute => self.draw_level(pixmap, params),
                KeyKind::Route if params.muted => self.draw_pill(pixmap, "Off", theme::TRACK),
                KeyKind::Route => self.draw_pill(pixmap, "On", params.accent_color()),
                KeyKind::Switch if params.muted => self.draw_pill(pixmap, "Muted", theme::MUTE),
                KeyKind::Switch => {}
            }
        })?;
        Some(pixmap_to_rgba(pixmap))
    }

    /// `value` on a 144px key, scaled to this one.
    fn scaled(&self, value: f32) -> f32 {
        value * self.size as f32 / 144.0
    }

    fn draw_name(&self, pixmap: &mut Pixmap, params: &RenderParams) {
        if self.size < MIN_SIZE_FOR_NAME {
            return;
        }
        let center = self.size as f32 * 0.5;
        let width = self.size as f32 - self.scaled(16.0);
        let mut line = |text: &str, cy: f32, size: f32, color: Rgba| {
            TextStyle::new(self.scaled(size), Weight::SemiBold, color, Align::Center).draw_fitted(
                pixmap,
                text,
                (center, self.scaled(cy)),
                width,
                self.scaled(size * 0.76),
            );
        };
        match params.route_target.as_deref() {
            // A route has two ends.
            Some(target) => {
                line(&params.name, 16.0, 18.0, theme::TEXT_PRIMARY);
                line(target, 38.0, 16.0, theme::TEXT_SECONDARY);
            }
            None => line(&params.name, 19.0, 20.0, theme::TEXT_PRIMARY),
        }
    }

    fn draw_symbol(
        &self,
        pixmap: &mut Pixmap,
        kind: KeyKind,
        params: &RenderParams,
        icon: Option<&CachedIcon>,
    ) {
        let cy = match kind {
            KeyKind::Route => 76.0,
            KeyKind::Switch if !params.muted => 78.0,
            _ => 62.0,
        };
        let center = (self.size as f32 * 0.5, self.scaled(cy));
        let accent = params.accent_color();

        let Some(icon) = icon else {
            let (glyph, color) = match kind {
                KeyKind::VolumeUp => (Glyph::SpeakerPlus, theme::TEXT_PRIMARY),
                KeyKind::VolumeDown => (Glyph::SpeakerMinus, theme::TEXT_PRIMARY),
                KeyKind::Mute if params.muted => (Glyph::SpeakerMuted, theme::MUTE),
                KeyKind::Mute => (Glyph::Speaker, theme::TEXT_PRIMARY),
                KeyKind::Route if params.muted => (Glyph::RouteOff, theme::TEXT_SECONDARY),
                KeyKind::Route => (Glyph::Route, accent),
                KeyKind::Switch => (Glyph::Switch, accent),
            };
            glyph.draw(pixmap, center, self.scaled(56.0), color);
            return;
        };

        let dimmed = params.muted && matches!(kind, KeyKind::Mute | KeyKind::Route);
        draw_image(pixmap, &icon.rgba8, center, if dimmed { 0.4 } else { 1.0 });
        let (glyph, fill) = match kind {
            KeyKind::VolumeUp => (Glyph::Plus, accent),
            KeyKind::VolumeDown => (Glyph::Minus, accent),
            KeyKind::Mute if params.muted => (Glyph::SpeakerMuted, theme::MUTE),
            KeyKind::Mute => (Glyph::Speaker, theme::CONTROL_BG),
            KeyKind::Route | KeyKind::Switch => return,
        };
        // On the icon's lower right corner.
        let radius = self.scaled(15.0);
        let offset = self.scaled(25.0);
        let (x, y) = (center.0 + offset, center.1 + self.scaled(14.0));
        Rect::new(x - radius, y - radius, radius * 2.0, radius * 2.0, radius).fill(pixmap, fill);
        glyph.draw(pixmap, (x, y), radius * 1.25, fill.content_color());
    }

    /// The current volume, as a number and a bar.
    fn draw_level(&self, pixmap: &mut Pixmap, params: &RenderParams) {
        let center = self.size as f32 * 0.5;
        let (text, color) = if params.muted {
            ("Muted".to_string(), theme::MUTE_TEXT)
        } else {
            (format!("{}%", params.volume), theme::TEXT_PRIMARY)
        };
        TextStyle::new(self.scaled(20.0), Weight::Bold, color, Align::Center).draw(
            pixmap,
            &text,
            center,
            self.scaled(108.0),
        );
        let inset = self.scaled(14.0).round();
        let height = self.scaled(8.0).round();
        let track = Rect::new(
            inset,
            self.scaled(126.0).round(),
            self.size as f32 - inset * 2.0,
            height,
            height * 0.5,
        );
        draw_volume_bar(pixmap, track, params.volume, params.fill_color());
    }

    fn draw_pill(&self, pixmap: &mut Pixmap, label: &str, fill: Rgba) {
        let style = TextStyle::new(
            self.scaled(18.0),
            Weight::Bold,
            fill.content_color(),
            Align::Center,
        );
        let width = (style.width(label) + self.scaled(28.0)).round();
        let height = self.scaled(28.0).round();
        let pill = Rect::new(
            ((self.size as f32 - width) * 0.5).round(),
            self.scaled(106.0).round(),
            width,
            height,
            height * 0.5,
        );
        pill.fill(pixmap, fill);
        let (cx, cy) = pill.center();
        style.draw(pixmap, label, cx, cy);
    }
}
