//! The window the trim editor is shown in.
//!
//! A plain X11 window, which every desktop has, on Wayland through XWayland. The editor draws and
//! handles everything itself, so a UI library would have nothing left to do here.

use std::error::Error;
use std::time::Duration;

use deckweaver_core::{MIN_WINDOW_SIZE, TrimCursor, TrimEditor, TrimKey, TrimRequest, WINDOW_SIZE};
use x11rb::connection::{Connection, RequestConnection};
use x11rb::cursor::Handle as CursorTheme;
use x11rb::properties::WmSizeHints;
use x11rb::protocol::Event;
use x11rb::protocol::xproto::*;
use x11rb::resource_manager;
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

x11rb::atom_manager! {
    Atoms: AtomsCookie {
        WM_PROTOCOLS,
        WM_DELETE_WINDOW,
        UTF8_STRING,
        _NET_WM_NAME,
        _NET_WM_ICON,
        _NET_WM_WINDOW_TYPE,
        _NET_WM_WINDOW_TYPE_DIALOG,
        _NET_ACTIVE_WINDOW,
    }
}

const FRAME: Duration = Duration::from_millis(16);
const ICON: &[u8] =
    include_bytes!("../../../opendeck/com.designgears.deckweaver.sdPlugin/icons/plugin.png");

/// Show the editor in a window of its own, without waiting for it.
pub fn open(request: TrimRequest) {
    tokio::spawn(async move {
        let asked = tokio::time::timeout(Duration::from_millis(500), prefers_dark()).await;
        let dark = asked.ok().and_then(Result::ok).unwrap_or(true);
        // If it fails, dropping the editor tells whoever asked for it.
        std::thread::spawn(move || {
            if let Err(error) = show(request, dark) {
                log::error!("The trim window failed: {error}");
            }
        });
    });
}

async fn prefers_dark() -> zbus::Result<bool> {
    let connection = zbus::Connection::session().await?;
    let settings =
        crate::file_dialog::portal(&connection, "org.freedesktop.portal.Settings").await?;
    let key = ("org.freedesktop.appearance", "color-scheme");
    let scheme: zbus::OwnedVariant = settings.call("ReadOne", &key).await?;
    Ok(u32::try_from(scheme)? == 1)
}

fn show(request: TrimRequest, dark: bool) -> Result<(), Box<dyn Error>> {
    let mut editor = TrimEditor::new(request);
    let (connection, screen) = x11rb::connect(None)?;
    let mut window = Window::open(&connection, screen, editor.title())?;
    loop {
        while let Some(event) = connection.poll_for_event()? {
            window.handle(event, &mut editor)?;
        }
        if editor.is_done() {
            return Ok(());
        }
        // Asked every time, because this is also how the editor notices what goes on.
        if editor.needs_redraw() || window.exposed {
            window.draw(&mut editor, dark)?;
        }
        std::thread::sleep(FRAME);
    }
}

struct Window<'a> {
    connection: &'a RustConnection,
    id: u32,
    context: Gcontext,
    depth: u8,
    atoms: Atoms,
    /// In pixels, `scale` of them to one of the editor's.
    size: (u32, u32),
    scale: f32,
    /// Something of the window has to be drawn again, whatever the editor says.
    exposed: bool,
    keys: GetKeyboardMappingReply,
    first_key: u8,
    cursor: TrimCursor,
    /// For the editor's default, its pointer and its resize cursor.
    cursors: [Cursor; 3],
}

impl<'a> Window<'a> {
    fn open(
        connection: &'a RustConnection,
        screen_number: usize,
        title: &str,
    ) -> Result<Self, Box<dyn Error>> {
        let setup = connection.setup();
        let screen = &setup.roots[screen_number];
        let depth = screen.root_depth;
        let packed = |format: &Format| format.depth == depth && format.bits_per_pixel == 32;
        if !setup.pixmap_formats.iter().any(packed) {
            return Err(format!("a screen with {depth} bit colours is not supported").into());
        }

        let resources = resource_manager::new_from_default(connection)?;
        let dpi: Option<f32> = resources.get_value("Xft.dpi", "").ok().flatten();
        let scale = (dpi.unwrap_or(96.0) / 96.0).clamp(1.0, 4.0);
        let scaled = |(w, h): (u32, u32)| ((w as f32 * scale) as u32, (h as f32 * scale) as u32);
        let size = scaled(WINDOW_SIZE);

        let id = connection.generate_id()?;
        let events = EventMask::EXPOSURE
            | EventMask::STRUCTURE_NOTIFY
            | EventMask::KEY_PRESS
            | EventMask::BUTTON_PRESS
            | EventMask::BUTTON_RELEASE
            | EventMask::POINTER_MOTION
            | EventMask::LEAVE_WINDOW;
        connection.create_window(
            x11rb::COPY_DEPTH_FROM_PARENT,
            id,
            screen.root,
            0,
            0,
            size.0 as u16,
            size.1 as u16,
            0,
            WindowClass::INPUT_OUTPUT,
            screen.root_visual,
            &CreateWindowAux::new().event_mask(events),
        )?;

        let atoms = Atoms::new(connection)?.reply()?;
        let set = |property, kind, text: &[u8]| {
            connection.change_property8(PropMode::REPLACE, id, property, kind, text)
        };
        set(
            AtomEnum::WM_CLASS.into(),
            AtomEnum::STRING.into(),
            b"deckweaver\0DeckWeaver\0",
        )?;
        for name in [AtomEnum::WM_NAME.into(), atoms._NET_WM_NAME] {
            set(name, atoms.UTF8_STRING, title.as_bytes())?;
        }
        let set = |property, kind: AtomEnum, values: &[u32]| {
            connection.change_property32(PropMode::REPLACE, id, property, kind, values)
        };
        set(
            atoms.WM_PROTOCOLS,
            AtomEnum::ATOM,
            &[atoms.WM_DELETE_WINDOW],
        )?;
        // A window manager that tiles leaves a dialog the size it has.
        let dialog = [atoms._NET_WM_WINDOW_TYPE_DIALOG];
        set(atoms._NET_WM_WINDOW_TYPE, AtomEnum::ATOM, &dialog)?;
        set(atoms._NET_WM_ICON, AtomEnum::CARDINAL, &icon()?)?;
        let least = scaled(MIN_WINDOW_SIZE);
        let hints = WmSizeHints {
            min_size: Some((least.0 as i32, least.1 as i32)),
            ..WmSizeHints::new()
        };
        hints.set_normal_hints(connection, id)?;

        let context = connection.generate_id()?;
        connection.create_gc(context, id, &CreateGCAux::new())?;
        let theme = CursorTheme::new(connection, screen_number, &resources)?.reply()?;
        let first_key = setup.min_keycode;
        let key_count = setup.max_keycode - first_key + 1;
        let window = Self {
            id,
            context,
            depth,
            atoms,
            size,
            scale,
            exposed: true,
            keys: connection
                .get_keyboard_mapping(first_key, key_count)?
                .reply()?,
            first_key,
            cursor: TrimCursor::Default,
            cursors: [
                theme.load_cursor(connection, "left_ptr")?,
                theme.load_cursor(connection, "hand2")?,
                theme.load_cursor(connection, "sb_h_double_arrow")?,
            ],
            connection,
        };
        window.show_cursor()?;
        connection.map_window(id)?;
        // A key was pressed for this window, though not one the window manager knows of. The 2 is
        // for a request by the user, which no focus stealing prevention holds back.
        let activate = ClientMessageEvent::new(32, id, atoms._NET_ACTIVE_WINDOW, [2, 0, 0, 0, 0]);
        let listeners = EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY;
        connection.send_event(false, screen.root, listeners, activate)?;
        connection.flush()?;
        Ok(window)
    }

    fn handle(&mut self, event: Event, editor: &mut TrimEditor) -> Result<(), Box<dyn Error>> {
        let at = |x: i16, y: i16| (x as f32 / self.scale, y as f32 / self.scale);
        match event {
            Event::Expose(_) => self.exposed = true,
            Event::ConfigureNotify(event) => {
                let size = (event.width.into(), event.height.into());
                self.exposed |= size != self.size;
                self.size = size;
            }
            Event::ClientMessage(event)
                if event.data.as_data32()[0] == self.atoms.WM_DELETE_WINDOW =>
            {
                editor.cancel()
            }
            Event::KeyPress(event) => {
                let row = usize::from(event.detail - self.first_key);
                let symbol = row * usize::from(self.keys.keysyms_per_keycode);
                let key = self.keys.keysyms.get(symbol).copied().and_then(key);
                if let Some(key) = key {
                    editor.key(key, event.state.contains(KeyButMask::SHIFT));
                }
            }
            Event::ButtonPress(event) => {
                let (x, y) = at(event.event_x, event.event_y);
                let pans = event.state.contains(KeyButMask::SHIFT);
                match event.detail {
                    1 => editor.pointer_down(x, y),
                    // The wheel, then the same to the sides.
                    4 => editor.scroll(-1.0, pans),
                    5 => editor.scroll(1.0, pans),
                    6 => editor.scroll(-1.0, true),
                    7 => editor.scroll(1.0, true),
                    _ => {}
                }
            }
            Event::ButtonRelease(event) if event.detail == 1 => {
                let (x, y) = at(event.event_x, event.event_y);
                editor.pointer_up(x, y);
            }
            Event::MotionNotify(event) => {
                let (x, y) = at(event.event_x, event.event_y);
                editor.pointer_moved(x, y);
            }
            Event::LeaveNotify(event) if event.mode == NotifyMode::NORMAL => editor.pointer_left(),
            _ => {}
        }
        if editor.cursor() != self.cursor {
            self.cursor = editor.cursor();
            self.show_cursor()?;
            self.connection.flush()?;
        }
        Ok(())
    }

    fn show_cursor(&self) -> Result<(), Box<dyn Error>> {
        let cursor = match self.cursor {
            TrimCursor::Default => self.cursors[0],
            TrimCursor::Pointer => self.cursors[1],
            TrimCursor::Resize => self.cursors[2],
        };
        let change = ChangeWindowAttributesAux::new().cursor(cursor);
        self.connection.change_window_attributes(self.id, &change)?;
        Ok(())
    }

    fn draw(&mut self, editor: &mut TrimEditor, dark: bool) -> Result<(), Box<dyn Error>> {
        self.exposed = false;
        let (width, height) = self.size;
        let Some(mut pixels) = editor.render(width, height, self.scale, dark) else {
            return Ok(());
        };
        // The server takes a colour as one number, in its own byte order.
        if self.connection.setup().image_byte_order == ImageOrder::LSB_FIRST {
            pixels
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .for_each(|pixel| pixel.swap(0, 2));
        } else {
            pixels
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .for_each(|pixel| pixel.rotate_right(1));
        }
        let row = width as usize * 4;
        const HEADER: usize = 32;
        let rows = ((self.connection.maximum_request_bytes() - HEADER) / row).max(1);
        for (index, part) in pixels.chunks(rows * row).enumerate() {
            self.connection.put_image(
                ImageFormat::Z_PIXMAP,
                self.id,
                self.context,
                width as u16,
                (part.len() / row) as u16,
                0,
                (index * rows) as i16,
                0,
                self.depth,
                part,
            )?;
        }
        self.connection.flush()?;
        Ok(())
    }
}

/// The plugin's icon the way window managers want it: its size, then a number per pixel.
fn icon() -> Result<Vec<u32>, Box<dyn Error>> {
    let icon = image::load_from_memory(ICON)?.to_rgba8();
    let color = |&image::Rgba([r, g, b, a]): &image::Rgba<u8>| u32::from_be_bytes([a, r, g, b]);
    let size = [icon.width(), icon.height()];
    Ok(size.into_iter().chain(icon.pixels().map(color)).collect())
}

/// The keys the editor knows, by their X11 keysym.
fn key(symbol: u32) -> Option<TrimKey> {
    Some(match symbol {
        0x0020 => TrimKey::Space,
        // Also on the number block.
        0xff0d | 0xff8d => TrimKey::Enter,
        0xff1b => TrimKey::Escape,
        0xff50 => TrimKey::Home,
        0xff51 => TrimKey::Left,
        0xff53 => TrimKey::Right,
        0xff57 => TrimKey::End,
        _ => return None,
    })
}
