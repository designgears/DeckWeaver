//! The folder clips are kept in: names, listing and saving.

use std::collections::HashMap;
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use parking_lot::Mutex;

use super::decode::{EXTENSIONS, Frame, Overview, RATE, Sound, loudness};

/// Always a copy of the newest clip of its folder, so that other programs have one path to use.
const LATEST: &str = "latest.wav";
/// Files taken from one folder. Someone may point a key at their whole music collection.
const MAX_FILES: usize = 5000;
/// How old a listing may get before the folder is read again.
const LISTING_TTL: Duration = Duration::from_secs(2);
/// Overviews kept in memory, a few kilobytes each.
const MAX_OVERVIEWS: usize = 400;

/// The folder a setting names: `~` is the home folder, nothing is `~/clips`.
pub fn folder_path(setting: Option<&str>) -> PathBuf {
    let home = || std::env::home_dir().unwrap_or_else(|| PathBuf::from("/"));
    match setting.map(str::trim).filter(|folder| !folder.is_empty()) {
        None => home().join("clips"),
        Some("~") => home(),
        Some(folder) => match folder.strip_prefix("~/") {
            Some(rest) => home().join(rest),
            None => PathBuf::from(folder),
        },
    }
}

/// The sounds in a folder and the folders right inside it, newest first.
pub fn list(folder: &Path) -> Vec<PathBuf> {
    let mut found: Vec<(SystemTime, PathBuf)> = Vec::new();
    let mut folders = vec![folder.to_path_buf()];
    let mut inside = Vec::new();
    for depth in 0..2 {
        for folder in folders.drain(..) {
            let Ok(entries) = std::fs::read_dir(&folder) else {
                continue;
            };
            for entry in entries.flatten() {
                if found.len() >= MAX_FILES {
                    break;
                }
                let path = entry.path();
                // Follows links, unlike the entry's own metadata.
                let Ok(meta) = std::fs::metadata(&path) else {
                    continue;
                };
                if meta.is_dir() {
                    if depth == 0 {
                        inside.push(path);
                    }
                } else if is_sound(&path) {
                    found.push((meta.modified().unwrap_or(SystemTime::UNIX_EPOCH), path));
                }
            }
        }
        folders.append(&mut inside);
    }
    found.sort_by(|a, b| b.cmp(a));
    found.into_iter().map(|(_, path)| path).collect()
}

fn is_sound(path: &Path) -> bool {
    let hidden = |name: &str| name.starts_with('.') || name == LATEST;
    let known = |extension: &str| EXTENSIONS.contains(&extension.to_ascii_lowercase().as_str());
    path.file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|name| !hidden(name))
        && path.extension().and_then(|e| e.to_str()).is_some_and(known)
}

/// What a file is called on a key: for a clip where it is from and when, else the file's name.
pub fn title(path: &Path) -> String {
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    if let Some((name, date, time)) = split_clip_name(&stem) {
        let today = date == now().0;
        // The day matters more than the minute once it isn't today.
        let when = if today {
            time[..5].replace('-', ":")
        } else {
            date[5..].to_string()
        };
        return format!("{name} {when}");
    }
    stem.replace('_', " ").trim().to_string()
}

/// "Music 2026-12-23 14-32-05" in its parts.
fn split_clip_name(stem: &str) -> Option<(&str, &str, &str)> {
    let (rest, time) = stem.rsplit_once(' ')?;
    let (name, date) = rest.rsplit_once(' ')?;
    let digits = |text: &str, shape: &str| {
        text.len() == shape.len()
            && text.bytes().zip(shape.bytes()).all(|(c, s)| match s {
                b'0' => c.is_ascii_digit(),
                s => c == s,
            })
    };
    (digits(date, "0000-00-00") && digits(time, "00-00-00")).then_some((name, date, time))
}

/// Now on the user's clock, as "2026-12-23" and "14-32-05".
fn now() -> (String, String) {
    let seconds = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs() as libc::time_t);
    // SAFETY: both pointers are to locals, and all zeroes is a valid `tm`.
    let tm = unsafe {
        let mut tm = std::mem::zeroed();
        libc::localtime_r(&seconds, &mut tm);
        tm
    };
    (
        format!(
            "{:04}-{:02}-{:02}",
            tm.tm_year + 1900,
            tm.tm_mon + 1,
            tm.tm_mday
        ),
        format!("{:02}-{:02}-{:02}", tm.tm_hour, tm.tm_min, tm.tm_sec),
    )
}

/// A name that is safe as a folder and file name on any system.
fn safe_name(name: &str) -> String {
    let safe: String = name
        .chars()
        .map(|c| {
            if c.is_control() || "/\\:*?\"<>|".contains(c) {
                ' '
            } else {
                c
            }
        })
        .collect();
    let safe = safe.split_whitespace().collect::<Vec<_>>().join(" ");
    let safe: String = safe.trim_matches('.').chars().take(60).collect();
    if safe.trim().is_empty() {
        "Clip".into()
    } else {
        safe.trim().into()
    }
}

/// Save a clip as `<folder>/<name>/<name> <date> <time>.wav`, and as that folder's `latest.wav`.
pub fn save(folder: &Path, name: &str, frames: &[Frame], factor: f32) -> Result<PathBuf, String> {
    // One at a time: both the free name and the unfinished file are up for grabs until the end.
    static SAVING: Mutex<()> = Mutex::new(());
    let _saving = SAVING.lock();

    let name = safe_name(name);
    let folder = folder.join(&name);
    std::fs::create_dir_all(&folder).map_err(|e| format!("{}: {e}", folder.display()))?;

    let (date, time) = now();
    let stem = format!("{name} {date} {time}");
    // Two clips in one second would otherwise be one.
    let path = (1..)
        .map(|n| match n {
            1 => folder.join(format!("{stem}.wav")),
            n => folder.join(format!("{stem} ({n}).wav")),
        })
        .find(|path| !path.exists())
        .expect("some number is free");

    // Under another name until it is complete, so nothing ever plays half a clip.
    let partial = folder.join(format!(".{}.part", std::process::id()));
    write_wav(&partial, frames, factor)
        .and_then(|()| std::fs::rename(&partial, &path))
        .and_then(|()| std::fs::copy(&path, &partial))
        .and_then(|_| std::fs::rename(&partial, folder.join(LATEST)))
        .map_err(|e| {
            let _ = std::fs::remove_file(&partial);
            format!("{}: {e}", path.display())
        })?;
    Ok(path)
}

/// 16 bit stereo, which everything can read.
fn write_wav(path: &Path, frames: &[Frame], factor: f32) -> std::io::Result<()> {
    const FRAME: u32 = 4;
    let size = u32::try_from(frames.len() * FRAME as usize).map_err(std::io::Error::other)?;
    let mut file = BufWriter::new(File::create(path)?);
    file.write_all(b"RIFF")?;
    file.write_all(&(size + 36).to_le_bytes())?;
    file.write_all(b"WAVEfmt ")?;
    file.write_all(&16u32.to_le_bytes())?;
    // Plain samples, two channels.
    for value in [1u16, 2] {
        file.write_all(&value.to_le_bytes())?;
    }
    for value in [RATE, RATE * FRAME] {
        file.write_all(&value.to_le_bytes())?;
    }
    for value in [FRAME as u16, 16] {
        file.write_all(&value.to_le_bytes())?;
    }
    file.write_all(b"data")?;
    file.write_all(&size.to_le_bytes())?;
    for sample in frames.iter().flatten() {
        let scaled = (sample * factor).clamp(-1.0, 1.0) * i16::MAX as f32;
        file.write_all(&(scaled.round() as i16).to_le_bytes())?;
    }
    file.into_inner()?.sync_all()
}

/// Where the sound in `frames` begins and ends, with a little room around it. All of it when it is
/// silent throughout.
pub fn audible(frames: &[Frame], factor: f32) -> std::ops::Range<usize> {
    const THRESHOLD: f32 = 256.0 / 32768.0;
    const ROOM: usize = RATE as usize * 15 / 100;
    let heard = |frame: &Frame| loudness(*frame) * factor > THRESHOLD;
    match (
        frames.iter().position(heard),
        frames.iter().rposition(heard),
    ) {
        (Some(first), Some(last)) => {
            first.saturating_sub(ROOM)..(last + 1 + ROOM).min(frames.len())
        }
        _ => 0..frames.len(),
    }
}

type FileStamp = (u64, Option<SystemTime>);

fn stamp(path: &Path) -> Option<FileStamp> {
    let meta = std::fs::metadata(path).ok()?;
    Some((meta.len(), meta.modified().ok()))
}

/// Listings and overviews, read on a thread of their own so that drawing never waits for a disk.
#[derive(Default)]
pub struct Library {
    listings: Mutex<HashMap<PathBuf, Listing>>,
    overviews: Mutex<HashMap<PathBuf, Known>>,
}

#[derive(Default)]
struct Listing {
    files: Arc<Vec<PathBuf>>,
    /// `None` until it was read, and after a clip was saved.
    read: Option<Instant>,
    reading: bool,
}

struct Known {
    stamp: Option<FileStamp>,
    checked: Instant,
    /// `None` while it is being read, an error for a file that can't be.
    overview: Option<Result<Arc<Overview>, ()>>,
}

impl Library {
    /// The sounds in a folder as far as known, newest first. `None` until it was read once.
    pub fn files(self: &Arc<Self>, folder: &Path) -> Option<Arc<Vec<PathBuf>>> {
        let mut listings = self.listings.lock();
        let listing = listings.entry(folder.to_path_buf()).or_default();
        let fresh = listing
            .read
            .is_some_and(|read| read.elapsed() < LISTING_TTL);
        if !fresh && !listing.reading {
            listing.reading = true;
            let (library, folder) = (self.clone(), folder.to_path_buf());
            std::thread::spawn(move || library.read_folder(&folder));
        }
        listing.read.map(|_| listing.files.clone())
    }

    /// Read a folder now, for a key press that can't act on an old listing.
    pub fn read_folder(&self, folder: &Path) -> Arc<Vec<PathBuf>> {
        let files = Arc::new(list(folder));
        let listing = Listing {
            files: files.clone(),
            read: Some(Instant::now()),
            reading: false,
        };
        self.listings.lock().insert(folder.to_path_buf(), listing);
        files
    }

    /// `None` until the file was read, an error if it can't be.
    pub fn overview(self: &Arc<Self>, path: &Path) -> Option<Result<Arc<Overview>, ()>> {
        let mut overviews = self.overviews.lock();
        if let Some(known) = overviews.get_mut(path) {
            if known.checked.elapsed() < LISTING_TTL {
                return known.overview.clone();
            }
            known.checked = Instant::now();
            if known.overview.is_none() || known.stamp == stamp(path) {
                return known.overview.clone();
            }
        }
        if overviews.len() >= MAX_OVERVIEWS {
            overviews.clear();
        }
        let known = Known {
            stamp: stamp(path),
            checked: Instant::now(),
            overview: None,
        };
        overviews.insert(path.to_path_buf(), known);
        let (library, path) = (self.clone(), path.to_path_buf());
        std::thread::spawn(move || {
            let overview = Overview::of(&Sound::File(path.clone()))
                .map(Arc::new)
                .map_err(|e| tracing::warn!("Can't read {e}"));
            if let Some(known) = library.overviews.lock().get_mut(&path) {
                known.overview = Some(overview);
            }
        });
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let path =
                std::env::temp_dir().join(format!("deckweaver-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// As when a multi action presses two clip keys.
    #[test]
    fn clips_saved_at_the_same_moment_are_all_kept() {
        let folder = Folder::new("together");
        let start = std::sync::Barrier::new(4);
        let paths: Vec<PathBuf> = std::thread::scope(|scope| {
            let saves: Vec<_> = (1..=4u8)
                .map(|n| {
                    let (folder, start) = (&folder.0, &start);
                    scope.spawn(move || {
                        let frames = vec![[f32::from(n) / 8.0; 2]; RATE as usize];
                        start.wait();
                        save(folder, "Music", &frames, 1.0).unwrap()
                    })
                })
                .collect();
            saves.into_iter().map(|save| save.join().unwrap()).collect()
        });
        for (path, n) in paths.iter().zip(1..=4u8) {
            let samples = &std::fs::read(path).unwrap()[44..];
            let expected = (f32::from(n) / 8.0 * i16::MAX as f32).round() as i16;
            assert_eq!(samples.len(), RATE as usize * 4);
            assert!(samples.chunks(2).all(|s| s == expected.to_le_bytes()));
        }
    }

    #[test]
    fn folders_may_start_at_home() {
        let home = std::env::home_dir().unwrap();
        assert_eq!(folder_path(None), home.join("clips"));
        assert_eq!(folder_path(Some("  ")), home.join("clips"));
        assert_eq!(folder_path(Some("~/a b")), home.join("a b"));
        assert_eq!(folder_path(Some("/srv/x")), PathBuf::from("/srv/x"));
    }

    #[test]
    fn a_saved_clip_is_listed_once_and_reads_back() {
        let folder = Folder::new("save");
        let frames = vec![[0.25, -0.5]; 4800];
        let first = save(&folder.0, "Music/Chat", &frames, 2.0).unwrap();
        let second = save(&folder.0, "Music/Chat", &frames, 2.0).unwrap();
        assert_ne!(first, second);
        assert_eq!(first.parent().unwrap(), folder.0.join("Music Chat"));
        assert!(folder.0.join("Music Chat/latest.wav").exists());

        let mut listed = list(&folder.0);
        listed.sort();
        let mut saved = vec![first.clone(), second];
        saved.sort();
        assert_eq!(listed, saved, "latest.wav is only a copy");

        let (rate, read) = super::super::decode::read_all(&Sound::File(first)).unwrap();
        assert_eq!((rate, read.len()), (RATE, 4800));
        // Boosted, and never beyond full scale.
        assert!((read[100][0] - 0.5).abs() < 0.001 && (read[100][1] + 1.0).abs() < 0.001);
    }

    #[test]
    fn listing_takes_sounds_one_folder_deep_newest_first() {
        let folder = Folder::new("list");
        for (i, name) in [
            "old.mp3",
            "a/new.FLAC",
            "a/b/deep.wav",
            "notes.txt",
            ".hidden.wav",
        ]
        .into_iter()
        .enumerate()
        {
            let path = folder.0.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            let file = std::fs::File::create(&path).unwrap();
            let at = SystemTime::UNIX_EPOCH + Duration::from_secs(1000 + i as u64);
            file.set_modified(at).unwrap();
        }
        let expected = [folder.0.join("a/new.FLAC"), folder.0.join("old.mp3")];
        assert_eq!(list(&folder.0), expected);
        assert!(list(&folder.0.join("missing")).is_empty());
    }

    #[test]
    fn clips_are_titled_by_time_and_files_by_name() {
        assert_eq!(
            title(Path::new("/x/Music 2020-01-31 14-32-05.wav")),
            "Music 01-31"
        );
        let today = format!("/x/Chat Mic {} 14-32-05.wav", now().0);
        assert_eq!(title(Path::new(&today)), "Chat Mic 14:32");
        assert_eq!(title(Path::new("/x/air_horn.mp3")), "air horn");
        assert_eq!(title(Path::new("/x/a 2020-01-31 b.mp3")), "a 2020-01-31 b");
    }

    #[test]
    fn names_are_made_safe() {
        assert_eq!(safe_name("../../etc"), " .. etc".trim());
        assert_eq!(safe_name(" a/b:c "), "a b c");
        assert_eq!(safe_name("..."), "Clip");
        assert_eq!(safe_name(""), "Clip");
    }

    #[test]
    fn silence_around_the_sound_is_found() {
        let second = RATE as usize;
        let mut frames = vec![[0.0; 2]; second];
        frames.extend(vec![[0.5; 2]; second]);
        frames.extend(vec![[0.0; 2]; second]);
        let room = second * 15 / 100;
        assert_eq!(audible(&frames, 1.0), second - room..second * 2 + room);
        assert_eq!(audible(&frames[..second], 1.0), 0..second);
        // Quiet sound counts once it is boosted.
        let mut quiet = vec![[0.0; 2]; second];
        quiet.push([0.005; 2]);
        assert_eq!(audible(&quiet, 1.0), 0..second + 1);
        assert_eq!(audible(&quiet, 4.0), second - room..second + 1);
    }
}
