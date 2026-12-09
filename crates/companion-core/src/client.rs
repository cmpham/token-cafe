//! Board-local UI, optimistic gestures and verified review gating. No platform IO.
use crate::{
    authority::Intents,
    codec,
    crypto::{Error, Result},
    model::{BlobCache, Replica},
    wire::{envelope::Payload, *},
};
use alloc::{
    collections::{BTreeMap, VecDeque},
    string::{String, ToString},
    vec,
    vec::Vec,
};
use cafe_ui::{
    approval::Request as UiRequest,
    gfx::{Gfx, text_width},
    review::Review,
    scene::{self, Scene},
};

/// Also used before authentication, when the board has no client yet.
pub fn render_desktop_hint(frame: &mut [u32]) {
    frame.fill(0x181021);
    let mut g = Gfx::new(frame);
    g.rect(24, 28, 432, 212, 0x5a465e);
    g.rect(26, 30, 428, 208, 0x241b2e);
    for (text, y, scale, color) in [
        ("WAITING FOR DESKTOP", 55, 1, 0xbdb6c6),
        ("START TOKEN CAFE", 96, 2, 0xffd352),
        ("ON YOUR DESKTOP", 122, 2, 0xf7f3ef),
        ("KEEP THE APP OPEN WITH BLUETOOTH ON.", 172, 1, 0xf7f3ef),
        ("THIS BOARD WILL CONNECT AUTOMATICALLY.", 193, 1, 0xbdb6c6),
    ] {
        g.text(text, (480 - text_width(text, scale)) / 2, y, color, scale, None);
    }
}
/// Keep the last synchronized frame through a brief reconnect, including the
/// new client's authentication/snapshot phase. This owns display policy only;
/// disconnected clients still reject input and approval actions immediately.
#[derive(Default)]
pub struct ReconnectDisplay {
    last_ready: Option<u64>,
}
impl ReconnectDisplay {
    pub fn render(&mut self, client: Option<&mut Client>, frame: &mut [u32], now: u64) {
        if let Some(client) = client.filter(|c| c.connected && c.replica.ready) {
            client.render(frame, now);
            self.last_ready = Some(now);
        } else if self.last_ready.is_none_or(|at| now.saturating_sub(at) >= 15_000) {
            render_desktop_hint(frame);
            self.last_ready = None;
        }
    }
}

/// Physical display inactivity timeout; heartbeats do not restart it.
pub const DISPLAY_IDLE_MS: u64 = 60 * 60 * 1000;

#[derive(Clone, Debug, PartialEq)]
pub struct Receipt {
    pub authority: Vec<u8>,
    pub session: String,
    pub request: String,
    pub digest: Vec<u8>,
    pub decision: i32,
}
#[derive(Clone, Debug, PartialEq)]
enum Target {
    Deck(u32),
    Controller(cafe_ui::controller::Hit),
    Patron(String),
    Body(String),
    ViewRequest(String),
    NextWaiting(String),
    Rail(bool),
    Back,
    Desktop(String),
    Decision(i32, Vec<u8>),
    Choice(u8, Vec<u8>),
    Dismiss,
    None,
}
struct Contact {
    target: Target,
    x: i32,
    y: i32,
    down: u64,
    cancelled: bool,
    armed: bool,
}
pub struct Client {
    pub replica: Replica,
    pub blobs: BlobCache,
    icons: crate::deck::Icons,
    fetching_icon: Option<Vec<u8>>,
    missing_icons: Vec<Vec<u8>>,
    pub scene: Scene,
    pub intents: Intents,
    pub connection: Vec<u8>,
    pub authority: Vec<u8>,
    pub device: String,
    pub connected: bool,
    outgoing: VecDeque<Envelope>,
    next_action: u64,
    hello: bool,
    can_decide: bool,
    fetching: Option<Vec<u8>>,
    fetching_meta: Option<(String, BlobRef, bool)>,
    shown_task: Option<(String, BlobRef, u64)>,
    refresh_at: Option<u64>,
    unavailable: Option<Vec<u8>>,
    last_tick: u64,
    last_heartbeat: u64,
    host_keypad_activity: Option<u64>,
    // Display time only; all input and approval deadlines remain monotonic.
    local_clock: Option<(u32, u64)>,
    contact: Option<Contact>,
    approval_button_down: bool,
    approval_button_contact: Option<(Target, u64)>,
    last_tap: Option<(Target, u64, i32, i32)>,
    last_touch: u64,
    voice_action: Option<u64>,
    controller_navigation: Option<u64>,
    keyboard_notice: Option<(&'static str, u64)>,
    attention_identities: BTreeMap<String, Vec<u8>>,
    attention_awake_until: u64,
    attention_acknowledged: bool,
    rendered_identity: Vec<u8>,
    review_identity: Vec<u8>,
    displayed_at: Option<u64>,
    local_review: bool,
    pub sleeping: bool,
    wake_contact: bool,
    pub receipts: Vec<Receipt>,
    receipt_wait: Option<u64>,
}
impl Client {
    pub fn new(device: String, connection: Vec<u8>, injection: bool, now: u64) -> Self {
        let mut c = Self {
            replica: Replica::default(),
            blobs: BlobCache::default(),
            icons: Default::default(),
            fetching_icon: None,
            missing_icons: Vec::new(),
            scene: Scene::new(),
            intents: Intents::default(),
            connection,
            authority: Vec::new(),
            device,
            outgoing: VecDeque::new(),
            next_action: 1,
            hello: false,
            can_decide: false,
            connected: true,
            fetching: None,
            fetching_meta: None,
            shown_task: None,
            refresh_at: None,
            unavailable: None,
            last_tick: now,
            last_heartbeat: now,
            host_keypad_activity: None,
            local_clock: None,
            contact: None,
            approval_button_down: false,
            approval_button_contact: None,
            last_tap: None,
            last_touch: now,
            voice_action: None,
            controller_navigation: None,
            keyboard_notice: None,
            attention_identities: BTreeMap::new(),
            attention_awake_until: 0,
            attention_acknowledged: false,
            rendered_identity: Vec::new(),
            review_identity: Vec::new(),
            displayed_at: None,
            local_review: false,
            sleeping: false,
            wake_contact: false,
            receipts: vec![],
            receipt_wait: None,
        };
        c.emit(Payload::Hello(Hello {
            device_id: c.device.clone(),
            minor: 0,
            asset_digest: cafe_ui::ASSET_DIGEST.to_vec(),
            max_envelope_bytes: 4096,
            max_blob_bytes: 32768,
            capabilities: vec![1, 2, 3, 4, 5, 6],
            required_capabilities: vec![1, 2, 6],
            input_injection_enabled: injection,
        }))
        .unwrap();
        c
    }
    fn emit(&mut self, p: Payload) -> Result<()> {
        if self.outgoing.len() >= 32 {
            return Err(Error::Limit);
        }
        let e = Envelope {
            major: 2,
            connection_epoch: self.connection.clone(),
            authority_epoch: self.authority.clone(),
            payload: Some(p),
        };
        codec::encode(&e)?;
        self.outgoing.push_back(e);
        Ok(())
    }
    pub fn outgoing(&mut self) -> Option<Envelope> {
        self.outgoing.pop_front()
    }
    pub fn disconnect(&mut self) {
        self.voice_action = None;
        self.keyboard_notice = None;
        self.approval_button_contact = None;
        self.connected = false;
        self.sleeping = false;
        self.replica.disconnect();
        self.intents.clear();
        self.outgoing.clear();
        self.contact = None;
        self.last_tap = None;
        self.can_decide = false;
        self.displayed_at = None;
        self.local_review = false;
        if let Some(r) = &mut self.scene.review {
            r.actionable = false;
            r.status = "DISCONNECTED - CHECK DESKTOP".into();
        }
    }
    pub fn receive(&mut self, e: Envelope, raw: &[u8], now: u64) -> Result<()> {
        let result = self.receive_inner(e, raw, now);
        if result.is_err() {
            self.disconnect();
        }
        result
    }
    fn receive_inner(&mut self, e: Envelope, raw: &[u8], now: u64) -> Result<()> {
        if !self.connected || e.connection_epoch != self.connection {
            return Err(Error::Sequence);
        }
        if let Some(Payload::HelloAck(a)) = &e.payload {
            if self.hello
                || a.minor != 0
                || a.asset_digest != cafe_ui::ASSET_DIGEST
                || a.heartbeat_ms != 1000
                || a.session_limit != 64
                || a.blob_limit != 32768
                || a.max_envelope_bytes != 4096
                || !a.required_capabilities.iter().all(|v| [1, 2, 3, 4, 5, 6].contains(v))
                || ![1, 2, 6].iter().all(|v| a.capabilities.contains(v))
                || e.authority_epoch.len() != 16
            {
                return Err(Error::Invalid);
            }
            self.sync_clock(a.local_time_ms, now)?;
            self.authority = e.authority_epoch;
            self.hello = true;
            self.can_decide = a.capabilities.contains(&3) || a.capabilities.contains(&4);
            self.emit(Payload::Resync(Resync { applied_revision: 0, reason: 1 }))?;
            return Ok(());
        }
        if !self.hello || e.authority_epoch != self.authority {
            return Err(Error::Sequence);
        }
        match e.payload.ok_or(Error::Invalid)? {
            Payload::SnapshotBegin(b) => self.replica.begin(&b, raw, now)?,
            Payload::SnapshotPart(p) => self.replica.part(&p, raw, now)?,
            Payload::SnapshotCommit(c) => {
                self.replica.commit(&c, now)?;
                self.emit(Payload::Applied(Applied { revision: self.replica.model.revision }))?;
                self.sync(now)?;
            }
            Payload::Delta(d) => match self.replica.delta(&d) {
                Ok(true) => {
                    self.emit(Payload::Applied(Applied { revision: self.replica.model.revision }))?;
                    self.sync(now)?;
                }
                Ok(false) => (),
                Err(_) => {
                    self.replica.resync();
                    self.intents.clear();
                    self.displayed_at = None;
                    self.emit(Payload::Resync(Resync { applied_revision: self.replica.model.revision, reason: 3 }))?;
                }
            },
            Payload::DeckIcon(icon) => {
                if self.fetching_icon.as_ref() != Some(&icon.sha256) {
                    return Err(Error::Sequence);
                }
                self.fetching_icon = None;
                if icon.pixels.is_empty() {
                    self.missing_icons.push(icon.sha256);
                } else {
                    if icon.pixels.len() != cafe_ui::deck::ICON_BYTES
                        || crate::crypto::hash(&icon.pixels).as_slice() != icon.sha256
                    {
                        return Err(Error::Invalid);
                    }
                    self.icons.put(icon.sha256, icon.pixels);
                }
                self.sync(now)?;
            }
            Payload::BlobChunk(b) => {
                if self.fetching.as_ref() != Some(&b.sha256) {
                    return Err(Error::Sequence);
                }
                if self.fetching_meta.as_ref().is_none_or(|(_, r, _)| r.byte_length != b.total_length) {
                    return Err(Error::Invalid);
                }
                if self.blobs.receive(&b)? {
                    if let Some((id, reference, true)) = self.fetching_meta.take() {
                        self.shown_task = Some((id, reference, now));
                    }
                    self.fetching = None;
                    self.sync(now)?;
                }
            }
            Payload::BlobUnavailable(b) => {
                if self.fetching.as_ref() != Some(&b.sha256) {
                    return Err(Error::Sequence);
                }
                self.unavailable = Some(b.sha256);
                self.fetching = None;
                self.blobs.cancel();
                self.sync(now)?;
            }
            Payload::ActionResult(r) => {
                if !(1..=4).contains(&r.status) || !(0..=12).contains(&r.reason) || !self.intents.result(r) {
                    return Err(Error::Limit);
                }
                if self.controller_navigation == Some(r.action_id) && r.status != 2 {
                    self.controller_navigation = None;
                    self.scene
                        .controller
                        .set_notice(if r.status == 1 { "OPEN REQUESTED" } else { "COULD NOT OPEN - RETRY" }.into());
                }
                if self.voice_action == Some(r.action_id) && r.status != 2 {
                    self.voice_action = None;
                    self.keyboard_notice =
                        Some((if r.status == 1 { "VOICE REQUESTED" } else { "CHECK VOICE APP" }, now + 6000));
                }
                self.sync(now)?;
            }
            Payload::Heartbeat(h) => {
                self.sync_clock(h.local_time_ms, now)?;
                if let Some(sequence) = h.keypad_activity {
                    if self.host_keypad_activity.is_some_and(|old| old != sequence) {
                        self.input_activity(now);
                    }
                    self.host_keypad_activity = Some(sequence);
                }
            }
            Payload::Error(_) => return Err(Error::Invalid),
            _ => return Err(Error::Sequence),
        }
        Ok(())
    }
    fn issue(&mut self, mut a: Action, now: u64) -> Result<()> {
        if !self.connected || !self.replica.ready {
            return Err(Error::Sequence);
        }
        a.id = self.next_action;
        a.observed_revision = self.replica.model.revision;
        if self.intents.len() >= 32 || self.outgoing.len() >= 32 {
            return Err(Error::Limit);
        }
        self.next_action = self.next_action.checked_add(1).ok_or(Error::Limit)?;
        self.emit(Payload::Action(a.clone()))?;
        self.intents.push(a);
        self.sync(now)
    }
    pub fn view(&self) -> View {
        self.intents.projected(&self.replica.model)
    }
    fn text(&self, b: Option<&BlobRef>) -> String {
        b.and_then(|b| self.blobs.peek(&b.sha256))
            .and_then(|v| core::str::from_utf8(v).ok())
            .unwrap_or("LOADING...")
            .to_string()
    }
    fn sync(&mut self, now: u64) -> Result<()> {
        if !self.replica.ready {
            return Ok(());
        }
        self.intents.reconcile(self.replica.model.revision);
        let v = self.view();
        self.scene.patrons = cafe_ui::patrons::Patrons::from_ids(&v.patron_ids).ok_or(Error::Invalid)?;
        let m = &self.replica.model;
        let sessions: Vec<_> = m
            .sessions
            .values()
            .map(|s| scene::Session {
                id: s.id.clone(),
                name: if s.display_name.is_empty() { s.title.clone() } else { s.display_name.clone() },
                kind: if s.provider == 1 { scene::Kind::Claude } else { scene::Kind::Codex },
                state: match s.status {
                    1 => scene::State::Work,
                    3 => scene::State::Wait,
                    _ => scene::State::Idle,
                },
                why: match s.waiting_reason {
                    1 => scene::Why::Perm,
                    2 | 3 => scene::Why::Ask,
                    _ => scene::Why::None,
                },
                pose: scene::ForcedPose::Auto,
                age_s: (s.state_age_ms / 1000).min(u32::MAX as u64) as u32,
                branch: s.branch.clone(),
                active_subagents: s.active_subagents.map(|n| n as usize),
            })
            .collect();
        let seats: Vec<_> = m.sessions.values().map(|s| (s.id.clone(), s.seat as usize)).collect();
        self.scene.set_authoritative_sessions(&sessions, &seats);
        self.scene.controller.unread = m.sessions.values().filter(|s| s.unread_output).map(|s| s.id.clone()).collect();
        if self.scene.controller.details != v.controller_details {
            self.scene.controller.detail_age = 0;
        }
        self.scene.controller.details = v.controller_details;
        self.scene.controller.status_order = v.controller_status_order;
        self.scene.deck = v.deck.as_ref().map(|p| self.icons.render_page(p));
        self.scene.controller.enabled = v.controller_mode;
        self.scene.controller.filter = v.controller_filter;
        self.scene.controller.available = m.sessions.values().map(|s| (s.id.clone(), s.navigation_available)).collect();
        self.scene.controller.disconnected =
            m.sessions.values().filter(|s| s.status == 4).map(|s| s.id.clone()).collect();
        for s in m.sessions.values() {
            self.scene.set_appearance(&s.id, s.appearance_seed);
        }
        // Only the selected patron's footer can display body text. The verified
        // blob cache retains other bodies; do not clone and lay them out for all
        // 64 sessions on every synchronization.
        let details = m
            .sessions
            .get(&v.selected_session_id)
            .into_iter()
            .map(|s| scene::SessionDetail {
                unread: None,
                output: None,
                id: s.id.clone(),
                target: None,
                task: {
                    let current = s.approval.as_ref().and_then(|r| r.body_blob.as_ref()).or(s.task_blob.as_ref());
                    let fallback = self
                        .shown_task
                        .as_ref()
                        .filter(|(id, _, _)| id == &s.id && s.id == v.selected_session_id && s.approval.is_none())
                        .map(|(_, b, _)| b);
                    self.text(current.filter(|b| self.blobs.peek(&b.sha256).is_some()).or(fallback).or(current))
                },
            })
            .collect();
        self.scene.set_details(details);
        let requests = m
            .sessions
            .values()
            .filter_map(|session| {
                let request = session.approval.as_ref().filter(|r| r.state == 1)?;
                Some(UiRequest {
                    choices: request.allowed_decisions.iter().filter(|d| **d >= 3).count() as u8,
                    id: request.id.clone(),
                    session: session.id.clone(),
                    title: request.title.clone(),
                    tool_name: request.tool_name.clone(),
                    text: if session.id == v.selected_session_id {
                        self.text(request.body_blob.as_ref())
                    } else {
                        request.title.clone()
                    },
                })
            })
            .collect();
        self.scene.set_requests(requests);
        let identities: BTreeMap<_, _> = m
            .sessions
            .values()
            .filter_map(|session| {
                let pending = session.approval.as_ref().filter(|r| r.state == 1);
                if session.status != 3 && pending.is_none() {
                    return None;
                }
                let mut key = vec![session.waiting_reason as u8];
                if let Some(request) = pending {
                    key.extend_from_slice(request.id.as_bytes());
                    key.push(0);
                    key.extend_from_slice(&request.digest);
                }
                Some((session.id.clone(), key))
            })
            .collect();
        let mut new_attention = false;
        for (id, key) in &identities {
            if self.attention_identities.get(id) != Some(key) {
                self.scene.notify_attention(id);
                new_attention = true;
            }
        }
        self.attention_identities = identities;
        if new_attention {
            self.attention_acknowledged = false;
            self.attention_awake_until = now.saturating_add(60_000);
            self.sleeping = false;
            self.approval_button_contact = None;
            // A wake or new request cannot reuse an in-flight gesture or armed review.
            self.wake_contact |= self.contact.is_some();
            self.contact = None;
            self.last_tap = None;
            self.displayed_at = None;
            self.rendered_identity.clear();
        }
        self.scene.set_usage_text(m.usage.tokens_display.clone(), m.usage.cost_display.clone());
        // A pending optimistic selection may name a session a delta has since removed.
        if m.sessions.contains_key(&v.selected_session_id) {
            self.scene.focus_patron(v.selected_session_id.clone());
        } else {
            self.scene.clear_selection();
        }
        if self.scene.controller.enabled && self.scene.selected_id().is_none() {
            self.scene.controller_preselect();
        }
        self.scene.set_task_anchor(v.task_anchor as usize);
        let wanted = if v.page == 2 {
            v.review_blob.clone()
        } else {
            m.sessions
                .get(&v.selected_session_id)
                .and_then(|s| s.approval.as_ref().and_then(|r| r.body_blob.clone()).or(s.task_blob.clone()))
        };
        self.blobs.pin(if v.page == 2 {
            wanted.as_ref().map(|b| b.sha256.as_slice())
        } else {
            self.shown_task
                .as_ref()
                .filter(|(id, _, _)| id == &v.selected_session_id)
                .map(|(_, b, _)| b.sha256.as_slice())
        });
        if v.page == 2 {
            let s = m.sessions.get(&v.selected_session_id).ok_or(Error::Invalid)?;
            let r = if v.review_kind == 1 { s.approval.as_ref() } else { None };
            let request = UiRequest {
                choices: r.map_or(0, |r| r.allowed_decisions.iter().filter(|d| **d >= 3).count() as u8),
                id: r.map_or_else(String::new, |r| r.id.clone()),
                session: s.id.clone(),
                title: r.map_or_else(|| s.title.clone(), |r| r.title.clone()),
                tool_name: r.map_or_else(String::new, |r| r.tool_name.clone()),
                text: self.text(wanted.as_ref()),
            };
            let verified = wanted.as_ref().is_some_and(|b| self.blobs.peek(&b.sha256).is_some());
            let mut identity = vec![];
            identity.extend_from_slice(s.id.as_bytes());
            identity.push(0);
            identity.extend_from_slice(&wanted.as_ref().map_or_else(Vec::new, |b| b.sha256.clone()));
            if let Some(r) = r {
                identity.extend_from_slice(&r.digest);
                identity.push(r.state as u8);
            }
            if identity != self.review_identity {
                self.approval_button_contact = None;
                self.review_identity = identity;
                self.displayed_at = None;
                self.rendered_identity.clear();
                self.contact = None;
            }
            let mut review = self
                .scene
                .review
                .take()
                .filter(|old| old.request() == &request)
                .unwrap_or_else(|| Review::new(request, false));
            review.allow_approve = r.is_some_and(|r| r.allowed_decisions.contains(&1));
            review.allow_deny = r.is_some_and(|r| r.allowed_decisions.contains(&2));
            let receipt = r.is_some_and(|r| self.receipts.iter().any(|x| x.request == r.id && x.digest == r.digest));
            let eligible = verified
                && self.can_decide
                && r.is_some_and(|r| r.state == 1 && r.desktop_only_reason.is_empty())
                && Review::identity_fits(review.request())
                && !receipt;
            review.actionable = eligible && self.receipts.len() < 8;
            review.dismiss_pending = (receipt || self.receipts.len() >= 8)
                && self.receipt_wait.is_none_or(|t| now.saturating_sub(t) >= 5000);
            review.dismiss_all = self.receipts.len() >= 8;
            review.status = if !verified {
                if self.unavailable == wanted.as_ref().map(|b| b.sha256.clone()) {
                    "TEXT UNAVAILABLE - OPEN DESKTOP"
                } else {
                    "LOADING VERIFIED TEXT..."
                }
                .into()
            } else if receipt {
                "DECISION SAVED - CHECK DESKTOP".into()
            } else if let Some(r) = r {
                match r.state {
                    2 => "SENDING DECISION...",
                    3 => "DECISION SENT",
                    5 => "REQUEST EXPIRED",
                    6 => Review::resolved_status(r.delivered_decision),
                    7 => "DELIVERY FAILED",
                    8 => "OUTCOME UNKNOWN - CHECK DESKTOP",
                    _ => {
                        if !eligible {
                            "CONTINUE ON DESKTOP"
                        } else if !self.local_review {
                            "TAP TEXT TO ENABLE OPTIONS"
                        } else if !self.armed(now) {
                            "PREPARING APPROVAL CONTROLS..."
                        } else {
                            ""
                        }
                    }
                }
                .into()
            } else {
                "DETAILS - CONTINUE ON DESKTOP".into()
            };
            review.set_anchor(v.review_anchor as usize);
            self.scene.review = Some(review);
        } else {
            self.scene.review = None;
            if !self.review_identity.is_empty() {
                self.approval_button_contact = None;
            }
            self.review_identity.clear();
            self.rendered_identity.clear();
            self.displayed_at = None;
            self.local_review = false;
        }
        self.missing_icons.retain(|id| v.deck.as_ref().is_some_and(|p| p.keys.iter().any(|k| &k.icon == id)));
        if self.fetching_icon.is_none()
            && let Some(key) = v.deck.as_ref().and_then(|p| {
                p.keys.iter().find(|k| {
                    !k.icon.is_empty() && self.icons.get(&k.icon).is_none() && !self.missing_icons.contains(&k.icon)
                })
            })
        {
            self.fetching_icon = Some(key.icon.clone());
            self.emit(Payload::DeckIconGet(BlobGet { sha256: key.icon.clone() }))?;
        }
        if self.fetching.is_none()
            && let Some(b) =
                wanted.filter(|b| self.blobs.peek(&b.sha256).is_none() && self.unavailable.as_ref() != Some(&b.sha256))
        {
            let task = v.page == 1
                && self.replica.model.sessions.get(&v.selected_session_id).is_some_and(|s| s.approval.is_none());
            if task
                && let Some((id, _, at)) = &self.shown_task
                && id == &v.selected_session_id
                && now.saturating_sub(*at) < 5000
            {
                self.refresh_at = Some(*at + 5000);
                return Ok(());
            }
            self.fetching_meta = Some((v.selected_session_id.clone(), b.clone(), task));
            self.fetching = Some(b.sha256.clone());
            self.emit(Payload::BlobGet(BlobGet { sha256: b.sha256 }))?;
        }
        Ok(())
    }
    pub fn reconcile_receipts(&mut self, persist: &mut impl FnMut(&[Receipt]) -> bool) {
        if !self.connected || !self.replica.ready {
            return;
        }
        let settled = |receipt: &Receipt| {
            self.replica.model.sessions.values().any(|s| {
                s.approval.as_ref().is_some_and(|r| {
                    r.id == receipt.request && r.digest == receipt.digest && matches!(r.state, 3 | 5 | 6 | 7)
                })
            })
        };
        // This is called every engine tick. Pending receipts usually do not
        // change; allocate a replacement only when there is something to retire.
        if !self.receipts.iter().any(settled) {
            return;
        }
        let remaining: Vec<_> = self.receipts.iter().filter(|r| !settled(r)).cloned().collect();
        if remaining.len() != self.receipts.len() && persist(&remaining) {
            self.receipts = remaining;
        }
    }
    pub fn tick(&mut self, now: u64) -> Result<()> {
        if self.keyboard_notice.is_some_and(|(_, until)| now >= until) {
            self.keyboard_notice = None;
        }
        if self.refresh_at.is_some_and(|at| now >= at) {
            self.refresh_at = None;
            self.sync(now)?;
        }
        let dt = now.saturating_sub(self.last_tick).min(100) as u32;
        self.last_tick = now;
        self.scene.tick(dt);
        if self.connected {
            self.replica.check_timeout(now)?;
            if now.saturating_sub(self.last_heartbeat) >= 1000 && self.hello {
                self.emit(Payload::Heartbeat(Heartbeat {
                    applied_revision: self.replica.model.revision,
                    monotonic_ms: now,
                    local_time_ms: None,
                    keypad_activity: None,
                }))?;
                self.last_heartbeat = now;
            }
        }
        if self.contact.is_none()
            && now >= self.attention_awake_until
            && now.saturating_sub(self.last_touch) >= DISPLAY_IDLE_MS
        {
            self.sleeping = true;
        }
        if self.receipt_wait.is_some_and(|t| now.saturating_sub(t) >= 5000) {
            self.receipt_wait = None;
            self.sync(now)?;
        }
        // Re-evaluate arming without replacing scene state every frame.
        if self.armed(now)
            && let Some(r) = &mut self.scene.review
            && r.actionable
            && r.status == "PREPARING APPROVAL CONTROLS..."
        {
            r.status.clear();
        }
        Ok(())
    }
    fn sync_clock(&mut self, local_ms: Option<u32>, now: u64) -> Result<()> {
        if let Some(local_ms) = local_ms {
            if local_ms >= 86_400_000 {
                return Err(Error::Invalid);
            }
            self.local_clock = Some((local_ms, now));
        }
        Ok(())
    }
    /// Host-local display time, advanced with elapsed board time between samples.
    /// An older host without clock samples displays midnight rather than uptime.
    pub fn local_time(&self, now: u64) -> chrono::NaiveTime {
        let ms =
            self.local_clock.map_or(0, |(ms, at)| (u64::from(ms) + now.saturating_sub(at) % 86_400_000) % 86_400_000);
        chrono::NaiveTime::from_num_seconds_from_midnight_opt((ms / 1000) as u32, (ms % 1000) as u32 * 1_000_000)
            .unwrap()
    }
    pub fn render(&mut self, frame: &mut [u32], now: u64) {
        if !self.connected || !self.replica.ready {
            render_desktop_hint(frame);
            return;
        }
        self.scene.render(frame, self.local_time(now));
        self.feedback(|x, y| frame[y as usize * 480 + x as usize] = 0xffd95f);
    }
    /// Paint only the pressed marker over an already presented frame. This can
    /// bypass a full scene redraw and never arms a decision or changes state.
    pub fn feedback(&self, mut pixel: impl FnMut(i32, i32)) -> bool {
        if let Some(c) = &self.contact
            && !c.cancelled
            && !matches!(c.target, Target::None)
        {
            for (sx, sy) in [(-1, -1), (1, -1), (-1, 1), (1, 1)] {
                for n in 0..5 {
                    for (x, y) in [(c.x + sx * 10, c.y + sy * (10 - n)), (c.x + sx * (10 - n), c.y + sy * 10)] {
                        if (0..480).contains(&x) && (0..272).contains(&y) {
                            pixel(x, y);
                        }
                    }
                }
            }
            return true;
        }
        false
    }
    /// Platform calls only after the panel finishes presenting this exact render.
    pub fn presented(&mut self, now: u64) {
        if self.scene.review.as_ref().is_some_and(|r| r.actionable) && self.rendered_identity != self.review_identity {
            self.rendered_identity = self.review_identity.clone();
            self.displayed_at = Some(now);
        }
    }
    pub fn armed(&self, now: u64) -> bool {
        self.connected
            && self.replica.ready
            && self.local_review
            && !self.sleeping
            && self.contact.is_none()
            && self.displayed_at.is_some_and(|t| now.saturating_sub(t) >= 500)
            && now.saturating_sub(self.last_touch) >= 500
            && self.rendered_identity == self.review_identity
    }
    fn target(&self, x: i32, y: i32) -> Target {
        if !(0..480).contains(&x) || !(0..272).contains(&y) {
            return Target::None;
        }
        if let Some(page) = &self.scene.deck {
            return page.hit(x, y).map_or(Target::None, Target::Deck);
        }
        if self.scene.controller.enabled {
            let hit = self.scene.controller_hit(x, y);
            return if hit == cafe_ui::controller::Hit::None { Target::None } else { Target::Controller(hit) };
        }
        if let Some(r) = &self.scene.review {
            if y < 48 {
                return if x < 120 {
                    Target::Back
                } else if x >= 360 {
                    Target::Desktop(r.request().session.clone())
                } else {
                    Target::None
                };
            }
            if let Some(n) = r.choice_at(x, y) {
                return Target::Choice(n, self.review_identity.clone());
            }
            if y >= 220 && r.dismiss_pending && (12..432).contains(&x) {
                return Target::Dismiss;
            }
            if y >= 220 {
                return if r.actionable && r.status.is_empty() {
                    if r.request().choices > 0 {
                        if (168..432).contains(&x) {
                            r.selected_choice.map_or(Target::None, |n| {
                                Target::Decision(3 + i32::from(n), self.review_identity.clone())
                            })
                        } else {
                            Target::None
                        }
                    } else if (12..156).contains(&x) && r.allow_deny {
                        Target::Decision(2, self.review_identity.clone())
                    } else if (168..432).contains(&x) && r.allow_approve {
                        Target::Decision(1, self.review_identity.clone())
                    } else {
                        Target::None
                    }
                } else {
                    Target::None
                };
            }
            if x >= 436 {
                return Target::Rail(y >= 142);
            }
            return Target::Body(r.request().session.clone());
        }
        if y >= cafe_ui::assets::WIN_Y {
            if let Some(id) = self.scene.attention_id() {
                if x >= 436 {
                    return self.scene.next_attention_id().map_or(Target::None, |id| Target::NextWaiting(id.into()));
                }
                if y >= cafe_ui::assets::WIN_Y + 38 && (50..190).contains(&x) {
                    return Target::ViewRequest(id.into());
                }
                return Target::Body(id.into());
            }
            if x >= 436 {
                return Target::Rail(y >= (cafe_ui::assets::WIN_Y + 272) / 2);
            }
            return self.scene.selected_id().map_or(Target::None, |s| Target::Body(s.into()));
        }
        self.scene.visible_patron_at(x, y).map_or(Target::None, |s| Target::Patron(s.into()))
    }
    fn needs_attention(&self, s: &Session) -> bool {
        match &s.approval {
            Some(r) => r.state == 1 && !self.receipts.iter().any(|x| x.request == r.id && x.digest == r.digest),
            None => s.status == 3,
        }
    }
    fn button_can_approve(&self, s: &Session) -> bool {
        self.can_decide
            && s.approval.as_ref().is_some_and(|r| {
                r.state == 1
                    && r.desktop_only_reason.is_empty()
                    && r.allowed_decisions.contains(&1)
                    && !r.allowed_decisions.iter().any(|d| *d >= 3)
            })
    }
    /// Attention indicator includes questions and requests that require desktop input.
    pub fn approval_waiting(&self) -> bool {
        self.connected
            && self.replica.ready
            && !self.attention_acknowledged
            && self.replica.model.sessions.values().any(|s| self.needs_attention(s))
    }
    fn approval_button_target(&self, now: u64, releasing: bool) -> Target {
        if self.scene.deck.is_some() {
            return Target::None;
        }
        if !self.connected || !self.replica.ready || self.sleeping || self.contact.is_some() {
            return Target::None;
        }
        if let Some(review) = &self.scene.review {
            let session = self.replica.model.sessions.get(&review.request().session);
            if let Some(s) = session
                && self.needs_attention(s)
                && !self.button_can_approve(s)
            {
                return if s.navigation_available { Target::Desktop(s.id.clone()) } else { Target::None };
            }
            let request = session.and_then(|s| s.approval.as_ref());
            if request.is_none_or(|r| matches!(r.state, 3 | 5 | 6 | 7 | 8)) {
                return Target::Back;
            }
            if !self.local_review {
                return Target::Body(review.request().session.clone());
            }
            if (self.armed(now) || (releasing && self.local_review && self.rendered_identity == self.review_identity))
                && self.receipts.len() < 8
            {
                let target = if releasing && review.actionable && review.allow_approve && review.request().choices == 0
                {
                    Target::Decision(1, self.review_identity.clone())
                } else {
                    self.target(250, 240)
                };
                if matches!(target, Target::Decision(1, _)) {
                    return target;
                }
            }
            return Target::None;
        }
        // Prefer the visible waiting session. Questions and desktop-only actions
        // go straight to the app; board approvals retain the separate review step.
        let eligible = |id: &str| self.replica.model.sessions.get(id).is_some_and(|s| self.needs_attention(s));
        let id = self
            .scene
            .attention_id()
            .filter(|id| eligible(id))
            .or_else(|| self.replica.model.sessions.keys().find(|id| eligible(id)).map(String::as_str));
        id.map_or(Target::None, |id| {
            let s = &self.replica.model.sessions[id];
            if !self.button_can_approve(s) && s.navigation_available {
                Target::Desktop(id.into())
            } else {
                Target::ViewRequest(id.into())
            }
        })
    }

    /// Each debounced click advances one step: open, locally enable, or approve once.
    /// Capture the step on press so one click can never both open and approve.
    pub fn approval_button(
        &mut self,
        pressed: bool,
        now: u64,
        persist: &mut impl FnMut(&[Receipt]) -> bool,
    ) -> Result<()> {
        if pressed == self.approval_button_down {
            return Ok(());
        }
        self.approval_button_down = pressed;
        if pressed {
            let target = self.approval_button_target(now, false);
            self.approval_button_contact = if target != Target::None { Some((target, now)) } else { None };
            self.sleeping = false;
            self.last_touch = now;
            self.last_tap = None;
        } else {
            let contact = self.approval_button_contact.take();
            if let Some((target, down)) = contact {
                let current = self.approval_button_target(now, true);
                if now.saturating_sub(down) <= 800 && target == current {
                    self.activate(target, true, false, now, persist)?;
                }
            }
            self.last_touch = now;
        }
        Ok(())
    }
    fn submit_decision(&mut self, decision: i32, now: u64, persist: &mut impl FnMut(&[Receipt]) -> bool) -> Result<()> {
        let v = self.view();
        let Some(s) = self.replica.model.sessions.get(&v.selected_session_id) else { return Ok(()) };
        let r = s.approval.as_ref().ok_or(Error::Invalid)?;
        let a = Action {
            kind: 7,
            session_id: s.id.clone(),
            request_id: r.id.clone(),
            request_digest: r.digest.clone(),
            displayed_body_sha256: r.body_blob.as_ref().unwrap().sha256.clone(),
            decision,
            ..Default::default()
        };
        let receipt = Receipt {
            authority: self.authority.clone(),
            session: s.id.clone(),
            request: r.id.clone(),
            digest: r.digest.clone(),
            decision,
        };
        if self.intents.len() >= 32 || self.outgoing.len() >= 32 {
            return Err(Error::Limit);
        }
        let mut next = self.receipts.clone();
        next.push(receipt);
        if persist(&next) {
            self.receipts = next;
            self.receipt_wait = Some(now);
            self.issue(a, now)?;
        } else if let Some(r) = &mut self.scene.review {
            r.status = "STORAGE ERROR - OPEN DESKTOP".into();
            r.actionable = false;
        }
        Ok(())
    }
    /// Wake on authenticated remote input and cancel any interrupted local gesture.
    /// The activity generation prevents repeated heartbeats from extending idle time.
    pub fn input_activity(&mut self, now: u64) {
        self.approval_button_contact = None;
        self.contact = None;
        self.last_tap = None;
        self.last_touch = now;
        self.wake_contact = false;
        self.sleeping = false;
    }

    /// Four ASCII rows for the 128x32 keypad OLED. Mode comes from the same
    /// selected view; READ describes the page, not a different knob-turn action.
    pub fn controller_mode(&self) -> bool {
        self.view().controller_mode
    }
    fn controller_select(&mut self, id: String, open: bool, now: u64) -> Result<()> {
        self.scene.controller.notice.clear();
        self.scene.focus_patron(id.clone());
        if self.view().controller_details {
            let v = self.view();
            self.issue(
                Action {
                    kind: 13,
                    anchor: Some(4 + v.controller_filter + u32::from(v.controller_status_order) * 16),
                    ..Default::default()
                },
                now,
            )?;
        }
        self.issue(Action { kind: 1, session_id: id.clone(), ..Default::default() }, now)?;
        if open {
            if self.scene.controller_available(&id) {
                self.controller_navigation = Some(self.next_action);
                self.issue(Action { kind: 6, session_id: id, ..Default::default() }, now)?;
                self.scene.controller.set_notice("OPENING SESSION".into());
                self.keyboard_notice = Some(("OPEN REQUESTED", now + 5000));
            } else {
                self.keyboard_notice = Some(("DETAILS ONLY", now + 5000));
            }
        }
        Ok(())
    }
    fn controller_input(&mut self, hit: cafe_ui::controller::Hit, now: u64) -> Result<()> {
        use cafe_ui::controller::Hit;
        self.scene.controller.notice.clear();
        match hit {
            Hit::Sort => {
                let v = self.view();
                self.issue(
                    Action {
                        kind: 13,
                        anchor: Some(4 + v.controller_filter + u32::from(!v.controller_status_order) * 16),
                        ..Default::default()
                    },
                    now,
                )?;
            }
            Hit::Mode | Hit::Filter(_) => {
                let v = self.view();
                let (enabled, filter) = match hit {
                    Hit::Mode => (!v.controller_mode, v.controller_filter),
                    Hit::Filter(f) => (true, f),
                    _ => unreachable!(),
                };
                self.issue(
                    Action {
                        kind: 13,
                        anchor: Some(u32::from(enabled) * 4 + filter + u32::from(v.controller_status_order) * 16),
                        ..Default::default()
                    },
                    now,
                )?;
            }
            Hit::Session(id) => return self.controller_select(id, true, now),
            Hit::Page(forward) => {
                self.scene.controller_page(forward);
                if let Some(id) = self.scene.selected_id() {
                    return self.controller_select(id.into(), false, now);
                }
            }
            Hit::Details => {
                let v = self.view();
                self.issue(
                    Action {
                        kind: 13,
                        anchor: Some(
                            4 + v.controller_filter
                                + u32::from(!v.controller_details) * 8
                                + u32::from(v.controller_status_order) * 16,
                        ),
                        ..Default::default()
                    },
                    now,
                )?;
            }
            Hit::None => (),
        }
        Ok(())
    }
    pub fn keyboard_display(&self) -> [[u8; 16]; 4] {
        fn row(s: &str) -> [u8; 16] {
            let mut out = [b' '; 16];
            for (slot, ch) in out.iter_mut().zip(s.chars()) {
                *slot = if ch.is_ascii_graphic() || ch == ' ' { ch as u8 } else { b'?' };
            }
            out
        }
        if !self.connected || !self.replica.ready {
            return [row("CAFE OFFLINE"), row("START TOKEN CAFE"), row("ON YOUR MAC"), row("")];
        }
        let v = self.view();
        let mut sessions: Vec<_> = self.replica.model.sessions.values().filter(|s| s.seat < 8).collect();
        sessions.sort_by(|a, b| (a.seat, &a.id).cmp(&(b.seat, &b.id)));
        let position = sessions.iter().position(|s| s.id == v.selected_session_id);
        let reading = v.page == 2;
        let mode = if reading { "READ" } else { "BROWSE" };
        let header = alloc::format!("{} {}/{}", mode, position.map_or(0, |i| i + 1), sessions.len());
        let Some(s) = self.replica.model.sessions.get(&v.selected_session_id) else {
            return [row(&header), row("SELECT AN AGENT"), row(""), row("TURN TO BROWSE")];
        };
        let name = if s.display_name.is_empty() { &s.title } else { &s.display_name };
        let status = match s.status {
            1 => "WORKING",
            2 => "IDLE",
            3 => "NEEDS INPUT",
            _ => "DISCONNECTED",
        };
        let hint = if v.page == 2 {
            if !s.navigation_available { "NO DESKTOP LINK" } else { "TURN>AGT PUSH>PC" }
        } else {
            "TURN>AGT PUSH>RD"
        };
        [row(&header), row(name), row(status), row(self.keyboard_notice.map_or(hint, |(text, _)| text))]
    }

    /// Physical keypad commands. No command can create an approval decision.
    /// 1/2 Scroll up/down, 3 Theme, 4 Select, 5 Toggle apps, 6 Native voice,
    /// 7 Claude, 8 Codex, 9 Select, 10/11 Previous/next agent.
    pub fn keyboard(&mut self, command: u8, now: u64) -> Result<()> {
        if !(1..=11).contains(&command) {
            return Ok(());
        }
        self.approval_button_contact = None;
        self.attention_acknowledged = true;
        self.contact = None;
        self.last_tap = None;
        self.last_touch = now;
        self.wake_contact = false;
        self.sleeping = false;
        if !self.connected || !self.replica.ready {
            return Ok(());
        }
        let v = self.view();
        if v.deck.is_some() && !matches!(command, 6..=8) {
            return Ok(());
        }
        if v.controller_mode && !matches!(command, 6..=8) {
            use cafe_ui::controller::Hit;
            match command {
                1 | 2 | 10 | 11 => {
                    if let Some(id) = self.scene.controller_move(matches!(command, 2 | 11), matches!(command, 1 | 2)) {
                        return self.controller_select(id, matches!(command, 1 | 2), now);
                    }
                    self.keyboard_notice = Some(("NO DESKTOP TARGET", now + 5000));
                    self.scene.controller.set_notice("NO DESKTOP TARGET".into());
                }
                3 => return self.controller_input(Hit::Details, now),
                5 => return self.controller_input(Hit::Filter((v.controller_filter + 1) % 4), now),
                4 | 9 => {
                    if let Some(id) = self.scene.selected_id() {
                        return self.controller_select(id.into(), true, now);
                    }
                }
                _ => (),
            }
            return Ok(());
        }
        match command {
            1 | 2 => self.keyboard_scroll(command == 2, now),
            3 => self.issue(Action { kind: 10, ..Default::default() }, now),
            5 => self.issue(Action { kind: 11, ..Default::default() }, now),
            7 | 8 => self.issue(Action { kind: if command == 7 { 8 } else { 9 }, ..Default::default() }, now),
            6 => {
                let id = self.next_action;
                self.issue(Action { kind: 12, ..Default::default() }, now)?;
                self.voice_action = Some(id);
                self.keyboard_notice = Some(("STARTING VOICE", now + 15000));
                Ok(())
            }
            4 | 9 => {
                if self.replica.model.sessions.get(&v.selected_session_id).is_some_and(|s| s.navigation_available) {
                    self.issue(
                        Action { kind: 6, session_id: v.selected_session_id.clone(), ..Default::default() },
                        now,
                    )?;
                }
                // Navigation closes the old review; reopen details in the same
                // ordered action stream so one press does both operations.
                self.keyboard_review(v.selected_session_id, now)?;
                Ok(())
            }
            10 | 11 => {
                let mut sessions: Vec<_> = self.replica.model.sessions.values().filter(|s| s.seat < 8).collect();
                sessions.sort_by(|a, b| (a.seat, &a.id).cmp(&(b.seat, &b.id)));
                if sessions.is_empty() {
                    return Ok(());
                }
                let forward = command == 11;
                let index = sessions
                    .iter()
                    .position(|s| s.id == v.selected_session_id)
                    .map(|i| if forward { (i + 1) % sessions.len() } else { (i + sessions.len() - 1) % sessions.len() })
                    .unwrap_or(if forward { 0 } else { sessions.len() - 1 });
                let id = sessions[index].id.clone();
                self.scene.acknowledge_attention(&id);
                self.issue(Action { kind: 1, session_id: id, ..Default::default() }, now)
            }
            _ => Ok(()),
        }
    }
    fn keyboard_scroll(&mut self, forward: bool, now: u64) -> Result<()> {
        let v = self.view();
        if v.page == 2 {
            if let Some(r) = &mut self.scene.review {
                let before = r.anchor();
                r.page(forward);
                let anchor = r.anchor();
                if before != anchor
                    && let Some(blob) = v.review_blob
                {
                    self.issue(
                        Action {
                            kind: 5,
                            session_id: v.selected_session_id,
                            request_id: v.review_request_id,
                            blob_id: blob.sha256,
                            anchor: Some(anchor as u32),
                            ..Default::default()
                        },
                        now,
                    )?;
                }
            }
        } else {
            let before = self.scene.task_anchor();
            self.scene.page_task(forward);
            let anchor = self.scene.task_anchor();
            if before != anchor
                && let Some(blob) =
                    self.replica.model.sessions.get(&v.selected_session_id).and_then(|s| s.task_blob.as_ref())
            {
                self.issue(
                    Action {
                        kind: 4,
                        session_id: v.selected_session_id,
                        blob_id: blob.sha256.clone(),
                        anchor: Some(anchor as u32),
                        ..Default::default()
                    },
                    now,
                )?;
            }
        }
        Ok(())
    }
    fn keyboard_review(&mut self, id: String, now: u64) -> Result<()> {
        let Some(s) = self.replica.model.sessions.get(&id) else { return Ok(()) };
        let (kind, request, blob) = if let Some(r) = &s.approval {
            (1, r.id.clone(), r.body_blob.clone())
        } else if s.unlinked_review_blob.is_some() {
            (3, String::new(), s.unlinked_review_blob.clone())
        } else {
            (2, String::new(), s.task_blob.clone())
        };
        if let Some(blob) = blob {
            self.scene.acknowledge_attention(&id);
            self.issue(
                Action {
                    kind: 2,
                    session_id: id,
                    request_id: request,
                    blob_id: blob.sha256,
                    review_kind: kind,
                    ..Default::default()
                },
                now,
            )?;
            self.local_review = true;
            self.displayed_at = None;
            self.rendered_identity.clear();
            self.sync(now)?;
        }
        Ok(())
    }

    /// Raw contact samples: pressed=1, released=0, cancelled/multiple=2.
    pub fn touch(
        &mut self,
        pressed: u8,
        x: i32,
        y: i32,
        now: u64,
        persist: &mut impl FnMut(&[Receipt]) -> bool,
    ) -> Result<()> {
        // Any simultaneous screen gesture cancels a physical-button approval.
        self.approval_button_contact = None;
        if pressed == 2 {
            self.contact = None;
            self.last_tap = None;
            self.last_touch = now;
            return Ok(());
        }
        let was_armed = self.armed(now);
        self.last_touch = now;
        if self.sleeping {
            self.sleeping = false;
            self.wake_contact = true;
            self.contact = None;
            self.last_tap = None;
        }
        if self.wake_contact {
            if pressed == 0 {
                self.wake_contact = false;
            }
            return Ok(());
        }
        if !self.connected || !self.replica.ready {
            return Ok(());
        }
        if pressed == 1 {
            if let Some(c) = &mut self.contact {
                if (x - c.x).abs() > 12 || (y - c.y).abs() > 12 {
                    c.cancelled = true;
                }
                return Ok(());
            }
            self.contact =
                Some(Contact { target: self.target(x, y), x, y, down: now, cancelled: false, armed: was_armed });
            return Ok(());
        }
        let Some(c) = self.contact.take() else { return Ok(()) };
        // A deliberate downward edge swipe enters the deck from either overview.
        if self.scene.deck.is_none()
            && self.scene.review.is_none()
            && c.y <= 20
            && y - c.y >= 55
            && (x - c.x).abs() < 45
            && now.saturating_sub(c.down) <= 900
        {
            self.last_tap = None;
            return self.activate(Target::Deck(cafe_ui::deck::ENTER), false, false, now, persist);
        }
        if c.cancelled
            || now.saturating_sub(c.down) > 800
            || (x - c.x).abs() > 12
            || (y - c.y).abs() > 12
            || c.target != self.target(x, y)
        {
            self.last_tap = None;
            return Ok(());
        }
        let double = self.last_tap.as_ref().is_some_and(|(t, time, px, py)| {
            *t == c.target && now.saturating_sub(*time) <= 450 && (x - px).abs() <= 20 && (y - py).abs() <= 20
        });
        self.last_tap = if double { None } else { Some((c.target.clone(), now, x, y)) };
        self.activate(c.target, c.armed, double, now, persist)
    }
    fn activate(
        &mut self,
        target: Target,
        armed: bool,
        double: bool,
        now: u64,
        persist: &mut impl FnMut(&[Receipt]) -> bool,
    ) -> Result<()> {
        // The external LED asks for the user's attention, rather than indicating
        // unresolved work. A completed click acknowledges the current alert batch.
        // A newly observed waiting identity rearms it in sync(); model refreshes
        // and repeated clicks on the same unresolved item do not.
        if target != Target::None {
            self.attention_acknowledged = true;
        }
        let view_request = matches!(target, Target::ViewRequest(_));
        match target {
            Target::Deck(key) => {
                self.issue(Action { kind: 14, anchor: Some(key), ..Default::default() }, now)?;
            }
            Target::Controller(hit) => {
                self.controller_input(hit, now)?;
            }
            Target::Patron(id) => {
                self.scene.acknowledge_attention(&id);
                if double {
                    self.issue(Action { kind: 6, session_id: id, ..Default::default() }, now)?;
                } else {
                    let selected = self.view().selected_session_id;
                    self.issue(
                        Action {
                            kind: 1,
                            session_id: if selected == id { String::new() } else { id },
                            ..Default::default()
                        },
                        now,
                    )?;
                }
            }
            Target::NextWaiting(id) => {
                self.scene.acknowledge_attention(&id);
                self.issue(Action { kind: 1, session_id: id, ..Default::default() }, now)?;
            }
            Target::Body(id) | Target::ViewRequest(id) => {
                self.scene.acknowledge_attention(&id);
                let open = double || view_request;
                if self.view().page == 2 {
                    if double {
                        self.issue(Action { kind: 6, session_id: id, ..Default::default() }, now)?;
                    } else {
                        self.local_review = true;
                        self.displayed_at = None;
                        self.rendered_identity.clear();
                        self.sync(now)?;
                    }
                } else if open {
                    let Some(s) = self.replica.model.sessions.get(&id) else { return Ok(()) };
                    let (kind, request, b) = if let Some(r) = &s.approval {
                        (1, r.id.clone(), r.body_blob.clone())
                    } else if s.unlinked_review_blob.is_some() {
                        (3, String::new(), s.unlinked_review_blob.clone())
                    } else {
                        (2, String::new(), s.task_blob.clone())
                    };
                    if let Some(b) = b {
                        self.issue(
                            Action {
                                kind: 2,
                                session_id: id,
                                request_id: request,
                                blob_id: b.sha256,
                                review_kind: kind,
                                ..Default::default()
                            },
                            now,
                        )?;
                        self.local_review = true;
                        self.sync(now)?;
                    }
                } else if self.view().selected_session_id != id {
                    self.issue(Action { kind: 1, session_id: id, ..Default::default() }, now)?;
                }
            }
            Target::Back => {
                self.issue(Action { kind: 3, ..Default::default() }, now)?;
            }
            Target::Desktop(id) => {
                self.issue(Action { kind: 6, session_id: id, ..Default::default() }, now)?;
            }
            Target::Rail(forward) => {
                let v = self.view();
                if v.page == 2 {
                    if let Some(r) = &mut self.scene.review {
                        r.page(forward);
                        let anchor = r.anchor();
                        self.issue(
                            Action {
                                kind: 5,
                                session_id: v.selected_session_id,
                                request_id: v.review_request_id,
                                blob_id: v.review_blob.unwrap().sha256,
                                anchor: Some(anchor as u32),
                                ..Default::default()
                            },
                            now,
                        )?;
                    }
                } else {
                    self.scene.page_task(forward);
                    let anchor = self.scene.task_anchor();
                    if let Some(b) =
                        self.replica.model.sessions.get(&v.selected_session_id).and_then(|s| s.task_blob.as_ref())
                    {
                        self.issue(
                            Action {
                                kind: 4,
                                session_id: v.selected_session_id,
                                blob_id: b.sha256.clone(),
                                anchor: Some(anchor as u32),
                                ..Default::default()
                            },
                            now,
                        )?;
                    }
                }
            }
            Target::Dismiss => {
                let current = self.scene.review.as_ref().map(|r| r.request().id.clone()).unwrap_or_default();
                let next = if self.receipts.len() >= 8 {
                    Vec::new()
                } else {
                    self.receipts.iter().filter(|r| r.request != current).cloned().collect()
                };
                if persist(&next) {
                    self.receipts = next;
                    self.displayed_at = None;
                    self.rendered_identity.clear();
                    self.last_tap = None;
                    self.sync(now)?;
                }
            }
            Target::Choice(n, identity) => {
                if identity == self.review_identity {
                    if let Some(r) = &mut self.scene.review {
                        r.selected_choice = Some(n);
                    }
                    self.displayed_at = None;
                    self.rendered_identity.clear();
                    self.last_tap = None;
                }
            }
            Target::Decision(decision, identity) => {
                if armed && identity == self.review_identity && self.receipts.len() < 8 {
                    self.submit_decision(decision, now, persist)?;
                }
            }
            Target::None => (),
        }
        Ok(())
    }
}
