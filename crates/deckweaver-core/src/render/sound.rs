//! Clip and sound actions: a waveform with the name above and a pill below, on a key and on the
//! encoder strip.

use super::common::*;
use super::glyphs::Glyph;
use super::text::{Align, TextStyle, Weight};
use super::theme;
use crate::action::{CachedIcon, Role};
use crate::clips::{SoundView, Tone};
use tiny_skia::Pixmap;

/// Below this a key has only room for the waveform.
const MIN_SIZE_FOR_TEXT: f32 = 100.0;

pub fn render_sound(
    role: Role,
    view: &SoundView,
    icon: Option<&CachedIcon>,
    show_name: bool,
    width: u32,
    height: u32,
) -> Option<(Vec<u8>, u32, u32)> {
    let pixmap = with_shadow(width, height, |pixmap| {
        if role == Role::Clips {
            draw_strip(pixmap, view, icon);
        } else {
            draw_key(pixmap, view, icon, show_name);
        }
    })?;
    Some(pixmap_to_rgba(pixmap))
}

/// Vertical bars around a middle line.
struct Waveform<'a> {
    /// Heights in percent, the last one at the right edge.
    pub bars: &'a [u8],
    /// Bars there is room for. The ones missing at the start are drawn as dots.
    pub room: usize,
    /// Bars drawn in full colour, the rest is dimmed.
    pub played: Option<usize>,
    pub color: Rgba,
}

impl Waveform<'_> {
    pub fn draw(&self, pixmap: &mut Pixmap, area: Rect) {
        let mut room = self.room.max(1);
        let mut bars = std::borrow::Cow::Borrowed(self.bars);
        let mut played = self.played;
        if area.w / (room as f32) < 3.5 {
            // One pixel wide they would lose their colour, so every two become one.
            room = room.div_ceil(2);
            bars = bars
                .rchunks(2)
                .rev()
                .map(|pair| pair.iter().copied().max().unwrap_or(0))
                .collect();
            played = played.map(|played| played.div_ceil(2));
        }
        let pitch = (area.w / room as f32).floor().max(2.0);
        let gap = (pitch * 0.35).round().max(1.0);
        let thickness = pitch - gap;
        let left = area.x + ((area.w - pitch * room as f32 + gap) * 0.5).floor();
        let missing = room.saturating_sub(bars.len());
        for slot in 0..room {
            let level = slot.checked_sub(missing).map(|bar| bars[bar]);
            let height = level.unwrap_or(0) as f32 / 100.0 * area.h;
            // Even numbers, so that both ends stay sharp around the middle.
            let height = ((height * 0.5).round() * 2.0).max(thickness.max(2.0));
            let color = match level {
                None => theme::TRACK,
                Some(_) if played.is_some_and(|played| slot >= played) => {
                    self.color.blend(theme::TRACK, 0.72)
                }
                Some(_) => self.color,
            };
            let x = left + slot as f32 * pitch;
            let y = (area.y + (area.h - height) * 0.5).round();
            Rect::new(x, y, thickness, height, thickness * 0.5).fill(pixmap, color);
        }
    }
}

fn waveform(view: &SoundView) -> Waveform<'_> {
    Waveform {
        bars: &view.bars,
        room: view.room,
        played: view.played,
        color: Rgba::from(view.color).lifted(),
    }
}

/// Fill and text colour of the pill.
fn pill_colors(view: &SoundView) -> (Rgba, Rgba) {
    match view.tone {
        Tone::Quiet | Tone::Recording => (theme::TRACK, theme::TEXT_PRIMARY),
        Tone::Accent => {
            let fill = Rgba::from(view.color).lifted();
            (fill, fill.content_color())
        }
        Tone::Fault => (theme::MUTE, theme::MUTE.content_color()),
    }
}

fn draw_key(pixmap: &mut Pixmap, view: &SoundView, icon: Option<&CachedIcon>, show_name: bool) {
    let size = pixmap.width() as f32;
    let scaled = |value: f32| value * size / 144.0;
    let has_text = size >= MIN_SIZE_FOR_TEXT;
    let middle = size * 0.5;

    if show_name && has_text {
        let style = TextStyle::new(
            scaled(20.0),
            Weight::SemiBold,
            theme::TEXT_PRIMARY,
            Align::Center,
        );
        let at = (middle, scaled(19.0));
        style.draw_fitted(pixmap, &view.title, at, size - scaled(16.0), scaled(15.0));
    }

    // Larger where the host draws the name itself.
    let area = if has_text {
        let top = if show_name { 36.0 } else { 24.0 };
        Rect::new(
            scaled(10.0),
            scaled(top),
            scaled(124.0),
            scaled(96.0 - top),
            0.0,
        )
    } else {
        Rect::new(4.0, size * 0.12, size - 8.0, size * 0.5, 0.0)
    };
    match icon {
        Some(icon) => draw_image(pixmap, &icon.rgba8, area.center(), 1.0),
        None if view.room == 0 => {
            let color = Rgba::from(view.color).lifted();
            Glyph::Shuffle.draw(pixmap, area.center(), scaled(50.0), color);
        }
        None => waveform(view).draw(pixmap, area),
    }

    let (fill, text) = pill_colors(view);
    let (text_size, height, cy) = if has_text {
        (scaled(18.0), scaled(28.0), scaled(120.0))
    } else {
        (13.0, 19.0, size - 13.0)
    };
    let style = TextStyle::new(text_size, Weight::Bold, text, Align::Left);
    let dot = if view.tone == Tone::Recording {
        text_size * 0.55
    } else {
        0.0
    };
    let gap = dot * 0.8;
    let inside = dot + gap + style.width(&view.pill);
    let width = (inside + height).round();
    let height = height.round();
    let pill = Rect::new(
        ((size - width) * 0.5).round(),
        (cy - height * 0.5).round(),
        width,
        height,
        height * 0.5,
    );
    pill.fill(pixmap, fill);
    let left = pill.x + (width - inside) * 0.5;
    let (_, cy) = pill.center();
    Rect::new(left, cy - dot * 0.5, dot, dot, dot * 0.5).fill(pixmap, theme::MUTE);
    style.draw(pixmap, &view.pill, left + dot + gap, cy);
}

fn draw_strip(pixmap: &mut Pixmap, view: &SoundView, icon: Option<&CachedIcon>) {
    const PAD: f32 = 10.0;
    const HEADER_CY: f32 = 18.0;
    const STATUS_CY: f32 = 85.0;
    const STATUS_H: f32 = 20.0;
    let right = pixmap.width() as f32 - PAD;

    let detail = TextStyle::new(17.0, Weight::Bold, theme::TEXT_PRIMARY, Align::Right);
    detail.draw(pixmap, &view.detail, right, HEADER_CY);
    let room = right - PAD - detail.width(&view.detail) - 10.0;
    TextStyle::new(17.0, Weight::SemiBold, theme::TEXT_PRIMARY, Align::Left).draw_fitted(
        pixmap,
        &view.title,
        (PAD, HEADER_CY),
        room,
        13.0,
    );

    let area = Rect::new(PAD, 33.0, right - PAD, 38.0, 0.0);
    match icon {
        Some(icon) => draw_image(pixmap, &icon.rgba8, area.center(), 1.0),
        None => waveform(view).draw(pixmap, area),
    }

    let playing = view.played.is_some();
    let (fill, text) = pill_colors(view);
    let (glyph, label) = match view.tone {
        Tone::Fault => (Glyph::Unplugged, view.pill.as_str()),
        _ if playing => (Glyph::Stop, view.pill.as_str()),
        _ => (Glyph::Play, view.pill.as_str()),
    };
    let style = TextStyle::new(13.0, Weight::SemiBold, text, Align::Left);
    let (inset, glyph_size, gap) = (9.0, 11.0, 6.0);
    let width = (inset * 2.0 + glyph_size + gap + style.width(label)).round();
    let left = ((pixmap.width() as f32 - width) * 0.5).round();
    Rect::new(
        left,
        STATUS_CY - STATUS_H * 0.5,
        width,
        STATUS_H,
        STATUS_H * 0.5,
    )
    .fill(pixmap, fill);
    glyph.draw(
        pixmap,
        (left + inset + glyph_size * 0.5, STATUS_CY),
        glyph_size,
        text,
    );
    style.draw(pixmap, label, left + inset + glyph_size + gap, STATUS_CY);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view() -> SoundView {
        SoundView {
            title: "Air horn".into(),
            bars: vec![40; 12],
            room: 23,
            played: Some(4),
            pill: "0:12".into(),
            tone: Tone::Recording,
            detail: "0:03".into(),
            color: (74, 158, 255),
        }
    }

    #[test]
    fn every_size_has_something_in_it() {
        for (role, width, height) in [
            (Role::Clip, 144, 144),
            (Role::Sound, 72, 72),
            (Role::Clips, 200, 100),
        ] {
            let view = view();
            let (data, w, h) = render_sound(role, &view, None, true, width, height).unwrap();
            assert_eq!(
                (w, h, data.len()),
                (width, height, (width * height * 4) as usize)
            );
            assert!(data.as_chunks::<4>().0.iter().any(|p| p[3] == 255));
        }
    }
}
