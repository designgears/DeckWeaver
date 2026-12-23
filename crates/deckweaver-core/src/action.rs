use crate::clips::{SoundSettings, SoundView};
use crate::devices::{Device, DeviceType, HardwareState, SavedHardware};
use crate::filters::{FilterKind, FilterView};
use crate::meter::{Meter, segments_lit};
use crate::render::Notice;
use parking_lot::RwLock;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ActionType {
    Knob,
    Slider,
    Button,
}

/// What an action is for.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Role {
    /// Volume and mute, and on a key also the route toggle.
    #[default]
    Volume,
    /// Key: moves the app in `device_id` to the channel in `route_target_id`.
    SendApp,
    /// Key: moves the PipeWeaver device in `device_id` to `hardware`.
    Switch { is_input: bool },
    /// Key: makes `device_id` the system's default output or input.
    DefaultDevice { is_input: bool },
    /// A PipeWeaver filter on `device_id`.
    Filter(FilterKind),
    /// Key: saves what was just heard.
    Clip,
    /// Key: plays a sound.
    Sound,
    /// Knob: chooses and plays saved clips.
    Clips,
}

#[derive(Debug, Clone)]
pub struct ActionConfig {
    pub role: Role,
    pub action_id: String,
    pub action_type: ActionType,
    pub device_id: Option<String>,
    pub device_type: Option<DeviceType>,
    pub volume_step: i8,
    pub width: u32,
    pub height: u32,
    pub meters_enabled: bool,
    pub meter_invert: bool,
    pub volume_bar_color: Option<(u8, u8, u8, u8)>,
    pub meter_color: Option<(u8, u8, u8, u8)>,
    pub orientation: String,
    pub is_top: bool,
    pub icon_png: Option<Arc<[u8]>>,
    pub icon_path: Option<String>,
    /// Buttons and sliders: draw the device name on the key. Off when the host lays its own label
    /// over it. The encoder strip always shows the name.
    pub show_name: bool,
    pub source_mix_b: bool,
    pub mute_profile_index: u8,
    pub mute_profile_muted: bool,
    pub mute_profile_data: Vec<bool>,
    /// Knob only: draw the volume percentage in the top right of the encoder strip.
    pub show_volume: bool,
    /// Populated by the render loop for app actions, not by the host: the channel the app is
    /// routed to, and the icon its own desktop entry advertises. They live here so the existing
    /// per-frame config clone carries them, and so the render caches key off them.
    pub routed_to: Option<String>,
    pub app_icon_path: Option<String>,
    /// Route toggle: the target whose route from `device_id` (a source) the key flips. The key
    /// renders as a toggle that reads muted while the route is off. For [`Role::SendApp`], the
    /// channel the app goes to.
    pub route_target_id: Option<String>,
    /// The device of [`Role::Switch`].
    pub hardware: Option<SavedHardware>,
    /// Populated by the render loop for [`Role::Switch`].
    pub hardware_state: HardwareState,
    /// Populated by the render loop: a second name, such as the route's target or the hardware of
    /// [`Role::Switch`].
    pub subtitle: Option<String>,
    /// Populated by the render loop: how the filter of [`Role::Filter`] is set.
    pub filter: Option<FilterView>,
    /// Settings of the roles that record or play sounds, which have no device.
    pub sound: Option<Arc<SoundSettings>>,
    /// Populated by the render loop: what those roles show.
    pub sound_view: Option<Result<Arc<SoundView>, Notice>>,
    /// Populated by the render loop: why the action can't work, though its device is there.
    pub problem: Option<&'static str>,
}

impl ActionConfig {
    pub fn new(action_id: String, action_type: ActionType, width: u32, height: u32) -> Self {
        Self {
            role: Role::default(),
            action_id,
            action_type,
            device_id: None,
            device_type: None,
            volume_step: 5,
            width,
            height,
            meters_enabled: true,
            meter_invert: true,
            volume_bar_color: None,
            meter_color: None,
            orientation: "vertical".to_string(),
            is_top: true,
            icon_png: None,
            icon_path: None,
            show_name: false,
            source_mix_b: false,
            mute_profile_index: 0,
            mute_profile_muted: false,
            mute_profile_data: vec![false, false],
            show_volume: true,
            routed_to: None,
            app_icon_path: None,
            route_target_id: None,
            hardware: None,
            hardware_state: HardwareState::default(),
            subtitle: None,
            filter: None,
            sound: None,
            sound_view: None,
            problem: None,
        }
    }
}

impl ActionConfig {
    /// Whether this action draws a level meter. Buttons never do, whatever `meters_enabled` says
    /// (it defaults to on for every action), so a level change must not redraw them or keep the
    /// meter feeds open.
    pub fn shows_meter(&self) -> bool {
        self.meters_enabled && self.action_type != ActionType::Button && self.sound.is_none()
    }

    /// Whether this action controls an app's audio streams rather than a PipeWeaver device.
    pub fn is_app_action(&self) -> bool {
        self.device_id
            .as_deref()
            .is_some_and(|id| crate::pulse::app_key_from_device_id(id).is_some())
    }

    /// The knob-only settings that change what the strip shows.
    fn hash_knob_settings(&self, hasher: &mut DefaultHasher) {
        self.source_mix_b.hash(hasher);
        self.mute_profile_index.hash(hasher);
        self.mute_profile_data.hash(hasher);
        self.show_volume.hash(hasher);
        self.filter.hash(hasher);
    }
}

/// The live device fields every renderer draws from, shared by the frame and base hashes. Anything
/// a renderer reads off the device belongs here: a field left out only reaches the deck when some
/// other field happens to change (a colour changed in PipeWeaver used to wait for a volume change).
fn hash_device_state(device: &Device, hasher: &mut DefaultHasher) {
    device.name.hash(hasher);
    device.volume.hash(hasher);
    device.is_muted.hash(hasher);
    device.source_mix_a_muted.hash(hasher);
    device.source_mix_b_muted.hash(hasher);
    device.source_volumes_linked.hash(hasher);
    device.target_mix_b.hash(hasher);
    device.color.hash(hasher);
}

/// An action's icon, decoded and scaled to the box the renderer draws it in.
#[derive(Debug)]
pub struct CachedIcon {
    pub rgba8: image::RgbaImage,
    pub width: u32,
    pub height: u32,
    /// Colour lifted from the icon, used to tint the volume bar. Computed here so it is derived
    /// once per icon rather than on every frame.
    pub accent: Option<(u8, u8, u8)>,
}

impl CachedIcon {
    /// Decode an image and aspect-fit it into a `max_size` box. `None` when it cannot be decoded.
    pub fn decode(data: &[u8], max_size: f32) -> Option<Self> {
        let img = image::load_from_memory(data).ok()?;
        let (iw, ih) = (img.width() as f32, img.height() as f32);
        // Not clamped to 1.0: a source smaller than the slot is scaled up here instead, which is
        // still a single resample from the original rather than a second one.
        let scale = (max_size / iw).min(max_size / ih);
        let (width, height) = ((iw * scale) as u32, (ih * scale) as u32);
        let rgba8 = img
            .resize(width, height, image::imageops::FilterType::Triangle)
            .to_rgba8();
        Some(Self {
            accent: crate::icon_loader::dominant_accent(&rgba8),
            rgba8,
            width,
            height,
        })
    }
}

#[derive(Debug)]
pub struct CachedBaseRender {
    pub pixmap: tiny_skia::Pixmap,
    pub base_hash: u64,
}

#[derive(Debug)]
pub struct ActionState {
    pub config: ActionConfig,
    pub device: Option<Device>,
    pub meter: Meter,
    pub last_render_hash: AtomicU64,
    pub last_label: RwLock<Option<String>>,
    /// The last icon asked for, keyed by its source. An icon that could not be decoded is cached
    /// as `None`, so a broken file is tried (and warned about) once rather than on every frame.
    pub cached_icon: RwLock<Option<(u64, Option<Arc<CachedIcon>>)>>,
    pub cached_base: RwLock<Option<Arc<CachedBaseRender>>>,
}

impl ActionState {
    pub fn new(config: ActionConfig) -> Self {
        Self {
            config,
            device: None,
            meter: Meter::default(),
            // Force first frame to render even when device/meter state hashes to 0.
            last_render_hash: AtomicU64::new(u64::MAX),
            last_label: RwLock::new(None),
            cached_icon: RwLock::new(None),
            cached_base: RwLock::new(None),
        }
    }

    pub fn base_hash(&self) -> u64 {
        let mut hasher = DefaultHasher::new();
        if let Some(ref device) = self.device {
            // The device name is drawn into the base image, so a rename has to invalidate the
            // cached base.
            hash_device_state(device, &mut hasher);
        }
        self.config.volume_bar_color.hash(&mut hasher);
        self.config.meters_enabled.hash(&mut hasher);
        self.config.show_name.hash(&mut hasher);
        if let Some(ref icon_png) = self.config.icon_png {
            icon_png.hash(&mut hasher);
        }
        self.config.icon_path.hash(&mut hasher);
        self.config.app_icon_path.hash(&mut hasher);
        self.config.routed_to.hash(&mut hasher);
        match self.config.action_type {
            ActionType::Slider => {
                self.config.orientation.hash(&mut hasher);
                self.config.is_top.hash(&mut hasher);
            }
            // Drawn whole, never from a cached base.
            ActionType::Button => {}
            ActionType::Knob => self.config.hash_knob_settings(&mut hasher),
        }
        hasher.finish()
    }

    /// The cached base render, if it was drawn from a state hashing to `base_hash`.
    pub fn cached_base_for(&self, base_hash: u64) -> Option<Arc<CachedBaseRender>> {
        self.cached_base
            .read()
            .as_ref()
            .filter(|cached| cached.base_hash == base_hash)
            .cloned()
    }

    /// The configured icon scaled to `max_size`: the PNG the host supplied, else the file at
    /// `icon_path`. Read and decoded only when the source changes, which for a file means its
    /// path, size or modification time.
    pub fn get_cached_icon(
        &self,
        png_data: Option<&[u8]>,
        icon_path: Option<&str>,
        max_size: f32,
    ) -> Option<Arc<CachedIcon>> {
        let Some(source_hash) = icon_source_hash(png_data, icon_path, max_size) else {
            *self.cached_icon.write() = None;
            return None;
        };

        if let Some((cached_hash, icon)) = self.cached_icon.read().as_ref()
            && *cached_hash == source_hash
        {
            return icon.clone();
        }

        let icon = match png_data {
            Some(png) => CachedIcon::decode(png, max_size),
            None => icon_path
                .and_then(crate::icon_loader::load_icon_native_png_bytes)
                .and_then(|png| CachedIcon::decode(&png, max_size)),
        }
        .map(Arc::new);
        *self.cached_icon.write() = Some((source_hash, icon.clone()));
        icon
    }

    pub fn label_changed(&self, new_label: Option<&str>) -> bool {
        let mut last = self.last_label.write();
        let changed = last.as_deref() != new_label;
        if changed {
            *last = new_label.map(|s| s.to_string());
        }
        changed
    }

    /// Move the meter one frame towards the level the backend last reported.
    pub fn set_meter(&mut self, value: u8) {
        self.meter.advance(value);
    }

    pub fn render_hash(&self) -> u64 {
        let mut hasher = DefaultHasher::new();
        self.config.action_type.hash(&mut hasher);
        self.config.device_id.hash(&mut hasher);
        self.config.device_type.hash(&mut hasher);
        self.config.routed_to.hash(&mut hasher);
        self.config.route_target_id.hash(&mut hasher);
        self.config.app_icon_path.hash(&mut hasher);
        self.config.meters_enabled.hash(&mut hasher);
        self.config.orientation.hash(&mut hasher);
        self.config.is_top.hash(&mut hasher);
        self.config.show_name.hash(&mut hasher);
        self.config.role.hash(&mut hasher);
        self.config.subtitle.hash(&mut hasher);
        self.config.hardware_state.hash(&mut hasher);
        self.config.filter.hash(&mut hasher);
        self.config.problem.hash(&mut hasher);
        self.config.sound_view.hash(&mut hasher);
        if self.config.action_type == ActionType::Knob {
            self.config.hash_knob_settings(&mut hasher);
        }
        if self.config.shows_meter() {
            // Only as fine as it is drawn: a level moving within a segment changes nothing.
            segments_lit(self.meter.level).hash(&mut hasher);
            segments_lit(self.meter.peak).hash(&mut hasher);
        }

        if let Some(ref device) = self.device {
            device.id.hash(&mut hasher);
            hash_device_state(device, &mut hasher);
        } else {
            0u8.hash(&mut hasher);
        }

        hasher.finish()
    }

    pub fn needs_render(&self) -> bool {
        let current = self.render_hash();
        let last = self.last_render_hash.swap(current, Ordering::Relaxed);
        current != last
    }
}

/// Identity of an icon source, or `None` when there is none (nothing configured, or no such file).
fn icon_source_hash(
    png_data: Option<&[u8]>,
    icon_path: Option<&str>,
    max_size: f32,
) -> Option<u64> {
    let mut hasher = DefaultHasher::new();
    max_size.to_bits().hash(&mut hasher);
    if let Some(png_data) = png_data {
        png_data.hash(&mut hasher);
    } else {
        let icon_path = icon_path?;
        let meta = std::fs::metadata(icon_path).ok()?;
        icon_path.hash(&mut hasher);
        meta.len().hash(&mut hasher);
        meta.modified().ok().hash(&mut hasher);
    }
    Some(hasher.finish())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config() -> ActionConfig {
        ActionConfig::new("test-action".to_string(), ActionType::Knob, 200, 100)
    }

    fn device(name: &str) -> Device {
        Device {
            id: "device-1".to_string(),
            name: name.to_string(),
            device_type: DeviceType::Source,
            is_physical: false,
            volume: 50,
            is_muted: false,
            color: None,
            source_mix_a_volume: Some(50),
            source_mix_b_volume: Some(50),
            source_mix_a_muted: Some(false),
            source_mix_b_muted: Some(false),
            source_mute_a_all: None,
            source_mute_b_all: None,
            source_mute_a_target_count: None,
            source_mute_b_target_count: None,
            source_volumes_linked: Some(false),
            target_mix_b: None,
        }
    }

    fn base_render(base_hash: u64) -> Arc<CachedBaseRender> {
        Arc::new(CachedBaseRender {
            pixmap: tiny_skia::Pixmap::new(200, 100).unwrap(),
            base_hash,
        })
    }

    fn png(size: u32) -> Vec<u8> {
        let mut bytes = std::io::Cursor::new(Vec::new());
        image::RgbaImage::from_pixel(size, size, image::Rgba([200, 30, 30, 255]))
            .write_to(&mut bytes, image::ImageFormat::Png)
            .unwrap();
        bytes.into_inner()
    }

    #[test]
    fn first_frame_requires_render() {
        let state = ActionState::new(config());
        assert!(state.needs_render());
        assert!(!state.needs_render());
    }

    #[test]
    fn a_meter_that_looks_the_same_is_not_redrawn() {
        let mut state = ActionState::new(config());
        for _ in 0..10 {
            state.set_meter(50);
        }
        assert!(state.needs_render());
        state.set_meter(48);
        assert_eq!(state.meter.level, 48);
        assert!(!state.needs_render());
    }

    #[test]
    fn meter_change_triggers_render() {
        let mut state = ActionState::new(config());
        assert!(state.needs_render());
        state.set_meter(17);
        assert!(state.needs_render());
    }

    /// The knob renderer draws the device name, so a rename has to invalidate both the frame
    /// hash and the cached base pixmap — otherwise the old name stays on the strip until some
    /// unrelated field happens to change.
    #[test]
    fn rename_triggers_render_and_base_rebuild() {
        let mut state = ActionState::new(config());
        state.device = Some(device("Chat"));
        assert!(state.needs_render());
        assert!(!state.needs_render());

        let base_hash = state.base_hash();
        *state.cached_base.write() = Some(base_render(base_hash));
        assert!(state.cached_base_for(state.base_hash()).is_some());

        state.device = Some(device("Game"));
        assert!(state.needs_render());
        assert!(state.cached_base_for(state.base_hash()).is_none());
    }

    /// Recolouring a device in PipeWeaver has to redraw at once, like a volume change: the knob's
    /// bar and the slider's fill are drawn in the device colour.
    #[test]
    fn colour_change_triggers_render_and_base_rebuild() {
        use crate::devices::DeviceColor;
        let mut state = ActionState::new(config());
        let mut dev = device("Chat");
        dev.color = Some(DeviceColor {
            red: 40,
            green: 160,
            blue: 220,
        });
        state.device = Some(dev.clone());
        assert!(state.needs_render());
        assert!(!state.needs_render());

        let base_hash = state.base_hash();
        *state.cached_base.write() = Some(base_render(base_hash));

        dev.color = Some(DeviceColor {
            red: 220,
            green: 40,
            blue: 40,
        });
        state.device = Some(dev);
        assert!(state.needs_render());
        assert!(state.cached_base_for(state.base_hash()).is_none());
    }

    /// Buttons draw no meter, so a level change must not redraw an identical image.
    #[test]
    fn meter_change_does_not_redraw_a_button() {
        let mut config = config();
        config.action_type = ActionType::Button;
        assert!(config.meters_enabled, "on by default, for buttons too");
        let mut state = ActionState::new(config);
        assert!(state.needs_render());
        state.set_meter(17);
        assert!(!state.needs_render());
    }

    /// The render loop asks for the icon on every frame, so an unchanged file must come from the
    /// cache, and an edited or deleted one must not.
    #[test]
    fn icon_files_are_decoded_once_until_they_change() {
        let path = std::env::temp_dir().join(format!("deckweaver-icon-{}.png", std::process::id()));
        let path_str = path.to_str().unwrap();
        let state = ActionState::new(config());
        let load = || state.get_cached_icon(None, Some(path_str), 64.0);

        assert!(load().is_none(), "no file yet");
        std::fs::write(&path, png(8)).unwrap();
        let first = load().expect("decoded icon");
        assert_eq!((first.width, first.height), (64, 64));
        assert!(
            Arc::ptr_eq(&first, &load().unwrap()),
            "served from the cache"
        );

        std::fs::write(&path, png(300)).unwrap();
        assert!(
            !Arc::ptr_eq(&first, &load().unwrap()),
            "edited file is reloaded"
        );

        std::fs::write(&path, b"not an image").unwrap();
        assert!(load().is_none());
        assert!(
            matches!(&*state.cached_icon.read(), Some((_, None))),
            "a broken icon is remembered instead of being decoded every frame"
        );

        std::fs::remove_file(&path).unwrap();
        assert!(load().is_none(), "deleted file drops the icon");
    }
}
