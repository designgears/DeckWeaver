mod actions;
mod fa_icons;
mod file_dialog;
mod key_repeat;
mod knob_touch;
mod shared;
mod trim_window;

use actions::{
    AppButtonAction, AppKnobAction, AppSliderAction, ButtonAction, ClipAction, ClipsKnobAction,
    Deck, DefaultDeviceAction, FilterAction, FilterKnobAction, KnobAction,
    PhysicalSourceSwitchAction, RouteToggleAction, SendAppAction, SliderAction, SoundAction,
    SourceSwitchAction,
};
use openaction::*;

#[tokio::main]
async fn main() -> OpenActionResult<()> {
    {
        use simplelog::*;
        if let Err(error) = TermLogger::init(
            LevelFilter::Debug,
            Config::default(),
            TerminalMode::Stdout,
            ColorChoice::Never,
        ) {
            eprintln!("Logger initialization failed: {error}");
        }
    }

    register_action(Deck(KnobAction)).await;
    register_action(Deck(ButtonAction)).await;
    register_action(Deck(SourceSwitchAction)).await;
    register_action(Deck(PhysicalSourceSwitchAction)).await;
    register_action(Deck(RouteToggleAction)).await;
    register_action(Deck(DefaultDeviceAction)).await;
    register_action(Deck(SliderAction)).await;
    register_action(Deck(FilterKnobAction)).await;
    register_action(Deck(FilterAction)).await;
    register_action(Deck(AppKnobAction)).await;
    register_action(Deck(AppButtonAction)).await;
    register_action(Deck(AppSliderAction)).await;
    register_action(Deck(SendAppAction)).await;
    register_action(Deck(ClipAction)).await;
    register_action(Deck(SoundAction)).await;
    register_action(Deck(ClipsKnobAction)).await;

    run(std::env::args().collect()).await
}
