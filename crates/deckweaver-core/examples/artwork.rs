//! Draws the project's pictures: the README's Stream Deck+ (`docs/images/deck.png`) and single keys
//! and dials (`docs/images/deck/`) with the real renderers, and the store thumbnail, the OpenDeck
//! icons and the README's dial diagram from the SVGs in `store/artwork/`.
//!
//! ```sh
//! cargo run -p deckweaver-core --example artwork
//! ```

use deckweaver_core::{
    ButtonRenderer, CachedIcon, ENCODER_STRIP_HEIGHT, ENCODER_STRIP_WIDTH, FilterKind, FilterView,
    KEY_ICON_RATIO, KEYPAD_SIZE, KNOB_ICON_SIZE, KeyKind, KnobRenderer, Notice, RenderParams,
    SliderHalf, SliderRenderer, svg_data_to_png_bytes,
};
use image::{Rgba, RgbaImage};
use resvg::{tiny_skia, usvg};

const KEY: u32 = KEYPAD_SIZE;
const PAD: u32 = 28;
const GAP: u32 = 20;
const VIOLET: Option<(u8, u8, u8)> = Some((168, 85, 247));
const ORANGE: Option<(u8, u8, u8)> = Some((255, 149, 0));

const OUTPUT: KeyKind = KeyKind::DefaultDevice { is_input: false };
const INPUT: KeyKind = KeyKind::DefaultDevice { is_input: true };

type Frame = Option<(Vec<u8>, u32, u32)>;

fn main() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
    let icons = std::fs::read_to_string(format!(
        "{root}/opendeck/com.designgears.deckweaver.sdPlugin/propertyInspector/fontawesome-icons.json"
    ))
    .expect("icon list");
    let icons: Vec<serde_json::Value> = serde_json::from_str(&icons).expect("icon list");
    let icon = |slug: &str, size: f32| {
        let icon = icons.iter().find(|icon| icon["slug"] == slug);
        let svg = icon.and_then(|icon| icon["svg"].as_str()).expect(slug);
        let svg = svg.replace("currentColor", "#ffffff");
        CachedIcon::decode(&svg_data_to_png_bytes(svg.as_bytes()).expect(slug), size)
    };

    let voice = RenderParams {
        name: "Voice".into(),
        show_name: true,
        volume: 80,
        is_source: true,
        meter_value: 58,
        meter_peak: 74,
        meters_enabled: true,
        show_volume: true,
        ..Default::default()
    };
    let music = RenderParams {
        name: "Music".into(),
        volume: 65,
        meter_value: 86,
        meter_peak: 97,
        mix_b_active: true,
        source_volumes_linked: true,
        device_color: VIOLET,
        ..voice.clone()
    };
    let game = RenderParams {
        name: "Game".into(),
        volume: 45,
        muted: true,
        meter_value: 40,
        meter_peak: 52,
        ..voice.clone()
    };
    let app = RenderParams {
        name: "Browser".into(),
        volume: 100,
        meter_value: 48,
        meter_peak: 66,
        device_color: ORANGE,
        routed_to: Some("System".into()),
        ..voice.clone()
    };
    let headphones = RenderParams {
        name: "Headphones".into(),
        is_source: false,
        ..voice.clone()
    };
    let route = RenderParams {
        subtitle: Some("Headphones".into()),
        ..voice.clone()
    };

    let slider = SliderRenderer::new(KEY);
    let slider = |params: &RenderParams, is_top, is_horizontal| {
        let half = SliderHalf {
            is_top,
            is_horizontal,
        };
        slider.render(params, half)
    };
    let button = ButtonRenderer::new(KEY);
    let key = |kind, params, slug: Option<&str>| {
        let icon = slug.and_then(|slug| icon(slug, KEY as f32 * KEY_ICON_RATIO));
        button.render(kind, params, icon.as_ref())
    };
    let keys = [
        slider(&music, true, false),
        key(KeyKind::VolumeUp, &voice, None),
        key(KeyKind::Mute, &game, Some("solid/gamepad")),
        key(KeyKind::Route, &route, None),
        slider(&music, false, false),
        key(KeyKind::VolumeDown, &voice, None),
        key(KeyKind::Mute, &app, Some("solid/globe")),
        key(KeyKind::Switch, &headphones, None),
    ];

    let (strip_w, strip_h) = (ENCODER_STRIP_WIDTH * 4, ENCODER_STRIP_HEIGHT);
    let width = strip_w + PAD * 2;
    let height = PAD * 2 + (KEY + GAP) * 2 + strip_h;
    let mut deck = RgbaImage::new(width, height);
    rounded(&mut deck, (0, 0, width, height), 32, [30, 32, 38, 255]);

    for (i, frame) in keys.into_iter().enumerate() {
        let (column, row) = (i as u32 % 4, i as u32 / 4);
        let x = PAD + column * ENCODER_STRIP_WIDTH + (ENCODER_STRIP_WIDTH - KEY) / 2;
        let y = PAD + row * (KEY + GAP);
        rounded(&mut deck, (x, y, KEY, KEY), 16, [0, 0, 0, 255]);
        place(&mut deck, frame, x, y);
    }

    let top = height - PAD - strip_h;
    rounded(&mut deck, (PAD, top, strip_w, strip_h), 12, [0, 0, 0, 255]);
    let knob = KnobRenderer::new(ENCODER_STRIP_WIDTH, ENCODER_STRIP_HEIGHT);
    for (i, (params, slug)) in [
        (&voice, "solid/microphone"),
        (&music, "solid/music"),
        (&game, "solid/gamepad"),
        (&app, "solid/globe"),
    ]
    .into_iter()
    .enumerate()
    {
        let frame = knob.render(params, icon(slug, KNOB_ICON_SIZE).as_ref());
        place(&mut deck, frame, PAD + i as u32 * ENCODER_STRIP_WIDTH, top);
    }

    let out = format!("{root}/docs/images/deck.png");
    deck.save(&out).expect("write image");
    println!("wrote {out}");

    let dial = |params: &RenderParams, slug: &str| {
        vec![knob.render(params, icon(slug, KNOB_ICON_SIZE).as_ref())]
    };
    let plain = RenderParams {
        meters_enabled: false,
        show_volume: false,
        ..voice.clone()
    };
    let output = RenderParams {
        volume: 55,
        meter_value: 44,
        meter_peak: 60,
        ..headphones.clone()
    };
    let microphone = RenderParams {
        name: "Microphone".into(),
        ..voice.clone()
    };
    let voice_muted = RenderParams {
        muted: true,
        ..voice.clone()
    };
    let route_off = RenderParams {
        muted: true,
        ..route.clone()
    };
    // For these keys, `muted` means "not there now".
    let send = |muted| RenderParams {
        name: "Browser".into(),
        subtitle: Some("Music".into()),
        muted,
        ..voice.clone()
    };
    let default = |name: &str, muted| RenderParams {
        name: name.into(),
        muted,
        ..voice.clone()
    };
    let filter = |kind: FilterKind, enabled, amount| RenderParams {
        subtitle: Some(kind.label().into()),
        filter: Some(FilterView {
            kind,
            enabled,
            amount,
        }),
        muted: !enabled,
        ..voice.clone()
    };
    let gain = filter(FilterKind::Gain, true, 6);
    let noise = filter(FilterKind::Noise, true, 30);
    let noise_off = filter(FilterKind::Noise, false, 30);
    let single = |kind, params| vec![key(kind, params, None)];
    let globe = Some("solid/globe");
    let notice = |notice: Notice| vec![notice.render(KEY, KEY)];
    let tiles = [
        ("dial-source", dial(&voice, "solid/microphone")),
        ("dial-mix-b", dial(&music, "solid/music")),
        ("dial-muted", dial(&game, "solid/gamepad")),
        ("dial-target", dial(&output, "solid/headphones")),
        ("dial-plain", dial(&plain, "solid/microphone")),
        ("dial-app", dial(&app, "solid/globe")),
        ("volume-up", single(KeyKind::VolumeUp, &voice)),
        ("volume-down", single(KeyKind::VolumeDown, &voice)),
        ("mute", single(KeyKind::Mute, &voice)),
        ("mute-on", single(KeyKind::Mute, &voice_muted)),
        (
            "volume-icon",
            vec![key(KeyKind::VolumeUp, &music, Some("solid/music"))],
        ),
        (
            "mute-icon",
            vec![key(KeyKind::Mute, &game, Some("solid/gamepad"))],
        ),
        ("route-on", single(KeyKind::Route, &route)),
        ("route-off", single(KeyKind::Route, &route_off)),
        ("switch-output", single(KeyKind::Switch, &headphones)),
        ("switch-input", single(KeyKind::Switch, &microphone)),
        ("send", single(KeyKind::SendApp, &send(true))),
        ("send-there", single(KeyKind::SendApp, &send(false))),
        (
            "default-output",
            single(OUTPUT, &default("Headphones", true)),
        ),
        (
            "default-output-on",
            single(OUTPUT, &default("Music", false)),
        ),
        ("default-input", single(INPUT, &default("Chat Mic", true))),
        ("gain-up", single(KeyKind::GainUp, &gain)),
        ("gain-down", single(KeyKind::GainDown, &gain)),
        ("gain-toggle", single(KeyKind::Filter, &gain)),
        ("noise-on", single(KeyKind::Filter, &noise)),
        ("noise-off", single(KeyKind::Filter, &noise_off)),
        (
            "bleep",
            single(KeyKind::Filter, &filter(FilterKind::Bleep, false, 0)),
        ),
        (
            "bleep-on",
            single(KeyKind::Filter, &filter(FilterKind::Bleep, true, 0)),
        ),
        ("dial-gain", dial(&gain, "solid/microphone")),
        ("dial-noise", dial(&noise, "solid/microphone")),
        ("dial-noise-off", dial(&noise_off, "solid/microphone")),
        ("app-key", vec![key(KeyKind::VolumeUp, &app, globe)]),
        ("app-mute", vec![key(KeyKind::Mute, &app, globe)]),
        ("notice-unset", notice(Notice::Unset("Not set up"))),
        (
            "notice-offline",
            notice(Notice::Fault("PipeWeaver offline")),
        ),
        ("notice-missing", notice(Notice::Fault("Device not found"))),
        ("notice-silent", notice(Notice::Idle("No sound playing"))),
    ];
    std::fs::create_dir_all(format!("{root}/docs/images/deck")).expect("create docs/images/deck");
    for (name, frames) in tiles {
        tile(root, name, frames, false);
    }
    // The top half comes first when stacked, but is the right one side by side.
    let stacked = [true, false].map(|top| slider(&music, top, false));
    tile(root, "slider", stacked.into(), true);
    for (name, params) in [("slider-horizontal", &music), ("app-slider", &app)] {
        let halves = [false, true].map(|top| slider(params, top, true));
        tile(root, name, halves.into(), false);
    }
    render_svg(root, "dial", 2.0, "docs/images/dial.png");

    // After the deck, which the thumbnail shows.
    let icons = "opendeck/com.designgears.deckweaver.sdPlugin/icons";
    render_svg(root, "thumbnail", 1.0, "store/Thumbnail.png");
    render_svg(root, "plugin", 0.5, &format!("{icons}/plugin.png"));
    render_svg(root, "plugin", 1.0, &format!("{icons}/plugin@2x.png"));
    for name in [
        "knob", "button", "slider", "switch", "route", "send", "default", "filter",
    ] {
        render_svg(root, name, 1.0, &format!("{icons}/{name}.png"));
    }
}

/// Keys or a dial on black as `docs/images/deck/<name>.png`, two keys as far apart as on a deck.
fn tile(root: &str, name: &str, frames: Vec<Frame>, stacked: bool) {
    let (_, w, h) = *frames[0].as_ref().expect("render");
    let last = frames.len() as u32 - 1;
    let (dx, dy) = if stacked { (0, h + GAP) } else { (w + GAP, 0) };
    let mut image = RgbaImage::new(w + dx * last, h + dy * last);
    for (i, frame) in frames.into_iter().enumerate() {
        let (x, y) = (dx * i as u32, dy * i as u32);
        rounded(&mut image, (x, y, w, h), 16, [0, 0, 0, 255]);
        place(&mut image, frame, x, y);
    }
    let out = format!("{root}/docs/images/deck/{name}.png");
    image.save(&out).expect("write image");
    println!("wrote {out}");
}

fn render_svg(root: &str, name: &str, scale: f32, out: &str) {
    let dir = format!("{root}/store/artwork");
    let options = usvg::Options {
        resources_dir: Some(dir.clone().into()),
        ..Default::default()
    };
    let mut fonts = usvg::fontdb::Database::new();
    for weight in ["SemiBold", "Bold"] {
        let font = format!("{root}/crates/deckweaver-core/assets/fonts/Inter-{weight}.ttf");
        fonts.load_font_file(font).expect("bundled Inter");
    }
    let fonts = usvg::FontdbResolver::new(|| fonts);
    let resolvers = usvg::Resolvers {
        font: &fonts,
        ..Default::default()
    };
    let svg = std::fs::read_to_string(format!("{dir}/{name}.svg")).expect("read SVG");
    let tree = usvg::Tree::from_str(&svg, &options, &resolvers).expect("valid SVG");
    let size = tree.size().to_int_size().scale_by(scale).expect("size");
    let mut pixmap = tiny_skia::Pixmap::new(size.width(), size.height()).expect("size");
    let transform = tiny_skia::Transform::from_scale(scale, scale);
    resvg::render(&tree, transform, &mut pixmap.as_mut());
    pixmap.save_png(format!("{root}/{out}")).expect("write PNG");
    println!("wrote {out}");
}

fn place(deck: &mut RgbaImage, frame: Frame, x: u32, y: u32) {
    let (data, w, h) = frame.expect("render");
    let image = RgbaImage::from_raw(w, h, data).expect("well-formed buffer");
    image::imageops::overlay(deck, &image, x as i64, y as i64);
}

fn rounded(image: &mut RgbaImage, (x, y, w, h): (u32, u32, u32, u32), radius: u32, color: [u8; 4]) {
    let r = radius as f32;
    for py in 0..h {
        for px in 0..w {
            // Distance outside the corner circle's centre, 0 along the straight edges.
            let beyond = |p: u32, size: u32| {
                let p = p as f32 + 0.5;
                (r - p).max(p - (size as f32 - r)).max(0.0)
            };
            let distance = beyond(px, w).hypot(beyond(py, h));
            let cover = (r - distance + 0.5).clamp(0.0, 1.0);
            let [red, green, blue, alpha] = color;
            let source = Rgba([red, green, blue, (alpha as f32 * cover) as u8]);
            image::Pixel::blend(image.get_pixel_mut(x + px, y + py), &source);
        }
    }
}
