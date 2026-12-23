//! Keeps the last stretch of a source in memory, so that a key can save what was just heard.
//!
//! Nothing recorded here reaches a disk until a key is pressed.

use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use libpulse_binding::callbacks::ListResult;
use libpulse_binding::context::{Context, State};
use libpulse_binding::def::BufferAttr;
use libpulse_binding::mainloop::standard::Mainloop;
use libpulse_binding::sample::{Format, Spec};
use libpulse_binding::stream::{FlagSet, PeekResult, State as StreamState, Stream};
use parking_lot::Mutex;

use super::decode::{Frame, RATE};
use crate::pulse;

/// Length of one peak of the live waveform.
const PEAK_FRAMES: usize = RATE as usize / 10;
/// Frames that arrive later than this after the ones before had silence in between, which some
/// sources leave out instead of sending it.
const GAP: Duration = Duration::from_millis(300);
const RETRY: Duration = Duration::from_secs(2);
/// How long a source is still recorded after its last key is gone, so that looking at another page
/// of the deck doesn't lose anything.
const LINGER: Duration = Duration::from_secs(120);

/// Whole samples as they come from the server. Half the memory of [`Frame`]s.
type Recorded = [i16; 2];

struct Ring {
    frames: VecDeque<Recorded>,
    capacity: usize,
    /// One per [`PEAK_FRAMES`], 0.0 to 1.0. The newest one is still growing.
    peaks: VecDeque<f32>,
    /// Frames ever recorded, which is what the peaks are aligned to.
    total: usize,
    last: Instant,
}

impl Ring {
    fn new(seconds: u32) -> Self {
        Self {
            frames: VecDeque::new(),
            capacity: seconds as usize * RATE as usize,
            peaks: VecDeque::new(),
            total: 0,
            last: Instant::now(),
        }
    }

    fn push(&mut self, frames: impl ExactSizeIterator<Item = Recorded>) {
        // Only the end matters of a pause longer than everything that is kept.
        let skip = frames.len().saturating_sub(self.capacity);
        self.total += skip / PEAK_FRAMES * PEAK_FRAMES;
        for frame in frames.skip(skip) {
            if self.total.is_multiple_of(PEAK_FRAMES) || self.peaks.is_empty() {
                self.peaks.push_back(0.0);
            }
            self.total += 1;
            let level = frame[0].unsigned_abs().max(frame[1].unsigned_abs()) as f32 / 32768.0;
            if let Some(peak) = self.peaks.back_mut() {
                *peak = peak.max(level);
            }
            self.frames.push_back(frame);
        }
        self.trim();
    }

    fn trim(&mut self) {
        let extra = self.frames.len().saturating_sub(self.capacity);
        self.frames.drain(..extra);
        let kept = self.frames.len().div_ceil(PEAK_FRAMES) + 1;
        self.peaks.drain(..self.peaks.len().saturating_sub(kept));
    }

    /// Fill a pause up to `now` with silence, where `arrived` frames of it are about to be added.
    fn fill_gap(&mut self, now: Instant, arrived: usize) {
        let since = now.saturating_duration_since(self.last);
        let is_gap = since > GAP && self.total > 0;
        if is_gap {
            let missing = (since.as_secs_f64() * RATE as f64) as usize;
            self.push(std::iter::repeat_n([0; 2], missing.saturating_sub(arrived)));
        }
        if is_gap || arrived > 0 {
            self.last = now;
        }
    }

    fn latest(&self, seconds: u32) -> Vec<Frame> {
        let count = (seconds as usize * RATE as usize).min(self.frames.len());
        let scaled = |sample: i16| sample as f32 / 32768.0;
        self.frames
            .range(self.frames.len() - count..)
            .map(|frame| frame.map(scaled))
            .collect()
    }
}

/// What a source looks like right now.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Live {
    /// The source is there and being recorded.
    pub recording: bool,
    pub label: Option<String>,
    /// The server's name of what is recorded, which says which one the default is.
    pub name: Option<String>,
    /// Seconds that could be saved right now.
    pub seconds: f32,
    /// Bars of the last while, the newest at the end. Fewer until there is enough to fill them.
    pub bars: Vec<f32>,
}

struct Shared {
    ring: Mutex<Ring>,
    source: Mutex<Option<(String, String)>>,
    recording: AtomicBool,
    stopped: AtomicBool,
}

struct Recorder {
    shared: Arc<Shared>,
    /// Since when no key needs it.
    unused: Option<Instant>,
}

impl Drop for Recorder {
    fn drop(&mut self) {
        self.shared.stopped.store(true, Ordering::Relaxed);
    }
}

/// The recordings that are running, by source. `None` is whatever the default output plays.
#[derive(Default)]
pub struct Recorders(Mutex<HashMap<Option<String>, Recorder>>);

impl Recorders {
    /// Record exactly these sources, each long enough for the key that wants the most.
    pub fn sync(&self, wanted: impl Iterator<Item = (Option<String>, u32)>) {
        let mut seconds: HashMap<Option<String>, u32> = HashMap::new();
        for (source, wants) in wanted {
            let longest = seconds.entry(source).or_default();
            *longest = (*longest).max(wants);
        }

        let mut recorders = self.0.lock();
        recorders.retain(|source, recorder| {
            if seconds.contains_key(source) {
                recorder.unused = None;
                return true;
            }
            recorder.unused.get_or_insert_with(Instant::now).elapsed() < LINGER
        });
        for (source, seconds) in seconds {
            let recorder = recorders.entry(source.clone()).or_insert_with(|| {
                let shared = Arc::new(Shared {
                    ring: Mutex::new(Ring::new(seconds)),
                    source: Mutex::new(None),
                    recording: AtomicBool::new(false),
                    stopped: AtomicBool::new(false),
                });
                let for_thread = shared.clone();
                std::thread::Builder::new()
                    .name("deckweaver-record".into())
                    .spawn(move || record(source.as_deref(), &for_thread))
                    .expect("Failed to spawn recorder thread");
                Recorder {
                    shared,
                    unused: None,
                }
            });
            let mut ring = recorder.shared.ring.lock();
            let capacity = seconds as usize * RATE as usize;
            if ring.capacity != capacity {
                ring.capacity = capacity;
                ring.trim();
                ring.frames.shrink_to_fit();
            }
        }
    }

    pub fn stop(&self) {
        self.0.lock().clear();
    }

    pub fn live(&self, source: &Option<String>, seconds: u32, bars: usize) -> Live {
        let recorders = self.0.lock();
        let Some(recorder) = recorders.get(source) else {
            return Live::default();
        };
        let shared = &recorder.shared;
        let recording = shared.recording.load(Ordering::Relaxed);
        let named = shared.source.lock().clone();
        let mut ring = shared.ring.lock();
        if recording {
            ring.fill_gap(Instant::now(), 0);
        }
        let recorded = ring.frames.len() as f32 / RATE as f32;
        Live {
            recording,
            name: named.as_ref().map(|(name, _)| name.clone()),
            label: named.map(|(_, label)| label),
            seconds: recorded.min(seconds as f32),
            bars: scrolling_bars(&ring.peaks, ring.total, seconds, bars),
        }
    }

    /// The last `seconds` of a source, and what it is called.
    pub fn latest(&self, source: &Option<String>, seconds: u32) -> Option<(Vec<Frame>, String)> {
        let recorders = self.0.lock();
        let shared = recorders.get(source)?.shared.clone();
        drop(recorders);
        let (_, label) = shared.source.lock().clone()?;
        let mut ring = shared.ring.lock();
        if shared.recording.load(Ordering::Relaxed) {
            ring.fill_gap(Instant::now(), 0);
        }
        let frames = ring.latest(seconds);
        (!frames.is_empty()).then_some((frames, label))
    }
}

/// Peaks reduced to `count` bars that move on as a whole, each always covering the same moments.
/// Bars cut at other moments every time would flicker instead.
fn scrolling_bars(peaks: &VecDeque<f32>, total: usize, seconds: u32, count: usize) -> Vec<f32> {
    let per_bar = (seconds as usize * 10 / count.max(1)).max(1);
    let newest = total.saturating_sub(1) / PEAK_FRAMES;
    let first = (newest + 1).saturating_sub(peaks.len());
    let mut bars: Vec<f32> = Vec::with_capacity(count + 1);
    let mut current = usize::MAX;
    for (i, &peak) in peaks.iter().enumerate() {
        let bar = (first + i) / per_bar;
        if bar != current {
            current = bar;
            bars.push(0.0);
        }
        if let Some(last) = bars.last_mut() {
            *last = last.max(peak);
        }
    }
    bars.drain(..bars.len().saturating_sub(count));
    bars
}

fn record(source: Option<&str>, shared: &Shared) {
    let stopped = || shared.stopped.load(Ordering::Relaxed);
    while !stopped() {
        if let Some((mut mainloop, mut context)) = pulse::connect("DeckWeaver recorder") {
            while !stopped() && context.get_state() == State::Ready {
                session(source, shared, &mut mainloop, &mut context);
                shared.recording.store(false, Ordering::Relaxed);
                let retry = Instant::now() + RETRY;
                while !stopped() && Instant::now() < retry {
                    if !pulse::wait(&mut mainloop, Duration::from_millis(100)) {
                        break;
                    }
                }
            }
        }
        let retry = Instant::now() + RETRY;
        while !stopped() && Instant::now() < retry {
            std::thread::sleep(Duration::from_millis(100));
        }
    }
}

/// Record until the source is gone, or for the default until it is another one.
fn session(source: Option<&str>, shared: &Shared, mainloop: &mut Mainloop, context: &mut Context) {
    let Some((name, label)) = find_source(source, mainloop, context) else {
        return;
    };
    // "Built-in Audio Analog Stereo" says less than what it is recorded for.
    let is_channel = name.starts_with("pipeweaver_");
    let label = if source.is_none() && !is_channel {
        DEFAULT_LABEL.to_string()
    } else {
        label
    };
    let spec = Spec {
        format: Format::S16NE,
        rate: RATE,
        channels: 2,
    };
    let attr = BufferAttr {
        maxlength: u32::MAX,
        tlength: u32::MAX,
        prebuf: u32::MAX,
        minreq: u32::MAX,
        fragsize: (RATE / 20) * spec.frame_size() as u32,
    };
    let Some(mut stream) = Stream::new(context, "Clip recorder", &spec, None) else {
        return;
    };
    let flags = FlagSet::ADJUST_LATENCY | FlagSet::DONT_MOVE | FlagSet::DONT_INHIBIT_AUTO_SUSPEND;
    if stream
        .connect_record(Some(&name), Some(&attr), flags)
        .is_err()
    {
        return;
    }
    *shared.source.lock() = Some((name.clone(), label));

    let mut checked = Instant::now();
    while !shared.stopped.load(Ordering::Relaxed) {
        if !pulse::wait(mainloop, Duration::from_millis(100)) || context.get_state() != State::Ready
        {
            return;
        }
        match stream.get_state() {
            StreamState::Ready => shared.recording.store(true, Ordering::Relaxed),
            StreamState::Failed | StreamState::Terminated => return,
            _ => continue,
        }
        loop {
            let arrived = match stream.peek() {
                Ok(PeekResult::Data(bytes)) => {
                    let frames = bytes.as_chunks::<4>().0;
                    let mut ring = shared.ring.lock();
                    ring.fill_gap(Instant::now(), frames.len());
                    ring.push(frames.iter().map(|b| {
                        [
                            i16::from_ne_bytes([b[0], b[1]]),
                            i16::from_ne_bytes([b[2], b[3]]),
                        ]
                    }));
                    true
                }
                // Left to `fill_gap`.
                Ok(PeekResult::Hole(_)) => true,
                Ok(PeekResult::Empty) | Err(_) => false,
            };
            if !arrived {
                break;
            }
            let _ = stream.discard();
        }
        if source.is_none() && checked.elapsed() > RETRY {
            checked = Instant::now();
            let default = default_monitor(mainloop, context);
            if default.is_some_and(|default| default != name) {
                return;
            }
        }
    }
}

/// What the default output is called, unless it is a PipeWeaver channel.
const DEFAULT_LABEL: &str = "Desktop";

/// Name and label of the source to record, if it is there. Asked for first, because connecting to
/// one that isn't there may silently record another one.
fn find_source(
    source: Option<&str>,
    mainloop: &mut Mainloop,
    context: &Context,
) -> Option<(String, String)> {
    let name = match source {
        Some(name) => name.to_string(),
        None => default_monitor(mainloop, context)?,
    };
    let found = Rc::new(RefCell::new(Answer::Waiting));
    let answer = found.clone();
    context
        .introspect()
        .get_source_info_by_name(&name, move |result| {
            let mut answer = answer.borrow_mut();
            match result {
                ListResult::Item(info) => {
                    let name = info.name.as_deref().unwrap_or_default();
                    let label = pulse::source_label(name, info.description.as_deref());
                    *answer = Answer::Is((name.to_string(), label));
                }
                ListResult::End | ListResult::Error => {
                    if matches!(*answer, Answer::Waiting) {
                        *answer = Answer::Nothing;
                    }
                }
            }
        });
    ask(&found, mainloop)
}

/// The source that records what the default output plays.
fn default_monitor(mainloop: &mut Mainloop, context: &Context) -> Option<String> {
    let found = Rc::new(RefCell::new(Answer::Waiting));
    let answer = found.clone();
    context.introspect().get_server_info(move |info| {
        *answer.borrow_mut() = match info.default_sink_name.as_deref() {
            Some(sink) => Answer::Is(format!("{sink}.monitor")),
            None => Answer::Nothing,
        };
    });
    ask(&found, mainloop)
}

enum Answer<T> {
    Waiting,
    Nothing,
    Is(T),
}

/// Wait a moment for the server to answer.
fn ask<T>(answer: &RefCell<Answer<T>>, mainloop: &mut Mainloop) -> Option<T> {
    let deadline = Instant::now() + Duration::from_secs(2);
    while Instant::now() < deadline && pulse::wait(mainloop, Duration::from_millis(20)) {
        match answer.replace(Answer::Waiting) {
            Answer::Is(value) => return Some(value),
            Answer::Nothing => return None,
            Answer::Waiting => {}
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(level: i16, count: usize) -> std::iter::RepeatN<Recorded> {
        std::iter::repeat_n([level, -level], count)
    }

    #[test]
    fn only_the_last_stretch_is_kept() {
        let mut ring = Ring::new(2);
        ring.push(tone(1000, RATE as usize * 3));
        ring.push(tone(16384, RATE as usize));
        assert_eq!(ring.frames.len(), RATE as usize * 2);
        let latest = ring.latest(1);
        assert_eq!(latest.len(), RATE as usize);
        assert_eq!(
            (latest[0], latest[RATE as usize - 1]),
            ([0.5, -0.5], [0.5, -0.5])
        );
        assert!(
            ring.latest(9).len() == RATE as usize * 2,
            "no more than there is"
        );
    }

    #[test]
    fn a_pause_is_silence() {
        let start = Instant::now();
        let mut ring = Ring::new(10);
        ring.fill_gap(start, 4800);
        ring.push(tone(16384, 4800));
        // Arriving on time adds nothing.
        ring.fill_gap(start + Duration::from_millis(100), 4800);
        ring.push(tone(16384, 4800));
        assert_eq!(ring.frames.len(), 9600);
        ring.fill_gap(start + Duration::from_millis(2100), 4800);
        ring.push(tone(16384, 4800));
        assert_eq!(ring.frames.len(), 9600 + 2 * RATE as usize);
        assert_eq!(ring.frames[9600 + 100], [0, 0]);
        // Far longer than everything that is kept.
        ring.fill_gap(start + Duration::from_secs(100_000), 0);
        assert_eq!(ring.frames.len(), 10 * RATE as usize);
        assert!(ring.latest(10).iter().all(|frame| *frame == [0.0; 2]));
        assert!(ring.peaks.len() <= 102);
    }

    /// The picture of a stretch that is over must not change while new sound comes in.
    #[test]
    fn bars_scroll_without_changing() {
        let mut ring = Ring::new(30);
        let level = |i: usize| ((i * 7919) % 30_000) as i16;
        for i in 0..600 {
            ring.push(tone(level(i), PEAK_FRAMES));
        }
        let bars = |ring: &Ring| scrolling_bars(&ring.peaks, ring.total, 30, 23);
        let before = bars(&ring);
        assert_eq!(before.len(), 23);
        // One bar is 13 peaks.
        for i in 600..613 {
            ring.push(tone(level(i), PEAK_FRAMES));
        }
        let after = bars(&ring);
        assert_eq!(before[2..22], after[1..21]);
    }
}
