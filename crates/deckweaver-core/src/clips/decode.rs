//! Reads any audio file as stereo samples.
//!
//! Symphonia decodes the common formats in-process. What it can't read (Opus, mostly) goes through
//! ffmpeg where that is installed.

use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;

use symphonia::core::codecs::audio::{AudioDecoder, AudioDecoderOptions};
use symphonia::core::errors::Error;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatReader, SeekMode, SeekTo, TrackType};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::units::Time;

/// One moment of stereo sound, left and right, -1.0 to 1.0.
pub type Frame = [f32; 2];

/// Rate of everything DeckWeaver records, and of what ffmpeg is asked for.
pub const RATE: u32 = 48_000;

/// File name endings that are offered as sounds.
pub const EXTENSIONS: [&str; 10] = [
    "wav", "mp3", "flac", "ogg", "oga", "opus", "m4a", "aac", "aif", "aiff",
];

/// Where a sound comes from.
#[derive(Debug, Clone)]
pub enum Sound {
    File(PathBuf),
    /// Already in memory, at [`RATE`].
    Frames(Arc<Vec<Frame>>),
}

/// Hands out a sound piece by piece.
pub struct Reader {
    rate: u32,
    input: Input,
    /// Read while finding out whether the file can be read, and still to be handed out.
    pending: Vec<Frame>,
}

enum Input {
    Symphonia {
        format: Box<dyn FormatReader>,
        decoder: Box<dyn AudioDecoder>,
        track: u32,
        samples: Vec<f32>,
    },
    Ffmpeg(Child),
    Frames {
        frames: Arc<Vec<Frame>>,
        at: usize,
    },
}

impl Reader {
    pub fn open(sound: &Sound) -> Result<Self, String> {
        let path = match sound {
            Sound::Frames(frames) => {
                let frames = frames.clone();
                return Ok(Self::new(RATE, Input::Frames { frames, at: 0 }));
            }
            Sound::File(path) => path,
        };
        Self::open_with(path, open_symphonia)
            .or_else(|error| Self::open_with(path, open_ffmpeg).map_err(|_| error))
            .map_err(|error| format!("{}: {error}", path.display()))
    }

    fn new(rate: u32, input: Input) -> Self {
        Self {
            rate,
            input,
            pending: Vec::new(),
        }
    }

    /// Only actual sound proves that a decoder can read the file, so the first piece is read here.
    fn open_with(
        path: &Path,
        open: fn(&Path) -> Result<(u32, Input), String>,
    ) -> Result<Self, String> {
        let (rate, input) = open(path)?;
        let mut reader = Self::new(rate, input);
        let mut first = Vec::new();
        if !reader.next(&mut first) {
            return Err("no sound in the file".into());
        }
        reader.pending = first;
        Ok(reader)
    }

    pub fn rate(&self) -> u32 {
        self.rate
    }

    /// Leave out the first `seconds`. Only for a reader nothing was read from yet.
    pub fn skip(&mut self, seconds: f32) {
        let rate = self.rate as f32;
        let mut frames = (seconds * rate) as usize;
        // Jumping there is only worth it, and only exact enough, for a longer way.
        if let Input::Symphonia {
            format,
            decoder,
            track,
            ..
        } = &mut self.input
            && seconds > 5.0
            && let Some(time) = Time::try_from_secs_f64(seconds as f64)
        {
            let track_id = Some(*track);
            if let Ok(found) = format.seek(SeekMode::Accurate, SeekTo::Time { time, track_id }) {
                decoder.reset();
                self.pending.clear();
                let time_base = format
                    .tracks()
                    .iter()
                    .find(|t| t.id == *track)
                    .and_then(|t| t.time_base);
                let at = time_base.and_then(|base| base.calc_time(found.actual_ts));
                let at = at.map_or(seconds, |at| at.as_secs_f64() as f32);
                frames = ((seconds - at).max(0.0) * rate) as usize;
            }
        }
        let mut piece = Vec::new();
        while frames > 0 && self.next(&mut piece) {
            let rest = piece.split_off(frames.min(piece.len()));
            frames -= piece.len();
            piece.clear();
            self.pending = rest;
        }
    }

    /// Append the next piece to `out`. False at the end.
    pub fn next(&mut self, out: &mut Vec<Frame>) -> bool {
        if !self.pending.is_empty() {
            out.append(&mut self.pending);
            return true;
        }
        match &mut self.input {
            Input::Frames { frames, at } => {
                let piece = &frames[*at..frames.len().min(*at + PIECE)];
                *at += piece.len();
                out.extend_from_slice(piece);
                !piece.is_empty()
            }
            Input::Ffmpeg(child) => {
                let Some(stdout) = child.stdout.as_mut() else {
                    return false;
                };
                let mut bytes = Vec::with_capacity(PIECE * 8);
                let read = stdout.take(PIECE as u64 * 8).read_to_end(&mut bytes);
                out.extend(bytes.as_chunks::<8>().0.iter().map(|b| {
                    [
                        f32::from_ne_bytes([b[0], b[1], b[2], b[3]]),
                        f32::from_ne_bytes([b[4], b[5], b[6], b[7]]),
                    ]
                }));
                read.is_ok() && bytes.len() >= 8
            }
            Input::Symphonia {
                format,
                decoder,
                track,
                samples,
            } => loop {
                let packet = match format.next_packet() {
                    Ok(Some(packet)) if packet.track_id == *track => packet,
                    Ok(Some(_)) => continue,
                    // A file cut short is played as far as it goes.
                    Ok(None) | Err(_) => return false,
                };
                match decoder.decode(&packet) {
                    Ok(buffer) => {
                        let channels = buffer.spec().channels().count();
                        if channels == 0 || buffer.frames() == 0 {
                            continue;
                        }
                        samples.clear();
                        buffer.copy_to_vec_interleaved(samples);
                        out.extend(samples.chunks_exact(channels).map(to_stereo));
                        return true;
                    }
                    // One damaged packet is skipped, like every player does.
                    Err(Error::DecodeError(_) | Error::IoError(_)) => {}
                    Err(_) => return false,
                }
            },
        }
    }
}

impl Drop for Reader {
    fn drop(&mut self) {
        if let Input::Ffmpeg(child) = &mut self.input {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

/// Frames handed out at once by the sources that don't have pieces of their own.
const PIECE: usize = 2048;

/// Mono goes to both sides. Of surround sound only the front is kept, with the centre, where the
/// voices are, mixed in.
fn to_stereo(samples: &[f32]) -> Frame {
    match *samples {
        [mono] => [mono, mono],
        [left, right, center, ..] => [left + center * 0.7, right + center * 0.7],
        [left, right] => [left, right],
        [] => [0.0, 0.0],
    }
}

fn open_symphonia(path: &Path) -> Result<(u32, Input), String> {
    let file = File::open(path).map_err(|e| e.to_string())?;
    let mut hint = Hint::new();
    if let Some(extension) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(extension);
    }
    let stream = MediaSourceStream::new(Box::new(file), Default::default());
    let format = symphonia::default::get_probe()
        .probe(&hint, stream, Default::default(), Default::default())
        .map_err(|e| e.to_string())?;
    let track = format
        .default_track(TrackType::Audio)
        .ok_or("no audio in the file")?;
    let params = track
        .codec_params
        .as_ref()
        .and_then(|params| params.audio())
        .ok_or("unknown codec")?;
    let rate = params.sample_rate.ok_or("unknown sample rate")?;
    let decoder = symphonia::default::get_codecs()
        .make_audio_decoder(params, &AudioDecoderOptions::default())
        .map_err(|e| e.to_string())?;
    let input = Input::Symphonia {
        track: track.id,
        format,
        decoder,
        samples: Vec::new(),
    };
    Ok((rate, input))
}

fn open_ffmpeg(path: &Path) -> Result<(u32, Input), String> {
    // Absolute, because a file called "-x.opus" is not an option.
    let path = std::path::absolute(path).map_err(|e| e.to_string())?;
    let child = Command::new("ffmpeg")
        .args(["-v", "error", "-nostdin", "-i"])
        .arg(path)
        .args(["-vn", "-f", "f32le", "-ac", "2", "-ar"])
        .arg(RATE.to_string())
        .arg("-")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    Ok((RATE, Input::Ffmpeg(child)))
}

/// A whole sound in memory, with its rate.
#[cfg(test)]
pub fn read_all(sound: &Sound) -> Result<(u32, Vec<Frame>), String> {
    let mut reader = Reader::open(sound)?;
    let mut frames = Vec::new();
    while reader.next(&mut frames) {}
    Ok((reader.rate(), frames))
}

/// How loud a sound is, moment by moment.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Peaks {
    pub seconds: f32,
    pub per_second: usize,
    /// 0.0 to 1.0, or above where the sound itself is.
    pub values: Vec<f32>,
}

impl Peaks {
    pub fn of(sound: &Sound, per_second: usize) -> Result<Self, String> {
        let mut reader = Reader::open(sound)?;
        let rate = reader.rate() as usize;
        let (mut values, mut peak, mut frames) = (Vec::new(), 0.0f32, 0usize);
        let mut piece = Vec::new();
        while reader.next(&mut piece) {
            for frame in piece.drain(..) {
                // Counted from the start each time, so that odd rates don't add up to an error.
                if frames * per_second / rate > values.len() {
                    values.push(std::mem::take(&mut peak));
                }
                peak = peak.max(loudness(frame));
                frames += 1;
            }
        }
        values.push(peak);
        Ok(Self {
            seconds: frames as f32 / rate as f32,
            per_second,
            values,
        })
    }

    /// The highest from `from` to `to` seconds.
    pub fn highest(&self, from: f32, to: f32) -> f32 {
        let at = |seconds: f32| (seconds.max(0.0) * self.per_second as f32) as usize;
        let to = (at(to) + 1).min(self.values.len());
        self.values[at(from).min(to)..to]
            .iter()
            .copied()
            .fold(0.0, f32::max)
    }
}

/// How loud a sound is over its length, reduced to what a key can show.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Overview {
    pub seconds: f32,
    /// Peak per slice, 0.0 to 1.0.
    pub peaks: Vec<f32>,
}

/// Slices an [`Overview`] is reduced to, more than any key or dial has bars.
const OVERVIEW_PEAKS: usize = 180;

impl Overview {
    pub fn of(sound: &Sound) -> Result<Self, String> {
        let Peaks {
            seconds, values, ..
        } = Peaks::of(sound, 100)?;
        let count = OVERVIEW_PEAKS.min(values.len());
        Ok(Self {
            seconds,
            peaks: resample_peaks(&values, count),
        })
    }

    /// The part from `start` to `end` seconds.
    pub fn part(&self, start: Option<f32>, end: Option<f32>) -> Self {
        let (start, end) = range(start, end, self.seconds);
        if (start, end) == (0.0, self.seconds) || self.seconds <= 0.0 {
            return self.clone();
        }
        let at = |seconds: f32| (seconds / self.seconds * self.peaks.len() as f32) as usize;
        let last = at(end).clamp(0, self.peaks.len());
        Self {
            seconds: end - start,
            peaks: self.peaks[at(start).min(last)..last].to_vec(),
        }
    }
}

/// The chosen part of a sound, kept inside it. All of it when the choice makes no sense.
pub fn range(start: Option<f32>, end: Option<f32>, seconds: f32) -> (f32, f32) {
    let start = start.unwrap_or(0.0).clamp(0.0, seconds);
    let end = end.unwrap_or(seconds).clamp(0.0, seconds);
    if end > start {
        (start, end)
    } else {
        (0.0, seconds)
    }
}

pub fn loudness([left, right]: Frame) -> f32 {
    left.abs().max(right.abs())
}

/// Fit peaks to `count` bars, each as high as the highest it covers.
pub fn resample_peaks(peaks: &[f32], count: usize) -> Vec<f32> {
    (0..count)
        .map(|i| {
            let from = i * peaks.len() / count;
            let to = ((i + 1) * peaks.len() / count).max(from + 1);
            peaks[from..to.min(peaks.len())]
                .iter()
                .copied()
                .fold(0.0, f32::max)
        })
        .collect()
}

/// Factor for a boost in dB.
pub fn gain_factor(db: f32) -> f32 {
    if db.is_finite() {
        10f32.powf(db.clamp(-super::MAX_BOOST_DB, super::MAX_BOOST_DB) / 20.0)
    } else {
        1.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_range_that_makes_no_sense_is_the_whole_sound() {
        assert_eq!(range(None, None, 4.0), (0.0, 4.0));
        assert_eq!(range(Some(1.0), Some(3.0), 4.0), (1.0, 3.0));
        assert_eq!(range(Some(1.0), Some(9.0), 4.0), (1.0, 4.0));
        assert_eq!(range(Some(3.0), Some(1.0), 4.0), (0.0, 4.0));
        assert_eq!(range(Some(9.0), None, 4.0), (0.0, 4.0));
    }

    #[test]
    fn peaks_keep_the_loudest_moment() {
        let mut peaks = vec![0.1; 100];
        peaks[57] = 1.0;
        for count in [1, 7, 23, 100] {
            let bars = resample_peaks(&peaks, count);
            assert_eq!(bars.len(), count);
            assert_eq!(bars.iter().filter(|&&p| p == 1.0).count(), 1, "{count}");
        }
        // More bars than there is anything to show in them.
        assert_eq!(resample_peaks(&[0.5], 3), [0.5, 0.5, 0.5]);
    }

    #[test]
    fn skipping_goes_to_the_exact_frame() {
        let frames: Vec<Frame> = (0..20_000).map(|i| [i as f32; 2]).collect();
        let mut reader = Reader::open(&Sound::Frames(Arc::new(frames))).unwrap();
        reader.skip(5000.0 / RATE as f32);
        let mut out = Vec::new();
        while reader.next(&mut out) {}
        assert_eq!((out[0][0], out.len()), (5000.0, 15_000));
    }

    #[test]
    fn an_overview_knows_length_and_shape() {
        // One second: silence, then half a second at half volume.
        let mut frames = vec![[0.0; 2]; RATE as usize / 2];
        frames.extend(vec![[0.5, -0.25]; RATE as usize / 2]);
        let overview = Overview::of(&Sound::Frames(Arc::new(frames))).unwrap();
        assert_eq!(overview.seconds, 1.0);
        assert_eq!(overview.peaks.len(), 100);
        assert_eq!((overview.peaks[10], overview.peaks[90]), (0.0, 0.5));
        let second_half = overview.part(Some(0.5), None);
        assert_eq!(second_half.seconds, 0.5);
        assert_eq!(second_half.peaks.len(), 50);
        assert!(second_half.peaks.iter().all(|&p| p == 0.5));
    }

    #[test]
    fn boosts_are_decibels_within_limits() {
        assert_eq!(gain_factor(0.0), 1.0);
        assert!((gain_factor(20.0) - 10.0).abs() < 1e-4);
        assert_eq!(gain_factor(400.0), gain_factor(30.0));
        assert_eq!(gain_factor(f32::NAN), 1.0);
    }

    #[test]
    fn a_file_that_is_no_sound_is_an_error() {
        let path = std::env::temp_dir().join(format!("deckweaver-noise-{}", std::process::id()));
        std::fs::write(&path, b"not a sound").unwrap();
        assert!(Reader::open(&Sound::File(path.clone())).is_err());
        std::fs::remove_file(&path).unwrap();
        assert!(Reader::open(&Sound::File(path)).is_err());
    }
}
