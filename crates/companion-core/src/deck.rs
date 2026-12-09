//! A deck view carries identities; icons are fetched once over the bulk lane.
use crate::wire::{DeckKey, DeckPage};
use alloc::{collections::VecDeque, vec::Vec};
use cafe_ui::deck::{self, Key, Page};

#[derive(Default)]
pub struct Icons {
    images: VecDeque<(Vec<u8>, Vec<u8>)>,
}
impl Icons {
    pub fn get(&self, digest: &[u8]) -> Option<&[u8]> {
        self.images.iter().find(|(id, _)| id == digest).map(|(_, data)| data.as_slice())
    }
    pub fn put(&mut self, digest: Vec<u8>, pixels: Vec<u8>) {
        if let Some(index) = self.images.iter().position(|(id, _)| id == &digest) {
            self.images.remove(index);
        } else if self.images.len() == 2 * deck::MAX_KEYS {
            self.images.pop_front();
        }
        self.images.push_back((digest, pixels));
    }
    pub fn publish(&mut self, p: &Page, previous: Option<&DeckPage>) -> DeckPage {
        let keys = p
            .keys
            .iter()
            .map(|k| {
                // A badge can change the icon pixels while its app keeps the same token.
                let existing = previous.and_then(|p| p.keys.iter().find(|old| old.token == k.token));
                let icon = if k.icon.is_empty() {
                    Vec::new()
                } else if let Some(old) = existing.filter(|old| self.get(&old.icon) == Some(k.icon.as_slice())) {
                    old.icon.clone()
                } else {
                    let digest = crate::crypto::hash(&k.icon).to_vec();
                    self.put(digest.clone(), k.icon.clone());
                    digest
                };
                DeckKey { token: k.token, label: k.label.clone(), icon }
            })
            .collect();
        DeckPage { title: p.title.clone(), notice: p.notice.clone(), detail: p.detail, keys }
    }
    pub fn render_page(&self, p: &DeckPage) -> Page {
        Page {
            title: p.title.clone(),
            notice: p.notice.clone(),
            detail: p.detail,
            keys: p
                .keys
                .iter()
                .map(|k| Key {
                    token: k.token,
                    label: k.label.clone(),
                    icon: self.get(&k.icon).unwrap_or_default().to_vec(),
                })
                .collect(),
        }
    }
}
pub fn valid(page: &DeckPage) -> bool {
    page.title.len() <= 64
        && page.notice.len() <= 80
        && page.keys.len() <= deck::MAX_KEYS
        && page.keys.iter().enumerate().all(|(i, k)| {
            k.token >= deck::FIRST_KEY
                && !k.label.is_empty()
                && k.label.len() <= 64
                && (k.icon.is_empty() || k.icon.len() == 32)
                && !page.keys[..i].iter().any(|old| old.token == k.token)
        })
}
