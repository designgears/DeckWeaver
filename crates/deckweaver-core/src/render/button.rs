//! Single keys: volume up/down, mute, route toggle and device switch.

use super::common::*;
use super::glyphs::Glyph;
use super::text::{Align, TextStyle, Weight};
use super::theme;
use crate::action::CachedIcon;
use crate::devices::HardwareState;
use crate::filters::FilterKind;
use image::imageops;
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
    /// Moves a PipeWeaver device to the hardware named in the subtitle.
    Switch(HardwareState),
    /// Moves an app to a channel. Reads "muted" until it plays there.
    SendApp,
    /// Makes a device the system's default. Reads "muted" while it isn't.
    DefaultDevice {
        is_input: bool,
    },
    GainUp,
    GainDown,
    /// Switches the filter on and off, or for a bleep, on while held.
    Filter,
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
                self.draw_name(pixmap, kind, params);
            }
            self.draw_symbol(pixmap, kind, params, icon);
            match kind {
                KeyKind::VolumeUp | KeyKind::VolumeDown => self.draw_level(pixmap, params),
                KeyKind::Mute if params.muted => self.draw_pill(pixmap, "Muted", theme::MUTE),
                KeyKind::Mute => self.draw_level(pixmap, params),
                KeyKind::Route if params.muted => self.draw_pill(pixmap, "Off", theme::TRACK),
                KeyKind::Route => self.draw_pill(pixmap, "On", params.accent_color()),
                KeyKind::Switch(HardwareState::InUse) if params.muted => {
                    self.draw_pill(pixmap, "Muted", theme::MUTE)
                }
                KeyKind::Switch(HardwareState::InUse) => {
                    self.draw_pill(pixmap, "In use", params.accent_color())
                }
                KeyKind::Switch(HardwareState::Available) => {
                    self.draw_pill(pixmap, "Switch", theme::TRACK)
                }
                KeyKind::Switch(HardwareState::Unplugged) => {
                    self.draw_pill(pixmap, "Unplugged", theme::TRACK)
                }
                KeyKind::SendApp if params.muted => self.draw_pill(pixmap, "Send", theme::TRACK),
                KeyKind::SendApp => self.draw_pill(pixmap, "Playing", params.accent_color()),
                KeyKind::DefaultDevice { is_input } if params.muted => {
                    let label = if is_input { "Input" } else { "Output" };
                    self.draw_pill(pixmap, label, theme::TRACK)
                }
                KeyKind::DefaultDevice { .. } => {
                    self.draw_pill(pixmap, "Default", params.accent_color())
                }
                KeyKind::GainUp | KeyKind::GainDown => self.draw_level(pixmap, params),
                KeyKind::Filter => {
                    let bleep = params.filter_kind() == Some(FilterKind::Bleep);
                    match (bleep, params.is_off()) {
                        (true, true) => self.draw_pill(pixmap, "Hold", theme::TRACK),
                        (true, false) => self.draw_pill(pixmap, "Bleep", theme::MUTE),
                        (false, true) => self.draw_pill(pixmap, "Off", theme::TRACK),
                        (false, false) => self.draw_pill(pixmap, "On", params.accent_color()),
                    }
                }
            }
        })?;
        Some(pixmap_to_rgba(pixmap))
    }

    /// `value` on a 144px key, scaled to this one.
    fn scaled(&self, value: f32) -> f32 {
        value * self.size as f32 / 144.0
    }

    fn draw_name(&self, pixmap: &mut Pixmap, kind: KeyKind, params: &RenderParams) {
        if self.size < MIN_SIZE_FOR_NAME {
            return;
        }
        let center = self.size as f32 * 0.5;
        let width = self.name_width();
        let mut line = |text: &str, cy: f32, size: f32, color: Rgba| {
            TextStyle::new(self.scaled(size), Weight::SemiBold, color, Align::Center).draw_fitted(
                pixmap,
                text,
                (center, self.scaled(cy)),
                width,
                self.scaled(size * 0.76),
            );
        };
        match params.subtitle.as_deref() {
            // The hardware first: it is what tells the switch keys of one channel apart.
            Some(hardware) if matches!(kind, KeyKind::Switch(_)) => {
                match self.split_name(hardware) {
                    Some((first, second)) => {
                        line(&first, 14.0, 17.0, theme::TEXT_PRIMARY);
                        line(&second, 32.0, 17.0, theme::TEXT_PRIMARY);
                        line(&params.name, 51.0, 14.0, theme::TEXT_SECONDARY);
                    }
                    None => {
                        line(hardware, 16.0, 18.0, theme::TEXT_PRIMARY);
                        line(&params.name, 38.0, 16.0, theme::TEXT_SECONDARY);
                    }
                }
            }
            Some(subtitle) => {
                line(&params.name, 16.0, 18.0, theme::TEXT_PRIMARY);
                line(subtitle, 38.0, 16.0, theme::TEXT_SECONDARY);
            }
            None => line(&params.name, 19.0, 20.0, theme::TEXT_PRIMARY),
        }
    }

    fn name_width(&self) -> f32 {
        self.size as f32 - self.scaled(16.0)
    }

    /// A long hardware name in two lines, or `None` if it fits in one.
    fn split_name(&self, name: &str) -> Option<(String, String)> {
        let style = |size| {
            let color = theme::TEXT_PRIMARY;
            TextStyle::new(self.scaled(size), Weight::SemiBold, color, Align::Center)
        };
        if style(16.0).width(name) <= self.name_width() {
            return None;
        }
        let lines = style(17.0).wrap(name, self.name_width());
        let (first, rest) = lines.split_first()?;
        (!rest.is_empty()).then(|| (first.clone(), rest.join(" ")))
    }

    fn draw_symbol(
        &self,
        pixmap: &mut Pixmap,
        kind: KeyKind,
        params: &RenderParams,
        icon: Option<&CachedIcon>,
    ) {
        let is_split = params.show_name
            && matches!(kind, KeyKind::Switch(_))
            && (params.subtitle.as_deref()).is_some_and(|name| self.split_name(name).is_some());
        // Lower and a little smaller under more lines of text.
        let (cy, size) = match kind {
            _ if is_split => (81.0, 42.0),
            KeyKind::Route | KeyKind::Switch(_) => (76.0, 56.0),
            KeyKind::SendApp | KeyKind::Filter => (76.0, 46.0),
            KeyKind::GainUp | KeyKind::GainDown => (72.0, 46.0),
            KeyKind::DefaultDevice { .. } => (66.0, 52.0),
            _ => (62.0, 56.0),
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
                KeyKind::Switch(HardwareState::InUse) => (Glyph::Switch, accent),
                KeyKind::Switch(_) => (Glyph::Switch, theme::TEXT_SECONDARY),
                KeyKind::SendApp | KeyKind::DefaultDevice { .. } => {
                    let glyph = match kind {
                        KeyKind::SendApp => Glyph::Send,
                        KeyKind::DefaultDevice { is_input: true } => Glyph::Input,
                        _ => Glyph::Output,
                    };
                    let there = !params.muted;
                    (glyph, if there { accent } else { theme::TEXT_SECONDARY })
                }
                KeyKind::GainUp => (Glyph::GainUp, theme::TEXT_PRIMARY),
                KeyKind::GainDown => (Glyph::GainDown, theme::TEXT_PRIMARY),
                KeyKind::Filter => {
                    let filter = params.filter_kind().unwrap_or(FilterKind::Gain);
                    let color = match filter {
                        _ if params.is_off() => theme::TEXT_SECONDARY,
                        FilterKind::Bleep => theme::MUTE,
                        _ => accent,
                    };
                    (Glyph::of_filter(filter), color)
                }
            };
            glyph.draw(pixmap, center, self.scaled(size), color);
            return;
        };

        let dimmed = match kind {
            KeyKind::Mute | KeyKind::Route | KeyKind::DefaultDevice { .. } => params.muted,
            KeyKind::Switch(state) => state != HardwareState::InUse,
            KeyKind::Filter => params.is_off() && params.filter_kind() != Some(FilterKind::Bleep),
            _ => false,
        };
        let is_switch = matches!(kind, KeyKind::Switch(_));
        let smaller = is_switch.then(|| {
            let side = |side: u32| (side * 4 / 5).max(1);
            let size = (side(icon.width), side(icon.height));
            imageops::resize(&icon.rgba8, size.0, size.1, imageops::FilterType::Triangle)
        });
        let image = smaller.as_ref().unwrap_or(&icon.rgba8);
        draw_image(pixmap, image, center, if dimmed { 0.4 } else { 1.0 });
        let (glyph, fill) = match kind {
            KeyKind::VolumeUp => (Glyph::Plus, accent),
            KeyKind::VolumeDown => (Glyph::Minus, accent),
            KeyKind::Mute if params.muted => (Glyph::SpeakerMuted, theme::MUTE),
            KeyKind::Mute => (Glyph::Speaker, theme::CONTROL_BG),
            KeyKind::SendApp => (Glyph::Send, accent),
            KeyKind::GainUp => (Glyph::GainUp, accent),
            KeyKind::GainDown => (Glyph::GainDown, accent),
            KeyKind::Route
            | KeyKind::Switch(_)
            | KeyKind::DefaultDevice { .. }
            | KeyKind::Filter => {
                return;
            }
        };
        // On the icon's lower right corner.
        let radius = self.scaled(15.0);
        let offset = self.scaled(25.0);
        let (x, y) = (center.0 + offset, center.1 + self.scaled(14.0));
        Rect::new(x - radius, y - radius, radius * 2.0, radius * 2.0, radius).fill(pixmap, fill);
        glyph.draw(pixmap, (x, y), radius * 1.25, fill.content_color());
    }

    /// The current volume or gain, as a number and a bar.
    fn draw_level(&self, pixmap: &mut Pixmap, params: &RenderParams) {
        let center = self.size as f32 * 0.5;
        let (text, color) = match params.filter {
            Some(filter) if filter.enabled => (filter.amount_text(), theme::TEXT_PRIMARY),
            Some(_) => ("Off".to_string(), theme::TEXT_SECONDARY),
            None if params.muted => ("Muted".to_string(), theme::MUTE_TEXT),
            None => (format!("{}%", params.volume), theme::TEXT_PRIMARY),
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
        draw_amount_bar(pixmap, track, params);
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
