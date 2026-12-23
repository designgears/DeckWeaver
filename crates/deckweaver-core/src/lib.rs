//! DeckWeaver core - PipeWeaver IPC, device state, and image rendering.

mod action;
mod clips;
mod config;
mod core;
mod devices;
mod dimensions;
mod filters;
mod focus;
mod icon_loader;
mod meter;
mod pulse;
mod render;
mod trim;

pub use action::{ActionConfig, ActionState, ActionType, CachedBaseRender, CachedIcon, Role};
pub use clips::{
    CLIP_SECONDS, Clips, MAX_BOOST_DB, Pick, PlayMode, SOUND_EXTENSIONS, Sound, SoundSettings,
    SoundView,
    Tone, Trim, TrimRequest, folder_path,
};
pub use filters::{FilterChange, FilterKind, FilterView};
pub use config::{mute_profile_muted, populate_common_fields};
pub use core::{DeckWeaverCore, PendingUpdate, DEFAULT_PORT, VERSION};
pub use devices::{Device, DeviceColor, DeviceType, HARDWARE_DEVICE_PREFIX, HardwareDevice, HardwareState, SavedHardware, Status};
pub use dimensions::{
    action_dimensions, ControllerKind, ENCODER_ICON_SIZE, ENCODER_STRIP_HEIGHT,
    ENCODER_STRIP_WIDTH, KEYPAD_SIZE,
};
pub use icon_loader::{
    dominant_accent, find_desktop_id_for_app, find_desktop_name_for_app, find_icon_by_name, find_icon_for_app, load_icon_native_png_bytes, load_icon_to_png_bytes,
    svg_data_to_png_bytes,
};
pub use focus::{detect_backend, is_same_or_descendant, Backend, FocusTracker, FocusedWindow};
pub use pulse::{
    app_key_from_device_id, is_focused_device_id, sound_devices, AppStream, PulseBackend,
    SoundDevice, APP_DEVICE_PREFIX,
    FOCUSED_APP_KEY, FOCUSED_DEVICE_ID,
};
pub use meter::METER_SEGMENTS;
pub use render::{
    ButtonRenderer, KEY_ICON_RATIO, KNOB_ICON_SIZE, KeyKind, KnobRenderer, Notice, RenderParams,
    SliderHalf, SliderRenderer, render_sound,
};
pub use trim::{MIN_WINDOW_SIZE, TrimCursor, TrimEditor, TrimKey, WINDOW_SIZE};
