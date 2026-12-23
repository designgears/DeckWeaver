use openaction::*;

use super::{DeckAction, Inspector};
use crate::shared::ActionSettings;
use deckweaver_core::{ActionType, Role};

/// Makes one device the system's default output or input.
pub struct DefaultDeviceAction;

#[async_trait]
impl DeckAction for DefaultDeviceAction {
    const UUID: &'static str = "com.designgears.deckweaver.defaultdevice";
    const ACTION_TYPE: ActionType = ActionType::Button;
    const INSPECTOR: Inspector = Inspector::Devices;

    fn render_settings(settings: &ActionSettings) -> ActionSettings {
        ActionSettings {
            role: Role::DefaultDevice {
                is_input: settings.is_input.unwrap_or(false),
            },
            ..settings.clone()
        }
    }

    async fn key_up(
        &self,
        _instance: &Instance,
        settings: &ActionSettings,
    ) -> OpenActionResult<()> {
        if let Some(device_id) = settings.device_id.as_deref() {
            crate::shared::core()
                .set_default_device(device_id, settings.is_input.unwrap_or(false));
        }
        Ok(())
    }
}
