use openaction::*;

use super::{DeckAction, Inspector};
use crate::shared::ActionSettings;
use deckweaver_core::{ActionType, Role};

/// Moves the app in use, or a chosen one, to a PipeWeaver channel.
pub struct SendAppAction;

#[async_trait]
impl DeckAction for SendAppAction {
    const UUID: &'static str = "com.designgears.deckweaver.sendapp";
    const ACTION_TYPE: ActionType = ActionType::Button;
    const INSPECTOR: Inspector = Inspector::AppsAndDevices;

    fn render_settings(settings: &ActionSettings) -> ActionSettings {
        ActionSettings {
            role: Role::SendApp,
            device_id: Some(settings.app_to_send().to_string()),
            ..settings.clone()
        }
    }

    async fn key_up(
        &self,
        _instance: &Instance,
        settings: &ActionSettings,
    ) -> OpenActionResult<()> {
        if let Some(channel_id) = settings.route_target_id.as_deref() {
            crate::shared::core().send_app_to_channel(settings.app_to_send(), channel_id);
        }
        Ok(())
    }
}
