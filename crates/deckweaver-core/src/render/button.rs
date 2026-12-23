use super::common::*;
use super::theme;
use crate::action::CachedIcon;
use tiny_skia::Pixmap;

const LARGE_SYMBOL_RATIO: f32 = 0.5;
const LARGE_LINE_WIDTH_RATIO: f32 = 0.13;
const SMALL_SYMBOL_RATIO: f32 = 0.12;
const SMALL_LINE_WIDTH_RATIO: f32 = 0.04;
const CORNER_INSET_RATIO: f32 = 0.08;
const ICON_INSET_RATIO: f32 = 0.25;
const MIN_LINE_WIDTH: f32 = 2.0;
const MIN_CORNER_INSET: f32 = 4.0;

pub struct ButtonRenderer {
    button_size: u32,
}

impl ButtonRenderer {
    pub fn new(button_size: u32) -> Self {
        Self { button_size }
    }

    /// `is_plus` picks the volume symbol; `None` draws a mute toggle instead.
    pub fn render_internal_png(
        &self,
        is_plus: Option<bool>,
        icon: Option<&CachedIcon>,
        is_muted: bool,
        show_overlay: bool,
    ) -> Option<(Vec<u8>, u32, u32)> {
        let size = self.button_size as f32;
        let mut pixmap = Pixmap::new(self.button_size, self.button_size)?;

        if let Some(icon) = icon {
            blit_rgba8(
                &mut pixmap,
                &icon.rgba8,
                ((size - icon.width as f32) / 2.0) as i32,
                ((size - icon.height as f32) / 2.0) as i32,
            );
        }

        if show_overlay {
            self.draw_overlay(&mut pixmap, size, is_plus, icon.is_some(), is_muted);
        }

        Some(pixmap_to_rgba(pixmap))
    }

    /// Dimmed placeholder with a reason, used instead of the fault cross when an app action simply
    /// has nothing playing to control.
    pub fn render_idle_internal(&self, message: &str) -> Option<(Vec<u8>, u32, u32)> {
        Some(pixmap_to_rgba(create_idle_pixmap(
            self.button_size,
            self.button_size,
            message,
            theme::LABEL_SIZE,
        )?))
    }

    pub fn render_unavailable_internal(&self) -> Option<(Vec<u8>, u32, u32)> {
        Some(pixmap_to_rgba(create_unavailable_pixmap(
            self.button_size,
            self.button_size,
        )?))
    }

    pub fn render_loading_internal(&self) -> Option<(Vec<u8>, u32, u32)> {
        Some(pixmap_to_rgba(create_filled_pixmap(
            self.button_size,
            self.button_size,
            COLOR_TRANSPARENT,
        )?))
    }

    fn draw_overlay(
        &self,
        pixmap: &mut Pixmap,
        size: f32,
        is_plus: Option<bool>,
        has_icon: bool,
        is_muted: bool,
    ) {
        if let Some(is_plus) = is_plus {
            let (cx, cy, sym_size, line_width) = self.symbol_layout(size, has_icon);
            draw_symbol(pixmap, cx, cy, sym_size, line_width, COLOR_WHITE, is_plus);
        } else if has_icon {
            if is_muted {
                self.draw_icon_mute_slash(pixmap, size);
            }
            self.draw_corner_toggle_hint(pixmap, size);
        } else if is_muted {
            self.draw_center_mute_slash(pixmap, size);
        }
    }

    fn symbol_layout(&self, size: f32, has_icon: bool) -> (f32, f32, f32, f32) {
        if has_icon {
            let inset = (size * CORNER_INSET_RATIO).max(MIN_CORNER_INSET);
            let sym = size * SMALL_SYMBOL_RATIO;
            (
                size - inset - sym / 2.0,
                size - inset - sym / 2.0,
                sym,
                (size * SMALL_LINE_WIDTH_RATIO).max(MIN_LINE_WIDTH),
            )
        } else {
            let center = size / 2.0;
            (
                center,
                center,
                size * LARGE_SYMBOL_RATIO,
                (size * LARGE_LINE_WIDTH_RATIO).max(3.0),
            )
        }
    }

    fn draw_icon_mute_slash(&self, pixmap: &mut Pixmap, size: f32) {
        let inset = (size * ICON_INSET_RATIO).max(MIN_CORNER_INSET);
        let icon_size = size - inset * 2.0;
        draw_diagonal_line(
            pixmap,
            inset,
            inset,
            inset + icon_size,
            inset + icon_size,
            6.0,
            COLOR_RED,
        );
    }

    fn draw_center_mute_slash(&self, pixmap: &mut Pixmap, size: f32) {
        let center = size / 2.0;
        let sym_size = size * LARGE_SYMBOL_RATIO;
        let offset = sym_size * 0.35;
        draw_diagonal_line(
            pixmap,
            center - offset,
            center - offset,
            center + offset,
            center + offset,
            6.0,
            COLOR_RED,
        );
    }

    fn draw_corner_toggle_hint(&self, pixmap: &mut Pixmap, size: f32) {
        let inset = (size * CORNER_INSET_RATIO).max(MIN_CORNER_INSET);
        let corner_sym = size * SMALL_SYMBOL_RATIO;
        let corner_cx = size - inset - corner_sym / 2.0;
        let corner_cy = size - inset - corner_sym / 2.0;
        let corner_width = (size * SMALL_LINE_WIDTH_RATIO).max(MIN_LINE_WIDTH);
        let corner_offset = corner_sym * 0.35;
        draw_diagonal_line(
            pixmap,
            corner_cx + corner_offset,
            corner_cy - corner_offset,
            corner_cx - corner_offset,
            corner_cy + corner_offset,
            corner_width,
            COLOR_WHITE,
        );
    }
}
