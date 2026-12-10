//! Stream Deck screen and touch geometry shared by the Mac and the semantic board.
use crate::controller_design::{self as ui, Rect, Text, color};
use crate::gfx::Gfx;
use alloc::{string::String, vec::Vec};

pub const ENTER: u32 = 1;
pub const EXIT: u32 = 2;
pub const BACK: u32 = 3;
pub const FIRST_KEY: u32 = 10;
pub const ICON_SIZE: usize = 44;
pub const ICON_BYTES: usize = ICON_SIZE * ICON_SIZE * 2;
pub const MAX_KEYS: usize = 6;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Page {
    pub title: String,
    pub notice: String,
    pub detail: bool,
    pub keys: Vec<Key>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Key {
    pub token: u32,
    pub label: String,
    pub icon: Vec<u8>,
}

const BACK_BUTTON: Rect = Rect::new(0, 0, 80, 44);
/// Stepped corners remain crisp at native display resolution.
fn keycap(g: &mut Gfx<'_>, r: Rect) {
    for (inset, y, h) in
        [(4, 0, 1), (2, 1, 1), (1, 2, 2), (0, 4, r.h - 8), (1, r.h - 4, 2), (2, r.h - 2, 1), (4, r.h - 1, 1)]
    {
        g.rect(r.x + inset, r.y + y, r.w - inset * 2, h, color::SURFACE);
    }
    g.rect(r.x + 4, r.y, r.w - 8, 1, color::BORDER);
}

fn detail_label(g: &mut Gfx<'_>, label: &str, r: Rect) {
    let width = r.w - 26;
    let role = Text::Control;
    let mut used = 0;
    let mut word_break = None;
    for (index, ch) in label.char_indices() {
        used += crate::controller_font::advance(ch, role.scale());
        if used > width {
            let split = word_break.unwrap_or(index);
            ui::label(g, label[..split].trim_end(), Rect::new(r.x + 12, r.y + 13, width, 22), role, color::TEXT);
            ui::label(g, label[split..].trim_start(), Rect::new(r.x + 12, r.y + 31, width, 22), role, color::TEXT);
            return;
        }
        if ch.is_whitespace() {
            word_break = Some(index);
        }
    }
    ui::label(g, label, Rect::new(r.x + 12, r.y + 22, width, 22), role, color::TEXT);
}

impl Page {
    fn tile(&self, i: usize) -> Rect {
        if self.detail {
            Rect::new(8 + (i % 2) as i32 * 236, 48 + (i / 2) as i32 * 67, 228, 61)
        } else {
            Rect::new(8 + (i % 3) as i32 * 157, 48 + (i / 3) as i32 * 101, 150, 95)
        }
    }

    pub fn hit(&self, x: i32, y: i32) -> Option<u32> {
        if BACK_BUTTON.contains(x, y) {
            return Some(if self.detail { BACK } else { EXIT });
        }
        self.keys
            .iter()
            .take(MAX_KEYS)
            .enumerate()
            .find(|(i, _)| self.tile(*i).contains(x, y))
            .map(|(_, key)| key.token)
    }

    pub fn render(&self, fb: &mut [u32]) {
        fb.fill(color::CANVAS);
        let mut g = Gfx::new(fb);
        keycap(&mut g, Rect::new(8, 6, 68, 32));
        for step in 0..5 {
            g.rect(18 - step, 17 + step, 2, 2, color::SECONDARY);
            g.rect(14 + step, 21 + step, 2, 2, color::SECONDARY);
        }
        ui::label(
            &mut g,
            if self.detail { "Apps" } else { "Cafe" },
            Rect::new(27, 14, 44, 22),
            Text::Control,
            color::TEXT,
        );
        ui::label(&mut g, "STREAM DECK", Rect::new(88, 3, 380, 16), Text::Caption, color::SECONDARY);
        ui::label(&mut g, &self.title, Rect::new(88, 18, 384, 24), Text::Title, color::TEXT);
        if self.keys.is_empty() {
            ui::centered(&mut g, &self.notice, Rect::new(8, 48, 464, 198), Text::Control, color::SECONDARY);
            return;
        }
        for (i, key) in self.keys.iter().take(MAX_KEYS).enumerate() {
            let r = self.tile(i);
            keycap(&mut g, r);
            if self.detail {
                detail_label(&mut g, &key.label, r);
                continue;
            }
            if key.icon.len() == ICON_BYTES {
                let size = ICON_SIZE as i32;
                for (p, pair) in key.icon.chunks_exact(2).enumerate() {
                    let rgb = u16::from_le_bytes([pair[0], pair[1]]) as u32;
                    let red = (rgb >> 11) * 255 / 31;
                    let green = ((rgb >> 5) & 63) * 255 / 63;
                    let blue = (rgb & 31) * 255 / 31;
                    let color = (red << 16) | (green << 8) | blue;
                    g.rect(r.x + (r.w - size) / 2 + (p as i32 % size), r.y + 8 + p as i32 / size, 1, 1, color);
                }
            } else {
                let initial = key.label.trim_start().chars().next().unwrap_or('?');
                let mut buf = [0; 4];
                ui::centered(
                    &mut g,
                    initial.encode_utf8(&mut buf),
                    Rect::new(r.x, r.y + 8, r.w, 48),
                    Text::Title,
                    color::SECONDARY,
                );
            }
            g.rect(r.x + 12, r.y + 60, r.w - 24, 1, color::BORDER);
            ui::centered(&mut g, &key.label, Rect::new(r.x + 2, r.y + 64, r.w - 4, 30), Text::Control, color::TEXT);
        }
        if !self.notice.is_empty() {
            g.rect(8, 253, 3, 14, color::NOTICE);
            ui::label(&mut g, &self.notice, Rect::new(18, 251, 454, 20), Text::Control, color::TEXT);
        }
    }
}
