use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use base64::{Engine as _, engine::general_purpose::STANDARD};
use deckweaver_core::{
    ActionConfig, ActionType, ControllerKind, DeckWeaverCore, DeviceType as CoreDeviceType,
    FOCUSED_DEVICE_ID, FilterKind, Role, SoundDevice, SoundSettings, action_dimensions,
    populate_common_fields,
};
use image::codecs::png::PngEncoder;
use image::{ColorType, ImageEncoder};
use once_cell::sync::OnceCell;
use openaction::{Instance, get_instance};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use serde_json::json;

static CORE: OnceCell<DeckWeaverCore> = OnceCell::new();

/// Every visible action's settings, for what is changed outside its property inspector.
static SETTINGS: Mutex<Option<HashMap<String, ActionSettings>>> = Mutex::new(None);

/// The engine, started on first use.
pub fn core() -> &'static DeckWeaverCore {
    CORE.get_or_init(|| {
        let engine = DeckWeaverCore::new();
        engine.clips().set_trimmer(crate::trim_window::open);
        engine.start();
        spawn_update_loop();
        engine
    })
}

fn controller_kind(instance: &Instance) -> ControllerKind {
    if instance.controller.eq_ignore_ascii_case("Encoder") {
        ControllerKind::Encoder
    } else {
        ControllerKind::Keypad
    }
}

/// Dimensions used by the shared renderer and sent to OpenDeck via setImage.
pub fn dimensions_for_instance(instance: &Instance, action_type: ActionType) -> (u32, u32) {
    action_dimensions(action_type, controller_kind(instance))
}

fn spawn_update_loop() {
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_millis(33)).await;
            let updates = core().get_pending_updates();
            for (action_id, update) in updates {
                let Some(instance) = get_instance(action_id).await else {
                    continue;
                };

                if let Some(bytes) = update.image
                    && let Some(width) = update.width
                    && let Some(height) = update.height
                    && let Some(data_uri) = rgba_to_data_uri(&bytes, width, height)
                {
                    if controller_kind(&instance) == ControllerKind::Encoder {
                        // An encoder's LCD strip draws from the layout, fed by setFeedback.
                        let feedback = json!({"img": data_uri});
                        let _ = instance.set_feedback(&feedback).await;
                    }
                    // Keys draw from the state image, and encoders need it too: setFeedback only
                    // reaches the LCD strip, while OpenDeck's UI draws encoder slots with the same
                    // square-canvas path as keypad keys, off the state image, and never reads the
                    // parsed layout. Without this the UI is stuck on the manifest's
                    // actionDefaultImage while the hardware animates. Harmless for the strip
                    // itself: OpenDeck only falls back to these bytes when an action has no
                    // encoder config, and while it does feed a differing state image to the
                    // renderer as an icon override, that override is dropped unless the layout
                    // declares an "icon" pixmap item (ours doesn't).
                    let _ = instance.set_image(Some(data_uri), None).await;
                }

                // Both the strip and the keys draw the device name themselves. A key's title is
                // cleared instead of left alone because older versions put the name there, and
                // OpenDeck keeps titles in the profile.
                if update.label.is_some() {
                    let _ = instance.set_title(Some(String::new()), None).await;
                }
            }
        }
    });
}

fn rgba_to_data_uri(rgba: &[u8], width: u32, height: u32) -> Option<String> {
    let mut png = Vec::new();
    PngEncoder::new(&mut png)
        .write_image(rgba, width, height, ColorType::Rgba8.into())
        .ok()?;
    Some(format!("data:image/png;base64,{}", STANDARD.encode(png)))
}

#[derive(Serialize, Deserialize, Default, Clone)]
#[serde(default)]
pub struct ActionSettings {
    pub device_id: Option<String>,
    pub device_type: Option<String>,
    /// `None` until the inspector has stored a value, so an untouched action gets the default
    /// step while an explicit 0 still means "mute toggle" on the keys that support it.
    pub volume_step: Option<i8>,
    /// `None` means on, for the same reason as `show_volume`: the inspector shows the box ticked
    /// until the user unticks it, so an action never opened in the inspector must match.
    pub meters_enabled: Option<bool>,
    pub meter_invert_color: Option<bool>,
    pub meter_color: Option<Vec<u8>>,
    pub volume_bar_color: Option<Vec<u8>>,
    pub icon_fa: Option<String>,
    pub icon_path: Option<String>,
    pub source_mix: Option<String>,
    pub mute_profile_index: u8,
    pub mute_profile_data: Option<String>,
    pub orientation: Option<String>,
    pub hardware_device_node_id: Option<u32>,
    pub hardware_device_description: Option<String>,
    /// Knob only. `None` means on: an action whose property inspector has never been opened
    /// should match the renderer's own default rather than silently hiding the readout. Kept as
    /// an `Option` so the derived `Default` — used as a fallback on the touch-tap path — agrees
    /// with what serde produces for absent settings.
    pub show_volume: Option<bool>,
    /// Route toggle: the target the source in `device_id` is routed into. Send app: the channel the
    /// app goes to.
    pub route_target_id: Option<String>,
    /// Default device only: set the input rather than the output.
    pub is_input: Option<bool>,
    /// Filter actions only: gain, noise or bleep. `None` means gain.
    pub filter: Option<String>,
    /// Volume keys: milliseconds between steps while the key is held. `None` uses the default.
    pub hold_repeat_ms: Option<u32>,
    /// Knob only. When set, a touch-strip tap toggles mute and a dial press cycles the mute
    /// profile (hold toggles the mix), the reverse of the default. `None` means off.
    pub swap_press_and_tap: Option<bool>,
    /// Clip and sound actions only.
    pub sound: Option<SoundSettings>,
    /// Set for the renderer by [`ActionSettings::as_switch_key`], never stored.
    #[serde(skip)]
    pub is_switch_key: bool,
    /// Set for the renderer by the action, never stored.
    #[serde(skip)]
    pub role: Role,
}

impl ActionSettings {
    /// The step a key or dial should use. On a signed action (volume keys) an explicit 0 is kept,
    /// because there it means "mute toggle". On an unsigned one (knobs) 0 means nothing, and
    /// v0.7.4 wrote `"volume_step": 0` into every knob it touched, so 0 falls back to the default
    /// there instead of becoming a 1% step.
    pub fn normalized_volume_step(&self, signed: bool, default: i8, min: i8, max: i8) -> i8 {
        let value = match self.volume_step {
            None => default,
            Some(0) if !signed => default,
            Some(step) if !signed => step.saturating_abs(),
            Some(step) => step,
        };
        value.clamp(min, max)
    }

    /// Settings for a key that is a toggle rather than a volume step (the route toggle): a step
    /// of 0 makes the shared button renderer draw it without a +/- symbol.
    pub fn as_toggle_key(&self) -> Self {
        self.with_volume_step(0)
    }

    /// Settings for the output/input switches, which change neither volume nor mute.
    pub fn as_switch_key(&self) -> Self {
        Self {
            is_switch_key: true,
            ..self.as_toggle_key()
        }
    }

    /// The app a send key moves. Until one is chosen, the one in use.
    pub fn app_to_send(&self) -> &str {
        self.device_id.as_deref().unwrap_or(FOCUSED_DEVICE_ID)
    }

    pub fn filter_kind(&self) -> FilterKind {
        self.filter
            .as_deref()
            .and_then(FilterKind::parse)
            .unwrap_or(FilterKind::Gain)
    }

    /// Step in dB for a gain key, where 0 switches the filter on and off. That is all a key does
    /// with the other filters.
    pub fn filter_key_step(&self) -> i8 {
        match self.filter_kind() {
            FilterKind::Gain => self.normalized_volume_step(true, 3, -12, 12),
            FilterKind::Noise | FilterKind::Bleep => 0,
        }
    }

    /// Step in dB per detent of a filter dial.
    pub fn filter_dial_step(&self) -> i8 {
        self.normalized_volume_step(false, 1, 1, 12)
    }

    /// A copy with `volume_step` resolved, as handed to the renderer.
    pub fn with_volume_step(&self, step: i8) -> Self {
        Self {
            volume_step: Some(step),
            ..self.clone()
        }
    }

    /// Step for a volume key: -20..=20, where 0 is a mute toggle.
    pub fn key_volume_step(&self) -> i8 {
        self.normalized_volume_step(true, 5, -20, 20)
    }

    /// Step per knob detent: 1..=20. Direction comes from the rotation, so the sign is dropped.
    pub fn knob_volume_step(&self) -> i8 {
        self.normalized_volume_step(false, 5, 1, 20)
    }

    /// Time between repeated steps while a volume key is held, kept within a sane range so a
    /// typo in the inspector can neither flood PipeWeaver nor make holding pointless.
    pub fn hold_repeat_interval(&self) -> std::time::Duration {
        let ms = self
            .hold_repeat_ms
            .unwrap_or(crate::key_repeat::DEFAULT_REPEAT_MS)
            .clamp(
                crate::key_repeat::MIN_REPEAT_MS,
                crate::key_repeat::MAX_REPEAT_MS,
            );
        std::time::Duration::from_millis(ms as u64)
    }

    /// Step for a slider half. Its sign picks the half (positive = top), so it can never be 0;
    /// an explicit 0 falls back to the default rather than producing a key that does nothing.
    pub fn slider_volume_step(&self) -> i8 {
        match self.key_volume_step() {
            0 => 5,
            step => step,
        }
    }

    /// Knob: whether the dial press and the touch-strip tap trade jobs.
    pub fn swaps_press_and_tap(&self) -> bool {
        self.swap_press_and_tap.unwrap_or(false)
    }

    /// Knob on a source: whether it addresses PipeWeaver's mix B rather than mix A.
    pub fn is_mix_b(&self) -> bool {
        self.source_mix.as_deref() == Some("B")
    }

    pub fn parse_device_type(&self) -> Option<CoreDeviceType> {
        match self.device_type.as_deref() {
            Some("source") => Some(CoreDeviceType::Source),
            Some("target") => Some(CoreDeviceType::Target),
            _ => None,
        }
    }

    fn color_tuple(value: &Option<Vec<u8>>) -> Option<(u8, u8, u8, u8)> {
        let color = value.as_ref()?;
        match color.len() {
            3 => Some((color[0], color[1], color[2], 255)),
            n if n >= 4 => Some((color[0], color[1], color[2], color[3])),
            _ => None,
        }
    }

    pub fn mute_profile_data(&self) -> Vec<bool> {
        let Some(raw) = self.mute_profile_data.as_ref() else {
            return vec![false, false];
        };
        serde_json::from_str::<Vec<bool>>(raw).unwrap_or_else(|_| vec![false, false])
    }
}

fn build_config(
    action_id: String,
    action_type: ActionType,
    settings: &ActionSettings,
    width: u32,
    height: u32,
) -> ActionConfig {
    let mut config = ActionConfig::new(action_id, action_type, width, height);
    let icon_fa = settings.icon_fa.as_deref().filter(|slug| !slug.is_empty());
    // A Font Awesome icon takes precedence over an image path.
    let icon_path = if icon_fa.is_some() {
        None
    } else {
        settings.icon_path.clone()
    };
    populate_common_fields(
        &mut config,
        settings.device_id.clone(),
        settings.parse_device_type(),
        settings.volume_step.unwrap_or(5),
        settings.meters_enabled.unwrap_or(true),
        settings.meter_invert_color.unwrap_or(true),
        ActionSettings::color_tuple(&settings.volume_bar_color),
        ActionSettings::color_tuple(&settings.meter_color),
        icon_path,
        settings.orientation.clone(),
    );

    if let Some(slug) = icon_fa {
        config.icon_png = crate::fa_icons::fa_icon_to_png(slug).map(Into::into);
    }

    // The update loop clears the key's title, so the name is ours to draw.
    config.show_name = true;
    config.button_overlay = !settings.is_switch_key;
    config.role = settings.role;
    config.route_target_id = settings.route_target_id.clone().filter(|id| !id.is_empty());

    if matches!(settings.role, Role::Clip | Role::Sound | Role::Clips) {
        config.sound = Some(Arc::new(settings.sound.clone().unwrap_or_default()));
    }

    if action_type == ActionType::Knob {
        config.apply_knob_settings(
            settings.is_mix_b(),
            settings.mute_profile_index,
            settings.mute_profile_data(),
            settings.show_volume.unwrap_or(true),
        );
    }

    config
}

pub fn build_config_for_instance(
    instance: &Instance,
    action_type: ActionType,
    settings: &ActionSettings,
) -> ActionConfig {
    let (width, height) = dimensions_for_instance(instance, action_type);
    build_config(
        instance.instance_id.to_string(),
        action_type,
        settings,
        width,
        height,
    )
}

pub fn register_instance(instance: &Instance, action_type: ActionType, settings: &ActionSettings) {
    let mut config = build_config_for_instance(instance, action_type, settings);
    let core = core();

    if config.device_type.is_none()
        && let Some(device_id) = config.device_id.as_deref()
    {
        config.device_type = core.infer_device_type(device_id, action_type == ActionType::Button);
    }

    core.register_action(config);
}

pub fn update_instance(instance: &Instance, action_type: ActionType, settings: &ActionSettings) {
    let config = build_config_for_instance(instance, action_type, settings);
    core().update_action(&instance.instance_id.to_string(), config);
}

/// The output/input switch keys: put the saved hardware device on the saved PipeWeaver device.
pub fn switch_hardware_device(settings: &ActionSettings, is_input: bool) {
    let core = core();
    let node_id = core.resolve_hardware_node(
        settings.hardware_device_description.as_deref(),
        settings.hardware_device_node_id,
        is_input,
    );
    if let (Some(device_id), Some(node_id)) = (settings.device_id.as_deref(), node_id) {
        core.switch_physical_hardware_device(device_id, node_id, is_input);
    }
}

pub async fn send_devices(instance: &Instance) -> openaction::OpenActionResult<()> {
    let payload = {
        let core = core();
        serde_json::json!({
            "event": "devices",
            "available": core.is_available(),
            "sources": core.get_sources(),
            "targets": core.get_targets(),
            "outputHardware": core.get_output_hardware_devices(),
            "inputHardware": core.get_input_hardware_devices(),
            "filtersSupported": core.supports_filters(),
        })
    };
    instance.send_to_property_inspector(payload).await
}

/// Applications currently playing audio, for the app actions' picker.
///
/// Built by hand rather than deriving `Serialize` on `AppStream` so the wire shape stays a
/// deliberate choice: the picker needs a stable id to store and a name to show, and nothing else
/// the backend happens to track.
pub async fn send_apps(instance: &Instance) -> openaction::OpenActionResult<()> {
    let payload = {
        let core = core();
        let apps: Vec<serde_json::Value> = core
            .get_apps()
            .into_iter()
            .map(|app| {
                serde_json::json!({
                    "id": app.device_id(),
                    "key": app.key,
                    "name": app.name,
                    "volume": app.volume,
                    "muted": app.is_muted,
                    "iconName": app.icon_name,
                    "routedTo": app.routed_to,
                })
            })
            .collect();

        serde_json::json!({
            "event": "apps",
            "available": core.is_pulse_available(),
            "apps": apps,
            // Lets the picker offer "focused application" only where it can actually work, and
            // show what it currently resolves to.
            "focusId": FOCUSED_DEVICE_ID,
            "focusAvailable": core.is_focus_tracking_available(),
            "focusedApp": core.focused_app_name(),
        })
    };
    instance.send_to_property_inspector(payload).await
}

/// Everything that can be recorded or played into, for the clip and sound actions' pickers.
pub async fn send_sound_devices(instance: &Instance) -> openaction::OpenActionResult<()> {
    // Asks the sound server and waits for its answer.
    let (sources, outputs) = tokio::task::spawn_blocking(deckweaver_core::sound_devices)
        .await
        .unwrap_or_default();
    let list = |devices: &[SoundDevice]| -> Vec<serde_json::Value> {
        let entry = |device: &SoundDevice| json!({"id": device.name, "name": device.label, "isMonitor": device.is_monitor});
        devices.iter().map(entry).collect()
    };
    let payload = json!({
        "event": "soundDevices",
        "available": !outputs.is_empty(),
        "sources": list(&sources),
        "outputs": list(&outputs),
    });
    instance.send_to_property_inspector(payload).await
}

pub fn remember_settings(instance: &Instance, settings: &ActionSettings) {
    let mut all = SETTINGS.lock();
    let all = all.get_or_insert_default();
    all.insert(instance.instance_id.to_string(), settings.clone());
}

/// The settings of a visible action as they are now.
pub fn current_settings(instance_id: &str) -> Option<ActionSettings> {
    SETTINGS.lock().as_ref()?.get(instance_id).cloned()
}

pub fn unregister_instance(instance: &Instance) {
    if let Some(all) = SETTINGS.lock().as_mut() {
        all.remove(&instance.instance_id.to_string());
    }
    core().unregister_action(&instance.instance_id.to_string());
}

pub async fn handle_pi_message(
    instance: &Instance,
    payload: &serde_json::Value,
) -> openaction::OpenActionResult<()> {
    match payload.get("event").and_then(|v| v.as_str()) {
        Some("refreshDevices") => send_devices(instance).await,
        Some("refreshApps") => send_apps(instance).await,
        Some("refreshSoundDevices") => send_sound_devices(instance).await,
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::ActionSettings;

    fn with_step(step: Option<i8>) -> ActionSettings {
        ActionSettings {
            volume_step: step,
            ..Default::default()
        }
    }

    #[test]
    fn unset_step_uses_the_default() {
        assert_eq!(with_step(None).normalized_volume_step(true, 5, -20, 20), 5);
        assert_eq!(with_step(None).normalized_volume_step(false, 5, 1, 20), 5);
    }

    #[test]
    fn explicit_zero_is_a_mute_key_on_signed_actions() {
        assert_eq!(
            with_step(Some(0)).normalized_volume_step(true, 5, -20, 20),
            0
        );
    }

    #[test]
    fn negative_steps_survive_on_signed_actions() {
        assert_eq!(
            with_step(Some(-10)).normalized_volume_step(true, 5, -20, 20),
            -10
        );
        assert_eq!(
            with_step(Some(-10)).normalized_volume_step(false, 5, 1, 20),
            10
        );
    }

    #[test]
    fn zero_falls_back_to_the_default_on_knobs() {
        // v0.7.4 persisted `"volume_step": 0` on every knob press; that must stay a 5% detent
        assert_eq!(
            with_step(Some(0)).normalized_volume_step(false, 5, 1, 20),
            5
        );
    }

    #[test]
    fn toggle_keys_render_without_a_volume_symbol() {
        assert_eq!(with_step(None).as_toggle_key().volume_step, Some(0));
        assert_eq!(with_step(Some(7)).as_toggle_key().volume_step, Some(0));
        let switch = with_step(None).as_switch_key();
        assert_eq!((switch.volume_step, switch.is_switch_key), (Some(0), true));
    }

    #[test]
    fn only_gain_keys_have_a_step() {
        let filter = |filter: Option<&str>, step| ActionSettings {
            filter: filter.map(str::to_string),
            ..with_step(step)
        };
        assert_eq!(filter(None, None).filter_key_step(), 3);
        assert_eq!(filter(Some("gain"), Some(-20)).filter_key_step(), -12);
        assert_eq!(filter(Some("gain"), Some(0)).filter_key_step(), 0);
        assert_eq!(filter(Some("bleep"), Some(5)).filter_key_step(), 0);
        assert_eq!(filter(Some("noise"), None).filter_dial_step(), 1);
        assert_eq!(filter(Some("noise"), Some(-4)).filter_dial_step(), 4);
    }

    #[test]
    fn key_and_knob_steps_keep_their_zero_rules() {
        assert_eq!(with_step(Some(0)).key_volume_step(), 0);
        assert_eq!(with_step(Some(-30)).key_volume_step(), -20);
        assert_eq!(with_step(Some(0)).knob_volume_step(), 5);
        assert_eq!(with_step(Some(-30)).knob_volume_step(), 20);
        assert_eq!(with_step(Some(3)).with_volume_step(9).volume_step, Some(9));
    }

    #[test]
    fn slider_never_gets_a_zero_step() {
        assert_eq!(with_step(Some(0)).slider_volume_step(), 5);
        assert_eq!(with_step(Some(-5)).slider_volume_step(), -5);
    }

    #[test]
    fn hold_repeat_interval_defaults_and_clamps() {
        use std::time::Duration;
        let mut settings = ActionSettings::default();
        assert_eq!(settings.hold_repeat_interval(), Duration::from_millis(400));
        settings.hold_repeat_ms = Some(150);
        assert_eq!(settings.hold_repeat_interval(), Duration::from_millis(150));
        settings.hold_repeat_ms = Some(1);
        assert_eq!(settings.hold_repeat_interval(), Duration::from_millis(50));
        settings.hold_repeat_ms = Some(60_000);
        assert_eq!(settings.hold_repeat_interval(), Duration::from_millis(1000));
    }

    #[test]
    fn stored_number_deserializes_as_a_step() {
        let settings: ActionSettings = serde_json::from_str(r#"{"volume_step": 0}"#).unwrap();
        assert_eq!(settings.volume_step, Some(0));
        let settings: ActionSettings = serde_json::from_str("{}").unwrap();
        assert_eq!(settings.volume_step, None);
    }
}
