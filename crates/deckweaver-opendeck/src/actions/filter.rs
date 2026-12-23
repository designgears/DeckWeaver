//! PipeWeaver's gain, noise removal and bleep filters, on a key or a dial.

use std::collections::HashMap;

use once_cell::sync::Lazy;
use openaction::*;
use parking_lot::Mutex;

use super::{DeckAction, Inspector, start_hold};
use crate::shared::{ActionSettings, core};
use deckweaver_core::{ActionType, FilterChange, FilterKind, Role};

/// The device each held bleep key is bleeping. Kept apart from the settings, which can change or
/// go away while the key is held, and the tone has to stop whatever happens.
static BLEEPING: Lazy<Mutex<HashMap<String, String>>> = Lazy::new(|| Mutex::new(HashMap::new()));

fn stop_bleep(instance: &Instance) {
    if let Some(device_id) = BLEEPING.lock().remove(&instance.instance_id.to_string()) {
        core().change_filter(&device_id, FilterKind::Bleep, FilterChange::Enable(false));
    }
}

fn toggle(settings: &ActionSettings) {
    if let Some(device_id) = settings.device_id.as_deref() {
        core().change_filter(device_id, settings.filter_kind(), FilterChange::Toggle);
    }
}

pub struct FilterAction;

#[async_trait]
impl DeckAction for FilterAction {
    const UUID: &'static str = "com.designgears.deckweaver.filter";
    const ACTION_TYPE: ActionType = ActionType::Button;
    const INSPECTOR: Inspector = Inspector::Devices;

    fn render_settings(settings: &ActionSettings) -> ActionSettings {
        ActionSettings {
            role: Role::Filter(settings.filter_kind()),
            ..settings.with_volume_step(settings.filter_key_step())
        }
    }

    async fn key_down(
        &self,
        instance: &Instance,
        settings: &ActionSettings,
    ) -> OpenActionResult<()> {
        if settings.filter_kind() == FilterKind::Bleep {
            if let Some(device_id) = settings.device_id.clone() {
                core().change_filter(&device_id, FilterKind::Bleep, FilterChange::Enable(true));
                BLEEPING
                    .lock()
                    .insert(instance.instance_id.to_string(), device_id);
            }
            return Ok(());
        }
        start_hold(
            instance,
            settings,
            settings.filter_key_step(),
            |core, id, step| {
                core.change_filter(id, FilterKind::Gain, FilterChange::Step(step));
            },
        );
        Ok(())
    }

    async fn key_up(&self, instance: &Instance, settings: &ActionSettings) -> OpenActionResult<()> {
        crate::key_repeat::stop(&instance.instance_id.to_string());
        stop_bleep(instance);
        if settings.filter_kind() != FilterKind::Bleep && settings.filter_key_step() == 0 {
            toggle(settings);
        }
        Ok(())
    }

    fn gone(&self, instance: &Instance) {
        stop_bleep(instance);
    }
}

pub struct FilterKnobAction;

#[async_trait]
impl DeckAction for FilterKnobAction {
    const UUID: &'static str = "com.designgears.deckweaver.filterknob";
    const ACTION_TYPE: ActionType = ActionType::Knob;
    const INSPECTOR: Inspector = Inspector::Devices;

    fn render_settings(settings: &ActionSettings) -> ActionSettings {
        ActionSettings {
            role: Role::Filter(settings.filter_kind()),
            ..settings.with_volume_step(settings.filter_dial_step())
        }
    }

    async fn dial_rotate(
        &self,
        _instance: &Instance,
        settings: &ActionSettings,
        ticks: i16,
    ) -> OpenActionResult<()> {
        if let Some(device_id) = settings.device_id.as_deref() {
            let step = settings.filter_dial_step() as i16;
            let change = FilterChange::Step(step.saturating_mul(ticks).clamp(-100, 100) as i8);
            core().change_filter(device_id, settings.filter_kind(), change);
        }
        Ok(())
    }

    async fn dial_up(
        &self,
        _instance: &Instance,
        settings: &ActionSettings,
    ) -> OpenActionResult<()> {
        toggle(settings);
        Ok(())
    }

    async fn touch_tap(
        &self,
        _instance: &Instance,
        settings: &ActionSettings,
    ) -> OpenActionResult<()> {
        toggle(settings);
        Ok(())
    }
}
