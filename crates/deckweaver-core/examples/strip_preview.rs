//! Renders the encoder strip, the keys and the slider across a matrix of states, over four
//! backgrounds, into contact sheets under `target/preview/`.
//!
//! Everything is drawn onto transparency so the user's own background shows through. The white
//! and checkerboard columns are the ones that prove the shadow keeps it readable.
//!
//! ```sh
//! cargo run -p deckweaver-core --example strip_preview
//! ```

use deckweaver_core::{
    ButtonRenderer, CachedIcon, ENCODER_STRIP_HEIGHT, ENCODER_STRIP_WIDTH, HardwareState,
    KEY_ICON_RATIO, KEYPAD_SIZE, KNOB_ICON_SIZE, KeyKind, KnobRenderer, Notice, RenderParams,
    SliderHalf, SliderRenderer, load_icon_to_png_bytes,
};
use image::{Rgba, RgbaImage};

const GUTTER: u32 = 10;
const KEY: u32 = KEYPAD_SIZE;

type Frame = Option<(Vec<u8>, u32, u32)>;

fn main() {
    let strip = KnobRenderer::new(ENCODER_STRIP_WIDTH, ENCODER_STRIP_HEIGHT);
    let icon = icon(KNOB_ICON_SIZE);
    let mut strips: Vec<RgbaImage> = strip_states()
        .iter()
        .enumerate()
        // With and without an icon.
        .map(|(i, params)| image(strip.render(params, icon.as_ref().filter(|_| i % 2 == 0))))
        .collect();
    strips.extend(notices().map(|n| image(n.render(ENCODER_STRIP_WIDTH, ENCODER_STRIP_HEIGHT))));
    sheet("strip", &strips, 2);

    let mut keys = Vec::new();
    let button = ButtonRenderer::new(KEY);
    let key_icon = self::icon(KEY as f32 * KEY_ICON_RATIO);
    for (kind, params) in key_states() {
        keys.push(image(button.render(kind, &params, None)));
        keys.push(image(button.render(kind, &params, key_icon.as_ref())));
    }
    keys.extend(notices().map(|n| image(n.render(KEY, KEY))));
    // As StreamController shows them, which lays its own label over the top.
    let unnamed = RenderParams {
        show_name: false,
        ..key_params()
    };
    keys.push(image(button.render(KeyKind::VolumeUp, &unnamed, None)));
    keys.push(image(button.render(KeyKind::Mute, &unnamed, None)));
    // And in a 72px encoder slot.
    keys.push(image(ButtonRenderer::new(72).render(
        KeyKind::Mute,
        &key_params(),
        None,
    )));
    sheet("keys", &keys, 4);

    let slider = SliderRenderer::new(KEY);
    let mut vertical = Vec::new();
    let mut horizontal = Vec::new();
    for params in slider_states() {
        let half = |is_top, is_horizontal| {
            image(slider.render(
                &params,
                SliderHalf {
                    is_top,
                    is_horizontal,
                },
            ))
        };
        let mut pair = RgbaImage::new(KEY, KEY * 2);
        over(&mut pair, &half(true, false), 0, 0);
        over(&mut pair, &half(false, false), 0, KEY);
        vertical.push(pair);
        let mut pair = RgbaImage::new(KEY * 2, KEY);
        over(&mut pair, &half(false, true), 0, 0);
        over(&mut pair, &half(true, true), KEY, 0);
        horizontal.push(pair);
    }
    sheet("slider", &vertical, 4);
    sheet("slider_horizontal", &horizontal, 2);
}

fn icon(size: f32) -> Option<CachedIcon> {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../assets/icons/audio-lines.svg"
    );
    CachedIcon::decode(&load_icon_to_png_bytes(path)?, size)
}

fn image(frame: Frame) -> RgbaImage {
    let (data, w, h) = frame.expect("render");
    RgbaImage::from_raw(w, h, data).expect("well-formed buffer")
}

/// Every image over every background, `per_row` images side by side.
fn sheet(name: &str, images: &[RgbaImage], per_row: usize) {
    let (w, h) = images[0].dimensions();
    let backgrounds = backgrounds(w, h);
    let columns = (backgrounds.len() * per_row) as u32;
    let rows = images.len().div_ceil(per_row) as u32;
    let mut sheet = RgbaImage::from_pixel(
        columns * (w + GUTTER) + GUTTER,
        rows * (h + GUTTER) + GUTTER,
        Rgba([24, 24, 27, 255]),
    );
    for (i, image) in images.iter().enumerate() {
        for (b, background) in backgrounds.iter().enumerate() {
            let mut cell = background.clone();
            over(&mut cell, image, 0, 0);
            let column = (b * per_row + i % per_row) as u32;
            let row = (i / per_row) as u32;
            image::imageops::replace(
                &mut sheet,
                &cell,
                (GUTTER + column * (w + GUTTER)) as i64,
                (GUTTER + row * (h + GUTTER)) as i64,
            );
        }
    }
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/preview");
    std::fs::create_dir_all(dir).expect("create target/preview");
    let out = format!("{dir}/{name}.png");
    sheet.save(&out).expect("write contact sheet");
    println!("wrote {out}");
}

fn over(background: &mut RgbaImage, top: &RgbaImage, x: u32, y: u32) {
    image::imageops::overlay(background, top, x as i64, y as i64);
}

fn backgrounds(width: u32, height: u32) -> [RgbaImage; 4] {
    let solid = |v| RgbaImage::from_pixel(width, height, Rgba([v, v, v, 255]));
    let gradient = RgbaImage::from_fn(width, height, |x, y| {
        let u = x as f32 / width as f32;
        let v = y as f32 / height as f32;
        Rgba([
            (40.0 + 200.0 * u) as u8,
            (90.0 + 120.0 * v) as u8,
            (200.0 - 120.0 * u) as u8,
            255,
        ])
    });
    let checker = RgbaImage::from_fn(width, height, |x, y| {
        let v = if (x / 8 + y / 8) % 2 == 0 { 235 } else { 70 };
        Rgba([v, v, v, 255])
    });
    [solid(0), solid(255), gradient, checker]
}

fn notices() -> impl Iterator<Item = Notice> {
    [
        Notice::Fault("PipeWeaver offline"),
        Notice::Fault("Device not found"),
        Notice::Idle("No sound playing"),
        Notice::Unset("Not set up"),
    ]
    .into_iter()
}

fn strip_states() -> Vec<RenderParams> {
    let base = RenderParams {
        name: "Chat".into(),
        volume: 65,
        is_source: true,
        meter_value: 55,
        meter_peak: 70,
        meters_enabled: true,
        show_volume: true,
        ..Default::default()
    };
    vec![
        base.clone(),
        RenderParams {
            name: "Game".into(),
            volume: 100,
            meter_value: 92,
            meter_peak: 98,
            mix_b_active: true,
            source_volumes_linked: true,
            device_color: Some((168, 85, 247)),
            ..base.clone()
        },
        RenderParams {
            name: "Headphones (USB Audio)".into(),
            volume: 45,
            is_source: false,
            meter_value: 0,
            meter_peak: 0,
            ..base.clone()
        },
        RenderParams {
            name: "Music".into(),
            volume: 70,
            muted: true,
            mute_profile: 1,
            source_volumes_linked: true,
            ..base.clone()
        },
        RenderParams {
            name: "Browser".into(),
            volume: 5,
            device_color: Some((236, 72, 60)),
            meter_value: 85,
            ..base.clone()
        },
        RenderParams {
            name: "System".into(),
            volume: 0,
            meter_value: 0,
            meter_peak: 0,
            // Would vanish into the track as it is.
            device_color: Some((20, 20, 30)),
            ..base.clone()
        },
        RenderParams {
            name: "Line In".into(),
            meters_enabled: false,
            ..base.clone()
        },
        RenderParams {
            name: "Headphones (USB Audio)".into(),
            show_volume: false,
            meter_color: Some((80, 160, 255, 255)),
            ..base.clone()
        },
        RenderParams {
            name: "Firefox".into(),
            routed_to: Some("Browser".into()),
            volume: 100,
            device_color: Some((255, 149, 0)),
            ..base.clone()
        },
        RenderParams {
            name: "Spotify".into(),
            routed_to: Some("Some very long channel".into()),
            muted: true,
            ..base
        },
    ]
}

fn key_params() -> RenderParams {
    RenderParams {
        name: "Music".into(),
        show_name: true,
        volume: 65,
        is_source: true,
        device_color: Some((168, 85, 247)),
        ..Default::default()
    }
}

fn key_states() -> Vec<(KeyKind, RenderParams)> {
    let base = key_params();
    let muted = RenderParams {
        muted: true,
        ..base.clone()
    };
    let route = RenderParams {
        subtitle: Some("Headphones".into()),
        ..base.clone()
    };
    let route_off = RenderParams {
        muted: true,
        ..route.clone()
    };
    let switch = RenderParams {
        name: "Headphones".into(),
        subtitle: Some("USB-C Audio Adapter".into()),
        is_source: false,
        device_color: None,
        ..base.clone()
    };
    let switch_muted = RenderParams {
        muted: true,
        ..switch.clone()
    };
    let switch_long = RenderParams {
        subtitle: Some("Starship/Matisse HD Audio Controller".into()),
        ..switch.clone()
    };
    vec![
        (KeyKind::VolumeUp, base.clone()),
        (KeyKind::VolumeDown, base.clone()),
        (KeyKind::Mute, base),
        (KeyKind::Mute, muted.clone()),
        (KeyKind::Route, route),
        (KeyKind::Route, route_off),
        (KeyKind::Switch(HardwareState::InUse), switch.clone()),
        (KeyKind::Switch(HardwareState::InUse), switch_muted),
        (KeyKind::Switch(HardwareState::Available), switch),
        (KeyKind::Switch(HardwareState::Unplugged), switch_long),
        (KeyKind::VolumeUp, muted),
    ]
}

fn slider_states() -> Vec<RenderParams> {
    let base = RenderParams {
        name: "Chat".into(),
        show_name: true,
        meters_enabled: true,
        is_source: true,
        volume: 65,
        meter_value: 55,
        meter_peak: 70,
        ..Default::default()
    };
    vec![
        base.clone(),
        RenderParams {
            name: "Headphones (USB Audio)".into(),
            volume: 100,
            meter_value: 92,
            meter_peak: 98,
            device_color: Some((168, 85, 247)),
            ..base.clone()
        },
        RenderParams {
            volume: 5,
            muted: true,
            ..base.clone()
        },
        RenderParams {
            volume: 0,
            meters_enabled: false,
            show_name: false,
            ..base
        },
    ]
}
