//! Asynchronous bridge to the bundled macOS app tracker. Only one request may
//! run in the helper at a time. Back supersedes pending work on the displayed page.
use cafe_ui::deck::{self, Page};
use std::sync::mpsc::{self, Receiver, SyncSender};

use std::time::{Duration, Instant};

// Private helper command, never accepted as a tile action.
const REFRESH_BADGES: u32 = 0;
const BADGE_INTERVAL: Duration = Duration::from_secs(3);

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
    active: Option<(u64, u32)>,
    queued: Option<(u64, u32)>,
    recent: Option<Page>,
    next_badge_check: Instant,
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
            let Ok(mut child) =
                Command::new(helper).arg("stream-deck").stdin(Stdio::piped()).stdout(Stdio::piped()).spawn()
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
        Self {
            requests,
            replies,
            generation: 0,
            active: None,
            queued: None,
            recent: None,
            next_badge_check: Instant::now() + BADGE_INTERVAL,
        }
    }

    pub fn press(&mut self, screen: &mut Option<Page>, token: u32) -> bool {
        if token == deck::EXIT {
            if screen.is_none() {
                return false;
            }
            *screen = None;
            self.generation += 1;
            self.queued = None;
            return true;
        }
        // While Back refreshes the cached grid, the user can already select another app.
        if token != deck::BACK
            && self
                .queued
                .or(self.active)
                .is_some_and(|(g, t)| g == self.generation && t != deck::BACK && t != REFRESH_BADGES)
        {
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
        if token == deck::BACK {
            *screen = self.recent.clone();
        }
        let page = screen.get_or_insert_with(|| Page { title: "Recent apps".into(), ..Default::default() });
        if token != deck::BACK || page.keys.is_empty() {
            page.notice = "Loading...".into();
        }
        let request = (self.generation, token);
        if self.active.is_some() {
            self.queued = Some(request);
            return true;
        }
        self.send(request, page)
    }

    fn send(&mut self, request: (u64, u32), page: &mut Page) -> bool {
        if self.requests.try_send(request).is_err() {
            page.notice = if cfg!(target_os = "macos") { "App helper unavailable" } else { "Requires macOS" }.into();
            return false;
        }
        self.active = Some(request);
        true
    }

    pub fn poll(&mut self, screen: &mut Option<Page>) {
        loop {
            match self.replies.try_recv() {
                Ok((generation, page)) => {
                    let refreshing_badges = self.active.take().is_some_and(|(_, t)| t == REFRESH_BADGES);
                    self.next_badge_check = Instant::now() + BADGE_INTERVAL;
                    if let Some(current) = screen {
                        if generation == self.generation {
                            if let Some(page) = page {
                                if !page.detail {
                                    self.recent = Some(page.clone());
                                }
                                *current = page;
                            } else if !refreshing_badges {
                                current.notice = "App controls unavailable".into();
                            }
                        }
                        if let Some(request) = self.queued.take() {
                            self.send(request, current);
                        }
                    }
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    if self.active.take().is_some()
                        && let Some(current) = screen
                    {
                        current.notice = "App helper unavailable".into();
                    }
                    self.queued = None;
                    return;
                }
                Err(mpsc::TryRecvError::Empty) => break,
            }
        }
        if self.active.is_none()
            && screen.as_ref().is_some_and(|p| !p.detail && !p.keys.is_empty())
            && Instant::now() >= self.next_badge_check
        {
            self.next_badge_check = Instant::now() + BADGE_INTERVAL;
            let request = (self.generation, REFRESH_BADGES);
            if self.requests.try_send(request).is_ok() {
                self.active = Some(request);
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

#[cfg(test)]
mod tests {
    use super::*;
    use cafe_ui::deck::Key;

    #[test]
    fn badge_refresh_keeps_the_grid_interactive() {
        let (requests, worker) = mpsc::sync_channel(1);
        let (complete, replies) = mpsc::channel();
        let mut deck = Deck {
            requests,
            replies,
            generation: 0,
            active: None,
            queued: None,
            recent: None,
            next_badge_check: Instant::now(),
        };
        let grid = Page { keys: vec![Key { token: 10, label: "Slack".into(), icon: vec![] }], ..Default::default() };
        let mut screen = Some(grid.clone());
        deck.poll(&mut screen);
        assert_eq!(worker.recv().unwrap(), (0, REFRESH_BADGES));
        complete.send((0, None)).unwrap(); // Dock badges unchanged
        deck.poll(&mut screen);
        assert_eq!(screen, Some(grid.clone()));
        deck.next_badge_check = Instant::now();
        deck.poll(&mut screen);
        assert_eq!(worker.recv().unwrap(), (0, REFRESH_BADGES));
        assert!(deck.press(&mut screen, 10));
        complete.send((0, Some(grid))).unwrap();
        deck.poll(&mut screen);
        assert_eq!(worker.recv().unwrap(), (1, 10));
        assert_eq!(screen.unwrap().notice, "Loading...");
    }

    #[test]
    fn back_restores_the_grid_while_a_detail_action_is_still_running() {
        let (requests, worker) = mpsc::sync_channel(1);
        let (complete, replies) = mpsc::channel();
        let mut deck = Deck {
            requests,
            replies,
            generation: 0,
            active: None,
            queued: None,
            recent: None,
            next_badge_check: Instant::now() + BADGE_INTERVAL,
        };
        let grid = Page {
            title: "Recent apps".into(),
            keys: vec![Key { token: 10, label: "Browser".into(), icon: vec![] }],
            ..Default::default()
        };
        let detail = Page {
            title: "Browser".into(),
            detail: true,
            keys: vec![Key { token: 11, label: "Window".into(), icon: vec![] }],
            ..Default::default()
        };
        let mut screen = None;
        for (token, page) in [(deck::ENTER, &grid), (10, &detail)] {
            assert!(deck.press(&mut screen, token));
            let (generation, actual) = worker.recv().unwrap();
            assert_eq!(actual, token);
            complete.send((generation, Some(page.clone()))).unwrap();
            deck.poll(&mut screen);
        }

        assert!(deck.press(&mut screen, 11));
        let (window_generation, _) = worker.recv().unwrap();
        assert!(deck.press(&mut screen, deck::BACK));
        assert_eq!(screen.as_ref(), Some(&grid));
        complete.send((window_generation, Some(detail.clone()))).unwrap();
        deck.poll(&mut screen);
        assert_eq!(screen.as_ref(), Some(&grid));

        let (refresh, token) = worker.recv().unwrap();
        assert_eq!(token, deck::BACK);
        assert!(deck.press(&mut screen, 10));
        assert!(!deck.press(&mut screen, 10));
        complete.send((refresh, Some(grid))).unwrap();
        deck.poll(&mut screen);
        let (chosen, token) = worker.recv().unwrap();
        assert_eq!(token, 10);
        complete.send((chosen, Some(detail.clone()))).unwrap();
        deck.poll(&mut screen);
        assert_eq!(screen, Some(detail));

        assert!(deck.press(&mut screen, deck::BACK));
        let (refresh, _) = worker.recv().unwrap();
        assert!(deck.press(&mut screen, deck::EXIT));
        complete.send((refresh, Some(Page::default()))).unwrap();
        deck.poll(&mut screen);
        assert!(screen.is_none());
    }
}
