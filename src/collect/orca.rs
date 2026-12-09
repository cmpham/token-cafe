//! Orca's local worktree inventory adds structured chats and terminal status.
use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use serde::Deserialize;

use super::{Found, process};
use crate::scene::{Kind, State, Why};

const POLL: Duration = Duration::from_secs(3);
const STALE: Duration = Duration::from_secs(10);
const TIMEOUT: Duration = Duration::from_secs(1);
const MAX_OUTPUT: u64 = 8 * 1024 * 1024;

#[derive(Deserialize)]
struct Inventory {
    ok: bool,
    result: Option<InventoryResult>,
}

#[derive(Deserialize)]
struct InventoryResult {
    worktrees: Vec<Workspace>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Workspace {
    environment: Option<Environment>,
    #[serde(default)]
    is_archived: bool,
    display_name: Option<String>,
    path: Option<String>,
    #[serde(default)]
    agents: Vec<Agent>,
}

#[derive(Deserialize)]
struct Environment {
    id: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Agent {
    address: Option<String>,
    agent_type: Option<String>,
    parent_pane_key: Option<String>,
    #[serde(default)]
    has_live_pty: bool,
    state: Option<String>,
    agent_wait: Option<AgentWait>,
    state_started_at: Option<f64>,
    updated_at: Option<f64>,
    conversation_name: Option<String>,
    display_name: Option<String>,
}

#[derive(Deserialize)]
struct AgentWait {
    reason: Option<String>,
    since: Option<f64>,
}

#[derive(Clone)]
pub(super) struct Origin {
    pub address: String,
    pub reported: bool,
}

impl Origin {
    pub fn surface(&self) -> &'static str {
        if self.address.starts_with("term_") { "terminal" } else { "chat" }
    }
}

pub(super) fn terminal_origin(pid: u32) -> Option<Origin> {
    let (_, address) = process::environment(pid, &["ORCA_TERMINAL_HANDLE"]).into_iter().next()?;
    let id = address.strip_prefix("term_")?;
    valid_id(id).then_some(Origin { address, reported: false })
}

fn valid_id(id: &str) -> bool {
    (1..=80).contains(&id.len()) && id.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
}

#[derive(Default)]
pub(super) struct Orca {
    attempted: Option<Instant>,
    snapshot: Option<(Instant, Vec<Found>)>,
}

impl Orca {
    pub fn merge(&mut self, local: &mut Vec<Found>, now: f64) {
        if self.attempted.is_none_or(|at| at.elapsed() >= POLL) {
            self.attempted = Some(Instant::now());
            if let Some(mut rows) = read_inventory().and_then(|json| parse_inventory(&json, now)) {
                if let Some((_, previous)) = &self.snapshot {
                    let starts: HashMap<_, _> = previous.iter().map(|row| (&row.session_id, row.started)).collect();
                    for row in &mut rows {
                        if let Some(&started) = starts.get(&row.session_id) {
                            row.started = started;
                        }
                    }
                }
                self.snapshot = Some((Instant::now(), rows));
            }
        }
        if let Some((at, rows)) = &self.snapshot
            && at.elapsed() < STALE
        {
            merge_sessions(local, rows);
        }
    }
}

fn executable() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("ORCA_CLI_COMMAND").map(PathBuf::from).filter(|p| p.is_absolute()) {
        return Some(path);
    }
    if cfg!(target_os = "macos") {
        return ["/usr/local/bin/orca", "/Applications/Orca.app/Contents/Resources/bin/orca"]
            .into_iter()
            .map(Path::new)
            .find(|p| p.is_file())
            .map(Path::to_owned);
    }
    // On Linux, bare `orca` can be the GNOME screen reader.
    Some(PathBuf::from("orca-ide"))
}

fn read_inventory() -> Option<Vec<u8>> {
    let mut child = Command::new(executable()?)
        .args(["worktree", "ps", "--environment", "local", "--agent-wait", "--limit", "500", "--json"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()
        .ok()?;
    let output = child.stdout.take().expect("piped stdout");
    let (send, receive) = mpsc::channel();
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let read = output.take(MAX_OUTPUT + 1).read_to_end(&mut bytes);
        let _ = send.send(read.ok().filter(|&n| n as u64 <= MAX_OUTPUT).map(|_| bytes));
    });
    let deadline = Instant::now() + TIMEOUT;
    let result = receive.recv_timeout(TIMEOUT).ok().flatten();
    if let Some(bytes) = result {
        while Instant::now() < deadline {
            match child.try_wait() {
                Ok(Some(status)) => return status.success().then_some(bytes),
                Ok(None) => std::thread::sleep(Duration::from_millis(5)),
                Err(_) => break,
            }
        }
    }
    let _ = child.kill();
    let _ = child.wait();
    None
}

fn parse_inventory(json: &[u8], now: f64) -> Option<Vec<Found>> {
    // Decode metadata only. Orca's clipped terminal previews can contain an
    // unpaired UTF-16 surrogate, and we never display preview text.
    let inventory: Inventory = serde_json::from_slice(json).ok()?;
    if !inventory.ok {
        return None;
    }
    let mut ids = HashSet::new();
    let mut found = Vec::new();
    for workspace in inventory.result?.worktrees {
        if workspace.environment.as_ref().is_none_or(|env| env.id != "local") || workspace.is_archived {
            continue;
        }
        for agent in &workspace.agents {
            if let Some(row) = session(&workspace, agent, now)
                && ids.insert(row.session_id.clone())
            {
                found.push(row);
            }
        }
    }
    Some(found)
}

fn session(workspace: &Workspace, agent: &Agent, now: f64) -> Option<Found> {
    if agent.parent_pane_key.as_ref().is_some_and(|key| !key.is_empty()) {
        return None;
    }
    let kind = match agent.agent_type.as_deref()? {
        "claude" => Kind::Claude,
        "codex" => Kind::Codex,
        _ => return None,
    };
    let address = agent.address.as_deref()?;
    let id = if let Some(id) = address.strip_prefix("orca_session_id:") {
        id
    } else if agent.has_live_pty {
        address.strip_prefix("term_")?
    } else {
        return None;
    };
    if !valid_id(id) {
        return None;
    }
    let (state, why) = match agent.state.as_deref()? {
        "working" | "busy" => (State::Work, Why::None),
        "done" | "idle" => (State::Idle, Why::None),
        "waiting" | "blocked" => {
            let approval = matches!(
                agent.agent_wait.as_ref().and_then(|wait| wait.reason.as_deref()),
                Some("agent-approval-prompt" | "agent-hooks-review-prompt" | "agent-cwd-prompt")
            );
            (State::Wait, if approval { Why::Perm } else { Why::Ask })
        }
        _ => return None,
    };
    let since = agent
        .agent_wait.as_ref()
        .filter(|_| state == State::Wait)
        .and_then(|wait| wait.since)
        .or(agent.state_started_at)
        .or(agent.updated_at)
        .map_or(now, |ms| (ms / 1000.0).clamp(0.0, now));
    let name = [agent.conversation_name.as_deref(), agent.display_name.as_deref(), workspace.display_name.as_deref()]
        .into_iter()
        .flatten()
        .find(|name| !name.trim().is_empty())
        .unwrap_or("Orca")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(80)
        .collect();
    let cwd = workspace.path.as_deref().filter(|p| Path::new(p).is_absolute()).unwrap_or("").to_owned();
    let session_id = format!("orca:{address}");
    Some(Found {
        id: session_id.clone(),
        name,
        kind,
        state,
        why,
        since,
        started: since,
        session_id,
        project: cwd.clone(),
        cwd,
        transcript: None,
        target: None,
        active_subagents: None,
        claude_identity: None,
        orca: Some(Origin { address: address.into(), reported: true }),
    })
}

fn merge_sessions(local: &mut Vec<Found>, rows: &[Found]) {
    for row in rows {
        let Some(origin) = &row.orca else { continue };
        let existing = local.iter_mut().find(|candidate| {
            candidate.kind == row.kind && candidate.orca.as_ref().is_some_and(|o| o.address == origin.address)
        });
        if let Some(existing) = existing {
            if existing.state != State::Wait && (row.state == State::Wait || row.since >= existing.since) {
                existing.state = row.state;
                existing.why = row.why;
                existing.since = row.since;
                existing.orca = Some(origin.clone());
            }
        } else {
            local.push(row.clone());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn tracks_open_local_chats_and_live_terminal_panes_once() {
        let chat = json!({"address":"orca_session_id:chat", "agentType":"claude", "state":"done"});
        let inventory = json!({"ok":true,"result":{"worktrees":[
            {"environment":{"id":"local"}, "displayName":"Moon", "path":"/moon", "agents":[
                &chat, &chat,
                {"address":"term_live", "agentType":"codex", "state":"waiting", "hasLivePty":true,
                 "agentWait":{"reason":"agent-hooks-review-prompt"}, "stateStartedAt":42000},
                {"address":"term_sleeping", "agentType":"codex", "state":"done", "hasLivePty":false},
                {"address":"term_child", "agentType":"codex", "state":"working", "hasLivePty":true,
                 "parentPaneKey":"parent"},
                {"address":"orca_session_id:unknown", "agentType":"codex", "state":"unknown"}
            ]},
            {"environment":{"id":"ssh:host"}, "agents":[
                {"address":"orca_session_id:remote", "agentType":"claude", "state":"done"}
            ]},
            {"environment":{"id":"local"}, "isArchived":true, "agents":[
                {"address":"orca_session_id:archived", "agentType":"codex", "state":"working"}
            ]}
        ]}});
        let wire = inventory.to_string().replace("\"environment\":", r#""preview":"\ud800","environment":"#);
        let rows = parse_inventory(wire.as_bytes(), 60.0).unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!((rows[0].name.as_str(), rows[0].state), ("Moon", State::Idle));
        assert_eq!((rows[1].state, rows[1].why, rows[1].since), (State::Wait, Why::Perm, 42.0));
        assert!(parse_inventory(br#"{"ok":false}"#, 60.0).is_none());

        let mut native = rows[1].clone();
        native.session_id = "provider-session".into();
        native.state = State::Work;
        native.why = Why::None;
        native.orca.as_mut().unwrap().reported = false;
        let mut local = vec![native];
        merge_sessions(&mut local, &rows);
        assert_eq!(local.len(), 2);
        assert_eq!(local[0].session_id, "provider-session");
        assert_eq!(local[0].state, State::Wait);
        assert!(local[0].orca.as_ref().unwrap().reported);
    }
}
