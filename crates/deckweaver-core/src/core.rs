use crate::action::{ActionConfig, ActionState, ActionType, CachedBaseRender, CachedIcon};
use crate::devices::{Device, DeviceType, HardwareDevice, Status, apply_patch_op};
use crate::render::{ButtonRenderer, KNOB_ICON_SIZE, KnobRenderer, RenderParams, SliderRenderer};
use futures_util::{SinkExt, StreamExt};
use parking_lot::{Mutex, RwLock};
use serde::Deserialize;
use serde_json::Value;
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use tokio::sync::watch;
use tokio_tungstenite::{connect_async, tungstenite::Message};

const RENDER_INTERVAL: Duration = Duration::from_micros(33333);
const DEFAULT_HOST: &str = "localhost";
const RECONNECT_DELAY: Duration = Duration::from_secs(5);
/// How long a volume just sent to PipeWeaver counts as the device's volume before the status it
/// reports is trusted again. The echo normally arrives within a few milliseconds.
const SENT_VOLUME_TTL: Duration = Duration::from_millis(250);

/// The release version, stamped in by build.sh/release.sh (scripts/version.sh: the git tag). A plain
/// `cargo build` falls back to the crate version, a 0.0.0 placeholder: versions live in tags.
pub const VERSION: &str = match option_env!("DECKWEAVER_VERSION") {
    Some(version) => version,
    None => env!("CARGO_PKG_VERSION"),
};
pub const DEFAULT_PORT: u16 = 14565;

#[derive(Debug)]
enum Command {
    SetVolume {
        device_id: String,
        device_type: Option<DeviceType>,
        volume: u8,
    },
    SetVolumeRelative {
        device_id: String,
        device_type: Option<DeviceType>,
        delta: i8,
    },
    ToggleMute {
        device_id: String,
        device_type: Option<DeviceType>,
    },
    SetSourceVolumeRelative {
        device_id: String,
        mix_b: bool,
        delta: i8,
    },
    SetSourceMute {
        device_id: String,
        mix_b: bool,
        muted: bool,
    },
    SetSourceVolumesLinked {
        device_id: String,
        linked: bool,
    },
    SetTargetMute {
        device_id: String,
        muted: bool,
    },
    SetTargetMix {
        device_id: String,
        mix_b: bool,
    },
    AttachPhysicalNode {
        target_id: String,
        node_id: u32,
    },
    RemovePhysicalNode {
        target_id: String,
        index: usize,
    },
    SetRoute {
        source_id: String,
        target_id: String,
        enabled: bool,
    },
}

#[derive(Debug, Clone, Default)]
pub struct PendingUpdate {
    pub image: Option<Vec<u8>>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub label: Option<String>,
}

/// The worker threads of a started core. Dropping `stop` is what tells them to finish.
struct Workers {
    stop: watch::Sender<()>,
    threads: Vec<JoinHandle<()>>,
}

pub struct DeckWeaverCore {
    workers: Mutex<Option<Workers>>,
    service_available: Arc<AtomicBool>,
    status: Arc<RwLock<Option<Status>>>,
    actions: Arc<RwLock<HashMap<String, ActionState>>>,
    meter_data: Arc<RwLock<HashMap<String, u8>>>,
    command_tx: Arc<RwLock<Option<tokio::sync::mpsc::Sender<Command>>>>,
    pending_updates: Arc<RwLock<HashMap<String, PendingUpdate>>>,
    /// Per-application volume, independent of PipeWeaver. App actions stay live whether or not
    /// the websocket ever connects.
    pulse: Arc<crate::pulse::PulseBackend>,
    /// Which window has focus, for actions that follow it rather than a fixed app.
    focus: Arc<crate::focus::FocusTracker>,
}

impl DeckWeaverCore {
    pub fn new() -> Self {
        Self {
            workers: Mutex::new(None),
            service_available: Arc::new(AtomicBool::new(false)),
            status: Arc::new(RwLock::new(None)),
            actions: Arc::new(RwLock::new(HashMap::new())),
            meter_data: Arc::new(RwLock::new(HashMap::new())),
            command_tx: Arc::new(RwLock::new(None)),
            pending_updates: Arc::new(RwLock::new(HashMap::new())),
            pulse: crate::pulse::PulseBackend::new(),
            focus: crate::focus::FocusTracker::new(),
        }
    }

    pub fn start(&self) {
        let mut workers = self.workers.lock();
        if workers.is_some() {
            return;
        }
        let (stop, stopped) = watch::channel(());
        let threads = vec![
            self.start_websocket_thread(stopped.clone()),
            self.start_meter_thread(stopped.clone()),
            self.start_render_thread(stopped),
        ];
        *workers = Some(Workers { stop, threads });
        tracing::info!("DeckWeaverCore started");
    }

    /// Stop the worker threads and wait for them, so a later `start` never overlaps them.
    pub fn stop(&self) {
        let Some(Workers { stop, threads }) = self.workers.lock().take() else {
            return;
        };
        drop(stop);
        for thread in threads {
            let _ = thread.join();
        }
        tracing::info!("DeckWeaverCore stopped");
    }

    pub fn register_action(&self, config: ActionConfig) {
        self.actions
            .write()
            .insert(config.action_id.clone(), ActionState::new(config));
    }

    pub fn unregister_action(&self, action_id: &str) {
        self.actions.write().remove(action_id);
        self.pending_updates.write().remove(action_id);
    }

    pub fn update_action(&self, action_id: &str, config: ActionConfig) {
        if let Some(state) = self.actions.write().get_mut(action_id) {
            state.config = config;
            state.device = None;
            state.last_render_hash.store(u64::MAX, Ordering::Relaxed);
        }
    }

    pub fn get_pending_updates(&self) -> HashMap<String, PendingUpdate> {
        std::mem::take(&mut *self.pending_updates.write())
    }

    pub fn is_available(&self) -> bool {
        self.service_available.load(Ordering::Relaxed)
    }

    /// True once the sound server is reachable. Independent of [`Self::is_available`]: the app
    /// actions work with PipeWeaver stopped, and the PipeWeaver actions work with no sound server
    /// bound.
    pub fn is_pulse_available(&self) -> bool {
        self.pulse.is_available()
    }

    /// Applications currently playing audio, for the property inspector's picker.
    pub fn get_apps(&self) -> Vec<crate::pulse::AppStream> {
        self.pulse.apps()
    }

    /// Nudge an app's volume by `delta` percentage points. `device_id` is the `app:`-prefixed id
    /// stored on the action; a PipeWeaver id is ignored.
    ///
    /// The focus sentinel is resolved here rather than when the action was configured, so a press
    /// acts on whatever holds focus at that instant.
    pub fn set_app_volume_relative(&self, device_id: &str, delta: i16) -> bool {
        self.with_app_key(device_id, |key| self.pulse.adjust_volume(key, delta))
    }

    /// Set an app's volume to an absolute 0-100.
    pub fn set_app_volume(&self, device_id: &str, volume: u8) -> bool {
        self.with_app_key(device_id, |key| self.pulse.set_volume(key, volume))
    }

    pub fn set_app_mute(&self, device_id: &str, muted: bool) -> bool {
        self.with_app_key(device_id, |key| self.pulse.set_mute(key, muted))
    }

    pub fn toggle_app_mute(&self, device_id: &str) -> bool {
        self.with_app_key(device_id, |key| self.pulse.toggle_mute(key))
    }

    /// True once focus tracking is live. False on desktops with no supported compositor, which is
    /// how the hosts tell the user a focus-following action will not work there.
    pub fn is_focus_tracking_available(&self) -> bool {
        self.focus.is_active()
    }

    /// Name of the app a focus-following action would act on right now, for the config UI.
    pub fn focused_app_name(&self) -> Option<String> {
        self.pulse.focused_app(&self.focus).map(|app| app.name)
    }

    /// Whether this action is bound to an app stream rather than a PipeWeaver device.
    pub fn is_app_device(device_id: &str) -> bool {
        crate::pulse::app_key_from_device_id(device_id).is_some()
    }

    pub fn get_devices(&self) -> Vec<Device> {
        self.with_status(Status::get_all_devices)
            .unwrap_or_default()
    }

    pub fn get_sources(&self) -> Vec<Device> {
        self.with_status(Status::get_sources).unwrap_or_default()
    }

    pub fn get_targets(&self) -> Vec<Device> {
        self.with_status(Status::get_targets).unwrap_or_default()
    }

    pub fn get_physical_sources(&self) -> Vec<Device> {
        self.with_status(Status::get_physical_sources)
            .unwrap_or_default()
    }

    pub fn get_physical_targets(&self) -> Vec<Device> {
        self.with_status(Status::get_physical_targets)
            .unwrap_or_default()
    }

    pub fn get_device(&self, device_id: &str, device_type: Option<DeviceType>) -> Option<Device> {
        self.with_status(|s| s.get_device(device_id, device_type))
            .flatten()
    }

    pub fn get_target_sources(&self, target_id: &str) -> Vec<Device> {
        self.with_status(|s| s.get_target_sources(target_id))
            .unwrap_or_default()
    }

    pub fn get_output_hardware_devices(&self) -> Vec<HardwareDevice> {
        self.with_status(Status::get_output_hardware_devices)
            .unwrap_or_default()
    }

    pub fn get_input_hardware_devices(&self) -> Vec<HardwareDevice> {
        self.with_status(Status::get_input_hardware_devices)
            .unwrap_or_default()
    }

    /// The current node id of a hardware device saved in an action's settings. See
    /// [`Status::resolve_hardware_node`].
    pub fn resolve_hardware_node(
        &self,
        description: Option<&str>,
        saved_node_id: Option<u32>,
        is_input: bool,
    ) -> Option<u32> {
        self.with_status(|s| s.resolve_hardware_node(description, saved_node_id, is_input))
            .flatten()
    }

    pub fn get_hardware_device_name(&self, node_id: u32, is_input: bool) -> Option<String> {
        self.with_status(|s| s.get_hardware_device_name(node_id, is_input))
            .flatten()
    }

    /// Whether `source_id` is routed into `target_id`, or `None` before PipeWeaver has reported.
    pub fn is_routed(&self, source_id: &str, target_id: &str) -> Option<bool> {
        self.with_status(|status| status.is_routed(source_id, target_id))
    }

    pub fn set_route(&self, source_id: &str, target_id: &str, enabled: bool) -> bool {
        self.send_command(Command::SetRoute {
            source_id: source_id.to_string(),
            target_id: target_id.to_string(),
            enabled,
        })
    }

    /// Flip the route from `source_id` into `target_id`, based on what PipeWeaver currently
    /// reports so a change made in PipeWeaver's own UI is respected by the next press.
    pub fn toggle_route(&self, source_id: &str, target_id: &str) -> bool {
        self.is_routed(source_id, target_id)
            .is_some_and(|routed| self.set_route(source_id, target_id, !routed))
    }

    pub fn infer_device_type(&self, device_id: &str, prefer_target: bool) -> Option<DeviceType> {
        self.with_status(|status| status.infer_device_type(device_id, prefer_target))
            .flatten()
    }

    pub fn set_volume(&self, device_id: &str, volume: u8, device_type: Option<DeviceType>) -> bool {
        self.send_command(Command::SetVolume {
            device_id: device_id.to_string(),
            device_type,
            volume,
        })
    }

    pub fn set_volume_relative(
        &self,
        device_id: &str,
        delta: i8,
        device_type: Option<DeviceType>,
    ) -> bool {
        self.send_command(Command::SetVolumeRelative {
            device_id: device_id.to_string(),
            device_type,
            delta,
        })
    }

    pub fn toggle_mute(&self, device_id: &str, device_type: Option<DeviceType>) -> bool {
        self.send_command(Command::ToggleMute {
            device_id: device_id.to_string(),
            device_type,
        })
    }

    pub fn set_source_volume_relative(&self, device_id: &str, mix_b: bool, delta: i8) -> bool {
        self.send_command(Command::SetSourceVolumeRelative {
            device_id: device_id.to_string(),
            mix_b,
            delta,
        })
    }

    pub fn set_source_mute(&self, device_id: &str, mix_b: bool, muted: bool) -> bool {
        self.send_command(Command::SetSourceMute {
            device_id: device_id.to_string(),
            mix_b,
            muted,
        })
    }

    pub fn set_target_mute(&self, device_id: &str, muted: bool) -> bool {
        self.send_command(Command::SetTargetMute {
            device_id: device_id.to_string(),
            muted,
        })
    }

    pub fn set_target_mix(&self, device_id: &str, mix_b: bool) -> bool {
        self.send_command(Command::SetTargetMix {
            device_id: device_id.to_string(),
            mix_b,
        })
    }

    pub fn toggle_target_mute(&self, device_id: &str) -> bool {
        self.get_device(device_id, Some(DeviceType::Target))
            .is_some_and(|device| self.set_target_mute(device_id, !device.is_muted))
    }

    pub fn toggle_target_mix(&self, device_id: &str) -> bool {
        self.get_device(device_id, Some(DeviceType::Target))
            .and_then(|device| device.target_mix_b)
            .is_some_and(|mix_b| self.set_target_mix(device_id, !mix_b))
    }

    pub fn toggle_source_volumes_linked(&self, device_id: &str) -> bool {
        self.get_device(device_id, Some(DeviceType::Source))
            .and_then(|device| device.source_volumes_linked)
            .is_some_and(|linked| {
                self.send_command(Command::SetSourceVolumesLinked {
                    device_id: device_id.to_string(),
                    linked: !linked,
                })
            })
    }

    pub fn apply_mute_profile(&self, config: &ActionConfig) -> bool {
        let Some(device_id) = &config.device_id else {
            return false;
        };
        let Some(&muted) = config
            .mute_profile_data
            .get(config.mute_profile_index as usize)
        else {
            return false;
        };
        self.send_profile_mute(config, device_id, muted)
    }

    /// Flip the active mute profile.
    ///
    /// Works from what the server currently reports rather than the value stored in the action,
    /// so a mute made in PipeWeaver's own UI is undone by the next press instead of being
    /// re-applied. Returns the state that was requested so the host can persist it, or `None`
    /// when the device is not known.
    pub fn toggle_mute_profile(&self, config: &ActionConfig) -> Option<bool> {
        let device_id = config.device_id.as_deref()?;
        let is_app = Self::is_app_device(device_id);
        let device = if is_app {
            self.pulse.app_for(device_id, &self.focus)?.to_device()
        } else {
            self.get_device(device_id, config.device_type)?
        };
        let muted = !live_mute_state(config, &device);

        let sent = if is_app {
            self.set_app_mute(device_id, muted)
        } else {
            self.send_profile_mute(config, device_id, muted)
        };
        sent.then_some(muted)
    }

    pub fn switch_output_hardware_device(&self, target_id: &str, node_id: u32) -> bool {
        self.switch_physical_hardware_device(target_id, node_id, false)
    }

    pub fn switch_input_hardware_device(&self, source_id: &str, node_id: u32) -> bool {
        self.switch_physical_hardware_device(source_id, node_id, true)
    }

    pub fn switch_physical_hardware_device(
        &self,
        device_id: &str,
        node_id: u32,
        is_input: bool,
    ) -> bool {
        let Some(attached) = self.with_status(|status| {
            if is_input {
                status.get_attached_input_hardware_devices(device_id)
            } else {
                status.get_attached_output_hardware_devices(device_id)
            }
        }) else {
            return false;
        };
        let already_attached = attached
            .iter()
            .any(|device| device.node_id == Some(node_id));

        let mut success = true;

        if !already_attached {
            success &= self.send_command(Command::AttachPhysicalNode {
                target_id: device_id.to_string(),
                node_id,
            });
        }

        // Everything else attached to this device goes, unmatched descriptors included.
        let mut remove_indices: Vec<usize> = attached
            .iter()
            .filter(|device| device.node_id != Some(node_id))
            .filter_map(|device| device.attachment_index)
            .collect();
        remove_indices.sort_unstable_by(|a, b| b.cmp(a));

        for index in remove_indices {
            success &= self.send_command(Command::RemovePhysicalNode {
                target_id: device_id.to_string(),
                index,
            });
        }

        success
    }

    pub fn get_action_device_name(&self, action_id: &str) -> Option<String> {
        self.actions
            .read()
            .get(action_id)
            .and_then(|s| s.device.as_ref())
            .map(|d| d.name.clone())
    }
}

impl Default for DeckWeaverCore {
    fn default() -> Self {
        Self::new()
    }
}

impl DeckWeaverCore {
    fn with_status<T>(&self, f: impl FnOnce(&Status) -> T) -> Option<T> {
        self.status.read().as_ref().map(f)
    }

    /// Resolve an app action's device id (following focus if it is the focus sentinel) and run
    /// `f` on the stream key. False when no app currently matches.
    fn with_app_key(&self, device_id: &str, f: impl FnOnce(&str)) -> bool {
        let Some(key) = self.pulse.resolve_key(device_id, &self.focus) else {
            return false;
        };
        f(&key);
        true
    }

    /// Set the mute of the action's active profile: a source's "Mute 1" / "Mute 2" by
    /// `mute_profile_index`, a target's single mute.
    fn send_profile_mute(&self, config: &ActionConfig, device_id: &str, muted: bool) -> bool {
        match config.device_type {
            Some(DeviceType::Source) => {
                self.set_source_mute(device_id, config.mute_profile_index == 1, muted)
            }
            Some(DeviceType::Target) => self.set_target_mute(device_id, muted),
            None => false,
        }
    }

    /// Send command to WebSocket thread. Never blocks: uses try_send so button presses
    /// cannot stall the UI if the WebSocket is slow or reconnecting.
    fn send_command(&self, cmd: Command) -> bool {
        self.command_tx
            .read()
            .as_ref()
            .is_some_and(|tx| tx.try_send(cmd).is_ok())
    }

    fn start_websocket_thread(&self, stopped: watch::Receiver<()>) -> JoinHandle<()> {
        let service_available = self.service_available.clone();
        let status = self.status.clone();
        let command_tx = self.command_tx.clone();

        spawn_async("deckweaver-ws", stopped, async move {
            let url = format!("ws://{DEFAULT_HOST}:{DEFAULT_PORT}/api/websocket");
            // Resets the shared state however the session ends, including being cancelled by a stop.
            struct Disconnect<'a> {
                available: &'a AtomicBool,
                status: &'a RwLock<Option<Status>>,
                command_tx: &'a RwLock<Option<tokio::sync::mpsc::Sender<Command>>>,
            }
            impl Drop for Disconnect<'_> {
                fn drop(&mut self) {
                    *self.command_tx.write() = None;
                    self.available.store(false, Ordering::SeqCst);
                    *self.status.write() = None;
                }
            }

            loop {
                match connect_async(&url).await {
                    Ok((ws, _)) => {
                        tracing::info!("Connected to PipeWeaver");
                        let (tx, rx) = tokio::sync::mpsc::channel(32);
                        *command_tx.write() = Some(tx);
                        service_available.store(true, Ordering::SeqCst);
                        let _disconnect = Disconnect {
                            available: &service_available,
                            status: &status,
                            command_tx: &command_tx,
                        };
                        if let Err(e) = run_websocket_session(ws, rx, &status).await {
                            tracing::warn!("WebSocket error: {}", e);
                        }
                    }
                    Err(e) => tracing::warn!("WebSocket connection failed: {}", e),
                }
                tokio::time::sleep(RECONNECT_DELAY).await;
            }
        })
    }

    fn start_meter_thread(&self, stopped: watch::Receiver<()>) -> JoinHandle<()> {
        let meter_data = self.meter_data.clone();
        let actions = self.actions.clone();

        spawn_async("deckweaver-meter", stopped, async move {
            let url = format!("ws://{DEFAULT_HOST}:{DEFAULT_PORT}/api/websocket/meter");

            loop {
                if !any_channel_meters(&actions) {
                    tokio::time::sleep(Duration::from_secs(1)).await;
                    continue;
                }
                if let Ok((mut ws, _)) = connect_async(&url).await {
                    while any_channel_meters(&actions) {
                        tokio::select! {
                            msg = ws.next() => match msg {
                                Some(Ok(Message::Text(text))) => {
                                    handle_meter_message(&text, &meter_data);
                                }
                                Some(Ok(_)) => {}
                                Some(Err(_)) | None => break,
                            },
                            _ = tokio::time::sleep(Duration::from_secs(1)) => {}
                        }
                    }
                    // Nothing will update these any more; a level left behind would stay on the
                    // deck as a frozen meter.
                    meter_data.write().clear();
                }
                tokio::time::sleep(RECONNECT_DELAY).await;
            }
        })
    }

    fn start_render_thread(&self, stopped: watch::Receiver<()>) -> JoinHandle<()> {
        let service_available = self.service_available.clone();
        let status = self.status.clone();
        let actions = self.actions.clone();
        let meter_data = self.meter_data.clone();
        let pending_updates = self.pending_updates.clone();
        let pulse = self.pulse.clone();
        let focus = self.focus.clone();

        std::thread::Builder::new()
            .name("deckweaver-render".into())
            .spawn(move || {
                let mut renderers = Renderers::default();
                let mut last_backends = Backends::default();

                // The sender is only ever dropped, never sent on, so an error means "stop".
                while stopped.has_changed().is_ok() {
                    let frame_start = Instant::now();

                    let mut label_updates = Vec::new();
                    let backends = {
                        let status = status.read();
                        let meter_data = meter_data.read();
                        let mut actions = actions.write();

                        // Peak monitors only run while an app action is actually showing meters.
                        pulse.set_metering(
                            actions
                                .values()
                                .any(|s| s.config.shows_meter() && s.config.is_app_action()),
                        );

                        for (action_id, state) in actions.iter_mut() {
                            if let Some(label) =
                                refresh_action(state, status.as_ref(), &meter_data, &pulse, &focus)
                            {
                                label_updates.push((action_id.clone(), label));
                            }
                        }

                        Backends {
                            pipeweaver: service_available.load(Ordering::Relaxed),
                            pulse: pulse.is_available(),
                            has_status: status.is_some(),
                        }
                    };
                    queue_labels(&pending_updates, label_updates);

                    let backends_changed = backends != last_backends;
                    last_backends = backends;

                    let tasks: Vec<RenderTask> = actions
                        .read()
                        .values()
                        // needs_render() also records the state as drawn, so it always has to run.
                        .filter(|s| s.needs_render() | backends_changed)
                        .map(|s| RenderTask::snapshot(s, backends))
                        .collect();

                    for task in tasks {
                        if let Some(frame) = render_task(&mut renderers, &actions, &task) {
                            queue_image(&pending_updates, task.config.action_id, frame);
                        }
                    }

                    let elapsed = frame_start.elapsed();
                    if elapsed < RENDER_INTERVAL {
                        std::thread::sleep(RENDER_INTERVAL - elapsed);
                    }
                }
            })
            .expect("Failed to spawn render thread")
    }
}

impl Drop for DeckWeaverCore {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Raw RGBA bytes plus their width and height, as every renderer returns them.
type Frame = (Vec<u8>, u32, u32);

type WebSocket =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

/// Run `task` on its own named thread until it finishes or the core is stopped.
fn spawn_async(
    name: &str,
    mut stopped: watch::Receiver<()>,
    task: impl Future<Output = ()> + Send + 'static,
) -> JoinHandle<()> {
    std::thread::Builder::new()
        .name(name.into())
        .spawn(move || {
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .expect("Failed to create tokio runtime")
                .block_on(async move {
                    tokio::select! {
                        _ = stopped.changed() => {}
                        _ = task => {}
                    }
                });
        })
        .expect("Failed to spawn worker thread")
}

/// Mirror PipeWeaver's status and send it commands until the connection ends.
async fn run_websocket_session(
    ws: WebSocket,
    mut commands: tokio::sync::mpsc::Receiver<Command>,
    status: &RwLock<Option<Status>>,
) -> Result<(), tokio_tungstenite::tungstenite::Error> {
    let (mut write, mut read) = ws.split();
    let mut next_id = 0u64;
    let mut document = StatusDocument::default();
    let mut sent_volumes = SentVolumes::default();
    let mut needs_status = true;

    loop {
        if std::mem::take(&mut needs_status) {
            let request = serde_json::json!({ "id": next_id, "data": "GetStatus" });
            next_id += 1;
            write
                .send(Message::Text(request.to_string().into()))
                .await?;
        }

        tokio::select! {
            msg = read.next() => match msg {
                Some(Ok(Message::Text(text))) => {
                    needs_status = !document.handle_message(&text, status);
                }
                Some(Ok(_)) => {}
                Some(Err(e)) => return Err(e),
                None => return Ok(()),
            },
            // The sender lives in the core until this session is over, so `None` is not expected.
            Some(cmd) = commands.recv() => {
                if let Some(data) = build_command(status, &mut sent_volumes, cmd) {
                    let request = serde_json::json!({ "id": next_id, "data": data });
                    next_id += 1;
                    write.send(Message::Text(request.to_string().into())).await?;
                }
            }
        }
    }
}

/// Whether any action shows the level of a PipeWeaver channel. App actions meter through
/// PulseAudio and need nothing from this feed.
fn any_channel_meters(actions: &RwLock<HashMap<String, ActionState>>) -> bool {
    actions
        .read()
        .values()
        .any(|s| s.config.shows_meter() && !s.config.is_app_action())
}

/// Store one PipeWeaver meter reading. It sends one per channel every 100ms.
fn handle_meter_message(text: &str, meter_data: &RwLock<HashMap<String, u8>>) {
    #[derive(Deserialize)]
    struct Reading {
        id: String,
        percent: u8,
    }

    match serde_json::from_str::<Reading>(text) {
        Ok(Reading { id, percent }) => {
            meter_data.write().insert(id, percent);
        }
        Err(e) => {
            let preview: String = text.chars().take(200).collect();
            tracing::warn!(
                "Failed to parse meter message: {} (message: {})",
                e,
                preview
            );
        }
    }
}

/// Bring one action's device and meter up to date with the live backends, returning its label
/// when that has changed since the last frame.
fn refresh_action(
    state: &mut ActionState,
    status: Option<&Status>,
    meter_data: &HashMap<String, u8>,
    pulse: &crate::pulse::PulseBackend,
    focus: &crate::focus::FocusTracker,
) -> Option<String> {
    let device_id = state.config.device_id.as_deref()?;
    let is_app = state.config.is_app_action();

    // App actions resolve against the sound server instead of the PipeWeaver status, keyed off
    // the `app:` prefix in the device id.
    state.device = if is_app {
        let app = pulse.app_for(device_id, focus);
        // Routing and icon are properties of whichever app is resolved right now, which changes
        // under a focus-following action, so they are refreshed every frame rather than at
        // configure time.
        state.config.routed_to = app.as_ref().and_then(|a| a.routed_to.clone());
        state.config.app_icon_path = app.as_ref().and_then(|a| {
            crate::icon_loader::find_icon_for_app(
                a.icon_name.as_deref(),
                &a.name,
                Some(&a.key),
                a.steam_app_id.as_deref(),
            )
        });
        app.map(|a| a.to_device())
    } else {
        let config = &state.config;
        status.and_then(|st| {
            let device = st.get_device(device_id, config.device_type).or_else(|| {
                if config.action_type == ActionType::Slider {
                    st.get_device(device_id, None)
                } else {
                    None
                }
            })?;
            let mut device = device.with_selected_source_mix(config.source_mix_b);
            // A route toggle reads "muted" while the route is off.
            if let Some(target_id) = config.route_target_id.as_deref() {
                device.is_muted = !st.is_routed(&device.id, target_id);
            }
            Some(device)
        })
    };

    // PipeWeaver devices take their level from the PipeWeaver meter feed; app streams take
    // theirs from the PulseAudio peak monitors, resolved through the same app the key is
    // currently controlling.
    let level = if !state.config.shows_meter() {
        None
    } else if is_app {
        state
            .device
            .as_ref()
            .and_then(|d| crate::pulse::app_key_from_device_id(&d.id))
            .map(|key| pulse.peak(key))
    } else {
        meter_data.get(device_id).copied()
    };
    state.set_meter(level.unwrap_or(0));

    // A route toggle's label names both ends so the key says what it connects. Only the label:
    // the device keeps its own name, which is also what the host shows as the selected source.
    let device = state.device.as_ref()?;
    let label = status
        .zip(state.config.route_target_id.as_deref())
        .and_then(|(st, target_id)| st.get_device(target_id, Some(DeviceType::Target)))
        .map(|target| format!("{}\n→ {}", device.name, target.name))
        .unwrap_or_else(|| device.name.clone());
    state.label_changed(Some(&label)).then_some(label)
}

fn queue_labels(
    pending_updates: &RwLock<HashMap<String, PendingUpdate>>,
    label_updates: Vec<(String, String)>,
) {
    if label_updates.is_empty() {
        return;
    }
    let mut updates = pending_updates.write();
    for (action_id, label) in label_updates {
        if updates.get(&action_id).and_then(|u| u.label.as_ref()) != Some(&label) {
            updates.entry(action_id).or_default().label = Some(label);
        }
    }
}

fn queue_image(
    pending_updates: &RwLock<HashMap<String, PendingUpdate>>,
    action_id: String,
    (bytes, width, height): Frame,
) {
    let mut updates = pending_updates.write();
    let update = updates.entry(action_id).or_default();
    update.image = Some(bytes);
    update.width = Some(width);
    update.height = Some(height);
}

/// What is reachable right now. The two backends come and go independently, and a change in either
/// (or PipeWeaver's status arriving after it connects) has to redraw the actions that depend on it.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct Backends {
    pipeweaver: bool,
    pulse: bool,
    has_status: bool,
}

/// Everything one action needs to draw a frame, snapshotted under the actions lock so the
/// drawing itself runs without holding it.
struct RenderTask {
    config: ActionConfig,
    device: Option<Device>,
    meter: u8,
    icon: Option<Arc<CachedIcon>>,
    knob_base: KnobBase,
    backends: Backends,
}

/// How a knob's base (everything but the meter) is drawn this frame.
enum KnobBase {
    /// Not a metering knob: the whole image is drawn each time something changes.
    Uncached,
    Cached(Arc<CachedBaseRender>),
    /// Drawn this frame and stored under this hash of the state in the task.
    Stale(u64),
}

impl RenderTask {
    fn snapshot(s: &ActionState, backends: Backends) -> Self {
        let max_icon_size = match s.config.action_type {
            ActionType::Knob => KNOB_ICON_SIZE,
            _ => (s.config.width as f32) * 0.5,
        };
        // Explicit user choice first, the app's own icon only as a fallback, so setting a custom
        // icon always overrides it.
        let icon_path = s
            .config
            .icon_path
            .as_deref()
            .or(s.config.app_icon_path.as_deref());
        let icon = s.get_cached_icon(s.config.icon_png.as_deref(), icon_path, max_icon_size);

        let knob_base = if s.config.action_type == ActionType::Knob && s.config.shows_meter() {
            let base_hash = s.base_hash();
            match s.cached_base_for(base_hash) {
                Some(base) => KnobBase::Cached(base),
                None => KnobBase::Stale(base_hash),
            }
        } else {
            KnobBase::Uncached
        };

        // Tint the bar with the app's own icon, so a key reads as that app at a glance. Only when
        // nothing more specific applies: an explicit volume_bar_color still wins in
        // `accent_color`, and a PipeWeaver device keeps whatever colour PipeWeaver assigned it.
        let mut device = s.device.clone();
        if s.config.is_app_action()
            && let Some(dev) = device.as_mut()
            && dev.color.is_none()
            && let Some((red, green, blue)) = icon.as_ref().and_then(|icon| icon.accent)
        {
            dev.color = Some(crate::devices::DeviceColor { red, green, blue });
        }

        Self {
            config: s.config.clone(),
            device,
            meter: s.get_meter(),
            icon,
            knob_base,
            backends,
        }
    }
}

fn render_task(
    renderers: &mut Renderers,
    actions: &RwLock<HashMap<String, ActionState>>,
    task: &RenderTask,
) -> Option<Frame> {
    let config = &task.config;
    let is_app = config.is_app_action();

    // Each action is gated on the backend it actually talks to, so a dead PipeWeaver connection
    // does not blank the app actions (and vice versa).
    if is_app && !task.backends.pulse {
        // No sound server is a real fault, but the app actions should not suddenly sprout a red
        // cross across the deck for it either.
        return renderers.render_idle(config, "No audio server");
    }
    if !is_app && !task.backends.pipeweaver {
        return renderers.render_unavailable(config);
    }
    if let Some(device) = &task.device {
        return render_device(renderers, actions, task, device);
    }
    if is_app {
        // An app that is not currently playing has no stream to control, and the sound server is
        // known good here. That is the resting state of a focus-following knob, not a fault, so it
        // says so rather than showing an error.
        renderers.render_idle(config, "No sound playing")
    } else if config.device_id.is_some() && task.backends.has_status {
        renderers.render_unavailable(config)
    } else {
        renderers.render_loading(config)
    }
}

fn render_device(
    renderers: &mut Renderers,
    actions: &RwLock<HashMap<String, ActionState>>,
    task: &RenderTask,
    device: &Device,
) -> Option<Frame> {
    let config = &task.config;
    let icon = task.icon.as_deref();

    match config.action_type {
        ActionType::Knob => {
            let params = knob_render_params(config, device, task.meter);
            let knob = renderers.knob(config.width, config.height);
            match &task.knob_base {
                KnobBase::Uncached => knob.render_internal_png(&params, icon),
                KnobBase::Cached(base) => Some(knob.render_over_base(&params, &base.pixmap)),
                KnobBase::Stale(base_hash) => {
                    let base = Arc::new(CachedBaseRender {
                        pixmap: knob.render_base(&params, icon)?,
                        base_hash: *base_hash,
                    });
                    if let Some(state) = actions.read().get(&config.action_id) {
                        *state.cached_base.write() = Some(base.clone());
                    }
                    Some(knob.render_over_base(&params, &base.pixmap))
                }
            }
        }
        ActionType::Slider => {
            let params = slider_render_params(config, device, task.meter);
            renderers.slider(config.width).render_internal_png(
                &params,
                config.is_top,
                config.orientation == "horizontal",
            )
        }
        ActionType::Button => {
            // A zero step is a mute toggle rather than a volume key, so it gets no +/- symbol.
            let is_plus = (config.volume_step != 0).then_some(config.volume_step > 0);
            renderers.button(config.width).render_internal_png(
                is_plus,
                icon,
                device.is_muted,
                config.button_overlay,
            )
        }
    }
}

/// PipeWeaver's status exactly as it sent it, which is what its patches apply to.
///
/// This has to be the raw JSON and not our typed [`Status`] turned back into JSON: routes and mute
/// targets are sets, which serialise in a different order for every process, while the patches
/// address their entries by position. Patching a re-serialised copy removes the wrong route or mute.
#[derive(Default)]
struct StatusDocument(Option<Value>);

impl StatusDocument {
    /// Apply one websocket message and publish the resulting status. False when a patch did not
    /// fit, so our copy no longer matches PipeWeaver's and the full status has to be requested.
    fn handle_message(&mut self, text: &str, status: &RwLock<Option<Status>>) -> bool {
        let mut response: Value = match serde_json::from_str(text) {
            Ok(response) => response,
            Err(e) => {
                let preview: String = text.chars().take(200).collect();
                tracing::warn!(
                    "Failed to parse WebSocket message: {} (message: {})",
                    e,
                    preview
                );
                return true;
            }
        };
        let Some(data) = response.get_mut("data") else {
            return true;
        };

        if let Some(full) = data.get_mut("Status") {
            self.0 = Some(full.take());
        } else if let Some(patch) = data.get("Patch").and_then(Value::as_array) {
            // Before the first status there is nothing to patch, and that status is on its way.
            let Some(document) = self.0.as_mut() else {
                return true;
            };
            for op in patch {
                if let Err(e) = apply_patch_op(document, op) {
                    tracing::warn!("Failed to apply patch, requesting the full status: {}", e);
                    self.0 = None;
                    return false;
                }
            }
        } else {
            return true;
        }

        match self.0.as_ref().map(Status::from_document) {
            Some(Ok(new_status)) => *status.write() = Some(new_status),
            Some(Err(e)) => tracing::warn!("Failed to deserialize Status: {}", e),
            None => {}
        }
        true
    }
}

/// Volumes sent to PipeWeaver that it may not have reported back yet, by device and mix.
///
/// A relative change is computed from the current volume. Turning a dial quickly sends the next step
/// before the previous one is echoed, and computing that from the reported volume would drop steps.
#[derive(Default)]
struct SentVolumes(HashMap<(String, bool), (u8, Instant)>);

impl SentVolumes {
    /// `reported` moved by `delta`, counting a change still on its way.
    fn nudge(&mut self, device_id: &str, mix_b: bool, reported: u8, delta: i8) -> u8 {
        self.0
            .retain(|_, (_, sent)| sent.elapsed() < SENT_VOLUME_TTL);
        let key = (device_id.to_string(), mix_b);
        let current = self.0.get(&key).map_or(reported, |(volume, _)| *volume);
        let next = (current as i16 + delta as i16).clamp(0, 100) as u8;
        self.0.insert(key, (next, Instant::now()));
        next
    }

    /// An absolute change replaces whatever was on its way.
    fn set(&mut self, device_id: &str, mix_b: bool, volume: u8) {
        self.0
            .insert((device_id.to_string(), mix_b), (volume, Instant::now()));
    }
}

fn device_is_source(config: &ActionConfig, device: &Device) -> bool {
    match config.device_type {
        Some(DeviceType::Source) => true,
        Some(DeviceType::Target) => false,
        None => device.device_type == DeviceType::Source,
    }
}

fn device_color(device: &Device) -> Option<(u8, u8, u8)> {
    device
        .color
        .as_ref()
        .map(|color| (color.red, color.green, color.blue))
}

/// What the server currently says about the active mute profile.
///
/// A PipeWeaver source has two mute profiles (its "Mute 1" / "Mute 2" buttons, `TargetA` and
/// `TargetB` on the wire), each muting whichever targets it is configured for; the `mix_a` /
/// `mix_b` field names on [`Device`] are historical and refer to those, not to the volume mixes.
/// A target has a single mute, and so does an app stream (which presents as a source without
/// per-profile flags), so every profile reads the same flag there.
fn live_mute_state(config: &ActionConfig, device: &Device) -> bool {
    device
        .source_muted_for_mix(config.mute_profile_index == 1)
        .unwrap_or(device.is_muted)
}

fn knob_render_params(config: &ActionConfig, device: &Device, meter_value: u8) -> RenderParams {
    let is_source = device_is_source(config, device);

    RenderParams {
        name: device.name.clone(),
        volume: device.volume,
        is_muted: device.is_muted,
        is_source,
        meter_value,
        device_color: device_color(device),
        volume_bar_color: config.volume_bar_color,
        meter_color: config.meter_color,
        meter_invert: config.meter_invert,
        meters_enabled: config.meters_enabled,
        mix_b_active: if is_source {
            config.source_mix_b
        } else {
            device.target_mix_b.unwrap_or(false)
        },
        source_volumes_linked: device.source_volumes_linked.unwrap_or(false),
        routed_to: config.routed_to.clone(),
        mute_profile: config.mute_profile_index,
        // The stored profile value is only what was last set from this key. Muting in PipeWeaver's
        // own UI (or pavucontrol, for an app) leaves it stale, so the dial dims off what the server
        // currently reports instead.
        mute_profile_muted: live_mute_state(config, device),
        show_volume: config.show_volume,
    }
}

fn slider_render_params(config: &ActionConfig, device: &Device, meter_value: u8) -> RenderParams {
    RenderParams {
        name: device.name.clone(),
        volume: device.volume,
        is_muted: false,
        is_source: device_is_source(config, device),
        meter_value,
        device_color: device_color(device),
        volume_bar_color: config.volume_bar_color,
        meter_color: config.meter_color,
        meter_invert: config.meter_invert,
        meters_enabled: config.meters_enabled,
        mix_b_active: false,
        source_volumes_linked: false,
        // Slider halves have no status row to put it in.
        routed_to: None,
        mute_profile: 0,
        mute_profile_muted: false,
        show_volume: false,
    }
}

/// The device a plain volume/mute command addresses: the configured type first, then whatever
/// device carries that id.
fn lookup_device(
    status: &RwLock<Option<Status>>,
    device_id: &str,
    device_type: Option<DeviceType>,
) -> Option<Device> {
    let guard = status.read();
    let status = guard.as_ref()?;
    status
        .get_device(device_id, device_type)
        .or_else(|| status.get_device(device_id, None))
}

/// The device of exactly `device_type`, for commands that only exist for one of the two.
fn typed_device(
    status: &RwLock<Option<Status>>,
    device_id: &str,
    device_type: DeviceType,
) -> Option<Device> {
    status
        .read()
        .as_ref()?
        .get_device(device_id, Some(device_type))
}

/// Mix A volume for a source, the only volume for a target.
fn set_volume_json(device_type: DeviceType, device_id: String, volume: u8) -> Value {
    match device_type {
        DeviceType::Source => {
            serde_json::json!({"Pipewire": {"SetSourceVolume": [device_id, "A", volume]}})
        }
        DeviceType::Target => {
            serde_json::json!({"Pipewire": {"SetTargetVolume": [device_id, volume]}})
        }
    }
}

/// The request body for a command, or `None` when the device it names is not known.
fn build_command(
    status: &RwLock<Option<Status>>,
    sent_volumes: &mut SentVolumes,
    cmd: Command,
) -> Option<Value> {
    Some(match cmd {
        Command::SetVolume {
            device_id,
            device_type,
            volume,
        } => {
            let device = lookup_device(status, &device_id, device_type)?;
            sent_volumes.set(&device_id, false, volume);
            set_volume_json(device.device_type, device_id, volume)
        }
        Command::SetVolumeRelative {
            device_id,
            device_type,
            delta,
        } => {
            let device = lookup_device(status, &device_id, device_type)?;
            let volume = sent_volumes.nudge(&device_id, false, device.volume, delta);
            set_volume_json(device.device_type, device_id, volume)
        }
        Command::ToggleMute {
            device_id,
            device_type,
        } => {
            let device = lookup_device(status, &device_id, device_type)?;
            match device.device_type {
                DeviceType::Source => {
                    if device.is_muted {
                        serde_json::json!({"Pipewire": {"DelSourceMuteTarget": [device_id, "TargetA"]}})
                    } else {
                        serde_json::json!({"Pipewire": {"AddSourceMuteTarget": [device_id, "TargetA"]}})
                    }
                }
                DeviceType::Target => {
                    let state = if device.is_muted { "Unmuted" } else { "Muted" };
                    serde_json::json!({"Pipewire": {"SetTargetMuteState": [device_id, state]}})
                }
            }
        }
        Command::SetSourceVolumeRelative {
            device_id,
            mix_b,
            delta,
        } => {
            let device = typed_device(status, &device_id, DeviceType::Source)?;
            let reported = device.source_volume_for_mix(mix_b)?;
            let new_volume = sent_volumes.nudge(&device_id, mix_b, reported, delta);
            let mix = if mix_b { "B" } else { "A" };
            serde_json::json!({"Pipewire": {"SetSourceVolume": [device_id, mix, new_volume]}})
        }
        Command::SetSourceMute {
            device_id,
            mix_b,
            muted,
        } => {
            typed_device(status, &device_id, DeviceType::Source)?;
            let target = if mix_b { "TargetB" } else { "TargetA" };
            if muted {
                serde_json::json!({"Pipewire": {"AddSourceMuteTarget": [device_id, target]}})
            } else {
                serde_json::json!({"Pipewire": {"DelSourceMuteTarget": [device_id, target]}})
            }
        }
        Command::SetSourceVolumesLinked { device_id, linked } => {
            typed_device(status, &device_id, DeviceType::Source)?;
            serde_json::json!({"Pipewire": {"SetSourceVolumeLinked": [device_id, linked]}})
        }
        Command::SetTargetMute { device_id, muted } => {
            typed_device(status, &device_id, DeviceType::Target)?;
            let state = if muted { "Muted" } else { "Unmuted" };
            serde_json::json!({"Pipewire": {"SetTargetMuteState": [device_id, state]}})
        }
        Command::SetTargetMix { device_id, mix_b } => {
            typed_device(status, &device_id, DeviceType::Target)?;
            let mix = if mix_b { "B" } else { "A" };
            serde_json::json!({"Pipewire": {"SetTargetMix": [device_id, mix]}})
        }
        Command::AttachPhysicalNode { target_id, node_id } => {
            serde_json::json!({"Pipewire": {"AttachPhysicalNode": [target_id, node_id]}})
        }
        Command::RemovePhysicalNode { target_id, index } => {
            serde_json::json!({"Pipewire": {"RemovePhysicalNode": [target_id, index]}})
        }
        Command::SetRoute {
            source_id,
            target_id,
            enabled,
        } => {
            serde_json::json!({"Pipewire": {"SetRoute": [source_id, target_id, enabled]}})
        }
    })
}

/// One renderer per size, created on first use.
#[derive(Default)]
struct Renderers {
    knobs: HashMap<(u32, u32), KnobRenderer>,
    sliders: HashMap<u32, SliderRenderer>,
    buttons: HashMap<u32, ButtonRenderer>,
}

/// Run `$body` with `$r` bound to the renderer for `$config`'s action type and size.
macro_rules! with_renderer {
    ($renderers:expr, $config:expr, |$r:ident| $body:expr) => {
        match $config.action_type {
            ActionType::Knob => {
                let $r = $renderers.knob($config.width, $config.height);
                $body
            }
            ActionType::Slider => {
                let $r = $renderers.slider($config.width);
                $body
            }
            ActionType::Button => {
                let $r = $renderers.button($config.width);
                $body
            }
        }
    };
}

impl Renderers {
    fn knob(&mut self, width: u32, height: u32) -> &mut KnobRenderer {
        self.knobs
            .entry((width, height))
            .or_insert_with(|| KnobRenderer::new(width, height))
    }

    fn slider(&mut self, width: u32) -> &mut SliderRenderer {
        self.sliders
            .entry(width)
            .or_insert_with(|| SliderRenderer::new(width))
    }

    fn button(&mut self, width: u32) -> &mut ButtonRenderer {
        self.buttons
            .entry(width)
            .or_insert_with(|| ButtonRenderer::new(width))
    }

    /// Dimmed "nothing to control" state, used for app actions in place of the fault cross.
    fn render_idle(&mut self, config: &ActionConfig, message: &str) -> Option<Frame> {
        with_renderer!(self, config, |r| r.render_idle_internal(message))
    }

    fn render_unavailable(&mut self, config: &ActionConfig) -> Option<Frame> {
        with_renderer!(self, config, |r| r.render_unavailable_internal())
    }

    fn render_loading(&mut self, config: &ActionConfig) -> Option<Frame> {
        with_renderer!(self, config, |r| r.render_loading_internal())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CHAT: &str = "01HZX0000000000000000000C1";
    const PHONES: &str = "01HZX0000000000000000000P1";
    const SPEAKERS: &str = "01HZX0000000000000000000S1";
    const STREAM: &str = "01HZX0000000000000000000T1";

    /// A status message as PipeWeaver sends it: one source called Chat at 50%, routed to `routes`.
    fn status_message(routes: Value) -> String {
        let mut status = serde_json::json!({ "config": {}, "audio": Status::default().audio });
        status["audio"]["profile"]["devices"]["sources"]["virtual_devices"] = serde_json::json!([{
            "description": {
                "id": CHAT, "name": "Chat", "colour": { "red": 1, "green": 2, "blue": 3 }
            },
            "mute_states": {
                "mute_state": [], "mute_targets": { "TargetA": [], "TargetB": [] }
            },
            "volumes": { "volume": { "A": 50, "B": 50 }, "volumes_linked": null }
        }]);
        status["audio"]["profile"]["routes"] = serde_json::json!({ CHAT: routes });
        serde_json::json!({ "id": 0, "data": { "Status": status } }).to_string()
    }

    fn patch_message(patch: Value) -> String {
        serde_json::json!({ "id": u64::MAX, "data": { "Patch": patch } }).to_string()
    }

    fn connected() -> (StatusDocument, RwLock<Option<Status>>) {
        let status = RwLock::new(None);
        let mut document = StatusDocument::default();
        let message = status_message(serde_json::json!([PHONES, SPEAKERS, STREAM]));
        assert!(document.handle_message(&message, &status));
        assert!(status.read().is_some());
        (document, status)
    }

    /// Patches address set entries by their position in PipeWeaver's own JSON. Applied to a copy
    /// that went through our `HashSet`s, the same index is a different route. Repeated because a
    /// set of three keeps its order by chance now and then.
    #[test]
    fn a_patch_removes_the_route_pipeweaver_removed() {
        for _ in 0..20 {
            let (mut document, status) = connected();
            for removed in [SPEAKERS, STREAM] {
                let patch = patch_message(serde_json::json!([
                    { "op": "remove", "path": format!("/audio/profile/routes/{CHAT}/1") }
                ]));
                assert!(document.handle_message(&patch, &status));
                let status = status.read();
                let status = status.as_ref().unwrap();
                assert!(!status.is_routed(CHAT, removed));
                assert!(status.is_routed(CHAT, PHONES));
            }
        }
    }

    /// Settings outside `audio` are part of the document too, though we do not use them.
    #[test]
    fn a_patch_to_an_unused_field_applies() {
        let (mut document, status) = connected();
        let patch = patch_message(serde_json::json!([
            { "op": "add", "path": "/config/auto_start", "value": true }
        ]));
        assert!(document.handle_message(&patch, &status));
    }

    #[test]
    fn a_patch_that_does_not_fit_asks_for_the_full_status() {
        let (mut document, status) = connected();
        let patch = patch_message(serde_json::json!([
            { "op": "remove", "path": format!("/audio/profile/routes/{CHAT}/9") }
        ]));
        assert!(!document.handle_message(&patch, &status));
        assert!(
            status.read().is_some(),
            "the last good status stays on the deck"
        );

        let message = status_message(serde_json::json!([PHONES]));
        assert!(document.handle_message(&message, &status));
        assert!(!status.read().as_ref().unwrap().is_routed(CHAT, STREAM));
    }

    /// Two dial steps sent before PipeWeaver reports the first must add up.
    #[test]
    fn quick_dial_steps_accumulate() {
        let (_, status) = connected();
        let mut sent = SentVolumes::default();
        let mut step = |delta| {
            build_command(
                &status,
                &mut sent,
                Command::SetSourceVolumeRelative {
                    device_id: CHAT.into(),
                    mix_b: false,
                    delta,
                },
            )
            .expect("a known source")["Pipewire"]["SetSourceVolume"][2]
                .clone()
        };
        assert_eq!(step(5), 55);
        assert_eq!(step(5), 60);
        assert_eq!(step(-10), 50);
    }

    /// Once the window has passed, a change made elsewhere is what the next step starts from.
    #[test]
    fn a_dial_step_starts_from_the_reported_volume_after_a_while() {
        let mut sent = SentVolumes::default();
        assert_eq!(sent.nudge(CHAT, false, 50, 5), 55);
        assert_eq!(sent.nudge(CHAT, true, 50, 5), 55, "each mix is separate");
        for (_, sent_at) in sent.0.values_mut() {
            *sent_at -= SENT_VOLUME_TTL;
        }
        assert_eq!(sent.nudge(CHAT, false, 20, 5), 25);
    }

    #[test]
    fn meter_readings_are_stored_including_silence() {
        let meters = RwLock::new(HashMap::new());
        handle_meter_message(&format!(r#"{{"id":"{CHAT}","percent":40}}"#), &meters);
        assert_eq!(meters.read().get(CHAT), Some(&40));
        handle_meter_message(&format!(r#"{{"id":"{CHAT}","percent":0}}"#), &meters);
        handle_meter_message("not json", &meters);
        assert_eq!(meters.read().get(CHAT), Some(&0));
    }

    /// `stop` joins the workers, so one that kept waiting on its socket would hang the host.
    #[test]
    fn stopping_ends_a_worker_that_is_waiting() {
        let (stop, stopped) = watch::channel(());
        let worker = spawn_async("test", stopped, std::future::pending());
        drop(stop);
        worker.join().unwrap();
    }

    #[test]
    fn set_route_serializes_to_the_pipeweaver_command() {
        let status = RwLock::new(None);
        let data = build_command(
            &status,
            &mut SentVolumes::default(),
            Command::SetRoute {
                source_id: "mic".into(),
                target_id: "phones".into(),
                enabled: true,
            },
        )
        .expect("SetRoute needs no status");
        assert_eq!(
            data,
            serde_json::json!({"Pipewire": {"SetRoute": ["mic", "phones", true]}})
        );
    }
}
