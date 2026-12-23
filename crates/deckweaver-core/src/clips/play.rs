//! Plays sounds.
//!
//! Every sound has a thread, a decoder and a connection of its own, so none of them ever waits for
//! another one, and starting one takes a few milliseconds.

use std::cell::Cell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::{Duration, Instant};

use libpulse_binding::context::State;
use libpulse_binding::def::BufferAttr;
use libpulse_binding::sample::{Format, Spec};
use libpulse_binding::stream::{FlagSet, SeekMode, State as StreamState, Stream};
use parking_lot::Mutex;

use super::decode::{Frame, Reader, Sound, gain_factor};
use crate::pulse;

/// Sound handed to the server ahead of time: how late a stop is, and how long a hiccup may last.
const BUFFERED: Duration = Duration::from_millis(80);
const TICK: Duration = Duration::from_millis(15);
/// Sounds playing at once. Hammering a key that overlaps must not end in hundreds.
const MAX_VOICES: usize = 24;
/// A looped sound up to this long is kept in memory, so that it repeats without a gap.
const LOOP_MEMORY_SECONDS: usize = 60;

#[derive(Debug, Clone)]
pub struct Request {
    pub sound: Sound,
    pub start: Option<f32>,
    pub end: Option<f32>,
    pub gain_db: f32,
    pub looped: bool,
    /// The server's name of the device to play into, or its default.
    pub output: Option<String>,
}

/// A sound that is playing.
#[derive(Debug)]
pub struct Voice {
    /// The action it belongs to.
    owner: String,
    pub path: Option<PathBuf>,
    pub looped: bool,
    stopped: AtomicBool,
    position_ms: AtomicU32,
}

impl Voice {
    /// Seconds of the sound heard so far, counted from the start of its chosen part.
    pub fn position(&self) -> f32 {
        self.position_ms.load(Ordering::Relaxed) as f32 / 1000.0
    }
}

#[derive(Default)]
pub struct Player {
    voices: Arc<Mutex<Vec<Arc<Voice>>>>,
}

impl Player {
    /// Start a sound. `failed` is called, on another thread, if it can't be played.
    pub fn play(&self, owner: &str, request: Request, failed: impl FnOnce() + Send + 'static) {
        let voice = Arc::new(Voice {
            owner: owner.to_string(),
            path: match &request.sound {
                Sound::File(path) => Some(path.clone()),
                Sound::Frames(_) => None,
            },
            looped: request.looped,
            stopped: AtomicBool::new(false),
            position_ms: AtomicU32::new(0),
        });
        {
            let mut voices = self.voices.lock();
            if voices.len() >= MAX_VOICES {
                voices.remove(0).stopped.store(true, Ordering::Relaxed);
            }
            voices.push(voice.clone());
        }
        let voices = self.voices.clone();
        std::thread::spawn(move || {
            let result = run(&voice, &request);
            voices.lock().retain(|other| !Arc::ptr_eq(other, &voice));
            if let Err(error) = result {
                tracing::warn!("Can't play {error}");
                failed();
            }
        });
    }

    /// Stop everything an action plays. False if it played nothing.
    pub fn stop(&self, owner: &str) -> bool {
        let mut voices = self.voices.lock();
        let before = voices.len();
        voices.retain(|voice| {
            let ends = voice.owner == owner;
            if ends {
                voice.stopped.store(true, Ordering::Relaxed);
            }
            !ends
        });
        voices.len() != before
    }

    pub fn stop_all(&self) {
        for voice in self.voices.lock().drain(..) {
            voice.stopped.store(true, Ordering::Relaxed);
        }
    }

    /// The sound an action started last, if it still plays.
    pub fn current(&self, owner: &str) -> Option<Arc<Voice>> {
        let voices = self.voices.lock();
        voices
            .iter()
            .rev()
            .find(|voice| voice.owner == owner)
            .cloned()
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        self.stop_all();
    }
}

fn run(voice: &Voice, request: &Request) -> Result<(), String> {
    let mut source = Source::open(request)?;
    let rate = source.reader.rate();
    let (mut mainloop, mut context) =
        pulse::connect("DeckWeaver").ok_or("without a sound server")?;

    let spec = Spec {
        format: Format::FLOAT32NE,
        rate,
        channels: 2,
    };
    if !spec.is_valid() {
        return Err(format!("sound at {rate} Hz"));
    }
    let frame_size = spec.frame_size();
    let bytes = |time: Duration| (rate as f32 * time.as_secs_f32()) as u32 * frame_size as u32;
    let buffered = bytes(BUFFERED);
    let attr = BufferAttr {
        maxlength: u32::MAX,
        tlength: buffered,
        prebuf: u32::MAX,
        minreq: u32::MAX,
        fragsize: u32::MAX,
    };
    let mut stream = Stream::new(&mut context, "Sound", &spec, None).ok_or("a stream")?;
    let output = request.output.as_deref().filter(|name| !name.is_empty());
    stream
        .connect_playback(
            output,
            Some(&attr),
            FlagSet::ADJUST_LATENCY | FlagSet::INTERPOLATE_TIMING | FlagSet::AUTO_TIMING_UPDATE,
            None,
            None,
        )
        .map_err(|e| format!("into {output:?}: {e}"))?;

    let mut data = Vec::new();
    // The end of the sound was handed over at this time, with the server's buffer still to go.
    let mut finished: Option<Instant> = None;
    let mut drained = None;
    while !voice.stopped.load(Ordering::Relaxed) {
        if !pulse::wait(&mut mainloop, TICK) || context.get_state() != State::Ready {
            return Err("on, the sound server is gone".into());
        }
        match stream.get_state() {
            StreamState::Ready => {}
            StreamState::Failed | StreamState::Terminated => {
                return Err(format!("into {output:?}: {}", context.errno()));
            }
            _ => continue,
        }

        if let Ok(Some(time)) = stream.get_time() {
            let mut played = time.0 as f32 / 1e6;
            if voice.looped
                && let Some(length) = source.length
            {
                played %= length as f32 / rate as f32;
            }
            voice
                .position_ms
                .store((played * 1000.0) as u32, Ordering::Relaxed);
        }

        if let Some(since) = finished {
            let done = drained
                .as_ref()
                .is_none_or(|drain: &Rc<Cell<bool>>| drain.get());
            // A device that is asleep never says that it is done.
            if done || since.elapsed() > BUFFERED + Duration::from_secs(2) {
                return Ok(());
            }
            continue;
        }

        let room = stream.writable_size().unwrap_or(0) / frame_size;
        if room == 0 {
            continue;
        }
        data.clear();
        let more = source.fill(room, &mut data);
        if !data.is_empty() {
            stream
                .write_copy(&data, 0, SeekMode::Relative)
                .map_err(|e| format!("on: {e}"))?;
        }
        if !more {
            finished = Some(Instant::now());
            let done = Rc::new(Cell::new(false));
            let set = done.clone();
            stream.drain(Some(Box::new(move |_| set.set(true))));
            drained = Some(done);
        }
    }
    Ok(())
}

/// The chosen part of a sound, louder or quieter, once or over and over.
struct Source<'a> {
    request: &'a Request,
    reader: Reader,
    /// Decoded and not yet handed out.
    ready: std::collections::VecDeque<Frame>,
    /// Frames of the current round that were decoded.
    decoded: usize,
    /// Frames of one round, once that is known.
    length: Option<usize>,
    /// One round of a looped sound, as long as it is short enough.
    memory: Option<Vec<Frame>>,
    factor: f32,
}

impl<'a> Source<'a> {
    fn open(request: &'a Request) -> Result<Self, String> {
        Ok(Self {
            request,
            reader: Self::reader(request)?,
            ready: Default::default(),
            decoded: 0,
            length: None,
            memory: request.looped.then(Vec::new),
            factor: gain_factor(request.gain_db),
        })
    }

    fn reader(request: &Request) -> Result<Reader, String> {
        let mut reader = Reader::open(&request.sound)?;
        if let Some(start) = request.start.filter(|start| *start > 0.0) {
            reader.skip(start);
        }
        Ok(reader)
    }

    /// Append `count` frames to `data` as the server wants them. False when that was the end.
    fn fill(&mut self, count: usize, data: &mut Vec<u8>) -> bool {
        while self.ready.len() < count && self.decode() {}
        let more = self.ready.len() >= count;
        for frame in self.ready.drain(..count.min(self.ready.len())) {
            for sample in frame {
                let sample = (sample * self.factor).clamp(-1.0, 1.0);
                data.extend_from_slice(&sample.to_ne_bytes());
            }
        }
        more
    }

    fn decode(&mut self) -> bool {
        let rate = self.reader.rate() as f32;
        let start = self.request.start.unwrap_or(0.0).max(0.0);
        // An end before the start is no end.
        let limit = self.request.end.filter(|end| *end > start);
        let limit = limit.map_or(usize::MAX, |end| ((end - start) * rate) as usize);

        let mut piece = Vec::new();
        if self.decoded < limit && self.reader.next(&mut piece) {
            piece.truncate(limit - self.decoded);
            self.decoded += piece.len();
            if let Some(memory) = &mut self.memory {
                memory.extend_from_slice(&piece);
                if memory.len() > LOOP_MEMORY_SECONDS * rate as usize {
                    self.memory = None;
                }
            }
            self.ready.extend(piece);
            return true;
        }

        // Nothing at all in the chosen part, so going round again would never end.
        if !self.request.looped || self.decoded == 0 {
            return false;
        }
        self.length = Some(self.decoded);
        match &self.memory {
            Some(memory) => self.ready.extend(memory),
            None => match Self::reader(self.request) {
                Ok(reader) => (self.reader, self.decoded) = (reader, 0),
                Err(_) => return false,
            },
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clips::decode::RATE;

    fn request(frames: usize) -> Request {
        let frames = (0..frames).map(|i| [i as f32 / 1e6; 2]).collect();
        Request {
            sound: Sound::Frames(Arc::new(frames)),
            start: None,
            end: None,
            gain_db: 0.0,
            looped: false,
            output: None,
        }
    }

    /// The left channel, back as frame numbers.
    fn numbers(data: &[u8]) -> Vec<u32> {
        let left = data.as_chunks::<8>().0.iter();
        left.map(|b| (f32::from_ne_bytes([b[0], b[1], b[2], b[3]]) * 1e6).round() as u32)
            .collect()
    }

    #[test]
    fn only_the_chosen_part_plays() {
        let request = Request {
            start: Some(1000.0 / RATE as f32),
            end: Some(4000.0 / RATE as f32),
            ..request(48_000)
        };
        let mut source = Source::open(&request).unwrap();
        let mut data = Vec::new();
        assert!(source.fill(2000, &mut data));
        assert!(!source.fill(2000, &mut data));
        let played = numbers(&data);
        assert!(played.len().abs_diff(3000) <= 1, "{}", played.len());
        assert!(played[0].abs_diff(1000) <= 1);
        assert!(played.windows(2).all(|pair| pair[1] == pair[0] + 1));
    }

    #[test]
    fn a_loop_repeats_without_a_gap() {
        let request = Request {
            looped: true,
            ..request(3000)
        };
        let mut source = Source::open(&request).unwrap();
        let mut data = Vec::new();
        assert!(source.fill(7500, &mut data));
        let expected: Vec<u32> = (0..7500).map(|i| i % 3000).collect();
        assert_eq!(numbers(&data), expected);
        assert_eq!(source.length, Some(3000));
    }

    #[test]
    fn an_empty_loop_ends() {
        let request = Request {
            looped: true,
            start: Some(9.0),
            ..request(3000)
        };
        let mut source = Source::open(&request).unwrap();
        assert!(!source.fill(100, &mut Vec::new()));
    }

    #[test]
    fn a_boost_never_goes_beyond_full_scale() {
        let request = Request {
            sound: Sound::Frames(Arc::new(vec![[0.5, -0.5]; 10])),
            gain_db: 20.0,
            ..request(0)
        };
        let mut data = Vec::new();
        Source::open(&request).unwrap().fill(1, &mut data);
        assert_eq!(data[..4], 1.0f32.to_ne_bytes());
        assert_eq!(data[4..], (-1.0f32).to_ne_bytes());
    }
}
