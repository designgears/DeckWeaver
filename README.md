<p align="center"><img src="docs/images/deck.png" width="856" alt="DeckWeaver on a Stream Deck+: a volume slider, volume, mute and route keys, a key that saves clips and one that plays a sound, and four dials with volume bars and level meters" /></p>

# DeckWeaver

DeckWeaver puts your Linux audio on a Stream Deck:

- **Volume and mute** for every [PipeWeaver](https://github.com/pipeweaver/pipeweaver) channel, or for a single app, with live level meters.
- **Devices and routes:** swap your speakers for your headset, or send an app to another channel, with one key.
- **Clips and sounds:** save the last 30 seconds you heard, trim them, and play them back into your call or stream.

It works in both [OpenDeck](https://github.com/nekename/OpenDeck) and [StreamController](https://github.com/StreamController/StreamController).

**[Download the latest release](https://github.com/designgears/DeckWeaver/releases/latest)** · [Install](#install) · [Actions](#actions) · [Settings](#settings) · [Troubleshooting](#troubleshooting) · [Build](#build-from-source)

## Actions

There are 16 actions in four groups:

| Group | What it's for | Needs PipeWeaver |
|---|---|:---:|
| [Channels](#channels) | Volume, mute, gain and noise removal of PipeWeaver channels | Yes |
| [Devices and routes](#devices-and-routes) | Where your sound goes and comes from | Yes |
| [Apps](#apps) | Volume and mute of one app | No |
| [Clips and sounds](#clips-and-sounds) | Save what you just heard, and play sounds | No |

**Some things to set up**

- **Swap speakers and headset:** two [Switch Output Device](#switch-devices) keys, one for each.
- **One dial for whatever you're using:** an [App Volume Dial](#app-volume) set to "Focused application".
- **A soundboard your friends can hear:** [Play Sound](#play-sound) keys that play into the PipeWeaver channel your call listens to.
- **Keep the funny moments:** a [Save Audio Clip](#save-audio-clip) key, and a [Browse and Play Clips](#browse-and-play-clips) dial beside it.

### Channels

| Action | Goes on | What it does |
|---|---|---|
| <img src="opendeck/com.designgears.deckweaver.sdPlugin/icons/knob.png" width="36" alt="" align="absmiddle" />&nbsp; [Channel Volume Dial](#dials) | Dial | Volume, mute and mix A or B |
| <img src="opendeck/com.designgears.deckweaver.sdPlugin/icons/button.png" width="36" alt="" align="absmiddle" />&nbsp; [Channel Volume or Mute](#volume-and-mute-keys) | Key | Volume up, volume down or mute |
| <img src="opendeck/com.designgears.deckweaver.sdPlugin/icons/slider.png" width="36" alt="" align="absmiddle" />&nbsp; [Channel Volume Slider](#sliders) | Two keys | A volume slider across two keys |
| <img src="opendeck/com.designgears.deckweaver.sdPlugin/icons/filter.png" width="36" alt="" align="absmiddle" />&nbsp; [Gain or Noise Dial](#filters) | Dial | Gain, or how much noise is removed |
| <img src="opendeck/com.designgears.deckweaver.sdPlugin/icons/filter.png" width="36" alt="" align="absmiddle" />&nbsp; [Gain, Noise or Bleep](#filters) | Key | Gain up or down, noise removal, or a bleep |

In PipeWeaver, a **source** is a channel that sound comes in on, such as your microphone, music or game. A **target** is where the sound goes, such as your headphones or a stream mix. These actions control either kind, and follow PipeWeaver live: change something there and the deck updates too.

#### Dials

<p align="center"><img src="docs/images/dial.png" width="700" alt="The parts of a dial's strip: icon, device name, volume, volume bar, level meter, mute 1 or 2, linked volumes, and mix A or B" /></p>

The bar takes the colour the device has in PipeWeaver. The level meter goes from green through yellow to red, and its peak stays lit for a moment.

| Mix A | Mix B, linked | Muted |
|:---:|:---:|:---:|
| <img src="docs/images/deck/dial-source.png" width="200" alt="Voice at 80 percent on mix A" /> | <img src="docs/images/deck/dial-mix-b.png" width="200" alt="Music at 65 percent on mix B, with the link symbol" /> | <img src="docs/images/deck/dial-muted.png" width="200" alt="Game, greyed out with a red mute label" /> |
| **Target** | **Bar only** | **App** |
| <img src="docs/images/deck/dial-target.png" width="200" alt="Headphones at 55 percent" /> | <img src="docs/images/deck/dial-plain.png" width="200" alt="Voice with only its name and a volume bar" /> | <img src="docs/images/deck/dial-app.png" width="200" alt="Browser at 100 percent, playing into the System channel" /> |

**Gestures**

| Gesture | OpenDeck | Swapped | StreamController |
|---|---|---|---|
| Turn | Volume | Volume | Volume |
| Press | Mute | Mute 1/2 | Mute |
| Hold | Mute 1/2 | Mix A/B | – |
| Tap | Mute 1/2 | Mute | Mute 1/2 |
| Double-tap | Mix A/B | – | Mix A/B |
| Tap and hold | – | – | Link volumes |

Press and hold are on the dial; the taps are on the strip above it. "Swapped" is OpenDeck with [Swap press and tap](#settings) turned on.

- **Mix A/B** switches the mix. A source has a separate volume for each mix, and the dial changes the one shown. On a target, switching the mix changes which one it plays.
- **Mute 1/2** picks which mute the dial works on; it doesn't mute anything by itself. A source has two mutes in PipeWeaver, and each can silence it everywhere or only in the targets you choose there. A target has one mute.
- **Link volumes** links or unlinks the A and B volumes, so they move together.

#### Volume and mute keys

| Up | Down | Own icon |
|:---:|:---:|:---:|
| <img src="docs/images/deck/volume-up.png" width="110" alt="Volume up key" /> | <img src="docs/images/deck/volume-down.png" width="110" alt="Volume down key" /> | <img src="docs/images/deck/volume-icon.png" width="110" alt="Volume up key with a music icon" /> |
| **Mute** | **Muted** | **Own icon** |
| <img src="docs/images/deck/mute.png" width="110" alt="Mute key, not muted" /> | <img src="docs/images/deck/mute-on.png" width="110" alt="Mute key, muted" /> | <img src="docs/images/deck/mute-icon.png" width="110" alt="Muted key with a gamepad icon" /> |

Hold an up or down key to keep going. You set how fast it repeats for each key.

On a source, volume keys and sliders work on mix A and Mute 1. Use a dial for mix B and Mute 2.

#### Sliders

| Vertical | Horizontal |
|:---:|:---:|
| <img src="docs/images/deck/slider.png" width="120" alt="A slider across two stacked keys" /> | <img src="docs/images/deck/slider-horizontal.png" width="256" alt="A slider across two keys side by side" /> |

Put the action on two keys next to each other, choose the same device, and set one key to each half. The top or right key raises the volume and the other lowers it. Hold either to keep going.

#### Filters

> [!NOTE]
> Filters are new in PipeWeaver and not in a release yet. With 0.1.9 the key says "Update PipeWeaver".

| Gain | Noise removal | Off |
|:---:|:---:|:---:|
| <img src="docs/images/deck/dial-gain.png" width="200" alt="Gain dial for Voice at plus 6 dB" /> | <img src="docs/images/deck/dial-noise.png" width="200" alt="Noise removal dial for Voice at 30 dB" /> | <img src="docs/images/deck/dial-noise-off.png" width="200" alt="Noise removal dial, switched off" /> |

| Gain up | Gain down | Gain on or off | Noise removal | Bleep |
|:---:|:---:|:---:|:---:|:---:|
| <img src="docs/images/deck/gain-up.png" width="110" alt="Gain up key" /> | <img src="docs/images/deck/gain-down.png" width="110" alt="Gain down key" /> | <img src="docs/images/deck/gain-toggle.png" width="110" alt="Gain key, on" /> | <img src="docs/images/deck/noise-on.png" width="110" alt="Noise removal key, on" /> | <img src="docs/images/deck/bleep-on.png" width="110" alt="Bleep key, held" /> |

- **Gain** makes a device louder or quieter, from −36 to +36 dB.
- **Noise removal** takes the background noise out of a microphone. A dial changes how much.
- **Bleep** plays a tone instead of the sound for as long as you hold the key.

On a dial, turn to change the amount, and press or tap to switch the filter on or off. If the device doesn't have the filter yet, DeckWeaver adds it.

### Devices and routes

| Action | Goes on | What it does |
|---|---|---|
| <img src="opendeck/com.designgears.deckweaver.sdPlugin/icons/switch.png" width="36" alt="" align="absmiddle" />&nbsp; [Switch Output Device](#switch-devices) | Key | Moves an output to another speaker or headset |
| <img src="opendeck/com.designgears.deckweaver.sdPlugin/icons/switch.png" width="36" alt="" align="absmiddle" />&nbsp; [Switch Input Device](#switch-devices) | Key | Moves an input to another microphone |
| <img src="opendeck/com.designgears.deckweaver.sdPlugin/icons/route.png" width="36" alt="" align="absmiddle" />&nbsp; [Turn Route On or Off](#routes) | Key | Sends a source to a target, or stops sending it |
| <img src="opendeck/com.designgears.deckweaver.sdPlugin/icons/default.png" width="36" alt="" align="absmiddle" />&nbsp; [Set Default Device](#default-device) | Key | Makes a device the system's default output or input |
| <img src="opendeck/com.designgears.deckweaver.sdPlugin/icons/send.png" width="36" alt="" align="absmiddle" />&nbsp; [Send App to Channel](#send-app-to-channel) | Key | Moves the app you're using to a channel |

#### Switch devices

| In use | Ready to switch to | Not connected |
|:---:|:---:|:---:|
| <img src="docs/images/deck/switch-output.png" width="110" alt="Output switch key: Headphones are on the USB Headset" /> | <img src="docs/images/deck/switch-output-other.png" width="110" alt="Output switch key: move Headphones to the Desk Speakers" /> | <img src="docs/images/deck/switch-input.png" width="110" alt="Input switch key: the Webcam Mic for Microphone is unplugged" /> |

Each key moves a PipeWeaver hardware channel to one physical device and disconnects whatever it was using before. Make one key for your speakers and one for your headset to swap between them. The key shows the device it switches to, with the channel under it, and lights up while the channel is on that device.

The device is remembered by name, so the key still works after a reboot or after you plug the device back in.

#### Routes

| On | Off |
|:---:|:---:|
| <img src="docs/images/deck/route-on.png" width="110" alt="Voice to Headphones, on" /> | <img src="docs/images/deck/route-off.png" width="110" alt="Voice to Headphones, off" /> |

Sends a source to a target, or stops sending it. For example, you can hear your own microphone in your headphones only when you want to.

#### Default device

| Not the default | Default output | Default input |
|:---:|:---:|:---:|
| <img src="docs/images/deck/default-output.png" width="110" alt="Headphones, not the default output" /> | <img src="docs/images/deck/default-output-on.png" width="110" alt="Music, the default output" /> | <img src="docs/images/deck/default-input.png" width="110" alt="Chat Mic, not the default input" /> |

Apps that don't have a device of their own play into the system's default output and record from its default input. Each key sets one of them, and lights up while its device is the default.

Choose a PipeWeaver channel or a device plugged into the computer. For input, choose a PipeWeaver virtual target, such as a mix for your calls, or a microphone.

#### Send App to Channel

| Send | Already there |
|:---:|:---:|
| <img src="docs/images/deck/send.png" width="110" alt="Send Browser to Music" /> | <img src="docs/images/deck/send-there.png" width="110" alt="Browser is playing in Music" /> |

Moves an app to a PipeWeaver channel, such as Music or Chat. It moves the app you're using, or always the same one if you choose it. PipeWeaver remembers the channel, so the app plays there next time too.

### Apps

These control one app instead of a channel. They talk to PipeWire or PulseAudio directly, so they work without PipeWeaver.

| Action | Goes on | What it does |
|---|---|---|
| <img src="opendeck/com.designgears.deckweaver.sdPlugin/icons/knob.png" width="36" alt="" align="absmiddle" />&nbsp; [App Volume Dial](#app-volume) | Dial | Volume and mute, and where the app plays |
| <img src="opendeck/com.designgears.deckweaver.sdPlugin/icons/button.png" width="36" alt="" align="absmiddle" />&nbsp; [App Volume or Mute](#app-volume) | Key | Volume up, volume down or mute |
| <img src="opendeck/com.designgears.deckweaver.sdPlugin/icons/slider.png" width="36" alt="" align="absmiddle" />&nbsp; [App Volume Slider](#app-volume) | Two keys | A volume slider across two keys |

#### App volume

| Dial | Volume | Mute | Slider |
|:---:|:---:|:---:|:---:|
| <img src="docs/images/deck/dial-app.png" width="200" alt="App dial for Browser" /> | <img src="docs/images/deck/app-key.png" width="110" alt="App volume up key" /> | <img src="docs/images/deck/app-mute.png" width="110" alt="App mute key" /> | <img src="docs/images/deck/app-slider.png" width="230" alt="App slider across two keys" /> |

On the dial, both a press and a tap mute. The dial also shows where the app is playing.

- **An app is listed while it plays sound.** Once chosen, it stays set when the app closes and works again when it comes back.
- **Focused application** follows the window you're using, so one dial can control whatever is in front of you.

"Focused application" appears where the desktop can report the focused window. GNOME on Wayland has no way to ask.

| Desktop | Supported |
|---|:---:|
| KDE Plasma | ✅ |
| Hyprland | ✅ |
| niri | ✅ |
| Sway and i3 | ✅ |
| Other X11 desktops | ✅ |
| GNOME on Wayland | ❌ |

### Clips and sounds

These work without PipeWeaver too.

| Action | Goes on | What it does |
|---|---|---|
| <img src="opendeck/com.designgears.deckweaver.sdPlugin/icons/clip.png" width="36" alt="" align="absmiddle" />&nbsp; [Save Audio Clip](#save-audio-clip) | Key | Saves the last seconds of what you heard or said |
| <img src="opendeck/com.designgears.deckweaver.sdPlugin/icons/sound.png" width="36" alt="" align="absmiddle" />&nbsp; [Play Sound](#play-sound) | Key | Plays a file, your newest clip or a random sound |
| <img src="opendeck/com.designgears.deckweaver.sdPlugin/icons/clips.png" width="36" alt="" align="absmiddle" />&nbsp; [Browse and Play Clips](#browse-and-play-clips) | Dial | Goes through your clips and plays them |

#### Save Audio Clip

| Listening | Saved |
|:---:|:---:|
| <img src="docs/images/deck/clip.png" width="110" alt="Save Audio Clip key for Music, with a waveform and 30 seconds ready to save" /> | <img src="docs/images/deck/clip-saved.png" width="110" alt="Save Audio Clip key just after a press" /> |

Something good just happened? Press the key, and the seconds before the press become a sound file. The key shows the sound it has right now and how many seconds there are.

- **Record** everything you hear, one PipeWeaver channel or target, or a microphone.
- **Keep** between 5 seconds and 2 minutes. Silence at the start and end is cut off.
- **Find it** in `~/clips`, in a folder named after what you recorded. `latest.wav` there is always the newest one.

Nothing is written to disk until you press the key. While a Save Audio Clip key is on the deck, DeckWeaver keeps listening, so a microphone shows as in use.

##### Trim before saving

Choose "Trim first" and a window opens when you press the key. Drag the ends, listen, make it louder or quieter, and save only the good part.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/trim-dark.png" />
  <img src="docs/images/trim-light.png" width="900" alt="The trim window: a waveform with a handle at each end, a play button, a boost slider, and buttons to cancel or save the clip" />
</picture>

#### Play Sound

| Ready | Playing | Random |
|:---:|:---:|:---:|
| <img src="docs/images/deck/sound.png" width="110" alt="Play Sound key for an air horn, 3 seconds long" /> | <img src="docs/images/deck/sound-playing.png" width="110" alt="Play Sound key while it plays, with 2 seconds left" /> | <img src="docs/images/deck/sound-random.png" width="110" alt="Play Sound key for a folder of 14 sounds" /> |

Plays a sound file, the newest clip, or a random sound from a folder. For a file, you can choose which part of it to play in the same trim window.

- **Press** to play and press again to stop. The key can also start over, play on top of itself, repeat, or play only while you hold it.
- **Play into** a PipeWeaver channel to let your call or stream hear it too, or into any other output.
- **Formats:** WAV, MP3, FLAC, Ogg, M4A and more. Opus needs FFmpeg installed.

#### Browse and Play Clips

| Choosing | Playing |
|:---:|:---:|
| <img src="docs/images/deck/dial-clips.png" width="200" alt="Clips dial on clip 3 of 12, 12 seconds long" /> | <img src="docs/images/deck/dial-clips-playing.png" width="200" alt="Clips dial playing clip 3 of 12" /> |

Turn to go through your clips, newest first. Press or tap to play the one shown, and again to stop.

## Install

You need:

- Linux. The downloads are for x86-64; on ARM64, [build from source](#build-from-source).
- OpenDeck, or StreamController 1.5.0-beta.12 or later.
- [PipeWeaver](https://github.com/pipeweaver/pipeweaver) running on the same computer, on its usual port (14565). Only the app and clip actions work without it.
- A Stream Deck. Dial actions need a model with dials, such as the Stream Deck+.

### OpenDeck

1. Download the `.streamDeckPlugin` file from the [latest release](https://github.com/designgears/DeckWeaver/releases/latest).
2. In OpenDeck's plugin manager, install it from the file.
3. Drag an action from the DeckWeaver category onto a key or dial, then choose a device in its settings.

### StreamController

1. Download the `.zip` file from the [latest release](https://github.com/designgears/DeckWeaver/releases/latest).
2. Unzip it into StreamController's plugins folder. For the Flatpak, that is:

   ```text
   ~/.var/app/com.core447.StreamController/data/plugins/
   ```

3. Restart StreamController, add a DeckWeaver action, and choose a device in its settings.

## Settings

| Setting | Actions | What it does |
|---|---|---|
| Device or app | All | What the action controls |
| Mix | Channel dial | Starts the dial on mix A or B (OpenDeck only) |
| System default | Set Default Device | Output or input |
| Channel | Send App to Channel | Where the app goes |
| Filter | Gain, Noise or Bleep | Gain, noise removal or bleep |
| Volume step | Dials, keys, sliders | How far one step goes, 1–20%, or 1–12 dB for a filter |
| Repeat while held | Volume keys, gain keys, sliders | Time between steps while you hold the key, 50–1000 ms |
| Orientation | Sliders | Vertical or horizontal |
| Icon | All but sliders | Your own icon instead of the standard one |
| Volume percentage | Dials | Shows or hides the number |
| Level meter | Dials, sliders | Shows or hides the meter |
| Record, length | Save Audio Clip | What to listen to, and how much of it to keep |
| Folder | All clip actions | Where the clips or sounds are |
| When pressed | Save Audio Clip, Play Sound | Save or trim first; stop, start over, play on top, repeat or hold |
| Boost | All clip actions | Makes the sound up to 30 dB louder or quieter |
| Play into | Play Sound, clips dial | The output to play the sound on |
| Swap press and tap | Channel dial | Changes the [gestures](#dials) (OpenDeck only) |

### In OpenDeck

The settings follow OpenDeck's language and your light or dark theme.

**Channel Volume Dial**

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/settings/dial-dark.png" />
  <img src="docs/images/settings/dial-light.png" width="900" alt="Channel Volume Dial settings: device, mix, volume step, swap press and tap, icon, volume percentage and level meter" />
</picture>

**Channel Volume or Mute**

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/settings/volume-dark.png" />
  <img src="docs/images/settings/volume-light.png" width="900" alt="Channel Volume or Mute settings: device, up, down or mute, volume step, repeat while held and icon" />
</picture>

<details>
<summary><b>More pictures:</b> every other action and the icon picker</summary>

**Channel Volume Slider**

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/settings/slider-dark.png" />
  <img src="docs/images/settings/slider-light.png" width="900" alt="Channel Volume Slider settings: device, top or bottom half, volume step, repeat while held, orientation and level meter" />
</picture>

**Turn Route On or Off**

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/settings/route-dark.png" />
  <img src="docs/images/settings/route-light.png" width="900" alt="Turn Route On or Off settings: source, target and icon" />
</picture>

**Switch Output Device**

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/settings/output-dark.png" />
  <img src="docs/images/settings/output-light.png" width="900" alt="Switch Output Device settings: hardware output, the device to switch it to, and icon" />
</picture>

**Set Default Device**

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/settings/default-dark.png" />
  <img src="docs/images/settings/default-light.png" width="900" alt="Set Default Device settings: output or input, the device, and icon" />
</picture>

**Gain, Noise or Bleep**

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/settings/filter-dark.png" />
  <img src="docs/images/settings/filter-light.png" width="900" alt="Gain, Noise or Bleep settings: device, gain, noise or bleep, up, down or on and off, step, repeat while held, and icon" />
</picture>

**Send App to Channel**

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/settings/send-dark.png" />
  <img src="docs/images/settings/send-light.png" width="900" alt="Send App to Channel settings: application, channel and icon" />
</picture>

**App Volume Dial**

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/settings/app-dark.png" />
  <img src="docs/images/settings/app-light.png" width="900" alt="App Volume Dial settings: application set to the focused application, volume step, icon, volume percentage and level meter" />
</picture>

**Save Audio Clip**

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/settings/clip-dark.png" />
  <img src="docs/images/settings/clip-light.png" width="900" alt="Save Audio Clip settings: what to record, length, save or trim first, folder, boost and icon" />
</picture>

**Play Sound**

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/settings/sound-dark.png" />
  <img src="docs/images/settings/sound-light.png" width="900" alt="Play Sound settings: a file, the newest clip or a random one, the file, the part of it to play, what a press does, boost, output and icon" />
</picture>

**Browse and Play Clips**

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/settings/clips-dark.png" />
  <img src="docs/images/settings/clips-light.png" width="900" alt="Browse and Play Clips settings: folder, boost, output and icon" />
</picture>

**Icon picker**, with more than 2,000 [Font Awesome](https://fontawesome.com) icons to search

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/settings/icons-dark.png" />
  <img src="docs/images/settings/icons-light.png" width="900" alt="The icon picker open, with a search box and a grid of icons" />
</picture>

</details>

### In StreamController

StreamController shows the same actions with its own settings rows. A few things differ:

- **Volume keys and sliders** use a signed volume step from −20 to 20. A positive step makes an up key or the top (or right) half of a slider, and a negative one makes a down key or the other half. On a volume key, `0` makes it a mute key. A gain key works the same way from −12 to 12 dB, where `0` switches it on and off.
- **Icons** come from StreamController's icon packs or your own image files.
- **Language** is in the plugin's settings.

**Channel Volume Dial**

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/settings/sc-dial-dark.png" />
  <img src="docs/images/settings/sc-dial-light.png" width="604" alt="Channel Volume Dial settings in StreamController: device, icon, volume step, meters and volume percentage" />
</picture>

<details>
<summary><b>More pictures:</b> Save Audio Clip and Play Sound</summary>

**Save Audio Clip**

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/settings/sc-clip-dark.png" />
  <img src="docs/images/settings/sc-clip-light.png" width="604" alt="Save Audio Clip settings in StreamController: what to record, length, save or trim first, folder, boost and icon" />
</picture>

**Play Sound**

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/settings/sc-sound-dark.png" />
  <img src="docs/images/settings/sc-sound-light.png" width="604" alt="Play Sound settings in StreamController: a file, the part of it to play, what a press does, boost, output and icon" />
</picture>

</details>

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

A filter shows "Update PipeWeaver" if your PipeWeaver has no filters, and Send App to Channel shows "Channel not found" if its channel is gone. App actions show "No audio server" if PipeWire or PulseAudio can't be reached. Save Audio Clip shows "Nothing to record" while it can't listen to what you chose.

When you [open an issue](https://github.com/designgears/DeckWeaver/issues), include DeckWeaver's log from OpenDeck, after checking it for anything private. It's in this folder, in the file that starts with `com.designgears.deckweaver`:

```text
~/.local/share/opendeck/logs/plugins/
```

## Build from source

You need Rust, Python 3.11 or later, `zip`, `rsync` and the PulseAudio headers (`libpulse-dev` on Debian and Ubuntu, `libpulse` on Arch).

```bash
./build.sh release --opendeck --install          # build and install for OpenDeck
./build.sh release --streamcontroller --install  # build and install for StreamController
./build.sh release                               # build both, install nothing
```

Restart the app afterwards. `--install` replaces the installed plugin. To install somewhere else, set the plugin's folder first:

```bash
export DECKWEAVER_OPENDECK_DEST=/path/to/plugin  # OpenDeck
export DECKWEAVER_PLUGIN_DEST=/path/to/plugin    # StreamController
```

### How it's put together

Both plugins share one Rust core, so they behave and look the same.

| Part | What it is |
|---|---|
| [Core](crates/deckweaver-core) | Talks to PipeWeaver and PipeWire/PulseAudio, follows the focused window, draws every image, and records and plays clips |
| [OpenDeck plugin](crates/deckweaver-opendeck) | A native program |
| [OpenDeck files](opendeck) | The plugin's manifest, icons and settings pages |
| [Python bindings](crates/deckweaver-py) | The core for StreamController, for any Python from 3.11 |
| [StreamController plugin](main.py) | Its actions and settings, in Python |
| [Translations](locales) | Used by both plugins |

Run the tests with `cargo test --workspace --locked`.

To redraw the deck pictures on this page, the thumbnail and the icons:

```bash
cargo run -p deckweaver-core --example artwork
```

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

DeckWeaver is free software under the [GNU GPL, version 3](LICENSE). It uses the Inter typeface and icons from Font Awesome and Lucide, which are listed with the libraries it builds on in [attribution.json](attribution.json).
