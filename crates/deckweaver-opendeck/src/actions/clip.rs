use std::path::PathBuf;

use deckweaver_core::{
    ActionConfig, ActionType, ControllerKind, Pick, Role, SoundSettings, Trim, action_dimensions,
    folder_path,
};
use openaction::*;

use super::{DeckAction, Inspector};
use crate::file_dialog;
use crate::shared::{self, ActionSettings, core};

/// What the engine needs to know about an action that is pressed or turned.
fn config(instance: &Instance, role: Role, settings: &ActionSettings) -> ActionConfig {
    let (action_type, controller) = match role {
        Role::Clips => (ActionType::Knob, ControllerKind::Encoder),
        _ => (ActionType::Button, ControllerKind::Keypad),
    };
    let (width, height) = action_dimensions(action_type, controller);
    let id = instance.instance_id.to_string();
    let mut config = ActionConfig::new(id, action_type, width, height);
    config.role = role;
    config.sound = Some(settings.sound.clone().unwrap_or_default().into());
    config
}

fn with_role(settings: &ActionSettings, role: Role) -> ActionSettings {
    ActionSettings {
        role,
        ..settings.clone()
    }
}

/// Saves what was just heard.
pub struct ClipAction;

#[async_trait]
impl DeckAction for ClipAction {
    const UUID: &'static str = "com.designgears.deckweaver.clip";
    const ACTION_TYPE: ActionType = ActionType::Button;
    const INSPECTOR: Inspector = Inspector::SoundDevices;

    fn render_settings(settings: &ActionSettings) -> ActionSettings {
        with_role(settings, Role::Clip)
    }

    // On the way down: the clip ends at the press, not when the finger is off the key again.
    async fn key_down(
        &self,
        instance: &Instance,
        settings: &ActionSettings,
    ) -> OpenActionResult<()> {
        core()
            .clips()
            .press(&config(instance, Role::Clip, settings));
        Ok(())
    }
}

/// Plays a file, the newest clip or a random one.
pub struct SoundAction;

#[async_trait]
impl DeckAction for SoundAction {
    const UUID: &'static str = "com.designgears.deckweaver.sound";
    const ACTION_TYPE: ActionType = ActionType::Button;
    const INSPECTOR: Inspector = Inspector::SoundDevices;

    fn render_settings(settings: &ActionSettings) -> ActionSettings {
        with_role(settings, Role::Sound)
    }

    async fn key_down(
        &self,
        instance: &Instance,
        settings: &ActionSettings,
    ) -> OpenActionResult<()> {
        core()
            .clips()
            .press(&config(instance, Role::Sound, settings));
        Ok(())
    }

    async fn key_up(&self, instance: &Instance, settings: &ActionSettings) -> OpenActionResult<()> {
        core()
            .clips()
            .release(&config(instance, Role::Sound, settings));
        Ok(())
    }
}

/// Turn to choose a clip, press or tap to play it.
pub struct ClipsKnobAction;

#[async_trait]
impl DeckAction for ClipsKnobAction {
    const UUID: &'static str = "com.designgears.deckweaver.clips";
    const ACTION_TYPE: ActionType = ActionType::Knob;
    const INSPECTOR: Inspector = Inspector::SoundDevices;

    fn render_settings(settings: &ActionSettings) -> ActionSettings {
        with_role(settings, Role::Clips)
    }

    async fn dial_rotate(
        &self,
        instance: &Instance,
        settings: &ActionSettings,
        ticks: i16,
    ) -> OpenActionResult<()> {
        let config = config(instance, Role::Clips, settings);
        core().clips().turn(&config, ticks.into());
        Ok(())
    }

    async fn dial_down(
        &self,
        instance: &Instance,
        settings: &ActionSettings,
    ) -> OpenActionResult<()> {
        core()
            .clips()
            .press(&config(instance, Role::Clips, settings));
        Ok(())
    }

    async fn touch_tap(
        &self,
        instance: &Instance,
        settings: &ActionSettings,
    ) -> OpenActionResult<()> {
        core()
            .clips()
            .press(&config(instance, Role::Clips, settings));
        Ok(())
    }
}

/// Change an action's settings from outside its inspector, which is told about it by OpenDeck.
/// Does nothing for an action that has left the deck since.
async fn change_settings<A: DeckAction>(id: String, change: impl FnOnce(&mut SoundSettings)) {
    let Some(instance) = get_instance(id.clone()).await else {
        return;
    };
    let Some(mut settings) = shared::current_settings(&id) else {
        return;
    };
    change(settings.sound.get_or_insert_default());
    shared::remember_settings(&instance, &settings);
    shared::update_instance(&instance, A::ACTION_TYPE, &A::render_settings(&settings));
    if let Err(error) = instance.set_settings(&settings).await {
        log::error!("Can't store the settings: {error}");
    }
}

fn sound_settings(id: &str) -> SoundSettings {
    let settings = shared::current_settings(id);
    settings
        .and_then(|settings| settings.sound)
        .unwrap_or_default()
}

/// Let the user choose the sound to play. Neither of these waits for the dialog, because the
/// actions' events are handled one after another.
pub fn choose_file<A: DeckAction>(instance: &Instance) {
    let id = instance.instance_id.to_string();
    tokio::spawn(async move {
        let known = sound_settings(&id).file;
        let start = known.map(|file| folder_path(Some(&file)));
        let folder = match start.as_deref().and_then(|file| file.parent()) {
            Some(folder) => folder.to_path_buf(),
            None => folder_path(None),
        };
        let Some(path) = file_dialog::choose_file(&folder).await else {
            return;
        };
        change_settings::<A>(id, move |sound| {
            sound.pick = Pick::File;
            sound.file = Some(path.to_string_lossy().into_owned());
            // The part belonged to the file before.
            (sound.start, sound.end) = (None, None);
        })
        .await;
    });
}

pub fn choose_folder<A: DeckAction>(instance: &Instance) {
    let id = instance.instance_id.to_string();
    tokio::spawn(async move {
        let folder = folder_path(sound_settings(&id).folder.as_deref());
        if let Some(path) = file_dialog::choose_folder(&folder).await {
            let path = path.to_string_lossy().into_owned();
            change_settings::<A>(id, move |sound| sound.folder = Some(path)).await;
        }
    });
}

/// Choose the part of the file to play in the trim window.
pub fn trim_file<A: DeckAction>(instance: &Instance) {
    let id = instance.instance_id.to_string();
    let sound = sound_settings(&id);
    let Some(file) = sound.file.filter(|file| !file.is_empty()) else {
        return;
    };
    let path: PathBuf = folder_path(Some(&file));
    let trim = Trim {
        start: sound.start,
        end: sound.end,
        gain_db: sound.gain_db,
    };
    let runtime = tokio::runtime::Handle::current();
    core().clips().trim_file(path, trim, move |chosen| {
        let Some(chosen) = chosen else {
            return;
        };
        runtime.spawn(change_settings::<A>(id, move |sound| {
            // Another file may have been chosen while the window was open.
            if sound.file.as_deref() == Some(&file) {
                (sound.start, sound.end) = (chosen.start, chosen.end);
                sound.gain_db = chosen.gain_db;
            }
        }));
    });
}
