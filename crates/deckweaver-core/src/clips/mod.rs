//! Clips: saving what was just heard, and playing clips and other sounds.
//!
//! This talks to the sound server directly, like the app actions, so it works without PipeWeaver.

pub(crate) mod decode;
mod library;
mod play;
mod record;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use serde::{Deserialize, Serialize};

use crate::action::{ActionConfig, ActionState, Role};
use crate::devices::{DeviceColor, Status};
use crate::pulse::channel_sink_name;
use crate::render::Notice;
use library::Library;
use record::{Live, Recorders};

pub use decode::{EXTENSIONS as SOUND_EXTENSIONS, Frame, RATE as CLIP_RATE, Sound};
use decode::{Overview, range, resample_peaks};
pub(crate) use decode::{Peaks, gain_factor};
pub use library::folder_path;
use library::{audible, title as sound_title};
pub(crate) use play::{Player, Request as PlayRequest, Voice};

/// The most a sound can be made louder or quieter.
pub const MAX_BOOST_DB: f32 = 30.0;
/// Seconds a clip key can keep.
pub const CLIP_SECONDS: std::ops::RangeInclusive<u32> = 5..=120;
const DEFAULT_CLIP_SECONDS: u32 = 30;
/// How long a key says what just happened.
const FLASH: Duration = Duration::from_millis(1600);
/// Without a turn for this long, the dial goes back to following the newest clip.
const CHOICE_TTL: Duration = Duration::from_secs(300);

/// Bars of the waveform on a key and on the encoder strip.
pub const KEY_BARS: usize = 23;
pub const STRIP_BARS: usize = 45;

/// Which sound a key plays.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Pick {
    /// The newest one in the folder.
    Newest,
    /// Another one from the folder each time.
    Random,
    #[default]
    File,
}

/// What pressing a key does while its sound plays.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PlayMode {
    #[default]
    Stop,
    Restart,
    /// Plays it once more on top.
    Overlap,
    /// Plays over and over until the next press.
    Loop,
    /// Plays only while the key is held.
    Hold,
}

/// The settings of the clip and sound actions.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SoundSettings {
    /// Clip key: the sound server's name of what to record, or what the default output plays.
    pub source: Option<String>,
    pub seconds: u32,
    /// Clip key: open the trim window instead of saving straight away.
    pub trim: bool,
    /// Where clips are saved, and where sounds are picked from. `~/clips` if not set.
    pub folder: Option<String>,
    pub pick: Pick,
    pub file: Option<String>,
    pub mode: PlayMode,
    pub gain_db: f32,
    /// The sound server's name of the device to play into, or its default.
    pub output: Option<String>,
    /// The part of `file` to play, in seconds.
    pub start: Option<f32>,
    pub end: Option<f32>,
}

impl Default for SoundSettings {
    fn default() -> Self {
        Self {
            source: None,
            seconds: DEFAULT_CLIP_SECONDS,
            trim: false,
            folder: None,
            pick: Pick::default(),
            file: None,
            mode: PlayMode::default(),
            gain_db: 0.0,
            output: None,
            start: None,
            end: None,
        }
    }
}

impl SoundSettings {
    fn source(&self) -> Option<String> {
        self.source.clone().filter(|name| !name.is_empty())
    }

    fn seconds(&self) -> u32 {
        self.seconds
            .clamp(*CLIP_SECONDS.start(), *CLIP_SECONDS.end())
    }

    fn folder(&self) -> PathBuf {
        folder_path(self.folder.as_deref())
    }

    fn file(&self) -> Option<PathBuf> {
        let file = self.file.as_deref().filter(|file| !file.is_empty())?;
        Some(folder_path(Some(file)))
    }

    /// The chosen part of the file, which means nothing for any other sound.
    fn range(&self) -> (Option<f32>, Option<f32>) {
        match self.pick {
            Pick::File => (self.start, self.end),
            _ => (None, None),
        }
    }
}

/// What a pill says about the action.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Tone {
    /// Nothing special.
    Quiet,
    /// Being recorded.
    Recording,
    /// Playing, or done.
    Accent,
    Fault,
}

/// What a clip or sound action shows.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SoundView {
    pub title: String,
    /// Waveform bars in percent, all of them grey if there is nothing in them.
    pub bars: Vec<u8>,
    /// Bars there is room for. A recording that hasn't filled them yet has fewer.
    pub room: usize,
    /// Bars already played, while the sound is playing.
    pub played: Option<usize>,
    pub pill: String,
    pub tone: Tone,
    /// Encoder strip: a second text next to the pill.
    pub detail: String,
    pub color: (u8, u8, u8),
}

/// The part of a sound chosen in the trim window, in seconds, and its boost. `None` is where the
/// sound itself starts or ends.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Trim {
    pub start: Option<f32>,
    pub end: Option<f32>,
    pub gain_db: f32,
}

/// A sound to open the trim window with. Dropped without an answer, it counts as failed.
pub struct TrimRequest {
    pub title: String,
    pub sound: Sound,
    /// What was chosen before.
    pub trim: Trim,
    /// What the button that takes the choice says.
    pub accept: &'static str,
    pub color: (u8, u8, u8),
    answer: Option<Answer>,
}

/// The chosen part, `None` if the window was cancelled, an error if it never opened.
type Answer = Box<dyn FnOnce(Result<Option<Trim>, String>) + Send>;

impl TrimRequest {
    pub fn new(
        title: String,
        sound: Sound,
        trim: Trim,
        accept: &'static str,
        color: (u8, u8, u8),
        answer: impl FnOnce(Result<Option<Trim>, String>) + Send + 'static,
    ) -> Self {
        Self {
            title,
            sound,
            trim,
            accept,
            color,
            answer: Some(Box::new(answer)),
        }
    }

    pub fn answer(mut self, result: Result<Option<Trim>, String>) {
        if let Some(answer) = self.answer.take() {
            answer(result);
        }
    }
}

impl Drop for TrimRequest {
    fn drop(&mut self) {
        if let Some(answer) = self.answer.take() {
            answer(Err("closed without an answer".into()));
        }
    }
}

/// Something a key shows for a moment.
#[derive(Debug, Clone)]
struct Flash {
    text: &'static str,
    tone: Tone,
    until: Option<Instant>,
}

/// What is remembered of an action between presses.
#[derive(Debug, Default)]
struct Memory {
    flash: Option<Flash>,
    /// The sound it played last.
    last: Option<PathBuf>,
    /// What it is drawn in.
    color: Option<(u8, u8, u8)>,
    /// Dial: the chosen sound and when it was chosen.
    chosen: Option<(PathBuf, Instant)>,
}

#[derive(Default)]
struct Inner {
    recorders: Recorders,
    player: Player,
    library: Arc<Library>,
    memory: Mutex<HashMap<String, Memory>>,
    /// Opens the trim window, which is the host's part.
    trimmer: Mutex<Option<Arc<OpenTrimmer>>>,
    dice: AtomicU32,
}

type OpenTrimmer = dyn Fn(TrimRequest) + Send + Sync;

#[derive(Clone, Default)]
pub struct Clips(Arc<Inner>);

impl Clips {
    /// How to open the trim window. `open` must not wait for it to close.
    pub fn set_trimmer(&self, open: impl Fn(TrimRequest) + Send + Sync + 'static) {
        *self.0.trimmer.lock() = Some(Arc::new(open));
    }

    fn open_trimmer(&self, request: TrimRequest) {
        let open = self.0.trimmer.lock().clone();
        match open {
            Some(open) => open(request),
            None => request.answer(Err("not available".into())),
        }
    }

    /// Record what the clip keys among these actions need, and nothing else.
    pub fn sync<'a>(&self, actions: impl Iterator<Item = &'a ActionState>) {
        self.0.recorders.sync(
            actions
                .filter(|state| state.config.role == Role::Clip)
                .filter_map(|state| state.config.sound.as_ref())
                .map(|sound| (sound.source(), sound.seconds())),
        );
    }

    /// Stop every recording and every sound.
    pub fn stop(&self) {
        self.0.recorders.stop();
        self.0.player.stop_all();
    }

    /// The action is gone, and so is what it plays.
    pub fn forget(&self, action_id: &str) {
        self.0.player.stop(action_id);
        self.0.memory.lock().remove(action_id);
    }

    pub fn press(&self, config: &ActionConfig) {
        let Some(sound) = &config.sound else {
            return;
        };
        match config.role {
            Role::Clip => self.clip(&config.action_id, sound),
            Role::Sound | Role::Clips => self.play(config, sound),
            _ => {}
        }
    }

    pub fn release(&self, config: &ActionConfig) {
        let holds = |sound: &Arc<SoundSettings>| sound.mode == PlayMode::Hold;
        if config.role == Role::Sound && config.sound.as_ref().is_some_and(holds) {
            self.0.player.stop(&config.action_id);
        }
    }

    /// Choose another clip on the dial, to the right the older ones.
    pub fn turn(&self, config: &ActionConfig, steps: i32) {
        let Some(sound) = &config.sound else {
            return;
        };
        let files = self.files(sound);
        if files.is_empty() {
            return;
        }
        let at = self.chosen(&config.action_id, &files) as i32;
        let next = (at + steps).clamp(0, files.len() as i32 - 1) as usize;
        self.remember(&config.action_id, |memory| {
            memory.chosen = Some((files[next].clone(), Instant::now()));
        });
    }

    /// Open the trim window on a file, and hand over what was chosen there. `None` if nothing was.
    pub fn trim_file(
        &self,
        path: PathBuf,
        trim: Trim,
        done: impl FnOnce(Option<Trim>) + Send + 'static,
    ) {
        let (title, color) = (sound_title(&path), file_color(&path));
        let answer = |result: Result<Option<Trim>, String>| {
            done(result.unwrap_or_else(|error| {
                tracing::error!("The trim window failed: {error}");
                None
            }))
        };
        let sound = Sound::File(path);
        self.open_trimmer(TrimRequest::new(title, sound, trim, "Apply", color, answer));
    }

    fn remember(&self, action_id: &str, change: impl FnOnce(&mut Memory)) {
        change(
            self.0
                .memory
                .lock()
                .entry(action_id.to_string())
                .or_default(),
        );
    }

    fn flash(&self, action_id: &str, text: &'static str, tone: Tone) {
        let until = Some(Instant::now() + FLASH);
        self.remember(action_id, |memory| {
            memory.flash = Some(Flash { text, tone, until });
        });
    }

    fn clip(&self, action_id: &str, sound: &Arc<SoundSettings>) {
        // Taken right now: whatever comes after the press doesn't belong to it.
        let Some((frames, label)) = self.0.recorders.latest(&sound.source(), sound.seconds())
        else {
            return self.flash(action_id, "Nothing yet", Tone::Quiet);
        };
        let whole = Trim {
            gain_db: sound.gain_db,
            ..Trim::default()
        };
        if !sound.trim {
            return self.save(action_id, sound, &label, &Arc::new(frames), whole);
        }

        self.remember(action_id, |memory| {
            memory.flash = Some(Flash {
                text: "Trimming",
                tone: Tone::Accent,
                until: None,
            });
        });
        let frames = Arc::new(frames);
        let (title, heard) = (label.clone(), Sound::Frames(frames.clone()));
        let (clips, sound, action_id) = (self.clone(), sound.clone(), action_id.to_string());
        let color = self
            .0
            .memory
            .lock()
            .get(&action_id)
            .and_then(|memory| memory.color);
        let answer = move |result| {
            let trim = match result {
                Ok(Some(trim)) => trim,
                Ok(None) => return clips.remember(&action_id, |memory| memory.flash = None),
                // The moment is gone, so better all of it than nothing.
                Err(error) => {
                    tracing::error!("The trim window failed, saving everything: {error}");
                    whole
                }
            };
            clips.save(&action_id, &sound, &label, &frames, trim);
        };
        let color = color.unwrap_or(LIVE_COLOR);
        self.open_trimmer(TrimRequest::new(
            title,
            heard,
            whole,
            "Save clip",
            color,
            answer,
        ));
    }

    /// Write a clip on a thread of its own, as the caller may be one that must not wait.
    fn save(
        &self,
        action_id: &str,
        sound: &Arc<SoundSettings>,
        name: &str,
        frames: &Arc<Vec<Frame>>,
        trim: Trim,
    ) {
        let (clips, sound, frames) = (self.clone(), sound.clone(), frames.clone());
        let (action_id, name) = (action_id.to_string(), name.to_string());
        std::thread::spawn(move || {
            let length = frames.len() as f32 / CLIP_RATE as f32;
            let (start, end) = range(trim.start, trim.end, length);
            let at = |seconds: f32| ((seconds * CLIP_RATE as f32) as usize).min(frames.len());
            let part = &frames[at(start)..at(end)];
            let factor = gain_factor(trim.gain_db);
            let folder = sound.folder();
            match library::save(&folder, &name, &part[audible(part, factor)], factor) {
                Ok(path) => {
                    tracing::info!("Saved {}", path.display());
                    clips.0.library.read_folder(&folder);
                    clips.flash(&action_id, "Saved", Tone::Accent);
                }
                Err(error) => {
                    tracing::error!("Can't save a clip: {error}");
                    clips.flash(&action_id, "Not saved", Tone::Fault);
                }
            }
        });
    }

    fn play(&self, config: &ActionConfig, sound: &SoundSettings) {
        let action_id = config.action_id.as_str();
        let player = &self.0.player;
        // A dial only starts and stops, whatever else is set.
        let mode = if config.role == Role::Clips {
            PlayMode::Stop
        } else {
            sound.mode
        };
        match mode {
            PlayMode::Stop | PlayMode::Loop if player.stop(action_id) => return,
            PlayMode::Restart | PlayMode::Hold => {
                player.stop(action_id);
            }
            _ => {}
        }

        let Some(path) = self.next_sound(config, sound) else {
            return self.flash(action_id, "No sound", Tone::Quiet);
        };
        self.remember(action_id, |memory| {
            memory.last = Some(path.clone());
            memory.flash = None;
        });
        let (start, end) = if config.role == Role::Clips {
            (None, None)
        } else {
            sound.range()
        };
        let request = PlayRequest {
            sound: Sound::File(path),
            start,
            end,
            gain_db: sound.gain_db,
            looped: mode == PlayMode::Loop,
            output: sound.output.clone(),
        };
        // The player lives in here, so it must not be kept alive by its own sounds.
        let (weak, owner) = (Arc::downgrade(&self.0), action_id.to_string());
        player.play(action_id, request, move || {
            if let Some(inner) = weak.upgrade() {
                Clips(inner).flash(&owner, "Can't play", Tone::Fault);
            }
        });
    }

    fn next_sound(&self, config: &ActionConfig, sound: &SoundSettings) -> Option<PathBuf> {
        if config.role == Role::Clips {
            let files = self.files(sound);
            let at = self.chosen(&config.action_id, &files);
            return files.get(at).cloned();
        }
        match sound.pick {
            Pick::File => sound.file(),
            // Read right now: the clip may have been saved a moment ago.
            Pick::Newest => self.0.library.read_folder(&sound.folder()).first().cloned(),
            Pick::Random => {
                let files = self.0.library.read_folder(&sound.folder());
                let last = self.last(&config.action_id);
                pick_random(&files, last.as_deref(), self.roll()).cloned()
            }
        }
    }

    fn last(&self, action_id: &str) -> Option<PathBuf> {
        self.0.memory.lock().get(action_id)?.last.clone()
    }

    /// A number that is hard to guess, which is all that is asked of it.
    fn roll(&self) -> usize {
        use std::hash::{BuildHasher, RandomState};
        let count = self.0.dice.fetch_add(1, Ordering::Relaxed);
        RandomState::new().hash_one(count) as usize
    }

    fn files(&self, sound: &SoundSettings) -> Arc<Vec<PathBuf>> {
        let folder = sound.folder();
        let known = self.0.library.files(&folder);
        known.unwrap_or_else(|| self.0.library.read_folder(&folder))
    }

    /// Where the dial stands in the list. The newest one until it was turned, and again later.
    fn chosen(&self, action_id: &str, files: &[PathBuf]) -> usize {
        let memory = self.0.memory.lock();
        let chosen = memory
            .get(action_id)
            .and_then(|memory| memory.chosen.as_ref());
        chosen
            .filter(|(_, at)| {
                at.elapsed() < CHOICE_TTL || self.0.player.current(action_id).is_some()
            })
            .and_then(|(path, _)| files.iter().position(|file| file == path))
            .unwrap_or(0)
    }

    /// What the action shows right now. Called on every frame, so nothing here waits for a disk.
    pub(crate) fn view(
        &self,
        config: &ActionConfig,
        status: Option<&Status>,
    ) -> Result<SoundView, Notice> {
        let sound = config.sound.as_ref().ok_or(Notice::Unset("Not set up"))?;
        let mut view = match config.role {
            Role::Clip => self.clip_view(sound, status)?,
            Role::Clips => self.dial_view(config, sound)?,
            _ => self.sound_view(config, sound)?,
        };
        self.remember(&config.action_id, |memory| {
            memory.color = Some(view.color);
            memory
                .flash
                .take_if(|flash| flash.until.is_some_and(|until| until < Instant::now()));
            if let Some(flash) = &memory.flash {
                view.pill = flash.text.to_string();
                view.tone = flash.tone;
            }
        });
        Ok(view)
    }

    fn clip_view(
        &self,
        sound: &SoundSettings,
        status: Option<&Status>,
    ) -> Result<SoundView, Notice> {
        let Live {
            recording,
            label,
            name,
            seconds,
            bars,
        } = self
            .0
            .recorders
            .live(&sound.source(), sound.seconds(), KEY_BARS);
        let title = match label {
            Some(label) if recording => label,
            None if recording => String::new(),
            _ => return Err(Notice::Idle("Nothing to record")),
        };
        let color = name
            .zip(status)
            .and_then(|(name, status)| channel_color(status, &name));
        Ok(SoundView {
            title,
            bars: quantised(&bars),
            room: KEY_BARS,
            played: None,
            pill: length_text(seconds.floor()),
            tone: Tone::Recording,
            detail: String::new(),
            color: color.map_or(LIVE_COLOR, |c| (c.red, c.green, c.blue)),
        })
    }

    fn sound_view(
        &self,
        config: &ActionConfig,
        sound: &SoundSettings,
    ) -> Result<SoundView, Notice> {
        let voice = self.0.player.current(&config.action_id);
        let playing = voice.as_ref().and_then(|voice| voice.path.clone());
        if sound.pick == Pick::Random && playing.is_none() {
            let folder = sound.folder();
            let files = self
                .0
                .library
                .files(&folder)
                .ok_or(Notice::Idle("Loading"))?;
            if files.is_empty() {
                return Err(Notice::Idle("No sounds"));
            }
            let name = folder.file_name().unwrap_or_default().to_string_lossy();
            return Ok(SoundView {
                title: name.into_owned(),
                bars: Vec::new(),
                room: 0,
                played: None,
                pill: match files.len() {
                    1 => "1 sound".into(),
                    count => format!("{count} sounds"),
                },
                tone: Tone::Quiet,
                detail: String::new(),
                color: file_color(&folder),
            });
        }
        let path = match (playing, sound.pick) {
            (Some(path), _) => path,
            (None, Pick::File) => sound.file().ok_or(Notice::Unset("Not set up"))?,
            (None, _) => {
                let files = self.0.library.files(&sound.folder());
                let files = files.ok_or(Notice::Idle("Loading"))?;
                files.first().cloned().ok_or(Notice::Idle("No clips yet"))?
            }
        };
        self.file_view(&path, sound.range(), voice.as_deref(), KEY_BARS)
    }

    fn dial_view(&self, config: &ActionConfig, sound: &SoundSettings) -> Result<SoundView, Notice> {
        let files = self.0.library.files(&sound.folder());
        let files = files.ok_or(Notice::Idle("Loading"))?;
        let at = self.chosen(&config.action_id, &files);
        let path = files.get(at).ok_or(Notice::Idle("No clips yet"))?;
        // The voice of a clip that was chosen before is not this one's.
        let voice = self.0.player.current(&config.action_id);
        let voice = voice.filter(|voice| voice.path.as_ref() == Some(path));
        let mut view = self.file_view(path, (None, None), voice.as_deref(), STRIP_BARS)?;
        view.detail = std::mem::take(&mut view.pill);
        view.pill = format!("{} of {}", at + 1, files.len());
        Ok(view)
    }

    fn file_view(
        &self,
        path: &Path,
        (start, end): (Option<f32>, Option<f32>),
        voice: Option<&Voice>,
        bars: usize,
    ) -> Result<SoundView, Notice> {
        let overview = match self.0.library.overview(path) {
            Some(Ok(overview)) => overview.part(start, end),
            Some(Err(())) if !path.exists() => return Err(Notice::Fault("File not found")),
            Some(Err(())) => return Err(Notice::Fault("Can't read the file")),
            None => Overview::default(),
        };
        let position = voice.map(Voice::position);
        let heard = position.map(|at| (at / overview.seconds.max(0.001)).min(1.0));
        let pill = match position {
            Some(_) if voice.is_some_and(|voice| voice.looped) => "Loop".to_string(),
            Some(at) => length_text((overview.seconds - at).max(0.0).ceil()),
            None if overview.seconds == 0.0 => "…".to_string(),
            None => length_text(overview.seconds.round().max(1.0)),
        };
        Ok(SoundView {
            title: sound_title(path),
            bars: quantised(&resample_peaks(&overview.peaks, bars)),
            room: bars,
            played: heard.map(|heard| (heard * bars as f32).round() as usize),
            pill,
            tone: if voice.is_some() {
                Tone::Accent
            } else {
                Tone::Quiet
            },
            detail: String::new(),
            color: file_color(path),
        })
    }
}

/// Peaks as percent of a bar's height. The root brings out the quiet parts, which is where speech
/// and music mostly are, and only what can be seen changes the number.
fn quantised(peaks: &[f32]) -> Vec<u8> {
    let percent = |peak: &f32| (peak.clamp(0.0, 1.0).sqrt() * 50.0).round() as u8 * 2;
    peaks.iter().map(percent).collect()
}

fn length_text(seconds: f32) -> String {
    let seconds = seconds as u32;
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

/// Another sound than last time, if there is one.
fn pick_random<'a>(files: &'a [PathBuf], last: Option<&Path>, roll: usize) -> Option<&'a PathBuf> {
    let others: Vec<&PathBuf> = files
        .iter()
        .filter(|file| Some(file.as_path()) != last)
        .collect();
    match others.len() {
        0 => files.first(),
        count => Some(others[roll % count]),
    }
}

/// Of a recording that belongs to no channel.
const LIVE_COLOR: (u8, u8, u8) = (74, 158, 255);

/// The colour PipeWeaver gives the channel a source belongs to.
fn channel_color(status: &Status, source: &str) -> Option<DeviceColor> {
    let name = source.strip_suffix(".monitor").unwrap_or(source);
    let mut devices = status.get_all_devices().into_iter();
    devices
        .find(|device| channel_sink_name(&device.name) == name)?
        .color
}

/// A colour of its own for every sound, always the same one.
fn file_color(path: &Path) -> (u8, u8, u8) {
    const COLORS: [(u8, u8, u8); 8] = [
        (74, 158, 255),
        (52, 211, 153),
        (255, 159, 67),
        (240, 112, 178),
        (167, 139, 250),
        (64, 201, 224),
        (250, 204, 21),
        (251, 113, 101),
    ];
    let name = path.file_name().unwrap_or_default().as_encoded_bytes();
    // FNV-1a, because the standard hasher may change between versions.
    let hash = name.iter().fold(0x811c_9dc5u32, |hash, byte| {
        (hash ^ *byte as u32).wrapping_mul(0x0100_0193)
    });
    COLORS[(hash >> 8) as usize % COLORS.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn random_never_repeats_until_it_has_to() {
        let files: Vec<PathBuf> = ["a", "b", "c"].iter().map(PathBuf::from).collect();
        for roll in 0..9 {
            assert_ne!(
                pick_random(&files, Some(Path::new("b")), roll),
                Some(&files[1])
            );
        }
        assert_eq!(
            pick_random(&files[..1], Some(Path::new("a")), 5),
            Some(&files[0])
        );
        assert_eq!(pick_random(&[], None, 5), None);
    }

    #[test]
    fn settings_may_leave_everything_out() {
        let settings: SoundSettings = serde_json::from_str("{}").unwrap();
        assert_eq!(settings, SoundSettings::default());
        assert_eq!(settings.seconds(), 30);
        let settings: SoundSettings =
            serde_json::from_str(r#"{"pick":"random","mode":"hold","seconds":9999}"#).unwrap();
        assert_eq!(
            (settings.pick, settings.mode),
            (Pick::Random, PlayMode::Hold)
        );
        assert_eq!(settings.seconds(), 120);
    }

    #[test]
    fn the_range_belongs_to_the_file() {
        let mut settings = SoundSettings {
            start: Some(1.0),
            end: Some(2.0),
            ..Default::default()
        };
        assert_eq!(settings.range(), (Some(1.0), Some(2.0)));
        settings.pick = Pick::Newest;
        assert_eq!(settings.range(), (None, None));
    }

    #[test]
    fn a_trim_window_that_goes_away_has_failed() {
        let ask = |use_it: fn(TrimRequest)| {
            let (tx, rx) = std::sync::mpsc::channel();
            let sound = Sound::Frames(Arc::default());
            let answer = move |result| tx.send(result).unwrap();
            let color = (0, 0, 0);
            use_it(TrimRequest::new(
                String::new(),
                sound,
                Trim::default(),
                "",
                color,
                answer,
            ));
            rx.try_recv().unwrap()
        };
        assert!(ask(drop).is_err());
        assert_eq!(ask(|request| request.answer(Ok(None))), Ok(None));
    }

    #[test]
    fn lengths_read_like_a_clock() {
        assert_eq!(length_text(7.0), "0:07");
        assert_eq!(length_text(125.0), "2:05");
    }
}
