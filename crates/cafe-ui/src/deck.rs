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
fn tile(i: usize) -> Rect {
    Rect::new(4 + (i % 3) as i32 * 159, 46 + (i / 3) as i32 * 103, 154, 99)
}

impl Page {
    pub fn hit(&self, x: i32, y: i32) -> Option<u32> {
        if BACK_BUTTON.contains(x, y) {
            return Some(if self.detail { BACK } else { EXIT });
        }
        self.keys.iter().enumerate().find(|(i, _)| tile(*i).contains(x, y)).map(|(_, key)| key.token)
    }

    pub fn render(&self, fb: &mut [u32]) {
        fb.fill(color::CANVAS);
        let mut g = Gfx::new(fb);
        ui::button(&mut g, BACK_BUTTON, if self.detail { "< Apps" } else { "< Cafe" }, true, false);
        ui::label(&mut g, &self.title, Rect::new(92, 13, 380, 24), Text::Title, color::TEXT);
        for (i, key) in self.keys.iter().take(MAX_KEYS).enumerate() {
            let r = tile(i);
            ui::tile(&mut g, r, false);
            if key.icon.len() == ICON_BYTES {
                let size = ICON_SIZE as i32;
                for (p, pair) in key.icon.chunks_exact(2).enumerate() {
                    let rgb = u16::from_le_bytes([pair[0], pair[1]]) as u32;
                    let red = (rgb >> 11) * 255 / 31;
                    let green = ((rgb >> 5) & 63) * 255 / 63;
                    let blue = (rgb & 31) * 255 / 31;
                    let color = (red << 16) | (green << 8) | blue;
                    g.rect(r.x + (r.w - size) / 2 + (p as i32 % size), r.y + 12 + p as i32 / size, 1, 1, color);
                }
                ui::centered(&mut g, &key.label, Rect::new(r.x, r.y + 58, r.w, 34), Text::Control, color::TEXT);
            } else {
                ui::centered(&mut g, &key.label, r, Text::Control, color::TEXT);
            }
        }
        ui::label(&mut g, &self.notice, Rect::new(8, 251, 464, 20), Text::Caption, color::SECONDARY);
    }
}
