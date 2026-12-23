use enum_map::EnumMap;
use pipeweaver_ipc::commands::PhysicalDevice as PipeweaverPhysicalDevice;
use pipeweaver_profile::{
    Devices, Filter, PhysicalDeviceDescriptor, PhysicalSourceDevice, PhysicalTargetDevice, Profile,
    VirtualSourceDevice, VirtualTargetDevice,
};
use pipeweaver_shared::{DeviceType as PipeweaverDeviceType, Mix, MuteTarget};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use ulid::Ulid;

/// Starts the id a default device key stores for a hardware device. PipeWeaver gives hardware a new
/// id every time it appears, so the rest is the name, which stays the same.
pub const HARDWARE_DEVICE_PREFIX: &str = "hw:";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DeviceType {
    Source,
    Target,
}

impl DeviceType {
    pub fn source() -> Self {
        DeviceType::Source
    }

    pub fn target() -> Self {
        DeviceType::Target
    }

    pub fn is_source(self) -> bool {
        matches!(self, DeviceType::Source)
    }

    pub fn is_target(self) -> bool {
        matches!(self, DeviceType::Target)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Device {
    pub id: String,
    pub name: String,
    pub device_type: DeviceType,
    pub is_physical: bool,
    pub volume: u8,
    pub is_muted: bool,
    pub color: Option<DeviceColor>,
    pub source_mix_a_volume: Option<u8>,
    pub source_mix_b_volume: Option<u8>,
    pub source_mix_a_muted: Option<bool>,
    pub source_mix_b_muted: Option<bool>,
    pub source_mute_a_all: Option<bool>,
    pub source_mute_b_all: Option<bool>,
    pub source_mute_a_target_count: Option<u8>,
    pub source_mute_b_target_count: Option<u8>,
    pub source_volumes_linked: Option<bool>,
    pub target_mix_b: Option<bool>,
}

impl Device {
    /// A device with only a name, for what PipeWeaver has no channel for.
    pub fn plain(id: impl Into<String>, name: String, device_type: DeviceType) -> Self {
        Self {
            id: id.into(),
            name,
            device_type,
            is_physical: false,
            volume: 0,
            is_muted: false,
            color: None,
            source_mix_a_volume: None,
            source_mix_b_volume: None,
            source_mix_a_muted: None,
            source_mix_b_muted: None,
            source_mute_a_all: None,
            source_mute_b_all: None,
            source_mute_a_target_count: None,
            source_mute_b_target_count: None,
            source_volumes_linked: None,
            target_mix_b: None,
        }
    }

    pub fn source_volume_for_mix(&self, mix_b: bool) -> Option<u8> {
        if mix_b {
            self.source_mix_b_volume
        } else {
            self.source_mix_a_volume
        }
    }

    pub fn source_muted_for_mix(&self, mix_b: bool) -> Option<bool> {
        if mix_b {
            self.source_mix_b_muted
        } else {
            self.source_mix_a_muted
        }
    }

    pub fn with_selected_source_mix(mut self, mix_b: bool) -> Self {
        if self.device_type == DeviceType::Source {
            if let Some(volume) = self.source_volume_for_mix(mix_b) {
                self.volume = volume;
            }
            if let Some(is_muted) = self.source_muted_for_mix(mix_b) {
                self.is_muted = is_muted;
            }
        }
        self
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct DeviceColor {
    pub red: u8,
    pub green: u8,
    pub blue: u8,
}

impl DeviceColor {
    pub fn new(red: u8, green: u8, blue: u8) -> Self {
        Self { red, green, blue }
    }

    pub fn rgba(self) -> (u8, u8, u8, u8) {
        (self.red, self.green, self.blue, 255)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HardwareDevice {
    pub node_id: Option<u32>,
    pub name: Option<String>,
    pub description: Option<String>,
    pub attachment_index: Option<usize>,
}

/// A hardware device as an action's settings name it.
///
/// PipeWire hands out node ids anew on every start and replug, so the description is what
/// identifies it, and PipeWire's name for it tells two of the same model apart. The id is what
/// settings from before the name was saved have for that, and stands on its own when no
/// description was saved.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SavedHardware {
    pub description: Option<String>,
    pub name: Option<String>,
    pub node_id: Option<u32>,
}

impl SavedHardware {
    /// `None` without a description or an id, i.e. no device has been chosen.
    pub fn new(
        description: Option<String>,
        name: Option<String>,
        node_id: Option<u32>,
    ) -> Option<Self> {
        let description = description.filter(|text| !text.is_empty());
        (description.is_some() || node_id.is_some()).then_some(Self {
            description,
            name,
            node_id,
        })
    }
}

/// What a switch key's hardware device is doing.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum HardwareState {
    /// The channel is on it.
    InUse,
    /// Connected, for the key to switch to.
    Available,
    #[default]
    Unplugged,
}

/// The part of a hardware description that tells the device from others, for a small key: the
/// monitor behind an HDMI output, else everything but the audio profile.
pub fn short_hardware_name(description: &str) -> &str {
    let description = description.trim();
    if let Some((_, monitor)) = description
        .strip_suffix(']')
        .and_then(|text| text.rsplit_once('['))
        && !monitor.trim().is_empty()
    {
        return monitor.trim();
    }
    let profile = [
        " Analog Stereo",
        " Analog Surround",
        " Analog Mono",
        " Digital Stereo",
        " Digital Surround",
    ]
    .iter()
    .find_map(|profile| description.rfind(profile))
    .or_else(|| description.strip_suffix(" Mono").map(str::len))
    .or_else(|| description.strip_suffix(" Stereo").map(str::len));
    match profile {
        Some(end) if end > 0 => description[..end].trim_end(),
        _ => description,
    }
}

/// The parts of PipeWeaver's `AudioConfiguration` that are used here.
///
/// PipeWeaver's own type requires every field it knows, so reading a status with it only works when
/// the daemon is at least as new as the crate: one field added there and no device would load.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Audio {
    pub profile: Profile,
    pub devices: EnumMap<PipeweaverDeviceType, Vec<PipeweaverPhysicalDevice>>,
    /// The system's default input (`Source`) and output (`Target`).
    #[serde(default)]
    pub defaults_id: EnumMap<PipeweaverDeviceType, Option<Ulid>>,
    /// The apps PipeWeaver knows, by process and then by name.
    #[serde(default)]
    pub applications: EnumMap<PipeweaverDeviceType, Applications>,
    /// Every filter's state and parameters. Missing in versions without filters.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub filter_config: Option<HashMap<Ulid, FilterConfig>>,
}

type Applications = HashMap<String, HashMap<String, Vec<Application>>>;

/// One audio stream of an app.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Application {
    pub node_id: u32,
}

/// What a filter reports. Loosely typed, so a state or value kind added later doesn't keep the
/// whole status from loading.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct FilterConfig {
    pub state: serde_json::Value,
    pub parameters: Vec<FilterParameter>,
}

impl FilterConfig {
    /// Not for a filter that is still starting, or in a state this version doesn't know.
    pub fn failed(&self) -> bool {
        match &self.state {
            serde_json::Value::String(state) => state == "NotFound" || state == "NotCompatible",
            serde_json::Value::Object(state) => {
                state.contains_key("Error") || state.contains_key("FeatureMissing")
            }
            _ => false,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct FilterParameter {
    pub id: u32,
    pub symbol: String,
    /// Tagged with its type: `{"Float32": 3.0}`.
    pub value: serde_json::Value,
}

impl FilterParameter {
    pub fn value(&self) -> Option<&serde_json::Value> {
        self.value.as_object()?.values().next()
    }
}

/// A device that can be the system's default output or input.
#[derive(Debug, Clone)]
pub struct DefaultDevice {
    /// What PipeWeaver calls it right now.
    pub id: Ulid,
    pub device: Device,
    pub is_default: bool,
}

/// The audio streams of an app, sorted by who has to move them to a channel.
#[derive(Debug, Default, PartialEq)]
pub struct AppRoute {
    /// Process and name of what PipeWeaver lists. It moves these, and remembers the channel.
    pub apps: Vec<(String, String)>,
    /// Positions of the streams it doesn't list.
    pub unlisted: Vec<usize>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Status {
    #[serde(default)]
    pub audio: Audio,
    /// Every device by id, converted once when the status arrives. An id can name both a source
    /// and a target.
    #[serde(skip)]
    device_index: HashMap<String, Vec<Device>>,
}

impl Status {
    /// Read PipeWeaver's status JSON and index its devices.
    pub(crate) fn from_document(document: &serde_json::Value) -> serde_json::Result<Self> {
        let mut status = Self::deserialize(document)?;
        for device in status.get_all_devices() {
            status
                .device_index
                .entry(device.id.clone())
                .or_default()
                .push(device);
        }
        Ok(status)
    }

    fn normalize_volume(raw: u8) -> u8 {
        if raw > 100 {
            ((raw as u16 * 100) / 255) as u8
        } else {
            raw
        }
    }

    pub fn devices_tree(&self) -> &Devices {
        &self.audio.profile.devices
    }

    pub fn get_target_sources(&self, target_id: &str) -> Vec<Device> {
        let mut sources = Vec::new();

        for (source_id, targets) in &self.audio.profile.routes {
            if targets.iter().any(|target| target.to_string() == target_id)
                && let Some(device) =
                    self.get_device(&source_id.to_string(), Some(DeviceType::Source))
            {
                sources.push(device);
            }
        }

        sources
    }

    /// Whether audio from `source_id` is currently routed into `target_id`.
    pub fn is_routed(&self, source_id: &str, target_id: &str) -> bool {
        let (Ok(source), Ok(target)) = (source_id.parse(), target_id.parse()) else {
            return false;
        };
        self.audio
            .profile
            .routes
            .get(&source)
            .is_some_and(|targets| targets.contains(&target))
    }

    /// The device a default device key names: a hardware device by its name, else a PipeWeaver
    /// channel (for the output) or mix (for the input).
    pub fn default_device(&self, device_id: &str, is_input: bool) -> Option<DefaultDevice> {
        let (hardware, channel) = if is_input {
            (PipeweaverDeviceType::Source, DeviceType::Target)
        } else {
            (PipeweaverDeviceType::Target, DeviceType::Source)
        };
        let (id, device) = match device_id.strip_prefix(HARDWARE_DEVICE_PREFIX) {
            Some(name) => {
                let devices = &self.audio.devices[hardware];
                let named =
                    |device: &&PipeweaverPhysicalDevice| device.name.as_deref() == Some(name);
                let described = |device: &&PipeweaverPhysicalDevice| {
                    device.description.as_deref() == Some(name)
                };
                let found = devices
                    .iter()
                    .find(named)
                    .or_else(|| devices.iter().find(described))?;
                let label = found.description.as_deref().or(found.name.as_deref());
                let device_type = if is_input {
                    DeviceType::Source
                } else {
                    DeviceType::Target
                };
                let device = Device::plain(
                    device_id,
                    short_hardware_name(label.unwrap_or_default()).to_string(),
                    device_type,
                );
                (found.id, device)
            }
            None => (
                device_id.parse().ok()?,
                self.get_device(device_id, Some(channel))?,
            ),
        };
        Some(DefaultDevice {
            id,
            device,
            is_default: self.audio.defaults_id[hardware] == Some(id),
        })
    }

    /// Who moves an app's streams, given the PipeWire node of each. Matching the node is exact,
    /// where names are not: PipeWeaver and the sound server can report different ones.
    pub fn app_route(&self, nodes: &[Option<u32>]) -> AppRoute {
        let mut route = AppRoute::default();
        for (index, node) in nodes.iter().enumerate() {
            let listed = self.audio.applications[PipeweaverDeviceType::Source]
                .iter()
                .flat_map(|(process, names)| names.iter().map(move |entry| (process, entry)))
                .find(|(_, (_, streams))| streams.iter().any(|s| Some(s.node_id) == *node));
            match listed {
                Some((process, (name, _))) => {
                    let app = (process.clone(), name.clone());
                    if !route.apps.contains(&app) {
                        route.apps.push(app);
                    }
                }
                None => route.unlisted.push(index),
            }
        }
        route
    }

    /// The filters on a source or target, in the order the sound goes through them.
    pub(crate) fn device_filters(&self, device_id: &str) -> Option<&[Filter]> {
        let id: Ulid = device_id.parse().ok()?;
        let Devices {
            sources, targets, ..
        } = self.devices_tree();
        macro_rules! filters {
            ($devices:expr) => {
                $devices
                    .iter()
                    .find(|device| device.description.id == id)
                    .map(|device| device.filters.as_slice())
            };
        }
        filters!(sources.virtual_devices)
            .or_else(|| filters!(sources.physical_devices))
            .or_else(|| filters!(targets.virtual_devices))
            .or_else(|| filters!(targets.physical_devices))
    }

    pub fn get_output_hardware_devices(&self) -> Vec<HardwareDevice> {
        self.audio.devices[PipeweaverDeviceType::Target]
            .iter()
            .map(Self::convert_hardware_device)
            .collect()
    }

    pub fn get_input_hardware_devices(&self) -> Vec<HardwareDevice> {
        self.audio.devices[PipeweaverDeviceType::Source]
            .iter()
            .map(Self::convert_hardware_device)
            .collect()
    }

    /// The current node id of a hardware device saved in an action's settings.
    ///
    /// See [`SavedHardware`] for what identifies it. `None` when it is not connected.
    pub fn resolve_hardware_node(&self, saved: &SavedHardware, is_input: bool) -> Option<u32> {
        let Some(description) = saved.description.as_deref() else {
            return saved.node_id;
        };
        let device_type = if is_input {
            PipeweaverDeviceType::Source
        } else {
            PipeweaverDeviceType::Target
        };
        let matches = || {
            self.audio.devices[device_type]
                .iter()
                .filter(|device| device.description.as_deref() == Some(description))
        };
        matches()
            .find(|device| saved.name.is_some() && device.name == saved.name)
            .or_else(|| matches().find(|device| Some(device.node_id) == saved.node_id))
            .or_else(|| matches().next())
            .map(|device| device.node_id)
    }

    pub fn get_hardware_device_name(&self, node_id: u32, is_input: bool) -> Option<String> {
        let device_type = if is_input {
            PipeweaverDeviceType::Source
        } else {
            PipeweaverDeviceType::Target
        };
        self.audio.devices[device_type]
            .iter()
            .find(|d| d.node_id == node_id)
            .and_then(|d| d.name.clone().or_else(|| d.description.clone()))
    }

    /// The name of a switch key's hardware, and whether `device_id` is on it.
    pub fn switch_hardware(
        &self,
        device_id: &str,
        saved: &SavedHardware,
        is_input: bool,
    ) -> (String, HardwareState) {
        let (hardware, attached) = if is_input {
            (
                PipeweaverDeviceType::Source,
                self.get_attached_input_hardware_devices(device_id),
            )
        } else {
            (
                PipeweaverDeviceType::Target,
                self.get_attached_output_hardware_devices(device_id),
            )
        };
        let connected = self.resolve_hardware_node(saved, is_input).and_then(|id| {
            self.audio.devices[hardware]
                .iter()
                .find(|d| d.node_id == id)
        });
        let state = match connected {
            None => HardwareState::Unplugged,
            Some(found) if attached.iter().any(|d| d.node_id == Some(found.node_id)) => {
                HardwareState::InUse
            }
            Some(_) => HardwareState::Available,
        };
        let name = connected
            .and_then(|found| found.description.as_deref().or(found.name.as_deref()))
            .or(saved.description.as_deref())
            .unwrap_or("Unknown device");
        (short_hardware_name(name).to_string(), state)
    }

    pub fn get_attached_output_hardware_devices(&self, target_id: &str) -> Vec<HardwareDevice> {
        let attached = self
            .devices_tree()
            .targets
            .physical_devices
            .iter()
            .find(|d| d.description.id.to_string() == target_id)
            .map(|d| d.attached_devices.as_slice());
        Self::resolve_attached(attached, &self.audio.devices[PipeweaverDeviceType::Target])
    }

    pub fn get_attached_input_hardware_devices(&self, source_id: &str) -> Vec<HardwareDevice> {
        let attached = self
            .devices_tree()
            .sources
            .physical_devices
            .iter()
            .find(|d| d.description.id.to_string() == source_id)
            .map(|d| d.attached_devices.as_slice());
        Self::resolve_attached(attached, &self.audio.devices[PipeweaverDeviceType::Source])
    }

    /// Match a physical device's attached descriptors against the hardware PipeWeaver currently
    /// sees. A descriptor with no live match is still reported (without a node id) so it can be
    /// detached.
    fn resolve_attached(
        attached: Option<&[PhysicalDeviceDescriptor]>,
        available: &[PipeweaverPhysicalDevice],
    ) -> Vec<HardwareDevice> {
        attached
            .unwrap_or_default()
            .iter()
            .enumerate()
            .map(|(index, descriptor)| {
                match Self::match_descriptor_to_hardware_device(descriptor, available) {
                    Some(hw) => HardwareDevice {
                        attachment_index: Some(index),
                        ..Self::convert_hardware_device(hw)
                    },
                    None => HardwareDevice {
                        node_id: None,
                        name: descriptor.name.clone(),
                        description: descriptor.description.clone(),
                        attachment_index: Some(index),
                    },
                }
            })
            .collect()
    }

    pub fn get_sources(&self) -> Vec<Device> {
        let sources = &self.devices_tree().sources;
        sources
            .virtual_devices
            .iter()
            .map(Self::convert_virtual_source)
            .chain(
                sources
                    .physical_devices
                    .iter()
                    .map(Self::convert_physical_source),
            )
            .collect()
    }

    pub fn get_targets(&self) -> Vec<Device> {
        let targets = &self.devices_tree().targets;
        targets
            .virtual_devices
            .iter()
            .map(Self::convert_virtual_target)
            .chain(
                targets
                    .physical_devices
                    .iter()
                    .map(Self::convert_physical_target),
            )
            .collect()
    }

    pub fn get_physical_sources(&self) -> Vec<Device> {
        self.devices_tree()
            .sources
            .physical_devices
            .iter()
            .map(Self::convert_physical_source)
            .collect()
    }

    pub fn get_physical_targets(&self) -> Vec<Device> {
        self.devices_tree()
            .targets
            .physical_devices
            .iter()
            .map(Self::convert_physical_target)
            .collect()
    }

    pub fn get_all_devices(&self) -> Vec<Device> {
        let mut devices = self.get_sources();
        devices.extend(self.get_targets());
        devices
    }

    pub fn get_device(&self, device_id: &str, device_type: Option<DeviceType>) -> Option<Device> {
        self.device_index
            .get(device_id)?
            .iter()
            .find(|d| device_type.is_none_or(|t| d.device_type == t))
            .cloned()
    }

    pub fn infer_device_type(&self, device_id: &str, prefer_target: bool) -> Option<DeviceType> {
        let has_source = self
            .get_device(device_id, Some(DeviceType::Source))
            .is_some();
        let has_target = self
            .get_device(device_id, Some(DeviceType::Target))
            .is_some();

        match (has_source, has_target, prefer_target) {
            (true, false, _) => Some(DeviceType::Source),
            (false, true, _) => Some(DeviceType::Target),
            (true, true, true) => Some(DeviceType::Target),
            (true, true, false) => Some(DeviceType::Source),
            _ => None,
        }
    }

    fn convert_virtual_source(raw: &VirtualSourceDevice) -> Device {
        Self::convert_source_common(&raw.description, &raw.volumes, &raw.mute_states, false)
    }

    fn convert_physical_source(raw: &PhysicalSourceDevice) -> Device {
        Self::convert_source_common(&raw.description, &raw.volumes, &raw.mute_states, true)
    }

    fn convert_virtual_target(raw: &VirtualTargetDevice) -> Device {
        Self::convert_target_common(
            &raw.description,
            &raw.volume,
            &raw.mute_state,
            raw.mix,
            false,
        )
    }

    fn convert_physical_target(raw: &PhysicalTargetDevice) -> Device {
        Self::convert_target_common(
            &raw.description,
            &raw.volume,
            &raw.mute_state,
            raw.mix,
            true,
        )
    }

    fn convert_source_common(
        description: &pipeweaver_profile::DeviceDescription,
        volumes: &pipeweaver_profile::Volumes,
        mute_states: &pipeweaver_profile::MuteStates,
        is_physical: bool,
    ) -> Device {
        let mix_a_volume = Self::normalize_volume(volumes.volume[Mix::A]);
        let mix_b_volume = Self::normalize_volume(volumes.volume[Mix::B]);
        let mix_a_muted = mute_states.mute_state.contains(&MuteTarget::TargetA);
        let mix_b_muted = mute_states.mute_state.contains(&MuteTarget::TargetB);
        let mix_a_target_count = mute_states.mute_targets[MuteTarget::TargetA]
            .len()
            .min(u8::MAX as usize) as u8;
        let mix_b_target_count = mute_states.mute_targets[MuteTarget::TargetB]
            .len()
            .min(u8::MAX as usize) as u8;
        let mix_a_all = mix_a_target_count == 0;
        let mix_b_all = mix_b_target_count == 0;

        Device {
            id: description.id.to_string(),
            name: description.name.clone(),
            device_type: DeviceType::Source,
            is_physical,
            volume: mix_a_volume,
            is_muted: mix_a_muted,
            color: Some(Self::device_color(description)),
            source_mix_a_volume: Some(mix_a_volume),
            source_mix_b_volume: Some(mix_b_volume),
            source_mix_a_muted: Some(mix_a_muted),
            source_mix_b_muted: Some(mix_b_muted),
            source_mute_a_all: Some(mix_a_all),
            source_mute_b_all: Some(mix_b_all),
            source_mute_a_target_count: Some(mix_a_target_count),
            source_mute_b_target_count: Some(mix_b_target_count),
            source_volumes_linked: Some(volumes.volumes_linked.is_some()),
            target_mix_b: None,
        }
    }

    fn convert_target_common(
        description: &pipeweaver_profile::DeviceDescription,
        volume: &u8,
        mute_state: &pipeweaver_shared::MuteState,
        mix: Mix,
        is_physical: bool,
    ) -> Device {
        let volume = Self::normalize_volume(*volume);

        let is_muted = matches!(mute_state, pipeweaver_shared::MuteState::Muted);

        Device {
            id: description.id.to_string(),
            name: description.name.clone(),
            device_type: DeviceType::Target,
            is_physical,
            volume,
            is_muted,
            color: Some(Self::device_color(description)),
            source_mix_a_volume: None,
            source_mix_b_volume: None,
            source_mix_a_muted: None,
            source_mix_b_muted: None,
            source_mute_a_all: None,
            source_mute_b_all: None,
            source_mute_a_target_count: None,
            source_mute_b_target_count: None,
            source_volumes_linked: None,
            target_mix_b: Some(matches!(mix, Mix::B)),
        }
    }

    fn device_color(description: &pipeweaver_profile::DeviceDescription) -> DeviceColor {
        let colour = &description.colour;
        DeviceColor::new(colour.red, colour.green, colour.blue)
    }

    fn convert_hardware_device(device: &PipeweaverPhysicalDevice) -> HardwareDevice {
        HardwareDevice {
            node_id: Some(device.node_id),
            name: device.name.clone(),
            description: device.description.clone(),
            attachment_index: None,
        }
    }

    fn match_descriptor_to_hardware_device<'a>(
        descriptor: &PhysicalDeviceDescriptor,
        devices: &'a [PipeweaverPhysicalDevice],
    ) -> Option<&'a PipeweaverPhysicalDevice> {
        if let Some(name) = descriptor.name.as_ref()
            && let Some(device) = devices
                .iter()
                .find(|device| device.name.as_ref() == Some(name))
        {
            return Some(device);
        }

        if let Some(description) = descriptor.description.as_ref() {
            return devices
                .iter()
                .find(|device| device.description.as_ref() == Some(description));
        }

        None
    }
}

pub(crate) fn apply_patch_op(
    doc: &mut serde_json::Value,
    op: &serde_json::Value,
) -> Result<(), String> {
    let operation = op.get("op").and_then(|v| v.as_str()).ok_or("Missing op")?;
    let path = op
        .get("path")
        .and_then(|v| v.as_str())
        .ok_or("Missing path")?;

    let (parent, key) = resolve_pointer_parent(doc, path)?;

    match operation {
        "add" => {
            let value = op.get("value").cloned().ok_or("Missing value")?;
            match parent {
                serde_json::Value::Array(arr) => {
                    if key == "-" {
                        arr.push(value);
                    } else {
                        let idx: usize = key.parse().map_err(|_| "Invalid array index")?;
                        if idx > arr.len() {
                            return Err("Array index out of bounds".into());
                        }
                        arr.insert(idx, value);
                    }
                }
                serde_json::Value::Object(obj) => {
                    obj.insert(key, value);
                }
                _ => return Err("Parent is not a container".into()),
            }
        }
        "replace" => {
            let value = op.get("value").cloned().ok_or("Missing value")?;
            match parent {
                serde_json::Value::Array(arr) => {
                    let idx: usize = key.parse().map_err(|_| "Invalid array index")?;
                    if idx >= arr.len() {
                        return Err("Array index out of bounds".into());
                    }
                    arr[idx] = value;
                }
                serde_json::Value::Object(obj) => {
                    if !obj.contains_key(&key) {
                        return Err("Object key not found".into());
                    }
                    obj.insert(key, value);
                }
                _ => return Err("Parent is not a container".into()),
            }
        }
        "remove" => match parent {
            serde_json::Value::Array(arr) => {
                let idx: usize = key.parse().map_err(|_| "Invalid array index")?;
                if idx >= arr.len() {
                    return Err("Array index out of bounds".into());
                }
                arr.remove(idx);
            }
            serde_json::Value::Object(obj) => {
                if obj.remove(&key).is_none() {
                    return Err("Object key not found".into());
                }
            }
            _ => return Err("Parent is not a container".into()),
        },
        _ => {
            tracing::warn!("Unsupported patch operation: {}", operation);
        }
    }

    Ok(())
}

fn resolve_pointer_parent<'a>(
    doc: &'a mut serde_json::Value,
    path: &str,
) -> Result<(&'a mut serde_json::Value, String), String> {
    if !path.starts_with('/') {
        return Err("Path must start with /".into());
    }

    let parts: Vec<String> = path[1..]
        .split('/')
        .map(|p| p.replace("~1", "/").replace("~0", "~"))
        .collect();

    if parts.is_empty() {
        return Err("Empty path".into());
    }

    let key = parts.last().ok_or("Empty path")?.clone();
    let parent_path = &parts[..parts.len() - 1];

    let mut current = doc;
    for part in parent_path {
        current = match current {
            serde_json::Value::Array(arr) => {
                let idx: usize = part.parse().map_err(|_| "Invalid array index")?;
                arr.get_mut(idx).ok_or("Array index out of bounds")?
            }
            serde_json::Value::Object(obj) => obj.get_mut(part).ok_or("Object key not found")?,
            _ => return Err("Cannot traverse non-container".into()),
        };
    }

    Ok((current, key))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const MIC: &str = "01HZX0000000000000000000M1";
    const PHONES: &str = "01HZX0000000000000000000P1";
    const SPEAKERS: &str = "01HZX0000000000000000000S1";

    #[test]
    fn is_routed_reads_the_profile_route_map() {
        let mut status = Status::default();
        status.audio.profile.routes =
            serde_json::from_value(json!({ MIC: [PHONES] })).expect("route map");

        assert!(status.is_routed(MIC, PHONES));
        assert!(!status.is_routed(MIC, SPEAKERS));
        assert!(!status.is_routed(PHONES, MIC));
    }

    /// Node ids are reassigned on every PipeWire start, so a saved one may belong to another
    /// device by now.
    #[test]
    fn saved_hardware_is_found_by_description_not_by_old_node_id() {
        let device = |node_id: u32, description: &str| PipeweaverPhysicalDevice {
            node_id,
            name: None,
            description: Some(description.to_string()),
            ..Default::default()
        };
        let mut status = Status::default();
        status.audio.devices[PipeweaverDeviceType::Target] = vec![
            device(50, "Speakers"),
            device(60, "Headset"),
            device(70, "Headset"),
        ];
        let resolve = |description: Option<&str>, node_id| {
            let saved = SavedHardware::new(description.map(str::to_string), None, node_id).unwrap();
            status.resolve_hardware_node(&saved, false)
        };

        // 50 was the headset before the reboot; now it is the speakers.
        assert_eq!(resolve(Some("Headset"), Some(50)), Some(60));
        assert_eq!(
            resolve(Some("Headset"), Some(70)),
            Some(70),
            "keeps the picked twin"
        );
        assert_eq!(resolve(Some("Unplugged"), Some(50)), None);
        assert_eq!(resolve(None, Some(50)), Some(50));
        assert_eq!(resolve(Some(""), Some(50)), Some(50));
        assert_eq!(resolve(Some("Speakers"), None), Some(50));
        let input = SavedHardware::new(Some("Speakers".to_string()), None, Some(50)).unwrap();
        assert_eq!(status.resolve_hardware_node(&input, true), None);
    }

    /// Two of the same model share a description, and after a reboot even the id of the one that
    /// was picked may be the other one's.
    #[test]
    fn the_picked_one_of_two_identical_devices_is_found_after_a_reboot() {
        let mut status = Status::default();
        status.audio.devices[PipeweaverDeviceType::Target] =
            [(60, "usb-dac.analog"), (70, "usb-dac.2.analog")]
                .map(|(node_id, name)| PipeweaverPhysicalDevice {
                    node_id,
                    name: Some(name.to_string()),
                    description: Some("USB DAC".to_string()),
                    ..Default::default()
                })
                .into();
        let resolve = |name: Option<&str>, node_id| {
            let description = Some("USB DAC".to_string());
            let saved = SavedHardware::new(description, name.map(str::to_string), node_id);
            status.resolve_hardware_node(&saved.unwrap(), false)
        };
        assert_eq!(resolve(Some("usb-dac.2.analog"), Some(60)), Some(70));
        assert_eq!(resolve(Some("usb-dac.2.analog"), None), Some(70));
        assert_eq!(resolve(Some("usb-dac.3.analog"), Some(70)), Some(70));
        assert_eq!(resolve(None, None), Some(60));
    }

    fn hardware(id: &str, name: Option<&str>, description: &str) -> PipeweaverPhysicalDevice {
        PipeweaverPhysicalDevice {
            id: id.parse().unwrap(),
            name: name.map(str::to_string),
            description: Some(description.to_string()),
            ..Default::default()
        }
    }

    /// Hardware gets a new id every time it appears, so a key names it, and finds the new id.
    #[test]
    fn default_devices_are_found_by_name_and_compared_by_id() {
        let mut status = Status::default();
        status.audio.devices[PipeweaverDeviceType::Target] = vec![
            hardware(PHONES, Some("alsa_output.usb"), "Headset"),
            hardware(SPEAKERS, None, "Speakers"),
        ];
        status.audio.defaults_id[PipeweaverDeviceType::Target] = Some(PHONES.parse().unwrap());

        let found = status.default_device("hw:alsa_output.usb", false).unwrap();
        assert_eq!(found.id.to_string(), PHONES);
        assert_eq!(found.device.name, "Headset");
        assert!(found.is_default);
        let found = status.default_device("hw:Speakers", false).unwrap();
        assert_eq!(found.id.to_string(), SPEAKERS);
        assert!(!found.is_default);

        assert!(status.default_device("hw:alsa_output.usb", true).is_none());
        assert!(status.default_device("hw:gone", false).is_none());
    }

    #[test]
    fn hardware_names_keep_what_tells_devices_apart() {
        for (description, short) in [
            ("USB-C Audio Adapter Analog Stereo", "USB-C Audio Adapter"),
            ("Elgato Wave 3 Mono", "Elgato Wave 3"),
            (
                "HD Audio Digital Stereo (HDMI) [Dell AW3423DW]",
                "Dell AW3423DW",
            ),
            ("HD Audio Digital Surround 5.1 (HDMI 2)", "HD Audio"),
            (
                "Ryzen Audio Digital Microphone",
                "Ryzen Audio Digital Microphone",
            ),
            ("Headset []", "Headset []"),
            ("Mono", "Mono"),
            ("", ""),
        ] {
            assert_eq!(short_hardware_name(description), short);
        }
    }

    #[test]
    fn a_switch_key_knows_whether_its_hardware_is_in_use() {
        let node = |node_id: u32, name: &str| PipeweaverPhysicalDevice {
            node_id,
            description: Some(name.to_string()),
            ..Default::default()
        };
        let mut status = Status::default();
        status.audio.devices[PipeweaverDeviceType::Target] =
            vec![node(50, "Speakers Analog Stereo"), node(60, "Headset")];
        let mut channel = PhysicalTargetDevice::default();
        channel.description.id = PHONES.parse().unwrap();
        channel.attached_devices = vec![PhysicalDeviceDescriptor {
            name: None,
            description: Some("Headset".to_string()),
        }];
        status.audio.profile.devices.targets.physical_devices = vec![channel];

        let check = |description: Option<&str>, node_id, is_input| {
            let saved = SavedHardware::new(description.map(str::to_string), None, node_id).unwrap();
            status.switch_hardware(PHONES, &saved, is_input)
        };
        let is = |name: &str, state| (name.to_string(), state);
        assert_eq!(
            check(Some("Headset"), Some(50), false),
            is("Headset", HardwareState::InUse),
            "found by description, not by an old node id"
        );
        assert_eq!(
            check(Some("Speakers Analog Stereo"), None, false),
            is("Speakers", HardwareState::Available)
        );
        assert_eq!(
            check(Some("Buds Mono"), Some(60), false),
            is("Buds", HardwareState::Unplugged)
        );
        assert_eq!(
            check(None, Some(60), false),
            is("Headset", HardwareState::InUse)
        );
        assert_eq!(check(None, Some(99), false).1, HardwareState::Unplugged);
        assert_eq!(
            check(Some("Headset"), None, true).1,
            HardwareState::Unplugged
        );
        assert_eq!(SavedHardware::new(Some(String::new()), None, None), None);
    }

    #[test]
    fn an_app_is_matched_by_its_streams() {
        let mut status = Status::default();
        status.audio.applications = serde_json::from_value(json!({
            "Source": { "vesktop (deleted)": { "Chromium": [
                { "node_id": 320, "name": "Chromium" }, { "node_id": 321, "name": "Chromium" }
            ] } },
            "Target": { "vesktop": { "Chromium input": [{ "node_id": 400 }] } }
        }))
        .unwrap();
        let vesktop = ("vesktop (deleted)".to_string(), "Chromium".to_string());

        let route = status.app_route(&[Some(320), Some(321)]);
        assert_eq!(
            (route.apps, route.unlisted),
            (vec![vesktop.clone()], vec![])
        );
        // A recording stream is not something to send to a channel.
        let route = status.app_route(&[Some(400), Some(320), None]);
        assert_eq!((route.apps, route.unlisted), (vec![vesktop], vec![0, 2]));
    }

    #[test]
    fn test_device_type() {
        assert_eq!(DeviceType::source(), DeviceType::Source);
        assert_eq!(DeviceType::target(), DeviceType::Target);
    }

    #[test]
    fn test_device_color_rgba() {
        let color = DeviceColor::new(100, 150, 200);
        assert_eq!(color.rgba(), (100, 150, 200, 255));
    }

    #[test]
    fn test_patch_add_array_inserts() {
        let mut doc = json!({ "arr": [1, 3] });
        let op = json!({ "op": "add", "path": "/arr/1", "value": 2 });
        apply_patch_op(&mut doc, &op).unwrap();
        assert_eq!(doc, json!({ "arr": [1, 2, 3] }));
    }

    #[test]
    fn test_patch_replace_array_out_of_bounds_fails() {
        let mut doc = json!({ "arr": [1, 2] });
        let op = json!({ "op": "replace", "path": "/arr/2", "value": 99 });
        assert!(apply_patch_op(&mut doc, &op).is_err());
    }

    #[test]
    fn test_patch_replace_missing_object_key_fails() {
        let mut doc = json!({ "obj": { "a": 1 } });
        let op = json!({ "op": "replace", "path": "/obj/b", "value": 2 });
        assert!(apply_patch_op(&mut doc, &op).is_err());
    }

    #[test]
    fn test_patch_remove_missing_key_fails() {
        let mut doc = json!({ "obj": { "a": 1 } });
        let op = json!({ "op": "remove", "path": "/obj/b" });
        assert!(apply_patch_op(&mut doc, &op).is_err());
    }

    #[test]
    fn test_patch_missing_parent_fails() {
        let mut doc = json!({ "obj": {} });
        let op = json!({ "op": "add", "path": "/obj/missing/value", "value": 5 });
        assert!(apply_patch_op(&mut doc, &op).is_err());
    }
}
