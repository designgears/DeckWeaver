<p align="center"><img src="docs/images/deck.png" width="856" alt="DeckWeaver on a Stream Deck+: a volume slider, volume, mute, route and switch keys, and four dials with volume bars and level meters" /></p>

# DeckWeaver

DeckWeaver puts your Linux audio on a Stream Deck. Turn a dial to change the volume of a [PipeWeaver](https://github.com/pipeweaver/pipeweaver) channel or a single app, mute with a press, switch headphones with one key, and watch the levels move while you do it.

It works in both [OpenDeck](https://github.com/nekename/OpenDeck) and [StreamController](https://github.com/StreamController/StreamController).

**[Download the latest release](https://github.com/designgears/DeckWeaver/releases/latest)** · [Install](#install) · [Actions](#actions) · [Settings](#settings) · [Troubleshooting](#troubleshooting) · [Build](#build-from-source)

## Actions

| Action | Goes on | What it does |
|:---:|---|---|
| <img src="opendeck/com.designgears.deckweaver.sdPlugin/icons/knob.png" width="44" alt="" /><br />[Knob](#dials) | Dial | Volume, mute and mix of a PipeWeaver device |
| <img src="opendeck/com.designgears.deckweaver.sdPlugin/icons/button.png" width="44" alt="" /><br />[Volume](#volume-and-mute-keys) | Key | Volume up, volume down or mute |
| <img src="opendeck/com.designgears.deckweaver.sdPlugin/icons/slider.png" width="44" alt="" /><br />[Slider](#sliders) | Two keys | A volume slider across two keys |
| <img src="opendeck/com.designgears.deckweaver.sdPlugin/icons/route.png" width="44" alt="" /><br />[Route Toggle](#route-toggle) | Key | Turns the route from a source into a target on or off |
| <img src="opendeck/com.designgears.deckweaver.sdPlugin/icons/switch.png" width="44" alt="" /><br />[Output Switch, Input Switch](#output-and-input-switches) | Key | Moves a channel to another physical device |
| <img src="opendeck/com.designgears.deckweaver.sdPlugin/icons/knob.png" width="44" alt="" /><br />[App Volume Knob, App Volume, App Volume Slider](#app-volume) | Dial or keys | The same controls for one app, or for the app you're using |

In PipeWeaver, a **source** is a channel that sound comes in on, such as your microphone, music or game. A **target** is where the sound goes, such as your headphones or a stream mix. Dials, volume keys and sliders control either kind.

Every action follows PipeWeaver live: change something in PipeWeaver itself and the deck updates too.

### Dials

<p align="center"><img src="docs/images/dial.png" width="700" alt="The parts of a dial's strip: icon, device name, volume, volume bar, level meter, mute 1 or 2, linked volumes, and mix A or B" /></p>

The bar takes the colour the device has in PipeWeaver. The level meter goes from green through yellow to red, and its peak stays lit for a moment.

| Source on mix A | Source on mix B, volumes linked | Muted |
|:---:|:---:|:---:|
| <img src="docs/images/deck/dial-source.png" width="200" alt="Voice at 80 percent on mix A" /> | <img src="docs/images/deck/dial-mix-b.png" width="200" alt="Music at 65 percent on mix B, with the link symbol" /> | <img src="docs/images/deck/dial-muted.png" width="200" alt="Game, greyed out with a red mute label" /> |
| **Target** | **Percentage and meter off** | **App** |
| <img src="docs/images/deck/dial-target.png" width="200" alt="Headphones at 55 percent" /> | <img src="docs/images/deck/dial-plain.png" width="200" alt="Voice with only its name and a volume bar" /> | <img src="docs/images/deck/dial-app.png" width="200" alt="Browser at 100 percent, playing into the System channel" /> |

**Gestures**

| Gesture | OpenDeck | OpenDeck, press and tap swapped | StreamController |
|---|---|---|---|
| Turn | Volume | Volume | Volume |
| Press the dial | Mute or unmute | Switch between Mute 1 and 2 | Mute or unmute |
| Hold the dial | Switch between Mute 1 and 2 | Switch between mix A and B | – |
| Tap the strip | Switch between Mute 1 and 2 | Mute or unmute | Switch between Mute 1 and 2 |
| Double-tap the strip | Switch between mix A and B | – | Switch between mix A and B |
| Hold the strip | – | – | Link or unlink the A and B volumes |

- **Mix A and B:** a source has a separate volume for each mix, and the dial changes the one shown. On a target, switching the mix changes which one it plays.
- **Mute 1 and 2:** a source has two mutes in PipeWeaver, and each can silence it everywhere or only in the targets you choose there. Switching picks which one the dial works on; it doesn't mute anything by itself. A target has one mute.

### Volume and mute keys

| Up | Down | With an icon |
|:---:|:---:|:---:|
| <img src="docs/images/deck/volume-up.png" width="110" alt="Volume up key" /> | <img src="docs/images/deck/volume-down.png" width="110" alt="Volume down key" /> | <img src="docs/images/deck/volume-icon.png" width="110" alt="Volume up key with a music icon" /> |
| **Mute** | **Muted** | **Muted, with an icon** |
| <img src="docs/images/deck/mute.png" width="110" alt="Mute key, not muted" /> | <img src="docs/images/deck/mute-on.png" width="110" alt="Mute key, muted" /> | <img src="docs/images/deck/mute-icon.png" width="110" alt="Muted key with a gamepad icon" /> |

Hold an up or down key to keep going. You set how fast it repeats for each key.

On a source, volume keys and sliders work on mix A and Mute 1. Use a dial for mix B and Mute 2.

### Sliders

| Vertical | Horizontal |
|:---:|:---:|
| <img src="docs/images/deck/slider.png" width="120" alt="A slider across two stacked keys" /> | <img src="docs/images/deck/slider-horizontal.png" width="256" alt="A slider across two keys side by side" /> |

Put the action on two keys next to each other, choose the same device, and set one key to each half. The top or right key raises the volume and the other lowers it. Hold either to keep going.

### Route Toggle

| On | Off |
|:---:|:---:|
| <img src="docs/images/deck/route-on.png" width="110" alt="Voice to Headphones, on" /> | <img src="docs/images/deck/route-off.png" width="110" alt="Voice to Headphones, off" /> |

Sends a source to a target, or stops sending it. For example, you can hear your own microphone in your headphones only when you want to.

### Output and input switches

| Output | Input |
|:---:|:---:|
| <img src="docs/images/deck/switch-output.png" width="110" alt="Output switch key for Headphones" /> | <img src="docs/images/deck/switch-input.png" width="110" alt="Input switch key for Microphone" /> |

Each key moves a PipeWeaver hardware channel to one physical device and disconnects whatever it was using before. Make one key for your speakers and one for your headset to swap between them.

The device is remembered by name, so the key still works after a reboot or after you plug the device back in.

### App volume

| Dial | Volume key | Mute key | Slider |
|:---:|:---:|:---:|:---:|
| <img src="docs/images/deck/dial-app.png" width="200" alt="App dial for Browser" /> | <img src="docs/images/deck/app-key.png" width="110" alt="App volume up key" /> | <img src="docs/images/deck/app-mute.png" width="110" alt="App mute key" /> | <img src="docs/images/deck/app-slider.png" width="230" alt="App slider across two keys" /> |

These control one app instead of a PipeWeaver device. On the app dial, both a press and a tap mute. The dial also shows where the app is playing.

- **They don't need PipeWeaver.** They talk to PipeWire or PulseAudio directly.
- **An app is listed while it plays sound.** Once chosen, it stays set when the app closes and works again when it comes back.
- **Focused application** follows the window you're using, so one dial can control whatever is in front of you.

"Focused application" appears where the desktop can report the focused window:

| Desktop | Supported |
|---|:---:|
| KDE Plasma | ✅ |
| Hyprland | ✅ |
| niri | ✅ |
| Sway and i3 | ✅ |
| Other X11 desktops | ✅ |
| GNOME on Wayland | ❌ GNOME doesn't offer a way to ask |

## Install

You need:

- Linux. The downloads are for x86-64; on ARM64, [build from source](#build-from-source).
- OpenDeck, or StreamController 1.5.0-beta.12 or later.
- [PipeWeaver](https://github.com/pipeweaver/pipeweaver) running on the same computer, on its usual port (14565). Only the app actions work without it.
- A Stream Deck. Dial actions need a model with dials, such as the Stream Deck+.

### OpenDeck

1. Download `deckweaver-opendeck-<version>.streamDeckPlugin` from the [latest release](https://github.com/designgears/DeckWeaver/releases/latest).
2. In OpenDeck's plugin manager, install it from the file.
3. Drag an action from the DeckWeaver category onto a key or dial, then choose a device in its settings.

### StreamController

1. Download `deckweaver-streamcontroller-<version>.zip` from the [latest release](https://github.com/designgears/DeckWeaver/releases/latest).
2. Unzip it into StreamController's plugins folder. For the Flatpak, that is `~/.var/app/com.core447.StreamController/data/plugins/`.
3. Restart StreamController, add a DeckWeaver action, and choose a device in its settings.

## Settings

| Setting | Actions | What it does |
|---|---|---|
| Device or application | All | What the action controls |
| Mix | Knob | Starts the dial on mix A or B (OpenDeck; on the deck, use the gesture) |
| Volume step | Knobs, volume keys, sliders | How far one step goes, 1–20% |
| Repeat while held | Volume keys, sliders | Time between steps while you hold the key, 50–1000 ms |
| Orientation | Sliders | Vertical or horizontal |
| Icon | All except sliders | Your own icon instead of the standard one |
| Volume percentage | Knobs | Shows or hides the number |
| Level meter | Knobs, sliders | Shows or hides the meter |
| Swap press and tap | Knob (OpenDeck) | Tap to mute and press to switch the mute, as in the [gestures table](#dials) |

### In OpenDeck

The settings follow OpenDeck's language and your light or dark theme.

**Knob**

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/settings/dial-dark.png" />
  <img src="docs/images/settings/dial-light.png" width="900" alt="Knob settings: device, mix, volume step, swap press and tap, icon, volume percentage and level meter" />
</picture>

**Volume**

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/settings/volume-dark.png" />
  <img src="docs/images/settings/volume-light.png" width="900" alt="Volume key settings: device, up, down or mute, volume step, repeat while held and icon" />
</picture>

<details>
<summary><b>More pictures:</b> slider, route, switch, app and the icon picker</summary>

**Slider**

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/settings/slider-dark.png" />
  <img src="docs/images/settings/slider-light.png" width="900" alt="Slider settings: device, top or bottom half, volume step, repeat while held, orientation and level meter" />
</picture>

**Route Toggle**

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/settings/route-dark.png" />
  <img src="docs/images/settings/route-light.png" width="900" alt="Route Toggle settings: source, target and icon" />
</picture>

**Output Switch**

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/settings/output-dark.png" />
  <img src="docs/images/settings/output-light.png" width="900" alt="Output Switch settings: hardware output, the device to switch it to, and icon" />
</picture>

**App Volume Knob**

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/settings/app-dark.png" />
  <img src="docs/images/settings/app-light.png" width="900" alt="App Volume Knob settings: application set to the focused application, volume step, icon, volume percentage and level meter" />
</picture>

**Icon picker**, with more than 2,000 [Font Awesome](https://fontawesome.com) icons to search

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/settings/icons-dark.png" />
  <img src="docs/images/settings/icons-light.png" width="900" alt="The icon picker open, with a search box and a grid of icons" />
</picture>

</details>

### In StreamController

StreamController shows the same actions with its own settings rows, and calls them "PipeWeaver Knob", "PipeWeaver Volume" and so on. A few things differ:

- **Volume keys and sliders** use a signed volume step from −20 to 20. A positive step makes an up key or the top (or right) half of a slider, and a negative one makes a down key or the other half. On a volume key, `0` makes it a mute key.
- **Icons** come from StreamController's icon packs or your own image files.
- **Language** is in the plugin's settings.

### Languages

English, German, Spanish, French and Simplified Chinese. Some of the settings text is still only in English.

## Troubleshooting

When an action has nothing to control, it says why:

| On the deck | What it means | What to do |
|:---:|---|---|
| <img src="docs/images/deck/notice-unset.png" width="110" alt="Not set up" /> | Nothing is chosen yet | Choose a device or app in the action's settings |
| <img src="docs/images/deck/notice-offline.png" width="110" alt="PipeWeaver offline" /> | DeckWeaver can't reach PipeWeaver | Start PipeWeaver. DeckWeaver reconnects by itself |
| <img src="docs/images/deck/notice-missing.png" width="110" alt="Device not found" /> | The chosen device isn't in PipeWeaver any more | Choose another device in the settings |
| <img src="docs/images/deck/notice-silent.png" width="110" alt="No sound playing" /> | The chosen or focused app isn't playing anything | Nothing: the controls come back when it plays |

App actions show "No audio server" if PipeWire or PulseAudio can't be reached.

OpenDeck keeps DeckWeaver's log in `~/.local/share/opendeck/logs/plugins/com.designgears.deckweaver.sdPlugin.log`. Include it when you [open an issue](https://github.com/designgears/DeckWeaver/issues), after checking it for anything private.

## Build from source

You need Rust, Python 3.11 or later, `zip`, `rsync` and the PulseAudio headers (`libpulse-dev` on Debian and Ubuntu, `libpulse` on Arch).

```bash
./build.sh release --opendeck --install          # build and install for OpenDeck
./build.sh release --streamcontroller --install  # build and install for StreamController
./build.sh release                               # build both, install nothing
```

Restart the app afterwards. `--install` replaces the installed plugin; to install somewhere else, set `DECKWEAVER_OPENDECK_DEST` or `DECKWEAVER_PLUGIN_DEST` (StreamController) to the plugin's folder.

### How it's put together

Both plugins share one Rust core, so they behave and look the same.

| Path | What it is |
|---|---|
| `crates/deckweaver-core` | Talks to PipeWeaver and PipeWire/PulseAudio, follows the focused window, and draws every image |
| `crates/deckweaver-opendeck` | The OpenDeck plugin, a native program |
| `opendeck/` | The OpenDeck plugin's manifest, icons and settings pages |
| `crates/deckweaver-py` | Python bindings for the core, for any Python from 3.11 |
| `main.py` | The StreamController plugin |
| `locales/` | Translations for both |

Run the tests with `cargo test --workspace --locked`.

To redraw the deck pictures on this page, the thumbnail and the icons, run `cargo run -p deckweaver-core --example artwork`.

### Releases

Push a tag, and GitHub Actions tests, builds and publishes the release:

```bash
git tag v1.2.3
git push origin v1.2.3
```

- The version lives only in the tag. The manifests in the repo say `0.0.0`, and each build fills in the real one.
- A tag such as `v1.3.0-beta.1` publishes a pre-release.
- Pushes to `main` and pull requests are built and tested the same way, without a release.
- `./release.sh 1.2.3` builds the same files locally into `out/1.2.3/`. It needs a clean working tree.

## Credits and licence

DeckWeaver is free software; see [LICENSE](LICENSE). It uses the Inter typeface and icons from Font Awesome and Lucide, which are listed with the libraries it builds on in [attribution.json](attribution.json).
