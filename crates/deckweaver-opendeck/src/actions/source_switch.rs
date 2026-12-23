use openaction::*;

use super::{DeckAction, Inspector};
use crate::shared::ActionSettings;
use deckweaver_core::ActionType;

pub struct SourceSwitchAction;

#[async_trait]
impl DeckAction for SourceSwitchAction {
    const UUID: &'static str = "com.designgears.deckweaver.sourceswitch";
    const ACTION_TYPE: ActionType = ActionType::Button;
    const INSPECTOR: Inspector = Inspector::Devices;

    fn render_settings(settings: &ActionSettings) -> ActionSettings {
        settings.as_switch_key()
    }

    async fn key_up(
        &self,
        _instance: &Instance,
        settings: &ActionSettings,
    ) -> OpenActionResult<()> {
        crate::shared::switch_hardware_device(settings, false);
        Ok(())
    }
}
