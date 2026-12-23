use openaction::*;

use super::{DeckAction, Inspector};
use crate::shared::ActionSettings;
use deckweaver_core::{ActionType, Role};

pub struct PhysicalSourceSwitchAction;

#[async_trait]
impl DeckAction for PhysicalSourceSwitchAction {
    const UUID: &'static str = "com.designgears.deckweaver.physicalsourceswitch";
    const ACTION_TYPE: ActionType = ActionType::Button;
    const INSPECTOR: Inspector = Inspector::Devices;

    fn render_settings(settings: &ActionSettings) -> ActionSettings {
        ActionSettings {
            role: Role::Switch { is_input: true },
            ..settings.clone()
        }
    }

    async fn key_up(
        &self,
        _instance: &Instance,
        settings: &ActionSettings,
    ) -> OpenActionResult<()> {
        crate::shared::switch_hardware_device(settings, true);
        Ok(())
    }
}
