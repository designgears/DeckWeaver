//! Drawing primitives and the parameters every renderer takes.
//!
//! Pixmaps hold premultiplied alpha, as tiny-skia expects, until [`pixmap_to_rgba`] converts the
//! finished frame to the straight alpha both hosts read.

use super::theme;
use crate::filters::{FilterKind, FilterView};
use crate::meter::METER_SEGMENTS;
use image::RgbaImage;
use tiny_skia::{
    Color, FillRule, GradientStop, IntSize, LinearGradient, Mask, Paint, Path, PathBuilder, Pixmap,
    PixmapPaint, Point, PremultipliedColorU8, Shader, SpreadMode, Transform,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Rgba {
    pub const fn new(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self::new(r, g, b, 255)
    }

    pub fn as_color(self) -> Color {
        Color::from_rgba8(self.r, self.g, self.b, self.a)
    }

    pub fn invert(self) -> Self {
        Self::new(255 - self.r, 255 - self.g, 255 - self.b, self.a)
    }

    /// Relative luminance, 0.0 black to 1.0 white, ignoring alpha.
    pub fn luminance(self) -> f32 {
        (0.2126 * self.r as f32 + 0.7152 * self.g as f32 + 0.0722 * self.b as f32) / 255.0
    }

    /// True for a grey with no real hue: black, white and everything between.
    pub fn is_neutral(self) -> bool {
        let max = self.r.max(self.g).max(self.b);
        let min = self.r.min(self.g).min(self.b);
        max - min <= 12
    }

    pub fn blend(self, other: Self, amount: f32) -> Self {
        let t = amount.clamp(0.0, 1.0);
        let lerp = |from: u8, to: u8| from as f32 + (to as f32 - from as f32) * t;
        Self::new(
            lerp(self.r, other.r).round() as u8,
            lerp(self.g, other.g).round() as u8,
            lerp(self.b, other.b).round() as u8,
            lerp(self.a, other.a).round() as u8,
        )
    }

    /// This colour, lighter if it is too dark to be told from the track. PipeWeaver accepts any.
    pub fn lifted(self) -> Self {
        let missing = 0.2 - self.luminance();
        if missing > 0.0 {
            self.blend(theme::TEXT_PRIMARY, missing + 0.15)
        } else {
            self
        }
    }

    /// Text colour that reads on a fill of this colour.
    pub fn content_color(self) -> Self {
        if self.luminance() > 0.5 {
            theme::TEXT_ON_BRIGHT
        } else {
            theme::TEXT_PRIMARY
        }
    }
}

impl From<(u8, u8, u8)> for Rgba {
    fn from((r, g, b): (u8, u8, u8)) -> Self {
        Self::rgb(r, g, b)
    }
}

impl From<(u8, u8, u8, u8)> for Rgba {
    fn from((r, g, b, a): (u8, u8, u8, u8)) -> Self {
        Self::new(r, g, b, a)
    }
}

#[derive(Debug, Clone, Default)]
pub struct RenderParams {
    /// Device name as reported by PipeWeaver. Always drawn on the encoder strip, and on the keys
    /// when `show_name` is set.
    pub name: String,
    /// Keys only: draw the name. Off when the host lays its own label over the key.
    pub show_name: bool,
    pub volume: u8,
    /// Muted, or for a route toggle, not routed.
    pub muted: bool,
    pub is_source: bool,
    pub meter_value: u8,
    /// Highest recent level, drawn as a single segment above the meter.
    pub meter_peak: u8,
    pub device_color: Option<(u8, u8, u8)>,
    pub volume_bar_color: Option<(u8, u8, u8, u8)>,
    pub meter_color: Option<(u8, u8, u8, u8)>,
    pub meter_invert: bool,
    pub meters_enabled: bool,
    pub mix_b_active: bool,
    pub source_volumes_linked: bool,
    pub mute_profile: u8,
    /// Draw the volume percentage in the top right of the encoder strip.
    pub show_volume: bool,
    /// Channel this app plays into. When set, the knob's bottom row shows it instead of the
    /// PipeWeaver mix controls, none of which apply to an app stream.
    pub routed_to: Option<String>,
    /// Keys only: a second line under the name, such as the target of a route.
    pub subtitle: Option<String>,
    /// The filter this action controls, whose amount then takes the place of the volume.
    pub filter: Option<FilterView>,
}

impl RenderParams {
    /// The device's own colour, whatever its mute state.
    pub fn accent_color(&self) -> Rgba {
        if let Some(color) = self.volume_bar_color {
            return color.into();
        }
        let fallback = if self.is_source {
            theme::SOURCE_ACCENT
        } else {
            theme::TARGET_ACCENT
        };
        self.device_color.map_or(fallback, Rgba::from).lifted()
    }

    pub fn filter_kind(&self) -> Option<FilterKind> {
        self.filter.map(|filter| filter.kind)
    }

    /// Whether what this controls is off: muted, or a filter that is switched off.
    pub fn is_off(&self) -> bool {
        self.filter.map_or(self.muted, |filter| !filter.enabled)
    }

    /// Fill for bars: the accent, or grey while off.
    pub fn fill_color(&self) -> Rgba {
        if self.is_off() {
            theme::MUTED_ACCENT
        } else {
            self.accent_color()
        }
    }

    /// Colour of a meter segment at `position` (0.0 to 1.0) along the meter.
    ///
    /// A colour the user picked replaces the green zone; `meter_invert` flips it first. A neutral
    /// one is no pick at all: StreamController's untouched default is black plus invert.
    fn meter_color_at(&self, position: f32) -> Rgba {
        if self.muted {
            return theme::MUTED_ACCENT;
        }
        if position >= theme::METER_CLIP_FROM {
            return theme::METER_CLIP;
        }
        if position >= theme::METER_HOT_FROM {
            return theme::METER_HOT;
        }
        self.meter_color
            .map(Rgba::from)
            .filter(|color| color.a > 0 && !color.is_neutral())
            .map(|color| {
                if self.meter_invert {
                    color.invert()
                } else {
                    color
                }
            })
            .unwrap_or(theme::METER_GOOD)
    }
}

/// Control point distance that makes a cubic Bézier a quarter circle.
const CIRCLE_KAPPA: f32 = 0.552_284_8;

#[derive(Debug, Clone, Copy)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub radius: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32, radius: f32) -> Self {
        Self { x, y, w, h, radius }
    }

    pub fn center(self) -> (f32, f32) {
        (self.x + self.w * 0.5, self.y + self.h * 0.5)
    }

    fn path(self) -> Option<Path> {
        let Self { x, y, w, h, radius } = self;
        if w <= 0.0 || h <= 0.0 {
            return None;
        }
        let r = radius.min(w * 0.5).min(h * 0.5).max(0.0);
        let k = r * (1.0 - CIRCLE_KAPPA);
        let (right, bottom) = (x + w, y + h);
        let mut pb = PathBuilder::new();
        pb.move_to(x + r, y);
        pb.line_to(right - r, y);
        pb.cubic_to(right - k, y, right, y + k, right, y + r);
        pb.line_to(right, bottom - r);
        pb.cubic_to(right, bottom - k, right - k, bottom, right - r, bottom);
        pb.line_to(x + r, bottom);
        pb.cubic_to(x + k, bottom, x, bottom - k, x, bottom - r);
        pb.line_to(x, y + r);
        pb.cubic_to(x, y + k, x + k, y, x + r, y);
        pb.close();
        pb.finish()
    }

    pub fn fill(self, pixmap: &mut Pixmap, color: Rgba) {
        self.fill_with(pixmap, Shader::SolidColor(color.as_color()), None);
    }

    fn fill_with(self, pixmap: &mut Pixmap, shader: Shader, clip: Option<&Mask>) {
        let Some(path) = self.path() else {
            return;
        };
        let paint = Paint {
            shader,
            ..Paint::default()
        };
        pixmap.fill_path(
            &path,
            &paint,
            FillRule::Winding,
            Transform::identity(),
            clip,
        );
    }

    /// Mask of this rect's outline, for clipping content drawn inside it.
    fn clip_mask(self, pixmap: &Pixmap) -> Option<Mask> {
        let mut mask = Mask::new(pixmap.width(), pixmap.height())?;
        mask.fill_path(
            &self.path()?,
            FillRule::Winding,
            true,
            Transform::identity(),
        );
        Some(mask)
    }
}

/// A volume bar: track, fill and a grip at the current level. Fills left to right, or bottom to
/// top when it is taller than it is wide.
pub fn draw_volume_bar(pixmap: &mut Pixmap, track: Rect, volume: u8, color: Rgba) {
    draw_bar(pixmap, track, volume.min(100) as f32 / 100.0, false, color);
}

/// The bar of whatever an action controls: its volume, or the amount of its filter. Gain is filled
/// from the middle, where it is 0 dB.
pub fn draw_amount_bar(pixmap: &mut Pixmap, track: Rect, params: &RenderParams) {
    let color = params.fill_color();
    match params.filter {
        Some(filter) => {
            let from_middle = filter.kind == FilterKind::Gain;
            draw_bar(pixmap, track, filter.position(), from_middle, color);
        }
        None => draw_volume_bar(pixmap, track, params.volume, color),
    }
}

/// `level` is 0.0 to 1.0.
fn draw_bar(pixmap: &mut Pixmap, track: Rect, level: f32, from_middle: bool, color: Rgba) {
    track.fill(pixmap, theme::TRACK);

    let vertical = track.h > track.w;
    let (length, thickness) = if vertical {
        (track.h, track.w)
    } else {
        (track.w, track.h)
    };
    let grip = (thickness * 0.42).clamp(3.0, 7.0).round();
    // The grip stays inside the track at both ends, and the fill always reaches under it.
    let grip_at = (level * (length - grip)).round();
    let filled = if level == 0.0 { 0.0 } else { grip_at + grip };

    // Lit from above, across the bar's thickness.
    let (from, to) = if vertical {
        (
            Point::from_xy(track.x, track.y),
            Point::from_xy(track.x + track.w, track.y),
        )
    } else {
        (
            Point::from_xy(track.x, track.y),
            Point::from_xy(track.x, track.y + track.h),
        )
    };
    let shader = LinearGradient::new(
        from,
        to,
        vec![
            GradientStop::new(0.0, color.blend(theme::TEXT_PRIMARY, 0.2).as_color()),
            GradientStop::new(1.0, color.blend(theme::TEXT_ON_BRIGHT, 0.12).as_color()),
        ],
        SpreadMode::Pad,
        Transform::identity(),
    )
    .unwrap_or(Shader::SolidColor(color.as_color()));
    // Clipped, so that a fill shorter than the bar is thick follows the track's rounded end.
    let clip = track.clip_mask(pixmap);
    let fill = if from_middle {
        let middle = track.w * 0.5;
        let grip_middle = grip_at + grip * 0.5;
        let (left, right) = (middle.min(grip_middle), middle.max(grip_middle));
        Rect::new(track.x + left, track.y, right - left, track.h, 0.0)
    } else if vertical {
        Rect::new(track.x, track.y + track.h - filled, track.w, filled, 0.0)
    } else {
        Rect::new(track.x, track.y, filled, track.h, 0.0)
    };
    fill.fill_with(pixmap, shader, clip.as_ref());

    let overhang = (thickness * 0.22).clamp(1.0, 4.0).round();
    let handle = if vertical {
        Rect::new(
            track.x - overhang,
            track.y + track.h - grip_at - grip,
            track.w + overhang * 2.0,
            grip,
            grip * 0.5,
        )
    } else {
        Rect::new(
            track.x + grip_at,
            track.y - overhang,
            grip,
            track.h + overhang * 2.0,
            grip * 0.5,
        )
    };
    handle.fill(pixmap, theme::TEXT_PRIMARY);
}

/// A segmented level meter in `area`, lit left to right, or bottom to top when it is taller than
/// it is wide.
#[derive(Debug, Clone, Copy)]
pub struct SegmentMeter {
    pub area: Rect,
}

impl SegmentMeter {
    /// Segment `index` on whole pixels, so every segment is equally sharp.
    fn segment(&self, index: u8) -> Rect {
        let Rect { x, y, w, h, .. } = self.area;
        let vertical = h > w;
        let length = if vertical { h } else { w };
        let pitch = (length / METER_SEGMENTS as f32).floor().max(2.0);
        let gap = (pitch * 0.3).round().max(1.0);
        let size = pitch - gap;
        // What rounding the pitch left over goes to both ends.
        let start = ((length - pitch * METER_SEGMENTS as f32 + gap) * 0.5).floor();
        let offset = start + index as f32 * pitch;
        if vertical {
            Rect::new(x, y + h - offset - size, w, size, 1.0)
        } else {
            Rect::new(x + offset, y, size, h, 1.0)
        }
    }

    /// The unlit segments, which belong to the cached part of the image.
    pub fn draw_track(&self, pixmap: &mut Pixmap) {
        for index in 0..METER_SEGMENTS {
            self.segment(index).fill(pixmap, theme::METER_OFF);
        }
    }

    pub fn draw_level(&self, pixmap: &mut Pixmap, params: &RenderParams) {
        let lit = crate::meter::segments_lit(params.meter_value);
        let peak = crate::meter::segments_lit(params.meter_peak);
        for index in (0..lit).chain((peak > lit).then(|| peak - 1)) {
            let position = (index as f32 + 0.5) / METER_SEGMENTS as f32;
            self.segment(index)
                .fill(pixmap, params.meter_color_at(position));
        }
    }
}

/// Draw `content` on a layer of its own and put a soft dark shadow underneath it.
///
/// This is what keeps white text and icons readable on a light or busy background. On a dark one
/// it cannot be seen.
pub fn with_shadow(width: u32, height: u32, content: impl FnOnce(&mut Pixmap)) -> Option<Pixmap> {
    const RADIUS: usize = 2;
    /// Blurring thins out narrow strokes, so the coverage is boosted before it is capped.
    const GAIN: f32 = 2.6;
    const MAX_ALPHA: f32 = 190.0;

    let mut layer = Pixmap::new(width, height)?;
    content(&mut layer);

    let mut alpha: Vec<f32> = layer.pixels().iter().map(|p| p.alpha() as f32).collect();
    for _ in 0..2 {
        blur_rows(&mut alpha, width as usize, RADIUS);
        blur_columns(&mut alpha, width as usize, RADIUS);
    }

    let mut out = Pixmap::new(width, height)?;
    // One pixel down, as if lit from above.
    let shifted = out.pixels_mut().iter_mut().skip(width as usize);
    for (pixel, coverage) in shifted.zip(&alpha) {
        let a = (coverage * GAIN).min(MAX_ALPHA) as u8;
        *pixel = PremultipliedColorU8::from_rgba(0, 0, 0, a).unwrap_or(*pixel);
    }
    draw_pixmap(&mut out, &layer, 0, 0);
    Some(out)
}

fn blur_rows(values: &mut [f32], width: usize, radius: usize) {
    let mut source = vec![0.0; width];
    for row in values.chunks_exact_mut(width) {
        source.copy_from_slice(row);
        blur_line(&source, radius, |i, value| row[i] = value);
    }
}

fn blur_columns(values: &mut [f32], width: usize, radius: usize) {
    let mut source = vec![0.0; values.len() / width];
    for column in 0..width {
        for (i, value) in source.iter_mut().enumerate() {
            *value = values[i * width + column];
        }
        blur_line(&source, radius, |i, value| {
            values[i * width + column] = value;
        });
    }
}

/// Moving average over `radius` values to each side.
fn blur_line(source: &[f32], radius: usize, mut set: impl FnMut(usize, f32)) {
    let window = (radius * 2 + 1) as f32;
    let mut sum: f32 = source.iter().take(radius).sum();
    for i in 0..source.len() {
        sum += source.get(i + radius).copied().unwrap_or(0.0);
        set(i, sum / window);
        if i >= radius {
            sum -= source[i - radius];
        }
    }
}

pub fn draw_pixmap(pixmap: &mut Pixmap, image: &Pixmap, x: i32, y: i32) {
    draw_pixmap_with_opacity(pixmap, image, x, y, 1.0);
}

fn draw_pixmap_with_opacity(pixmap: &mut Pixmap, image: &Pixmap, x: i32, y: i32, opacity: f32) {
    let paint = PixmapPaint {
        opacity,
        ..PixmapPaint::default()
    };
    pixmap.draw_pixmap(x, y, image.as_ref(), &paint, Transform::identity(), None);
}

/// Draw a straight-alpha image centred on a point.
pub fn draw_image(pixmap: &mut Pixmap, image: &RgbaImage, (cx, cy): (f32, f32), opacity: f32) {
    let (width, height) = image.dimensions();
    let mut data = image.as_raw().clone();
    for pixel in data.as_chunks_mut::<4>().0 {
        let color = tiny_skia::ColorU8::from_rgba(pixel[0], pixel[1], pixel[2], pixel[3]);
        let color = color.premultiply();
        pixel.copy_from_slice(&[color.red(), color.green(), color.blue(), color.alpha()]);
    }
    let image = IntSize::from_wh(width, height).and_then(|size| Pixmap::from_vec(data, size));
    if let Some(image) = image {
        let x = (cx - width as f32 * 0.5).round() as i32;
        let y = (cy - height as f32 * 0.5).round() as i32;
        draw_pixmap_with_opacity(pixmap, &image, x, y, opacity);
    }
}

/// The finished frame as straight-alpha RGBA bytes.
pub fn pixmap_to_rgba(pixmap: Pixmap) -> (Vec<u8>, u32, u32) {
    let (width, height) = (pixmap.width(), pixmap.height());
    let mut data = pixmap.take();
    for pixel in data.as_chunks_mut::<4>().0 {
        let alpha = pixel[3] as u32;
        if alpha != 0 && alpha != 255 {
            for channel in &mut pixel[..3] {
                *channel = ((*channel as u32 * 255 + alpha / 2) / alpha).min(255) as u8;
            }
        }
    }
    (data, width, height)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Both hosts read straight alpha; handing them premultiplied values darkened every soft edge.
    #[test]
    fn frames_have_straight_alpha() {
        let mut pixmap = Pixmap::new(4, 4).unwrap();
        Rect::new(0.0, 0.0, 4.0, 4.0, 0.0).fill(&mut pixmap, Rgba::new(200, 100, 40, 128));
        let (data, _, _) = pixmap_to_rgba(pixmap);
        for (got, want) in data[..4].iter().zip([200u8, 100, 40, 128]) {
            assert!(got.abs_diff(want) <= 1, "{:?}", &data[..4]);
        }
    }

    #[test]
    fn meter_segments_are_whole_pixels_inside_the_area() {
        for area in [
            Rect::new(10.0, 60.0, 180.0, 7.0, 0.0),
            Rect::new(90.0, 40.0, 12.0, 210.0, 0.0),
            Rect::new(45.0, 20.0, 6.0, 104.0, 0.0),
        ] {
            let meter = SegmentMeter { area };
            for index in 0..METER_SEGMENTS {
                let s = meter.segment(index);
                assert_eq!((s.x.fract(), s.y.fract()), (0.0, 0.0));
                assert!(s.w >= 1.0 && s.h >= 1.0);
                assert!(s.x >= area.x && s.x + s.w <= area.x + area.w, "{s:?}");
                assert!(s.y >= area.y && s.y + s.h <= area.y + area.h, "{s:?}");
            }
        }
    }

    #[test]
    fn a_neutral_meter_colour_means_the_default() {
        let mut params = RenderParams {
            meter_color: Some((0, 0, 0, 255)),
            meter_invert: true,
            ..Default::default()
        };
        assert_eq!(params.meter_color_at(0.1), theme::METER_GOOD);
        params.meter_color = Some((250, 100, 200, 255));
        assert_eq!(params.meter_color_at(0.1), Rgba::rgb(5, 155, 55));
        params.meter_invert = false;
        assert_eq!(params.meter_color_at(0.1), Rgba::rgb(250, 100, 200));
        assert_eq!(params.meter_color_at(0.99), theme::METER_CLIP);
        params.muted = true;
        assert_eq!(params.meter_color_at(0.99), theme::MUTED_ACCENT);
    }
}
