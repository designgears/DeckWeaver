//! The trim window's contents: choose the part of a sound to keep, listen to it, make it louder.
//!
//! No window of its own. A host passes on input in logical pixels and shows the picture it gets
//! back, which keeps this free of any UI library and the same in both hosts.

use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::{Duration, Instant};

use tiny_skia::Pixmap;

use crate::clips::{
    MAX_BOOST_DB, Peaks, PlayRequest, Player, Trim, TrimRequest, Voice, gain_factor,
};
use crate::render::common::{Rect, Rgba};
use crate::render::glyphs::Glyph;
use crate::render::text::{Align, TextStyle, Weight};
use crate::render::theme;

/// Size a host opens the window at, and the smallest that has room for everything.
pub const WINDOW_SIZE: (u32, u32) = (900, 380);
pub const MIN_WINDOW_SIZE: (u32, u32) = (640, 280);

/// Peaks per second of the waveform, which is as fine as the closest zoom shows.
const DETAIL: usize = 200;
/// The shortest part that can be chosen, and the shortest that fills the view.
const MIN_PART: f32 = 0.05;
const MIN_VIEW: f32 = 0.5;
/// How far off a handle still counts as on it.
const REACH: f32 = 9.0;
const DOUBLE_CLICK: Duration = Duration::from_millis(400);
/// A pointer that moved less than this was clicked, not dragged.
const CLICK_SLOP: f32 = 4.0;

const PAD: f32 = 24.0;
const HEADER_CY: f32 = 30.0;
const WAVE_TOP: f32 = 58.0;
/// Room below the waveform: times, then the row of controls.
const BELOW_WAVE: f32 = 116.0;
const CONTROL_H: f32 = 40.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrimKey {
    Space,
    Enter,
    Escape,
    Left,
    Right,
    Home,
    End,
}

/// What the pointer should look like.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrimCursor {
    Default,
    /// Over something that can be pressed.
    Pointer,
    /// Over something that moves left and right.
    Resize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Handle {
    Start,
    End,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Target {
    Handle(Handle),
    Wave,
    Boost,
    Play,
    Cancel,
    Accept,
}

#[derive(Debug, Clone, Copy)]
struct Press {
    target: Target,
    x: f32,
    /// Time under the pointer when it went down.
    at: f32,
    dragged: bool,
}

struct Layout {
    wave: Rect,
    times_cy: f32,
    play: Rect,
    boost: Rect,
    cancel: Rect,
    accept: Rect,
}

impl Layout {
    fn new(width: f32, height: f32) -> Self {
        let row = height - PAD - CONTROL_H;
        let wave = Rect::new(
            PAD,
            WAVE_TOP,
            width - PAD * 2.0,
            (height - WAVE_TOP - BELOW_WAVE).max(40.0),
            12.0,
        );
        let button = |right: f32, w: f32| Rect::new(right - w, row, w, CONTROL_H, 10.0);
        let accept = button(width - PAD, 112.0);
        let cancel = button(accept.x - 10.0, 92.0);
        let boost_right = cancel.x - 32.0;
        Self {
            wave,
            times_cy: wave.y + wave.h + 18.0,
            play: Rect::new(PAD, row, CONTROL_H, CONTROL_H, CONTROL_H * 0.5),
            boost: Rect::new(boost_right - 150.0, row + 25.0, 150.0, 6.0, 3.0),
            cancel,
            accept,
        }
    }
}

struct Palette {
    background: Rgba,
    /// Behind the waveform, and behind the chosen part of it.
    wave: Rgba,
    chosen: Rgba,
    text: Rgba,
    dim: Rgba,
    control: Rgba,
    control_hover: Rgba,
    playhead: Rgba,
}

const DARK: Palette = Palette {
    background: Rgba::rgb(22, 25, 31),
    wave: Rgba::rgb(30, 34, 41),
    chosen: Rgba::rgb(43, 49, 60),
    text: theme::TEXT_PRIMARY,
    dim: Rgba::rgb(147, 156, 171),
    control: theme::TRACK,
    control_hover: Rgba::rgb(57, 64, 76),
    playhead: theme::TEXT_PRIMARY,
};

const LIGHT: Palette = Palette {
    background: Rgba::rgb(247, 248, 250),
    wave: Rgba::rgb(234, 237, 241),
    chosen: Rgba::rgb(255, 255, 255),
    text: theme::TEXT_ON_BRIGHT,
    dim: Rgba::rgb(94, 103, 117),
    control: Rgba::rgb(224, 228, 234),
    control_hover: Rgba::rgb(211, 216, 224),
    playhead: theme::TEXT_ON_BRIGHT,
};

/// Draws in logical pixels.
struct Canvas {
    pixmap: Pixmap,
    scale: f32,
}

impl Canvas {
    fn fill(&mut self, rect: Rect, color: Rgba) {
        let s = self.scale;
        Rect::new(
            rect.x * s,
            rect.y * s,
            rect.w * s,
            rect.h * s,
            rect.radius * s,
        )
        .fill(&mut self.pixmap, color);
    }

    fn text(&mut self, style: TextStyle, text: &str, x: f32, cy: f32) {
        let scaled = TextStyle {
            size: style.size * self.scale,
            ..style
        };
        scaled.draw(&mut self.pixmap, text, x * self.scale, cy * self.scale);
    }

    fn glyph(&mut self, glyph: Glyph, (cx, cy): (f32, f32), size: f32, color: Rgba) {
        let s = self.scale;
        glyph.draw(&mut self.pixmap, (cx * s, cy * s), size * s, color);
    }
}

pub struct TrimEditor {
    request: Option<TrimRequest>,
    title: String,
    accept: &'static str,
    color: Rgba,
    /// `None` until the file was read, which happens on a thread.
    peaks: Option<Arc<Peaks>>,
    loading: Option<Receiver<Result<Peaks, String>>>,
    error: Option<String>,
    /// The chosen part and boost.
    start: f32,
    end: f32,
    gain_db: f32,
    /// The part of the sound that is on screen.
    view: (f32, f32),
    size: (f32, f32),
    player: Player,
    /// What the preview started at, and whether it was seen playing.
    preview: Option<(f32, Arc<Voice>)>,
    pointer: (f32, f32),
    press: Option<Press>,
    last_click: Option<(Target, Instant)>,
    /// The handle the arrow keys move.
    active: Handle,
    dirty: bool,
}

impl TrimEditor {
    pub fn new(request: TrimRequest) -> Self {
        let (send, loading) = channel();
        let sound = request.sound.clone();
        std::thread::spawn(move || send.send(Peaks::of(&sound, DETAIL)));
        Self {
            title: request.title.clone(),
            accept: request.accept,
            color: Rgba::from(request.color).lifted(),
            peaks: None,
            loading: Some(loading),
            error: None,
            start: 0.0,
            end: 0.0,
            gain_db: request.trim.gain_db.clamp(-MAX_BOOST_DB, MAX_BOOST_DB),
            view: (0.0, 1.0),
            size: (WINDOW_SIZE.0 as f32, WINDOW_SIZE.1 as f32),
            player: Player::default(),
            preview: None,
            pointer: (-1.0, -1.0),
            press: None,
            last_click: None,
            active: Handle::Start,
            dirty: true,
            request: Some(request),
        }
    }

    pub fn title(&self) -> &str {
        &self.title
    }

    /// Whether the window has done its job and should close.
    pub fn is_done(&self) -> bool {
        self.request.is_none()
    }

    /// Whether there is something new to draw. To be asked regularly: this is also where a file
    /// that was read and the progress of the preview are noticed.
    pub fn needs_redraw(&mut self) -> bool {
        if let Some(loading) = &self.loading {
            match loading.try_recv() {
                Err(TryRecvError::Empty) => {}
                result => {
                    self.loading = None;
                    self.loaded(result.unwrap_or_else(|_| Err("Can't read the file".into())));
                }
            }
        }
        if let Some((_, voice)) = &self.preview {
            let playing = self
                .player
                .current(PREVIEW)
                .is_some_and(|now| Arc::ptr_eq(&now, voice));
            if !playing {
                self.preview = None;
            }
            self.dirty = true;
        }
        self.dirty
    }

    fn loaded(&mut self, result: Result<Peaks, String>) {
        self.dirty = true;
        let peaks = match result {
            Ok(peaks) => peaks,
            Err(error) => {
                tracing::error!("Can't trim: {error}");
                self.error = Some("Can't read this sound".into());
                return;
            }
        };
        let trim = self
            .request
            .as_ref()
            .map(|request| request.trim)
            .unwrap_or_default();
        (self.start, self.end) = crate::clips::decode::range(trim.start, trim.end, peaks.seconds);
        self.view = (0.0, peaks.seconds.max(MIN_PART));
        self.peaks = Some(Arc::new(peaks));
    }

    fn seconds(&self) -> f32 {
        self.peaks.as_ref().map_or(0.0, |peaks| peaks.seconds)
    }

    fn layout(&self) -> Layout {
        Layout::new(self.size.0, self.size.1)
    }

    fn x_of(&self, seconds: f32, wave: Rect) -> f32 {
        let (from, to) = self.view;
        wave.x + (seconds - from) / (to - from) * wave.w
    }

    fn time_at(&self, x: f32, wave: Rect) -> f32 {
        let (from, to) = self.view;
        (from + (x - wave.x) / wave.w * (to - from)).clamp(0.0, self.seconds())
    }

    fn target_at(&self, (x, y): (f32, f32)) -> Option<Target> {
        let layout = self.layout();
        let inside = |rect: Rect, margin: f32| {
            (rect.x - margin..=rect.x + rect.w + margin).contains(&x)
                && (rect.y - margin..=rect.y + rect.h + margin).contains(&y)
        };
        if inside(layout.cancel, 0.0) {
            return Some(Target::Cancel);
        }
        self.peaks.as_ref()?;
        if inside(layout.accept, 0.0) {
            return Some(Target::Accept);
        }
        if inside(layout.play, 0.0) {
            return Some(Target::Play);
        }
        if inside(layout.boost, 12.0) {
            return Some(Target::Boost);
        }
        if !inside(layout.wave, REACH) {
            return None;
        }
        let distance = |seconds| (self.x_of(seconds, layout.wave) - x).abs();
        let (to_start, to_end) = (distance(self.start), distance(self.end));
        if to_start.min(to_end) <= REACH {
            // Where they meet, the side the pointer is on decides, so neither can get stuck.
            let end =
                to_end < to_start || to_end == to_start && x > self.x_of(self.end, layout.wave);
            return Some(Target::Handle(if end {
                Handle::End
            } else {
                Handle::Start
            }));
        }
        inside(layout.wave, 0.0).then_some(Target::Wave)
    }

    pub fn cursor(&self) -> TrimCursor {
        let target = self.press.map(|press| press.target);
        match target.or_else(|| self.target_at(self.pointer)) {
            Some(Target::Handle(_)) => TrimCursor::Resize,
            Some(Target::Play | Target::Cancel | Target::Accept | Target::Boost) => {
                TrimCursor::Pointer
            }
            Some(Target::Wave) | None => TrimCursor::Default,
        }
    }

    pub fn pointer_down(&mut self, x: f32, y: f32) {
        self.pointer = (x, y);
        self.dirty = true;
        let Some(target) = self.target_at((x, y)) else {
            return;
        };
        let double = self
            .last_click
            .take_if(|(last, at)| *last == target && at.elapsed() < DOUBLE_CLICK)
            .is_some();
        if !double {
            self.last_click = Some((target, Instant::now()));
        }
        let wave = self.layout().wave;
        self.press = Some(Press {
            target,
            x,
            at: self.time_at(x, wave),
            dragged: false,
        });
        match target {
            Target::Wave if double => {
                self.stop_preview();
                (self.start, self.end) = (0.0, self.seconds());
                self.press = None;
            }
            Target::Boost if double => {
                self.set_boost(0.0);
                self.press = None;
            }
            Target::Boost => self.drag_boost(x),
            Target::Handle(handle) => self.active = handle,
            _ => {}
        }
    }

    pub fn pointer_moved(&mut self, x: f32, y: f32) {
        let hovered = self.target_at(self.pointer);
        self.pointer = (x, y);
        self.dirty |= hovered != self.target_at(self.pointer);
        let Some(mut press) = self.press else {
            return;
        };
        press.dragged |= (x - press.x).abs() > CLICK_SLOP;
        self.press = Some(press);
        let at = self.time_at(x, self.layout().wave);
        match press.target {
            Target::Handle(handle) if press.dragged => self.move_handle(handle, at),
            Target::Wave if press.dragged => {
                self.stop_preview();
                let (from, to) = (press.at.min(at), press.at.max(at));
                self.start = from.min(self.seconds() - MIN_PART).max(0.0);
                self.end = to.max(self.start + MIN_PART).min(self.seconds());
                self.active = if at < press.at {
                    Handle::Start
                } else {
                    Handle::End
                };
                self.dirty = true;
            }
            Target::Boost => self.drag_boost(x),
            _ => {}
        }
    }

    pub fn pointer_up(&mut self, x: f32, y: f32) {
        self.pointer = (x, y);
        self.dirty = true;
        let Some(press) = self.press.take() else {
            return;
        };
        let released_on = self.target_at((x, y)) == Some(press.target);
        match press.target {
            Target::Wave if !press.dragged => self.play_from(press.at),
            // Heard at once, from where it is.
            Target::Boost => {
                if let Some(at) = self.playhead() {
                    self.play_from(at);
                }
            }
            Target::Play if released_on => self.toggle_preview(),
            Target::Cancel if released_on => self.close(None),
            Target::Accept if released_on => self.accept(),
            _ => {}
        }
    }

    pub fn pointer_left(&mut self) {
        self.pointer = (-1.0, -1.0);
        self.dirty = true;
    }

    /// `dy` in notches, away from the user being negative. Zooms at the pointer; `pan` moves along.
    pub fn scroll(&mut self, dy: f32, pan: bool) {
        if self.peaks.is_none() {
            return;
        }
        if self.target_at(self.pointer) == Some(Target::Boost) {
            return self.set_boost(self.gain_db - dy.signum());
        }
        let (from, to) = self.view;
        let shown = to - from;
        self.view = if pan {
            self.kept_inside(from + dy * shown * 0.1, shown)
        } else {
            let wave = self.layout().wave;
            let share = ((self.pointer.0 - wave.x) / wave.w).clamp(0.0, 1.0);
            let longest = self.seconds().max(MIN_PART);
            let zoomed = (shown * 1.25f32.powf(dy)).clamp(MIN_VIEW.min(longest), longest);
            self.kept_inside(from + share * (shown - zoomed), zoomed)
        };
        self.dirty = true;
    }

    fn kept_inside(&self, from: f32, shown: f32) -> (f32, f32) {
        let from = from.min(self.seconds() - shown).max(0.0);
        (from, from + shown)
    }

    /// `fine` makes the arrow keys move in smaller steps.
    pub fn key(&mut self, key: TrimKey, fine: bool) {
        if key == TrimKey::Escape {
            return self.close(None);
        }
        if self.peaks.is_none() {
            return;
        }
        let step = if fine { 0.01 } else { 0.1 };
        let at = match self.active {
            Handle::Start => self.start,
            Handle::End => self.end,
        };
        match key {
            TrimKey::Space => self.toggle_preview(),
            TrimKey::Enter => self.accept(),
            TrimKey::Left => self.move_handle(self.active, at - step),
            TrimKey::Right => self.move_handle(self.active, at + step),
            TrimKey::Home => self.move_handle(Handle::Start, 0.0),
            TrimKey::End => self.move_handle(Handle::End, self.seconds()),
            TrimKey::Escape => {}
        }
        self.dirty = true;
    }

    fn move_handle(&mut self, handle: Handle, to: f32) {
        self.stop_preview();
        self.active = handle;
        match handle {
            Handle::Start => self.start = to.min(self.end - MIN_PART).max(0.0),
            Handle::End => self.end = to.max(self.start + MIN_PART).min(self.seconds()),
        }
        self.dirty = true;
    }

    fn drag_boost(&mut self, x: f32) {
        let track = self.layout().boost;
        let share = ((x - track.x) / track.w).clamp(0.0, 1.0);
        let db = (share * 2.0 - 1.0) * MAX_BOOST_DB;
        // The middle is easy to hit again.
        self.set_boost(if db.abs() < 1.2 { 0.0 } else { db.round() });
    }

    fn set_boost(&mut self, db: f32) {
        self.gain_db = db.clamp(-MAX_BOOST_DB, MAX_BOOST_DB);
        self.dirty = true;
    }

    fn toggle_preview(&mut self) {
        if self.preview.is_some() {
            self.stop_preview();
        } else {
            self.play_from(self.start);
        }
    }

    /// Play to the end of the chosen part, or past it to the end of the sound from further right.
    fn play_from(&mut self, at: f32) {
        self.stop_preview();
        let Some(request) = &self.request else {
            return;
        };
        let end = if at < self.end {
            self.end
        } else {
            self.seconds()
        };
        let play = PlayRequest {
            sound: request.sound.clone(),
            start: Some(at),
            end: Some(end),
            gain_db: self.gain_db,
            looped: false,
            output: None,
        };
        self.player.play(PREVIEW, play, || {});
        self.preview = self.player.current(PREVIEW).map(|voice| (at, voice));
        self.dirty = true;
    }

    fn stop_preview(&mut self) {
        if self.preview.take().is_some() {
            self.player.stop(PREVIEW);
            self.dirty = true;
        }
    }

    /// Where the preview is right now.
    fn playhead(&self) -> Option<f32> {
        self.preview
            .as_ref()
            .map(|(from, voice)| from + voice.position())
    }

    fn accept(&mut self) {
        if self.peaks.is_none() {
            return;
        }
        let is_end = self.end >= self.seconds() - 0.001;
        self.close(Some(Trim {
            start: (self.start > 0.0).then_some(self.start),
            end: (!is_end).then_some(self.end),
            gain_db: self.gain_db,
        }));
    }

    /// Hand over the result. The window itself has to go when [`Self::is_done`] says so.
    fn close(&mut self, trim: Option<Trim>) {
        self.stop_preview();
        if let Some(request) = self.request.take() {
            request.answer(Ok(trim));
        }
    }

    /// The window was closed by the user.
    pub fn cancel(&mut self) {
        self.close(None);
    }

    /// A frame of `width` by `height` pixels as opaque RGBA, `scale` of them to a logical one.
    pub fn render(&mut self, width: u32, height: u32, scale: f32, dark: bool) -> Option<Vec<u8>> {
        self.dirty = false;
        self.size = (width as f32 / scale, height as f32 / scale);
        let palette = if dark { &DARK } else { &LIGHT };
        let mut pixmap = Pixmap::new(width, height)?;
        pixmap.fill(palette.background.as_color());
        let mut canvas = Canvas { pixmap, scale };
        let layout = self.layout();

        self.draw_header(&mut canvas, palette);
        self.draw_wave(&mut canvas, palette, &layout);
        self.draw_controls(&mut canvas, palette, &layout);
        Some(canvas.pixmap.take())
    }

    fn draw_header(&self, canvas: &mut Canvas, palette: &Palette) {
        let hint = TextStyle::new(12.5, Weight::SemiBold, palette.dim, Align::Right);
        let text = "Scroll to zoom  ·  Click to listen  ·  Space plays";
        let right = self.size.0 - PAD;
        canvas.text(hint, text, right, HEADER_CY);
        let title = TextStyle::new(19.0, Weight::Bold, palette.text, Align::Left);
        let room = right - PAD - hint.width(text) - 20.0;
        canvas.text(title, &title.truncate(&self.title, room), PAD, HEADER_CY);
    }

    fn draw_wave(&self, canvas: &mut Canvas, palette: &Palette, layout: &Layout) {
        let wave = layout.wave;
        canvas.fill(wave, palette.wave);
        let Some(peaks) = &self.peaks else {
            let text = self.error.as_deref().unwrap_or("Reading the sound…");
            let style = TextStyle::new(15.0, Weight::SemiBold, palette.dim, Align::Center);
            let (cx, cy) = wave.center();
            return canvas.text(style, text, cx, cy);
        };

        let inside = |seconds: f32| self.x_of(seconds, wave).clamp(wave.x, wave.x + wave.w);
        let (left, right) = (inside(self.start), inside(self.end));
        let edge = |x: f32| (x - wave.x).min(wave.x + wave.w - x) < 1.0;
        let radius = if edge(left) || edge(right) {
            wave.radius
        } else {
            4.0
        };
        canvas.fill(
            Rect::new(left, wave.y, right - left, wave.h, radius),
            palette.chosen,
        );

        const PITCH: f32 = 4.0;
        const INSET: f32 = 8.0;
        let bars = ((wave.w - INSET) / PITCH) as usize;
        let per_bar = (self.view.1 - self.view.0) * PITCH / wave.w;
        // Cut at the same moments whatever part is shown, so that the picture moves as a whole.
        let first = (self.view.0 / per_bar).ceil();
        let factor = gain_factor(self.gain_db);
        let playhead = self.playhead();
        for i in 0..bars {
            let from = (first + i as f32) * per_bar;
            if from >= peaks.seconds {
                break;
            }
            let x = self.x_of(from, wave);
            if x < wave.x + INSET * 0.5 || x + 2.5 > wave.x + wave.w - INSET * 0.5 {
                continue;
            }
            let level = peaks.highest(from, from + per_bar * 0.999) * factor;
            let chosen = from >= self.start && from < self.end;
            let color = match (chosen, level > 1.0) {
                (true, true) => theme::MUTE,
                (true, false) if playhead.is_some_and(|at| from > at) => {
                    self.color.blend(palette.chosen, 0.45)
                }
                (true, false) => self.color,
                (false, _) => palette.dim.blend(palette.wave, 0.6),
            };
            let height = (level.min(1.0).sqrt() * (wave.h - 20.0)).max(2.5);
            let y = wave.y + (wave.h - height) * 0.5;
            canvas.fill(Rect::new(x, y, 2.5, height, 1.25), color);
        }

        for (handle, seconds) in [(Handle::Start, self.start), (Handle::End, self.end)] {
            let x = self.x_of(seconds, wave);
            if x < wave.x - 1.0 || x > wave.x + wave.w + 1.0 {
                continue;
            }
            let held = match self.press {
                Some(press) => press.target == Target::Handle(handle),
                None => self.target_at(self.pointer) == Some(Target::Handle(handle)),
            };
            canvas.fill(Rect::new(x - 1.5, wave.y, 3.0, wave.h, 1.5), self.color);
            let (w, h) = if held { (14.0, 44.0) } else { (12.0, 38.0) };
            let (_, cy) = wave.center();
            canvas.fill(
                Rect::new(x - w * 0.5, cy - h * 0.5, w, h, w * 0.5),
                self.color,
            );
            let grip = self.color.content_color();
            for offset in [-2.0, 2.0] {
                canvas.fill(
                    Rect::new(x + offset - 0.75, cy - 6.0, 1.5, 12.0, 0.75),
                    grip,
                );
            }
        }

        if let Some(at) = playhead {
            let x = self.x_of(at, wave);
            if (wave.x..=wave.x + wave.w).contains(&x) {
                canvas.fill(
                    Rect::new(x - 1.0, wave.y + 4.0, 2.0, wave.h - 8.0, 1.0),
                    palette.playhead,
                );
            }
        }
        self.draw_times(canvas, palette, layout);
    }

    /// Times below the waveform, at steps that fit the zoom.
    fn draw_times(&self, canvas: &mut Canvas, palette: &Palette, layout: &Layout) {
        const STEPS: [f32; 14] = [
            0.1, 0.2, 0.5, 1.0, 2.0, 5.0, 10.0, 15.0, 30.0, 60.0, 120.0, 300.0, 600.0, 1800.0,
        ];
        let wave = layout.wave;
        let per_second = wave.w / (self.view.1 - self.view.0);
        let step = STEPS.iter().copied().find(|step| step * per_second >= 64.0);
        let step = step.unwrap_or(3600.0);
        let style = TextStyle::new(12.0, Weight::SemiBold, palette.dim, Align::Center);
        let mut n = (self.view.0 / step).ceil();
        while n * step <= self.view.1 {
            let x = self.x_of(n * step, wave);
            let decimals = usize::from(step < 1.0);
            let text = clock(n * step, decimals);
            let half = style.width(&text) * 0.5;
            let x = x.clamp(wave.x + half, wave.x + wave.w - half);
            canvas.text(style, &text, x, layout.times_cy);
            n += 1.0;
        }
    }

    fn draw_controls(&self, canvas: &mut Canvas, palette: &Palette, layout: &Layout) {
        let ready = self.peaks.is_some();
        let hovered = match self.press {
            Some(press) => Some(press.target),
            None => self.target_at(self.pointer),
        };

        // Play, with the chosen part next to it.
        let playing = self.preview.is_some();
        let fill = if ready { self.color } else { palette.control };
        let fill = if hovered == Some(Target::Play) {
            fill.blend(palette.text, 0.15)
        } else {
            fill
        };
        canvas.fill(layout.play, fill);
        let (cx, cy) = layout.play.center();
        let (glyph, nudge) = if playing {
            (Glyph::Stop, 0.0)
        } else {
            (Glyph::Play, 0.5)
        };
        canvas.glyph(glyph, (cx + nudge, cy), 17.0, fill.content_color());
        if ready {
            let left = layout.play.x + layout.play.w + 14.0;
            let length = TextStyle::new(17.0, Weight::Bold, palette.text, Align::Left);
            let text = format!("{:.1} s", self.end - self.start);
            canvas.text(length, &text, left, cy - 9.0);
            let part = TextStyle::new(12.5, Weight::SemiBold, palette.dim, Align::Left);
            let text = format!("{} – {}", clock(self.start, 2), clock(self.end, 2));
            canvas.text(part, &text, left, cy + 11.0);

            self.draw_boost(canvas, palette, layout.boost, cy);
        }

        let buttons = [
            (
                layout.cancel,
                "Cancel",
                Target::Cancel,
                palette.control,
                palette.control_hover,
            ),
            (
                layout.accept,
                self.accept,
                Target::Accept,
                self.color,
                self.color.blend(palette.text, 0.15),
            ),
        ];
        for (rect, label, target, fill, hover) in buttons {
            let off = target == Target::Accept && !ready;
            let fill = match hovered == Some(target) {
                _ if off => palette.control,
                true => hover,
                false => fill,
            };
            canvas.fill(rect, fill);
            let color = if off {
                palette.dim
            } else {
                fill.content_color()
            };
            let style = TextStyle::new(14.0, Weight::Bold, color, Align::Center);
            let (cx, cy) = rect.center();
            canvas.text(style, label, cx, cy);
        }
    }

    fn draw_boost(&self, canvas: &mut Canvas, palette: &Palette, track: Rect, cy: f32) {
        let loudest = self
            .peaks
            .as_ref()
            .map_or(0.0, |peaks| peaks.highest(self.start, self.end));
        let distorts = loudest * gain_factor(self.gain_db) > 1.0 && self.gain_db > 0.0;
        let label = TextStyle::new(12.5, Weight::SemiBold, palette.dim, Align::Left);
        canvas.text(
            label,
            if distorts { "Distorts" } else { "Boost" },
            track.x,
            cy - 9.0,
        );
        let color = if distorts { theme::MUTE } else { palette.text };
        let value = TextStyle::new(12.5, Weight::Bold, color, Align::Right);
        let text = match self.gain_db {
            0.0 => "0 dB".to_string(),
            db if db > 0.0 => format!("+{db:.0} dB"),
            // The font has no minus sign.
            db => format!("–{:.0} dB", -db),
        };
        canvas.text(value, &text, track.x + track.w, cy - 9.0);

        canvas.fill(track, palette.control);
        let middle = track.x + track.w * 0.5;
        let knob = middle + self.gain_db / MAX_BOOST_DB * track.w * 0.5;
        let fill = if distorts { theme::MUTE } else { self.color };
        let from = middle.min(knob);
        canvas.fill(
            Rect::new(from, track.y, (knob - middle).abs(), track.h, 0.0),
            fill,
        );
        let (_, cy) = track.center();
        canvas.fill(
            Rect::new(middle - 1.0, cy - 6.0, 2.0, 12.0, 1.0),
            palette.dim,
        );
        canvas.fill(Rect::new(knob - 8.0, cy - 8.0, 16.0, 16.0, 8.0), fill);
        canvas.fill(
            Rect::new(knob - 5.0, cy - 5.0, 10.0, 10.0, 5.0),
            theme::TEXT_PRIMARY,
        );
    }
}

/// Owner of the preview in the editor's own player.
const PREVIEW: &str = "preview";

/// "1:02.50"
fn clock(seconds: f32, decimals: usize) -> String {
    let unit = 10u32.pow(decimals as u32);
    let whole = (seconds * unit as f32).round() as u32;
    let (minutes, rest) = (whole / unit / 60, whole % (60 * unit));
    let text = format!("{minutes}:{:02}", rest / unit);
    match decimals {
        0 => text,
        _ => format!("{text}.{:0decimals$}", rest % unit),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clips::{CLIP_RATE, Sound};

    type Answered = Receiver<Result<Option<Trim>, String>>;

    /// Ten seconds, ready to be edited.
    fn editor(trim: Trim) -> (TrimEditor, Answered) {
        let frames = vec![[0.5, 0.25]; CLIP_RATE as usize * 10];
        let sound = Sound::Frames(Arc::new(frames));
        let (send, answered) = channel();
        // Not every test looks at the answer.
        let answer = move |result| drop(send.send(result));
        let color = (74, 158, 255);
        let request = TrimRequest::new("Clip".into(), sound, trim, "Save clip", color, answer);
        let mut editor = TrimEditor::new(request);
        let peaks = editor.loading.take().unwrap().recv().unwrap();
        editor.loaded(peaks);
        editor.render(900, 380, 1.0, true).unwrap();
        (editor, answered)
    }

    fn drag(editor: &mut TrimEditor, from: f32, to: f32) {
        let wave = editor.layout().wave;
        let (from, to) = (editor.x_of(from, wave), editor.x_of(to, wave));
        editor.pointer_down(from, wave.y + 5.0);
        editor.pointer_moved((from + to) * 0.5, wave.y + 5.0);
        editor.pointer_moved(to, wave.y + 5.0);
        editor.pointer_up(to, wave.y + 5.0);
    }

    fn near(a: f32, b: f32) -> bool {
        (a - b).abs() < 0.02
    }

    #[test]
    fn handles_are_dragged_and_never_cross() {
        let (mut editor, _) = editor(Trim::default());
        drag(&mut editor, 0.0, 3.0);
        drag(&mut editor, 10.0, 6.0);
        assert!(near(editor.start, 3.0) && near(editor.end, 6.0));
        drag(&mut editor, 3.0, 9.0);
        assert!(
            near(editor.start, editor.end - MIN_PART),
            "{}",
            editor.start
        );
    }

    #[test]
    fn dragging_over_the_waveform_chooses_that_part_in_either_direction() {
        let (mut editor, _) = editor(Trim::default());
        drag(&mut editor, 7.0, 2.0);
        assert!(near(editor.start, 2.0) && near(editor.end, 7.0));
    }

    #[test]
    fn untouched_ends_stay_open() {
        let (mut editor, answered) = editor(Trim::default());
        editor.key(TrimKey::Right, false);
        editor.key(TrimKey::Enter, false);
        assert!(editor.is_done());
        let trim = answered.try_recv().unwrap().unwrap().unwrap();
        assert!(near(trim.start.unwrap(), 0.1));
        assert_eq!(trim.end, None);
    }

    #[test]
    fn opens_with_what_was_chosen_before() {
        let before = Trim {
            start: Some(2.0),
            end: Some(4.0),
            gain_db: 6.0,
        };
        let (mut editor, answered) = editor(before);
        editor.key(TrimKey::Enter, false);
        assert_eq!(answered.try_recv().unwrap(), Ok(Some(before)));
    }

    #[test]
    fn closing_is_cancelling() {
        let (mut editor, answered) = editor(Trim::default());
        editor.cancel();
        assert_eq!(answered.try_recv().unwrap(), Ok(None));
        assert!(editor.is_done());
    }

    #[test]
    fn zooming_keeps_the_moment_under_the_pointer() {
        let (mut editor, _) = editor(Trim::default());
        let wave = editor.layout().wave;
        let x = editor.x_of(7.0, wave);
        editor.pointer_moved(x, wave.y + 5.0);
        for _ in 0..8 {
            editor.scroll(-1.0, false);
            assert!(near(editor.time_at(x, wave), 7.0));
        }
        for _ in 0..60 {
            editor.scroll(-1.0, false);
        }
        assert!(near(editor.view.1 - editor.view.0, MIN_VIEW));
        for _ in 0..60 {
            editor.scroll(1.0, false);
        }
        assert_eq!(editor.view, (0.0, 10.0));
    }

    #[test]
    fn the_boost_is_easy_to_set_back_to_nothing() {
        let (mut editor, _) = editor(Trim::default());
        let track = editor.layout().boost;
        editor.pointer_down(track.x + track.w, track.y);
        editor.pointer_up(track.x + track.w, track.y);
        assert_eq!(editor.gain_db, MAX_BOOST_DB);
        editor.pointer_down(track.x + track.w * 0.51, track.y);
        editor.pointer_up(track.x + track.w * 0.51, track.y);
        assert_eq!(editor.gain_db, 0.0);
    }

    #[test]
    fn times_read_like_a_clock() {
        assert_eq!(clock(62.5, 2), "1:02.50");
        assert_eq!(clock(59.999, 1), "1:00.0");
        assert_eq!(clock(3.0, 0), "0:03");
    }
}
