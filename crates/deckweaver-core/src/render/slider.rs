//! Slider keys: one fader with a level meter beside it, split across two keys.
//!
//! The fader is drawn once over both keys and cut in two, so a pair reads as one control. Names
//! and numbers are placed per key, clear of the gap between them.

use super::common::*;
use super::text::{Align, TextStyle, Weight};
use super::theme;
use tiny_skia::{IntRect, Pixmap};

pub struct SliderRenderer {
    size: u32,
}

/// Which key of the pair to draw.
#[derive(Debug, Clone, Copy)]
pub struct SliderHalf {
    /// The louder one: on top, or on the right when the slider lies down.
    pub is_top: bool,
    pub is_horizontal: bool,
}

impl SliderRenderer {
    pub fn new(size: u32) -> Self {
        Self { size }
    }

    pub fn render(&self, params: &RenderParams, half: SliderHalf) -> Option<(Vec<u8>, u32, u32)> {
        Some(self.render_over_base(params, half, &self.render_base(params, half)?))
    }

    /// Everything except the lit meter segments. Cached by the render loop, so it must not depend
    /// on the level.
    pub fn render_base(&self, params: &RenderParams, half: SliderHalf) -> Option<Pixmap> {
        let size = self.size;
        let (width, height) = if half.is_horizontal {
            (size * 2, size)
        } else {
            (size, size * 2)
        };
        let stack = with_shadow(width, height, |pixmap| {
            let bar = self.bar(params, half.is_horizontal);
            draw_volume_bar(pixmap, bar, params.volume, params.fill_color());
            if params.meters_enabled {
                self.meter(params, half.is_horizontal, (0, 0))
                    .draw_track(pixmap);
            }
            if params.show_name {
                self.draw_labels(pixmap, params, half.is_horizontal);
            }
        })?;
        let (x, y) = self.origin(half);
        stack.clone_rect(IntRect::from_xywh(x as i32, y as i32, size, size)?)
    }

    /// A frame from an already drawn [`SliderRenderer::render_base`], adding only the level.
    pub fn render_over_base(
        &self,
        params: &RenderParams,
        half: SliderHalf,
        base: &Pixmap,
    ) -> (Vec<u8>, u32, u32) {
        let mut pixmap = base.clone();
        if params.meters_enabled {
            self.meter(params, half.is_horizontal, self.origin(half))
                .draw_level(&mut pixmap, params);
        }
        pixmap_to_rgba(pixmap)
    }

    /// Where this key's corner is in the image of the pair.
    fn origin(&self, half: SliderHalf) -> (u32, u32) {
        match (half.is_horizontal, half.is_top) {
            (false, true) | (true, false) => (0, 0),
            (false, false) => (0, self.size),
            (true, true) => (self.size, 0),
        }
    }

    /// `value` on a 144px key, scaled to this one.
    fn scaled(&self, value: f32) -> f32 {
        (value * self.size as f32 / 144.0).round()
    }

    /// The volume bar over both keys. It moves aside for the meter so the pair stays centred.
    fn bar(&self, params: &RenderParams, is_horizontal: bool) -> Rect {
        let long = self.size as f32 * 2.0;
        let thickness = self.scaled(40.0);
        let with_meter = if params.meters_enabled {
            self.scaled(METER_GAP + METER_THICKNESS)
        } else {
            0.0
        };
        let across = |center: f32| (center - (thickness + with_meter) * 0.5).round();
        let radius = self.scaled(12.0);
        if is_horizontal {
            // Labels sit above the bar.
            let center = if params.show_name { 88.0 } else { 80.0 };
            let inset = self.scaled(9.0);
            Rect::new(
                inset,
                across(self.scaled(center)),
                long - inset * 2.0,
                thickness,
                radius,
            )
        } else {
            // Labels sit at the ends. Without them the host's own label still needs the top. The
            // lengths divide evenly into meter segments, so the meter is as long as the bar.
            let (top, bottom) = if params.show_name {
                (41.0, 37.0)
            } else {
                (35.0, 13.0)
            };
            let top = self.scaled(top);
            Rect::new(
                across(self.size as f32 * 0.5),
                top,
                thickness,
                long - top - self.scaled(bottom),
                radius,
            )
        }
    }

    /// The meter alongside the bar, for an image that starts at `origin`.
    fn meter(
        &self,
        params: &RenderParams,
        is_horizontal: bool,
        origin: (u32, u32),
    ) -> SegmentMeter {
        let bar = self.bar(params, is_horizontal);
        let (gap, thickness) = (self.scaled(METER_GAP), self.scaled(METER_THICKNESS));
        let (x, y) = (bar.x - origin.0 as f32, bar.y - origin.1 as f32);
        SegmentMeter {
            area: if is_horizontal {
                Rect::new(x, y + bar.h + gap, bar.w, thickness, 0.0)
            } else {
                Rect::new(x + bar.w + gap, y, thickness, bar.h, 0.0)
            },
        }
    }

    /// The volume on the louder key and the name on the other.
    fn draw_labels(&self, pixmap: &mut Pixmap, params: &RenderParams, is_horizontal: bool) {
        let size = self.size as f32;
        let (volume, volume_color) = if params.muted {
            ("Muted".to_string(), theme::MUTE_TEXT)
        } else {
            (format!("{}%", params.volume), theme::TEXT_PRIMARY)
        };
        let (volume_at, name_at, volume_align, name_align) = if is_horizontal {
            let cy = self.scaled(28.0);
            let inset = self.scaled(11.0);
            (
                (size * 2.0 - inset, cy),
                (inset, cy),
                Align::Right,
                Align::Left,
            )
        } else {
            (
                (size * 0.5, self.scaled(20.0)),
                (size * 0.5, size * 2.0 - self.scaled(19.0)),
                Align::Center,
                Align::Center,
            )
        };
        TextStyle::new(self.scaled(24.0), Weight::Bold, volume_color, volume_align).draw(
            pixmap,
            &volume,
            volume_at.0,
            volume_at.1,
        );
        TextStyle::new(
            self.scaled(20.0),
            Weight::SemiBold,
            theme::TEXT_PRIMARY,
            name_align,
        )
        .draw_fitted(
            pixmap,
            &params.name,
            name_at,
            size - self.scaled(18.0),
            self.scaled(15.0),
        );
    }
}

/// Between the bar and the meter, on a 144px key.
const METER_GAP: f32 = 14.0;
const METER_THICKNESS: f32 = 12.0;

#[cfg(test)]
mod tests {
    use super::*;

    /// The level is drawn onto each key on its own, so it has to land on the segments the base
    /// has there.
    #[test]
    fn the_level_covers_the_track_on_both_keys() {
        let renderer = SliderRenderer::new(144);
        let mut params = RenderParams {
            meters_enabled: true,
            ..Default::default()
        };
        for (is_top, is_horizontal) in [(true, false), (false, false), (true, true), (false, true)]
        {
            let half = SliderHalf {
                is_top,
                is_horizontal,
            };
            params.meter_value = 0;
            let (off, ..) = renderer.render(&params, half).unwrap();
            params.meter_value = 100;
            let (lit, ..) = renderer.render(&params, half).unwrap();
            let changed = off.as_chunks::<4>().0.iter().zip(lit.as_chunks::<4>().0);
            let changed: Vec<_> = changed.filter(|(off, lit)| off != lit).collect();
            assert!(changed.len() > 500, "{half:?}: {}", changed.len());
            assert!(changed.iter().all(|(off, _)| off[3] > 200), "{half:?}");
        }
    }
}
