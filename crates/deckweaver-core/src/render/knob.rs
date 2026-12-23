//! Stream Deck+ encoder strip (200x100): icon, name and volume on top, then the volume bar, the
//! level meter, and a row with the mute and mix state.

use super::common::*;
use super::glyphs::Glyph;
use super::text::{Align, TextStyle, Weight};
use super::theme;
use crate::action::CachedIcon;
use crate::filters::FilterView;
use tiny_skia::Pixmap;

const PAD: f32 = 10.0;

const HEADER_CY: f32 = 22.0;
/// Box the device icon is fitted into; the render loop pre-scales icons to it.
pub const ICON_SIZE: f32 = 28.0;
const ICON_GAP: f32 = 8.0;
const NAME_SIZE: f32 = 17.0;
const NAME_MIN_SIZE: f32 = 13.0;
const VOLUME_SIZE: f32 = 23.0;
const PERCENT_SIZE: f32 = 13.0;

const BAR_Y: f32 = 44.0;
const BAR_H: f32 = 12.0;
const METER_Y: f32 = 65.0;
const METER_H: f32 = 7.0;
/// Without a meter the bar takes over its room.
const BAR_ONLY_Y: f32 = 47.0;
const BAR_ONLY_H: f32 = 18.0;

const STATUS_CY: f32 = 87.0;
const STATUS_H: f32 = 17.0;
const STATUS_SIZE: f32 = 12.0;

pub struct KnobRenderer {
    width: u32,
    height: u32,
}

impl KnobRenderer {
    pub fn new(width: u32, height: u32) -> Self {
        Self { width, height }
    }

    pub fn render(
        &self,
        params: &RenderParams,
        icon: Option<&CachedIcon>,
    ) -> Option<(Vec<u8>, u32, u32)> {
        Some(self.render_over_base(params, &self.render_base(params, icon)?))
    }

    /// Everything except the lit meter segments. Cached by the render loop, so it must not depend
    /// on the level.
    pub fn render_base(&self, params: &RenderParams, icon: Option<&CachedIcon>) -> Option<Pixmap> {
        with_shadow(self.width, self.height, |pixmap| {
            self.draw_header(pixmap, params, icon);
            let width = self.width as f32 - PAD * 2.0;
            let (y, h) = if params.meters_enabled {
                self.meter().draw_track(pixmap);
                (BAR_Y, BAR_H)
            } else {
                (BAR_ONLY_Y, BAR_ONLY_H)
            };
            let track = Rect::new(PAD, y, width, h, h * 0.5);
            draw_amount_bar(pixmap, track, params);
            if let Some(filter) = params.filter {
                self.draw_filter_state(pixmap, params, filter);
            } else {
                self.draw_mute_state(pixmap, params);
                self.draw_routing(pixmap, params);
            }
        })
    }

    /// A frame from an already drawn [`KnobRenderer::render_base`], adding only the level.
    pub fn render_over_base(&self, params: &RenderParams, base: &Pixmap) -> (Vec<u8>, u32, u32) {
        let mut pixmap = base.clone();
        if params.meters_enabled {
            self.meter().draw_level(&mut pixmap, params);
        }
        pixmap_to_rgba(pixmap)
    }

    fn meter(&self) -> SegmentMeter {
        SegmentMeter {
            area: Rect::new(PAD, METER_Y, self.width as f32 - PAD * 2.0, METER_H, 0.0),
        }
    }

    fn draw_header(&self, pixmap: &mut Pixmap, params: &RenderParams, icon: Option<&CachedIcon>) {
        let mut left = PAD;
        let mut right = self.width as f32 - PAD;
        let text_color = if params.is_off() {
            theme::TEXT_SECONDARY
        } else {
            theme::TEXT_PRIMARY
        };

        if let Some(icon) = icon {
            let opacity = if params.is_off() { 0.55 } else { 1.0 };
            let center = (left + ICON_SIZE * 0.5, HEADER_CY);
            draw_image(pixmap, &icon.rgba8, center, opacity);
            left += ICON_SIZE + ICON_GAP;
        }

        if params.show_volume {
            let percent = TextStyle::new(
                PERCENT_SIZE,
                Weight::SemiBold,
                theme::TEXT_SECONDARY,
                Align::Right,
            );
            let number = TextStyle::new(VOLUME_SIZE, Weight::Bold, text_color, Align::Right);
            let amount = params.filter.map(|filter| filter.amount_text());
            let (digits, unit) = match amount.as_deref().and_then(|text| text.split_once(' ')) {
                Some((digits, unit)) => (digits.to_string(), unit),
                None => (params.volume.to_string(), "%"),
            };
            // Both stand on the number's baseline.
            let percent_cy = HEADER_CY + (VOLUME_SIZE - PERCENT_SIZE) * 0.36;
            percent.draw(pixmap, unit, right, percent_cy);
            right -= percent.width(unit) + 1.0;
            number.draw(pixmap, &digits, right, HEADER_CY);
            right -= number.width(&digits) + ICON_GAP;
        }

        TextStyle::new(NAME_SIZE, Weight::SemiBold, text_color, Align::Left).draw_fitted(
            pixmap,
            &params.name,
            (left, HEADER_CY),
            right - left,
            NAME_MIN_SIZE,
        );
    }

    /// Bottom left: the active mute profile, on red while muted. A target has a single mute, so
    /// there is no profile to number.
    fn draw_mute_state(&self, pixmap: &mut Pixmap, params: &RenderParams) {
        let label = if params.is_source && params.routed_to.is_none() {
            format!("Mute {}", params.mute_profile + 1)
        } else {
            "Mute".to_string()
        };
        let (glyph, color, fill) = if params.muted {
            (Glyph::SpeakerMuted, theme::TEXT_PRIMARY, theme::MUTE)
        } else {
            (Glyph::Speaker, theme::TEXT_SECONDARY, theme::CONTROL_BG)
        };
        self.draw_pill(pixmap, &label, glyph, color, fill);
    }

    /// Bottom row of a filter: which one it is, and whether it is on.
    fn draw_filter_state(&self, pixmap: &mut Pixmap, params: &RenderParams, filter: FilterView) {
        let (state, color, fill) = if filter.enabled {
            let fill = params.accent_color();
            ("On", fill.content_color(), fill)
        } else {
            ("Off", theme::TEXT_SECONDARY, theme::CONTROL_BG)
        };
        let glyph = Glyph::of_filter(filter.kind);
        self.draw_pill(pixmap, filter.kind.label(), glyph, color, fill);
        TextStyle::new(
            STATUS_SIZE,
            Weight::SemiBold,
            theme::TEXT_SECONDARY,
            Align::Right,
        )
        .draw(pixmap, state, self.width as f32 - PAD, STATUS_CY);
    }

    /// A label with a symbol, bottom left.
    fn draw_pill(&self, pixmap: &mut Pixmap, label: &str, glyph: Glyph, color: Rgba, fill: Rgba) {
        let style = TextStyle::new(STATUS_SIZE, Weight::SemiBold, color, Align::Left);
        let glyph_size = 14.0;
        let inset = 7.0;
        let gap = 5.0;
        let width = inset * 2.0 + glyph_size + gap + style.width(label);
        Rect::new(
            PAD,
            STATUS_CY - STATUS_H * 0.5,
            width.round(),
            STATUS_H,
            STATUS_H * 0.5,
        )
        .fill(pixmap, fill);
        let x = PAD + inset;
        glyph.draw(pixmap, (x + glyph_size * 0.5, STATUS_CY), glyph_size, color);
        style.draw(pixmap, label, x + glyph_size + gap, STATUS_CY);
    }

    /// Bottom right: the A/B mix switch and whether the two are linked, or for an app the channel
    /// it plays into.
    fn draw_routing(&self, pixmap: &mut Pixmap, params: &RenderParams) {
        let right = self.width as f32 - PAD;

        if let Some(channel) = params.routed_to.as_deref() {
            let style = TextStyle::new(
                STATUS_SIZE,
                Weight::SemiBold,
                theme::TEXT_SECONDARY,
                Align::Right,
            );
            let label = style.truncate(channel, 88.0);
            style.draw(pixmap, &label, right, STATUS_CY);
            let x = right - style.width(&label) - 12.0;
            Glyph::Route.draw(pixmap, (x, STATUS_CY), 13.0, theme::TEXT_SECONDARY);
            return;
        }

        const CELL: f32 = 22.0;
        let top = STATUS_CY - STATUS_H * 0.5;
        let left = right - CELL * 2.0;
        Rect::new(left, top, CELL * 2.0, STATUS_H, STATUS_H * 0.5).fill(pixmap, theme::CONTROL_BG);
        for (i, (label, color, active)) in [
            ("A", theme::MIX_A, !params.mix_b_active),
            ("B", theme::MIX_B, params.mix_b_active),
        ]
        .into_iter()
        .enumerate()
        {
            let cell = Rect::new(left + CELL * i as f32, top, CELL, STATUS_H, STATUS_H * 0.5);
            let text = if active {
                cell.fill(pixmap, color);
                theme::TEXT_ON_BRIGHT
            } else {
                theme::TEXT_TERTIARY
            };
            TextStyle::new(STATUS_SIZE, Weight::Bold, text, Align::Center).draw(
                pixmap,
                label,
                cell.center().0,
                STATUS_CY,
            );
        }

        if params.is_source && params.source_volumes_linked {
            Glyph::Link.draw(
                pixmap,
                (left - 14.0, STATUS_CY),
                15.0,
                theme::TEXT_SECONDARY,
            );
        }
    }
}
