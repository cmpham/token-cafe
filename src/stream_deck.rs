//! Asynchronous bridge to the bundled macOS app tracker. Only one request may
//! be in flight; leaving a page invalidates any pending reply.
use cafe_ui::deck::{self, Page};
use std::sync::mpsc::{self, Receiver, SyncSender};

pub fn bundled_helper() -> Option<std::path::PathBuf> {
    if !cfg!(target_os = "macos") {
        return None;
    }
    let helper = std::env::current_exe().ok()?.with_file_name("keypad-desktop");
    helper.is_file().then_some(helper)
}

pub struct Deck {
    requests: SyncSender<(u64, u32)>,
    replies: Receiver<(u64, Option<Page>)>,
    generation: u64,
    pending: bool,
}

impl Deck {
    pub fn new() -> Self {
        let (requests, rx) = mpsc::sync_channel(1);
        let (tx, replies) = mpsc::channel();
        #[cfg(target_os = "macos")]
        std::thread::spawn(move || {
            use std::io::{BufRead, BufReader, Write};
            use std::process::{Command, Stdio};
            let Some(helper) = bundled_helper() else { return };
            let Ok(mut child) = Command::new(helper)
                .arg("stream-deck")
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .spawn()
            else {
                return;
            };
            let mut input = child.stdin.take().unwrap();
            let mut output = BufReader::new(child.stdout.take().unwrap());
            while let Ok((generation, token)) = rx.recv() {
                let mut line = String::new();
                if writeln!(input, "{token}").is_err() || !output.read_line(&mut line).is_ok_and(|n| n > 0) {
                    break;
                }
                let page = parse(&line);
                if tx.send((generation, page)).is_err() {
                    break;
                }
            }
            drop(input);
            let _ = child.wait();
        });
        #[cfg(not(target_os = "macos"))]
        drop((rx, tx));
        Self { requests, replies, generation: 0, pending: false }
    }

    pub fn press(&mut self, screen: &mut Option<Page>, token: u32) -> bool {
        if token == deck::EXIT {
            if screen.is_none() {
                return false;
            }
            *screen = None;
            self.generation += 1;
            self.pending = false;
            return true;
        }
        if self.pending {
            return false;
        }
        let valid = match screen {
            None => token == deck::ENTER,
            Some(p) => (token == deck::BACK && p.detail) || p.keys.iter().any(|k| k.token == token),
        };
        if !valid {
            return false;
        }
        self.generation += 1;
        let p = screen.get_or_insert_with(|| Page { title: "Recent apps".into(), ..Default::default() });
        if self.requests.try_send((self.generation, token)).is_err() {
            p.notice = if cfg!(target_os = "macos") { "App helper unavailable" } else { "Requires macOS" }.into();
            return false;
        }
        self.pending = true;
        p.notice = "Loading...".into();
        true
    }

    pub fn poll(&mut self, screen: &mut Option<Page>) {
        loop {
            match self.replies.try_recv() {
                Ok((generation, page)) if generation == self.generation => {
                    self.pending = false;
                    if let Some(current) = screen {
                        if let Some(page) = page {
                            *current = page;
                        } else {
                            current.notice = "App controls unavailable".into();
                        }
                    }
                }
                Ok(_) => (),
                Err(mpsc::TryRecvError::Disconnected) if self.pending => {
                    self.pending = false;
                    if let Some(current) = screen {
                        current.notice = "App helper unavailable".into();
                    }
                    break;
                }
                Err(_) => break,
            }
        }
    }
}

#[cfg(target_os = "macos")]
fn parse(s: &str) -> Option<Page> {
    #[derive(serde::Deserialize)]
    struct Item {
        token: u32,
        label: String,
        icon: Vec<u8>,
    }
    #[derive(serde::Deserialize)]
    struct Reply {
        title: String,
        notice: String,
        detail: bool,
        keys: Vec<Item>,
    }
    let reply: Reply = serde_json::from_str(s).ok()?;
    let page = Page {
        title: reply.title,
        notice: reply.notice,
        detail: reply.detail,
        keys: reply.keys.into_iter().map(|k| deck::Key { token: k.token, label: k.label, icon: k.icon }).collect(),
    };
    (page.title.len() <= 64
        && page.notice.len() <= 80
        && page.keys.len() <= deck::MAX_KEYS
        && page.keys.iter().enumerate().all(|(i, k)| {
            k.token >= deck::FIRST_KEY
                && !k.label.is_empty()
                && k.label.len() <= 64
                && (k.icon.is_empty() || k.icon.len() == deck::ICON_BYTES)
                && !page.keys[..i].iter().any(|a| a.token == k.token)
        }))
    .then_some(page)
}
