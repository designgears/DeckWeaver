//! PyO3 wrappers around deckweaver-core.

//!
//! main.py is the only consumer, so this exposes just what it uses; the two change together.

use std::sync::Arc;

use deckweaver_core::{
    CLIP_SECONDS, action_dimensions as core_action_dimensions, ActionConfig as CoreActionConfig,
    ActionType as CoreActionType, ControllerKind, DeckWeaverCore as CoreEngine,
    Device as CoreDevice, DeviceType as CoreDeviceType, FilterChange, FilterKind,
    HardwareDevice as CoreHardwareDevice, Role, SOUND_EXTENSIONS, SavedHardware, SoundDevice, SoundSettings,
    Trim, TrimCursor, TrimEditor as CoreTrimEditor, TrimKey, TrimRequest, VERSION, folder_path,
};
use parking_lot::Mutex;
use pyo3::basic::CompareOp;
use pyo3::exceptions::PyValueError;
use pyo3::prelude::*;
use pyo3::types::{PyBytes, PyDict};

#[pyclass(from_py_object)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ActionType {
    Knob,
    Slider,
    Button,
}

#[pymethods]
impl ActionType {
    #[staticmethod]
    fn knob() -> Self {
        ActionType::Knob
    }

    #[staticmethod]
    fn slider() -> Self {
        ActionType::Slider
    }

    #[staticmethod]
    fn button() -> Self {
        ActionType::Button
    }

    fn __repr__(&self) -> &'static str {
        match self {
            ActionType::Knob => "ActionType.Knob",
            ActionType::Slider => "ActionType.Slider",
            ActionType::Button => "ActionType.Button",
        }
    }

    fn __richcmp__(&self, other: &Self, op: CompareOp) -> bool {
        match op {
            CompareOp::Eq => self == other,
            CompareOp::Ne => self != other,
            _ => false,
        }
    }

    fn __hash__(&self) -> u64 {
        match self {
            ActionType::Knob => 0,
            ActionType::Slider => 1,
            ActionType::Button => 2,
        }
    }
}

impl From<ActionType> for CoreActionType {
    fn from(value: ActionType) -> Self {
        match value {
            ActionType::Knob => CoreActionType::Knob,
            ActionType::Slider => CoreActionType::Slider,
            ActionType::Button => CoreActionType::Button,
        }
    }
}

impl From<CoreActionType> for ActionType {
    fn from(value: CoreActionType) -> Self {
        match value {
            CoreActionType::Knob => ActionType::Knob,
            CoreActionType::Slider => ActionType::Slider,
            CoreActionType::Button => ActionType::Button,
        }
    }
}

/// A render/behaviour config for one action. Wraps the core config directly, so a field added to
/// the core needs no copying here; Python only gets setters for the fields main.py fills in.
#[pyclass(from_py_object)]
#[derive(Debug, Clone)]
pub struct ActionConfig {
    inner: CoreActionConfig,
}

#[pymethods]
impl ActionConfig {
    #[new]
    #[pyo3(signature = (action_id, action_type, width=200, height=100))]
    fn new(action_id: String, action_type: ActionType, width: u32, height: u32) -> Self {
        Self {
            inner: CoreActionConfig::new(action_id, action_type.into(), width, height),
        }
    }

    fn apply_knob_settings(
        &mut self,
        source_mix_b: bool,
        mute_profile_index: u8,
        mute_profile_data: Vec<bool>,
        show_volume: bool,
    ) {
        self.inner.apply_knob_settings(
            source_mix_b,
            mute_profile_index,
            mute_profile_data,
            show_volume,
        );
    }

    #[setter]
    fn set_device_id(&mut self, value: Option<String>) {
        self.inner.device_id = value;
    }

    #[setter]
    fn set_device_type(&mut self, value: Option<DeviceType>) {
        self.inner.device_type = value.map(DeviceType::into_core);
    }

    #[setter]
    fn set_volume_step(&mut self, value: i8) {
        self.inner.volume_step = value;
    }

    #[setter]
    fn set_meters_enabled(&mut self, value: bool) {
        self.inner.meters_enabled = value;
    }

    #[setter]
    fn set_meter_invert(&mut self, value: bool) {
        self.inner.meter_invert = value;
    }

    #[setter]
    fn set_volume_bar_color(&mut self, value: Option<(u8, u8, u8, u8)>) {
        self.inner.volume_bar_color = value;
    }

    #[setter]
    fn set_meter_color(&mut self, value: Option<(u8, u8, u8, u8)>) {
        self.inner.meter_color = value;
    }

    #[setter]
    fn set_orientation(&mut self, value: String) {
        self.inner.orientation = value;
    }

    #[setter]
    fn set_is_top(&mut self, value: bool) {
        self.inner.is_top = value;
    }

    #[setter]
    fn set_icon_path(&mut self, value: Option<String>) {
        self.inner.icon_path = value;
    }

    /// Show the hardware device a key moves `device_id` to, and whether it is there.
    fn use_hardware_switch(
        &mut self,
        is_input: bool,
        description: Option<String>,
        name: Option<String>,
        node_id: Option<u32>,
    ) {
        self.inner.role = Role::Switch { is_input };
        self.inner.hardware = SavedHardware::new(description, name, node_id);
    }

    /// Route toggle: the target whose route from `device_id` the key flips. Send app: the channel
    /// the app goes to.
    #[setter]
    fn set_route_target_id(&mut self, value: Option<String>) {
        self.inner.route_target_id = value;
    }

    /// Show whether the app in `device_id` plays into the channel in `route_target_id`.
    fn use_send_app(&mut self) {
        self.inner.role = Role::SendApp;
    }

    /// Show whether `device_id` is the system's default output or input.
    fn use_default_device(&mut self, is_input: bool) {
        self.inner.role = Role::DefaultDevice { is_input };
    }

    /// Show a filter of the device instead of its volume: "gain", "noise" or "bleep".
    fn use_filter(&mut self, filter: &str) -> PyResult<()> {
        self.inner.role = Role::Filter(filter_kind(filter)?);
        Ok(())
    }

    /// A "clip" key, a "sound" key or a "clips" dial, with its settings as JSON.
    fn use_sound(&mut self, action: &str, settings: &str) -> PyResult<()> {
        self.inner.role = match action {
            "clip" => Role::Clip,
            "sound" => Role::Sound,
            "clips" => Role::Clips,
            _ => return Err(PyValueError::new_err(format!("unknown action {action:?}"))),
        };
        let settings: SoundSettings = serde_json::from_str(settings)
            .map_err(|error| PyValueError::new_err(format!("sound settings: {error}")))?;
        self.inner.sound = Some(Arc::new(settings));
        Ok(())
    }
}

fn filter_kind(filter: &str) -> PyResult<FilterKind> {
    FilterKind::parse(filter)
        .ok_or_else(|| PyValueError::new_err(format!("unknown filter {filter:?}")))
}

#[pyclass(from_py_object)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DeviceType {
    Source,
    Target,
}

#[pymethods]
impl DeviceType {
    #[staticmethod]
    fn source() -> Self {
        DeviceType::Source
    }

    #[staticmethod]
    fn target() -> Self {
        DeviceType::Target
    }

    fn __repr__(&self) -> &'static str {
        match self {
            DeviceType::Source => "DeviceType.Source",
            DeviceType::Target => "DeviceType.Target",
        }
    }

    fn __richcmp__(&self, other: &Self, op: CompareOp) -> bool {
        match op {
            CompareOp::Eq => self == other,
            CompareOp::Ne => self != other,
            _ => false,
        }
    }

    fn __hash__(&self) -> u64 {
        match self {
            DeviceType::Source => 0,
            DeviceType::Target => 1,
        }
    }

    fn is_source(&self) -> bool {
        matches!(self, DeviceType::Source)
    }

    fn is_target(&self) -> bool {
        matches!(self, DeviceType::Target)
    }
}

impl DeviceType {
    fn from_core(value: CoreDeviceType) -> Self {
        match value {
            CoreDeviceType::Source => DeviceType::Source,
            CoreDeviceType::Target => DeviceType::Target,
        }
    }

    fn into_core(self) -> CoreDeviceType {
        match self {
            DeviceType::Source => CoreDeviceType::Source,
            DeviceType::Target => CoreDeviceType::Target,
        }
    }
}

#[pyclass]
#[derive(Debug, Clone)]
pub struct DeviceColor {
    #[pyo3(get)]
    pub red: u8,
    #[pyo3(get)]
    pub green: u8,
    #[pyo3(get)]
    pub blue: u8,
}

/// An application currently playing audio, aggregated across all of its streams.
#[pyclass]
#[derive(Debug, Clone)]
pub struct AppStream {
    /// Device id to store on an action, e.g. "app:msedge".
    #[pyo3(get)]
    pub id: String,
    /// Stable identity across restarts, normally the process binary.
    #[pyo3(get)]
    pub key: String,
    #[pyo3(get)]
    pub name: String,
    #[pyo3(get)]
    pub volume: u8,
    #[pyo3(get)]
    pub is_muted: bool,
    /// `application.icon_name`, suitable for an XDG icon theme lookup.
    #[pyo3(get)]
    pub icon_name: Option<String>,
    /// Channel this app plays into, e.g. the PipeWeaver target.
    #[pyo3(get)]
    pub routed_to: Option<String>,
    /// Host pids behind this app's streams. Empty when the app is sandboxed and reported a pid
    /// from its own namespace, which is discarded as unusable.
    #[pyo3(get)]
    pub pids: Vec<u32>,
}

#[pymethods]
impl AppStream {
    fn __repr__(&self) -> String {
        format!(
            "AppStream(id={:?}, name={:?}, volume={}, is_muted={})",
            self.id, self.name, self.volume, self.is_muted
        )
    }
}

impl AppStream {
    fn from_core(app: deckweaver_core::AppStream) -> Self {
        Self {
            id: app.device_id(),
            key: app.key,
            name: app.name,
            volume: app.volume,
            is_muted: app.is_muted,
            icon_name: app.icon_name,
            routed_to: app.routed_to,
            pids: app.pids,
        }
    }
}

#[pyclass]
#[derive(Debug, Clone)]
pub struct Device {
    #[pyo3(get)]
    pub id: String,
    #[pyo3(get)]
    pub name: String,
    #[pyo3(get)]
    pub device_type: DeviceType,
    #[pyo3(get)]
    pub is_physical: bool,
    #[pyo3(get)]
    pub volume: u8,
    #[pyo3(get)]
    pub is_muted: bool,
    #[pyo3(get)]
    pub color: Option<DeviceColor>,
    #[pyo3(get)]
    pub source_mix_a_volume: Option<u8>,
    #[pyo3(get)]
    pub source_mix_b_volume: Option<u8>,
    #[pyo3(get)]
    pub source_mix_a_muted: Option<bool>,
    #[pyo3(get)]
    pub source_mix_b_muted: Option<bool>,
    #[pyo3(get)]
    pub source_mute_a_all: Option<bool>,
    #[pyo3(get)]
    pub source_mute_b_all: Option<bool>,
    #[pyo3(get)]
    pub source_mute_a_target_count: Option<u8>,
    #[pyo3(get)]
    pub source_mute_b_target_count: Option<u8>,
    #[pyo3(get)]
    pub source_volumes_linked: Option<bool>,
    #[pyo3(get)]
    pub target_mix_b: Option<bool>,
}

impl Device {
    fn from_core(device: CoreDevice) -> Self {
        Self {
            id: device.id,
            name: device.name,
            device_type: DeviceType::from_core(device.device_type),
            is_physical: device.is_physical,
            volume: device.volume,
            is_muted: device.is_muted,
            color: device.color.map(|c| DeviceColor {
                red: c.red,
                green: c.green,
                blue: c.blue,
            }),
            source_mix_a_volume: device.source_mix_a_volume,
            source_mix_b_volume: device.source_mix_b_volume,
            source_mix_a_muted: device.source_mix_a_muted,
            source_mix_b_muted: device.source_mix_b_muted,
            source_mute_a_all: device.source_mute_a_all,
            source_mute_b_all: device.source_mute_b_all,
            source_mute_a_target_count: device.source_mute_a_target_count,
            source_mute_b_target_count: device.source_mute_b_target_count,
            source_volumes_linked: device.source_volumes_linked,
            target_mix_b: device.target_mix_b,
        }
    }
}

#[pyclass]
#[derive(Debug, Clone)]
pub struct HardwareDevice {
    #[pyo3(get)]
    pub node_id: Option<u32>,
    #[pyo3(get)]
    pub name: Option<String>,
    #[pyo3(get)]
    pub description: Option<String>,
    #[pyo3(get)]
    pub attachment_index: Option<usize>,
}

impl HardwareDevice {
    fn from_core(device: CoreHardwareDevice) -> Self {
        Self {
            node_id: device.node_id,
            name: device.name,
            description: device.description,
            attachment_index: device.attachment_index,
        }
    }
}

fn devices(list: Vec<CoreDevice>) -> Vec<Device> {
    list.into_iter().map(Device::from_core).collect()
}

fn hardware_devices(list: Vec<CoreHardwareDevice>) -> Vec<HardwareDevice> {
    list.into_iter().map(HardwareDevice::from_core).collect()
}

/// The trim window without its window, which is main.py's part. See the core's `TrimEditor`.
#[pyclass]
pub struct TrimEditor {
    inner: Mutex<CoreTrimEditor>,
}

#[pymethods]
impl TrimEditor {
    fn title(&self) -> String {
        self.inner.lock().title().to_string()
    }

    fn is_done(&self) -> bool {
        self.inner.lock().is_done()
    }

    fn needs_redraw(&self) -> bool {
        self.inner.lock().needs_redraw()
    }

    /// The CSS name of the pointer.
    fn cursor(&self) -> &'static str {
        match self.inner.lock().cursor() {
            TrimCursor::Default => "default",
            TrimCursor::Pointer => "pointer",
            TrimCursor::Resize => "ew-resize",
        }
    }

    fn pointer_down(&self, x: f32, y: f32) {
        self.inner.lock().pointer_down(x, y);
    }

    fn pointer_moved(&self, x: f32, y: f32) {
        self.inner.lock().pointer_moved(x, y);
    }

    fn pointer_up(&self, x: f32, y: f32) {
        self.inner.lock().pointer_up(x, y);
    }

    fn pointer_left(&self) {
        self.inner.lock().pointer_left();
    }

    fn scroll(&self, dy: f32, pan: bool) {
        self.inner.lock().scroll(dy, pan);
    }

    /// `key` is GDK's name of it. False if it means nothing here.
    fn key(&self, key: &str, fine: bool) -> bool {
        let key = match key {
            "space" => TrimKey::Space,
            "Return" | "KP_Enter" => TrimKey::Enter,
            "Escape" => TrimKey::Escape,
            "Left" => TrimKey::Left,
            "Right" => TrimKey::Right,
            "Home" => TrimKey::Home,
            "End" => TrimKey::End,
            _ => return false,
        };
        self.inner.lock().key(key, fine);
        true
    }

    fn cancel(&self) {
        self.inner.lock().cancel();
    }

    /// A frame of `width` by `height` pixels as RGBA.
    fn render<'a>(
        &self,
        py: Python<'a>,
        width: u32,
        height: u32,
        scale: f32,
        dark: bool,
    ) -> Option<Bound<'a, PyBytes>> {
        let pixels = self.inner.lock().render(width, height, scale, dark)?;
        Some(PyBytes::new(py, &pixels))
    }
}

/// The engine, exposing only what main.py calls.
#[pyclass]
pub struct DeckWeaverCore {
    inner: CoreEngine,
    /// Trim windows main.py has yet to open.
    trims: Arc<Mutex<Vec<TrimRequest>>>,
}

#[pymethods]
impl DeckWeaverCore {
    #[new]
    fn new() -> Self {
        let inner = CoreEngine::new();
        let trims = Arc::new(Mutex::new(Vec::new()));
        let waiting = trims.clone();
        inner.clips().set_trimmer(move |request| waiting.lock().push(request));
        Self { inner, trims }
    }

    fn start(&self) {
        self.inner.start();
    }

    fn stop(&self) {
        self.inner.stop();
    }

    fn register_action(&self, config: ActionConfig) {
        self.inner.register_action(config.inner);
    }

    fn unregister_action(&self, action_id: &str) {
        self.inner.unregister_action(action_id);
    }

    fn update_action(&self, action_id: &str, config: ActionConfig) {
        self.inner.update_action(action_id, config.inner);
    }

    fn get_pending_updates<'a>(&self, py: Python<'a>) -> PyResult<Bound<'a, PyDict>> {
        let updates = self.inner.get_pending_updates();
        let dict = PyDict::new(py);
        for (action_id, update) in updates {
            let entry = PyDict::new(py);
            if let Some(bytes) = update.image {
                entry.set_item("image", PyBytes::new(py, &bytes))?;
                if let Some(w) = update.width {
                    entry.set_item("width", w)?;
                }
                if let Some(h) = update.height {
                    entry.set_item("height", h)?;
                }
            } else {
                entry.set_item("image", py.None())?;
            }
            entry.set_item("label", update.label)?;
            dict.set_item(action_id, entry)?;
        }
        Ok(dict)
    }

    fn is_available(&self) -> bool {
        self.inner.is_available()
    }

    fn get_devices(&self) -> Vec<Device> {
        devices(self.inner.get_devices())
    }

    fn get_sources(&self) -> Vec<Device> {
        devices(self.inner.get_sources())
    }

    fn get_targets(&self) -> Vec<Device> {
        devices(self.inner.get_targets())
    }

    fn get_physical_sources(&self) -> Vec<Device> {
        devices(self.inner.get_physical_sources())
    }

    fn get_physical_targets(&self) -> Vec<Device> {
        devices(self.inner.get_physical_targets())
    }

    #[pyo3(signature = (device_id, device_type=None))]
    fn get_device(&self, device_id: &str, device_type: Option<DeviceType>) -> Option<Device> {
        self.inner
            .get_device(device_id, device_type.map(DeviceType::into_core))
            .map(Device::from_core)
    }

    fn get_output_hardware_devices(&self) -> Vec<HardwareDevice> {
        hardware_devices(self.inner.get_output_hardware_devices())
    }

    fn get_input_hardware_devices(&self) -> Vec<HardwareDevice> {
        hardware_devices(self.inner.get_input_hardware_devices())
    }

    fn infer_device_type(&self, device_id: &str, prefer_target: bool) -> Option<DeviceType> {
        self.inner
            .infer_device_type(device_id, prefer_target)
            .map(DeviceType::from_core)
    }

    #[pyo3(signature = (device_id, delta, device_type=None))]
    fn set_volume_relative(
        &self,
        device_id: &str,
        delta: i8,
        device_type: Option<DeviceType>,
    ) -> bool {
        self.inner
            .set_volume_relative(device_id, delta, device_type.map(DeviceType::into_core))
    }

    #[pyo3(signature = (device_id, device_type=None))]
    fn toggle_mute(&self, device_id: &str, device_type: Option<DeviceType>) -> bool {
        self.inner
            .toggle_mute(device_id, device_type.map(DeviceType::into_core))
    }

    /// True once the sound server is reachable. Independent of `is_available`, which reports the
    /// PipeWeaver connection: app actions work without PipeWeaver running.
    fn is_pulse_available(&self) -> bool {
        self.inner.is_pulse_available()
    }

    /// Applications currently playing audio, sorted by name.
    fn get_apps(&self) -> Vec<AppStream> {
        self.inner
            .get_apps()
            .into_iter()
            .map(AppStream::from_core)
            .collect()
    }

    /// Nudge an app's volume by `delta` percentage points. `device_id` is the `app:`-prefixed id;
    /// returns False if it is not one.
    fn set_app_volume_relative(&self, device_id: &str, delta: i16) -> bool {
        self.inner.set_app_volume_relative(device_id, delta)
    }

    fn toggle_app_mute(&self, device_id: &str) -> bool {
        self.inner.toggle_app_mute(device_id)
    }

    /// True once focus tracking is live. False where no supported compositor was found, which is
    /// how the config UI knows to hide the focus-following option.
    fn is_focus_tracking_available(&self) -> bool {
        self.inner.is_focus_tracking_available()
    }

    /// Name of the app a focus-following action would act on right now, or None when the focused
    /// window's app is not playing anything.
    fn focused_app_name(&self) -> Option<String> {
        self.inner.focused_app_name()
    }

    fn set_source_volume_relative(&self, device_id: &str, mix_b: bool, delta: i8) -> bool {
        self.inner
            .set_source_volume_relative(device_id, mix_b, delta)
    }

    fn set_target_mix(&self, device_id: &str, mix_b: bool) -> bool {
        self.inner.set_target_mix(device_id, mix_b)
    }

    fn toggle_target_mix(&self, device_id: &str) -> bool {
        self.inner.toggle_target_mix(device_id)
    }

    fn toggle_source_volumes_linked(&self, device_id: &str) -> bool {
        self.inner.toggle_source_volumes_linked(device_id)
    }

    fn toggle_mute_profile(&self, config: &ActionConfig) -> Option<bool> {
        self.inner.toggle_mute_profile(&config.inner)
    }

    fn toggle_route(&self, source_id: &str, target_id: &str) -> bool {
        self.inner.toggle_route(source_id, target_id)
    }

    /// The current node id of the hardware device saved in a switch key's settings, or None while
    /// it isn't connected.
    fn resolve_hardware_node(
        &self,
        description: Option<String>,
        name: Option<String>,
        node_id: Option<u32>,
        is_input: bool,
    ) -> Option<u32> {
        let saved = SavedHardware::new(description, name, node_id)?;
        self.inner.resolve_hardware_node(&saved, is_input)
    }

    fn switch_output_hardware_device(&self, target_id: &str, node_id: u32) -> bool {
        self.inner.switch_output_hardware_device(target_id, node_id)
    }

    fn switch_input_hardware_device(&self, source_id: &str, node_id: u32) -> bool {
        self.inner.switch_input_hardware_device(source_id, node_id)
    }

    /// Move an app, or the focused one, to a PipeWeaver channel.
    fn send_app_to_channel(&self, app_id: &str, channel_id: &str) -> bool {
        self.inner.send_app_to_channel(app_id, channel_id)
    }

    /// Make a PipeWeaver device, or hardware as `HARDWARE_DEVICE_PREFIX` and its name, the
    /// system's default.
    fn set_default_device(&self, device_id: &str, is_input: bool) -> bool {
        self.inner.set_default_device(device_id, is_input)
    }

    /// Whether this PipeWeaver has filters, or None while it isn't connected.
    fn supports_filters(&self) -> Option<bool> {
        self.inner.supports_filters()
    }

    fn step_filter(&self, device_id: &str, step: i8, filter: &str) -> PyResult<bool> {
        let change = FilterChange::Step(step);
        Ok(self
            .inner
            .change_filter(device_id, filter_kind(filter)?, change))
    }

    fn toggle_filter(&self, device_id: &str, filter: &str) -> PyResult<bool> {
        let change = FilterChange::Toggle;
        Ok(self
            .inner
            .change_filter(device_id, filter_kind(filter)?, change))
    }

    fn enable_filter(&self, device_id: &str, enabled: bool, filter: &str) -> PyResult<bool> {
        let change = FilterChange::Enable(enabled);
        Ok(self
            .inner
            .change_filter(device_id, filter_kind(filter)?, change))
    }

    fn press_sound(&self, config: &ActionConfig) {
        self.inner.clips().press(&config.inner);
    }

    fn release_sound(&self, config: &ActionConfig) {
        self.inner.clips().release(&config.inner);
    }

    fn turn_clips(&self, config: &ActionConfig, steps: i32) {
        self.inner.clips().turn(&config.inner, steps);
    }

    /// What can be recorded and what can be played into, each as (name, label, is_monitor).
    fn sound_devices(&self, py: Python<'_>) -> (Vec<SoundChoice>, Vec<SoundChoice>) {
        let list = |devices: Vec<SoundDevice>| -> Vec<SoundChoice> {
            let choice = |device: SoundDevice| (device.name, device.label, device.is_monitor);
            devices.into_iter().map(choice).collect()
        };
        let (sources, outputs) = py.detach(deckweaver_core::sound_devices);
        (list(sources), list(outputs))
    }

    /// The trim windows to open since the last call.
    fn take_trims(&self) -> Vec<TrimEditor> {
        let requests = std::mem::take(&mut *self.trims.lock());
        let editor = |request| TrimEditor {
            inner: Mutex::new(CoreTrimEditor::new(request)),
        };
        requests.into_iter().map(editor).collect()
    }

    /// Open the trim window on a file. `done(start, end, gain_db)` gets what was chosen, and is
    /// not called if nothing was.
    fn trim_file(
        &self,
        path: &str,
        start: Option<f32>,
        end: Option<f32>,
        gain_db: f32,
        done: Py<PyAny>,
    ) {
        let trim = Trim {
            start,
            end,
            gain_db,
        };
        self.inner.clips().trim_file(folder_path(Some(path)), trim, move |chosen| {
            Python::attach(|py| {
                if let Some(chosen) = chosen
                    && let Err(error) = done.call1(py, (chosen.start, chosen.end, chosen.gain_db))
                {
                    error.print(py);
                }
            });
        });
    }

    fn get_action_device_name(&self, action_id: &str) -> Option<String> {
        self.inner.get_action_device_name(action_id)
    }
}

/// A device to record from or play into: its name, its label and whether it is what an output plays.
type SoundChoice = (String, String, bool);

#[pyfunction]
#[pyo3(signature = (action_type, is_encoder=false))]
pub fn action_dimensions(action_type: ActionType, is_encoder: bool) -> (u32, u32) {
    let controller = if is_encoder {
        ControllerKind::Encoder
    } else {
        ControllerKind::Keypad
    };
    core_action_dimensions(action_type.into(), controller)
}

pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<DeckWeaverCore>()?;
    m.add_class::<ActionConfig>()?;
    m.add_class::<ActionType>()?;
    m.add_class::<AppStream>()?;
    m.add_class::<Device>()?;
    m.add_class::<DeviceColor>()?;
    m.add_class::<DeviceType>()?;
    m.add_class::<HardwareDevice>()?;
    m.add_class::<TrimEditor>()?;
    m.add_function(wrap_pyfunction!(action_dimensions, m)?)?;
    m.add("VERSION", VERSION)?;
    m.add("SOUND_EXTENSIONS", SOUND_EXTENSIONS.to_vec())?;
    m.add("MAX_BOOST_DB", deckweaver_core::MAX_BOOST_DB)?;
    m.add("CLIP_SECONDS", (*CLIP_SECONDS.start(), *CLIP_SECONDS.end()))?;
    m.add("TRIM_WINDOW_SIZE", deckweaver_core::WINDOW_SIZE)?;
    m.add("TRIM_WINDOW_MIN_SIZE", deckweaver_core::MIN_WINDOW_SIZE)?;
    m.add("FOCUSED_DEVICE_ID", deckweaver_core::FOCUSED_DEVICE_ID)?;
    m.add(
        "HARDWARE_DEVICE_PREFIX",
        deckweaver_core::HARDWARE_DEVICE_PREFIX,
    )?;
    Ok(())
}
