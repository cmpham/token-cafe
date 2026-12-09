//! Codex: CLI sessions and desktop app-server chats -> their open rollout JSONL files.
//! Desktop servers hold multiple chats; each root session gets its own patron.
//! Each running `codex` TUI process -> the rollout JSONL it has open
//! (or the newest thread for its cwd in ~/.codex/state_5.sqlite) -> last
//! task_started (work) vs task_complete/turn_aborted (idle). An opt-in hook
//! can mark the live turn as waiting for native permission.

use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use chrono::{DateTime, Local, NaiveDateTime, TimeZone};
use rusqlite::{Connection, OpenFlags, OptionalExtension};
use serde_json::Value;

use super::{Found, basename, process};
use crate::scene::{Kind, State, Why};
use crate::usage::codex_dir;

/// codex subcommands that are not an interactive session a human answers
const NOT_TUI: &[&str] = &[
    "exec",
    "e",
    "exec-server",
    "app-server",
    "mcp-server",
    "mcp",
    "login",
    "logout",
    "completion",
    "debug",
    "apply",
    "a",
    "cloud",
    "sandbox",
    "proto",
    "features",
    "app",
    "help",
];

/// A long turn writes megabytes after its task_started (377 KB in 11
/// minutes was seen), so no fixed tail is enough: the first look scans back
/// until a task event turns up, later looks read only what Codex appended.
const SCAN_CHUNK: u64 = 256 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Tui,
    Desktop,
}

/// Skip global option values before interpreting the subcommand. In particular,
/// desktop starts `codex -c key=value app-server`, not always `codex app-server`.
fn mode(args: &[String]) -> Option<Mode> {
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        if arg == "--" {
            return Some(Mode::Tui);
        }
        if matches!(
            arg.as_str(),
            "-c" | "--config"
                | "-m"
                | "--model"
                | "-p"
                | "--profile"
                | "-C"
                | "--cd"
                | "-s"
                | "--sandbox"
                | "-a"
                | "--ask-for-approval"
                | "-i"
                | "--image"
                | "--enable"
                | "--disable"
                | "--add-dir"
                | "--local-provider"
        ) {
            args.next()?;
            continue;
        }
        if arg.starts_with('-') {
            continue;
        }
        return match arg.as_str() {
            "app-server" => Some(Mode::Desktop),
            command if NOT_TUI.contains(&command) => None,
            _ => Some(Mode::Tui),
        };
    }
    Some(Mode::Tui)
}

struct Process {
    mode: Mode,
    pid: u32,
    cwd: String,
    rollouts: Vec<PathBuf>,
    start: f64,
}

/// Per rollout file: where reading stopped, the state found so far and the
/// session it belongs to.
#[derive(Clone)]
struct Rollout {
    path: PathBuf,
    offset: u64,
    state: State,
    since: f64,
    turn: Option<String>,
    session: String,
    cwd: String,
    started: f64,
    child: bool,
    parent: Option<String>,
    own_id: String,
}

#[derive(Default)]
pub struct Codex {
    rollouts: HashMap<PathBuf, Rollout>,
}

fn processes() -> Vec<Process> {
    let sessions = codex_dir().join("sessions");
    let mut out = Vec::new();
    for pid in process::pids() {
        let Some(exe) = process::exe(pid) else { continue };
        let exe = exe.to_string_lossy();
        if basename(exe.strip_suffix(" (deleted)").unwrap_or(&exe)) != "codex" {
            continue;
        }
        let (Some(args), Some(cwd)) = (process::args(pid), process::cwd(pid)) else { continue };
        let Some(mode) = mode(&args) else { continue };
        let mut rollouts: Vec<PathBuf> = process::open_files(pid)
            .into_iter()
            .filter(|t| {
                let b = t.file_name().map(|b| b.to_string_lossy().into_owned()).unwrap_or_default();
                t.starts_with(&sessions) && b.starts_with("rollout-") && b.ends_with(".jsonl")
            })
            .collect();
        rollouts.sort();
        rollouts.dedup();
        out.push(Process {
            mode,
            pid,
            cwd: cwd.to_string_lossy().into_owned(),
            rollouts,
            start: process::start_epoch(pid),
        });
    }
    out
}

/// Newest thread for this cwd that changed since the process started.
fn thread_for(cwd: &str, start: f64) -> Option<PathBuf> {
    let db = codex_dir().join("state_5.sqlite");
    let con =
        Connection::open_with_flags(&db, OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX).ok()?;
    con.busy_timeout(std::time::Duration::from_secs(1)).ok()?;
    con.query_row(
        "SELECT rollout_path FROM threads WHERE cwd = ? AND archived = 0 AND updated_at_ms >= ? \
         AND coalesce(thread_source, 'user') = 'user' ORDER BY updated_at_ms DESC LIMIT 1",
        (cwd, ((start - 5.0) * 1000.0) as i64),
        |r| r.get::<_, String>(0),
    )
    .optional()
    .ok()
    .flatten()
    .map(PathBuf::from)
}

fn parse_ts(s: Option<&Value>) -> Option<f64> {
    let s = s?.as_str()?;
    let secs = |t: i64, ns: u32| t as f64 + ns as f64 / 1e9;
    match DateTime::parse_from_rfc3339(s) {
        Ok(dt) => Some(secs(dt.timestamp(), dt.timestamp_subsec_nanos())),
        Err(_) => {
            let dt = Local
                .from_local_datetime(&NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%S%.f").ok()?)
                .earliest()?;
            Some(secs(dt.timestamp(), dt.timestamp_subsec_nanos()))
        }
    }
}

fn has(hay: &[u8], needle: &[u8]) -> bool {
    memchr::memmem::find(hay, needle).is_some()
}

struct TaskEvent {
    state: State,
    timestamp: Option<f64>,
    turn: Option<String>,
}

/// The task event on this line, if it is one.
fn task_event(raw: &[u8]) -> Option<TaskEvent> {
    if !has(raw, b"\"event_msg\"")
        || !(has(raw, b"task_started") || has(raw, b"task_complete") || has(raw, b"turn_aborted"))
    {
        return None;
    }
    let o: Value = serde_json::from_slice(raw).ok()?;
    let payload = o.get("payload")?;
    let state = match payload.get("type")?.as_str()? {
        "task_started" => State::Work,
        "task_complete" | "turn_aborted" => State::Idle,
        _ => return None,
    };
    Some(TaskEvent {
        state,
        timestamp: parse_ts(o.get("timestamp")),
        turn: payload.get("turn_id").and_then(Value::as_str).map(str::to_owned),
    })
}

/// -> (last task event or None, offset just past the last complete line).
fn scan_back(f: &mut File, size: u64) -> std::io::Result<(Option<TaskEvent>, u64)> {
    let start0 = size.saturating_sub(SCAN_CHUNK);
    f.seek(SeekFrom::Start(start0))?;
    let mut tail = Vec::new();
    f.read_to_end(&mut tail)?;
    let done = memchr::memrchr(b'\n', &tail).map_or(0, |nl| start0 + nl as u64 + 1);
    let (mut pos, mut carry) = (done, Vec::new());
    while pos > 0 {
        let start = pos.saturating_sub(SCAN_CHUNK);
        f.seek(SeekFrom::Start(start))?;
        let mut chunk = vec![0; (pos - start) as usize];
        f.read_exact(&mut chunk)?;
        chunk.extend_from_slice(&carry);
        // a line cut at `start` is finished with the next chunk back
        let rest = if start > 0 {
            match memchr::memchr(b'\n', &chunk) {
                Some(i) => {
                    carry = chunk[..i].to_vec();
                    &chunk[i + 1..]
                }
                None => {
                    carry = chunk.clone();
                    &chunk[chunk.len()..]
                }
            }
        } else {
            &chunk[..]
        };
        if let Some(ev) = rest.split(|&b| b == b'\n').rev().find_map(task_event) {
            return Ok((Some(ev), done));
        }
        pos = start;
    }
    Ok((None, done))
}

fn mtime(meta: &fs::Metadata) -> f64 {
    meta.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0.0, |d| d.as_secs_f64())
}

/// Match the marker written by tools/approval/codex_attention.py to an exact,
/// still-running turn. Markers left by a terminated Codex process are inert.
fn native_permission_since(dir: &Path, rollout: &Rollout) -> Option<f64> {
    if rollout.state != State::Work {
        return None;
    }
    let turn = rollout.turn.as_deref()?;
    let safe_id = |id: &str| {
        (1..=80).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    };
    if !safe_id(&rollout.session) || !safe_id(turn) {
        return None;
    }
    let marker = fs::symlink_metadata(dir.join(format!("{}.{}", rollout.session, turn))).ok()?;
    (marker.is_file() && marker.permissions().mode() & 0o077 == 0).then(|| mtime(&marker))
}

fn status(rollout: &Rollout, attention: Option<&Path>, process_start: f64) -> (State, Why, f64) {
    let waiting_since = attention.and_then(|dir| native_permission_since(dir, rollout));
    match waiting_since.filter(|&since| since >= process_start) {
        Some(since) => (State::Wait, Why::Perm, since.max(rollout.since)),
        None => (rollout.state, Why::None, rollout.since),
    }
}

impl Codex {
    fn rollout_info(&mut self, path: &Path) -> Option<Rollout> {
        let meta = fs::metadata(path).ok()?;
        let (size, mtime) = (meta.len(), mtime(&meta));
        let mut f = File::open(path).ok()?;
        match self.rollouts.get_mut(path) {
            Some(r) if size >= r.offset => {
                if size > r.offset {
                    f.seek(SeekFrom::Start(r.offset)).ok()?;
                    let mut data = vec![0; (size - r.offset) as usize];
                    f.read_exact(&mut data).ok()?;
                    // leave a half-written last line for next time
                    let end = memchr::memrchr(b'\n', &data).map_or(0, |i| i + 1);
                    for raw in data[..end].split(|&b| b == b'\n') {
                        if let Some(event) = task_event(raw) {
                            r.state = event.state;
                            r.since = event.timestamp.filter(|&t| t != 0.0).unwrap_or(mtime);
                            r.turn = event.turn;
                        }
                    }
                    r.offset += end as u64;
                }
                Some(r.clone())
            }
            _ => {
                let mut first = Vec::new();
                BufReader::new(&mut f).take(1 << 20).read_until(b'\n', &mut first).ok()?;
                let meta: Value = serde_json::from_slice(&first).ok()?;
                if meta.get("type").and_then(Value::as_str) != Some("session_meta") {
                    return None;
                }
                // a compaction or sub-agent thread carries its parent's session_id
                let session = match meta.get("payload").and_then(|p| p.get("session_id")).and_then(Value::as_str) {
                    Some(s) if !s.is_empty() => s.to_string(),
                    _ => {
                        let b = basename(path.to_str().unwrap_or(""));
                        let stem: Vec<char> = b.strip_suffix(".jsonl").unwrap_or(b).chars().collect();
                        stem[stem.len().saturating_sub(36)..].iter().collect()
                    }
                };
                let (ev, done) = scan_back(&mut f, size).ok()?;
                let r = Rollout {
                    path: path.to_owned(),
                    parent: meta
                        .pointer("/payload/source/subagent/thread_spawn/parent_thread_id")
                        .or_else(|| meta.pointer("/payload/session_id"))
                        .and_then(Value::as_str)
                        .map(str::to_owned),
                    own_id: meta.pointer("/payload/id").and_then(Value::as_str).unwrap_or(&session).to_owned(),
                    offset: done,
                    state: ev.as_ref().map_or(State::Idle, |e| e.state),
                    since: ev.as_ref().and_then(|e| e.timestamp).filter(|&t| t != 0.0).unwrap_or(mtime),
                    turn: ev.and_then(|e| e.turn),
                    cwd: meta.pointer("/payload/cwd").and_then(Value::as_str).unwrap_or("").to_owned(),
                    started: parse_ts(meta.pointer("/payload/timestamp")).unwrap_or(0.0),
                    child: meta.pointer("/payload/source/subagent").is_some()
                        || meta.pointer("/payload/thread_source").and_then(Value::as_str) == Some("subagent"),
                    session,
                };
                self.rollouts.insert(path.to_path_buf(), r.clone());
                Some(r)
            }
        }
    }

    pub fn sessions(&mut self, now: f64) -> Vec<Found> {
        let db = Connection::open_with_flags(codex_dir().join("state_5.sqlite"), OpenFlags::SQLITE_OPEN_READ_ONLY).ok();
        let attention = crate::usage::home().join(".token-cafe/codex-attention");
        let private_dir = |path: &Path| {
            fs::symlink_metadata(path).is_ok_and(|meta| meta.is_dir() && meta.permissions().mode() & 0o077 == 0)
        };
        let attention = attention
            .parent()
            .filter(|path| private_dir(path) && private_dir(&attention))
            .map(|_| attention.as_path());
        self.collect(now, processes(), db.as_ref(), attention)
    }

    fn collect(
        &mut self, now: f64, mut processes: Vec<Process>, db: Option<&Connection>, attention: Option<&Path>,
    ) -> Vec<Found> {
        // Prefer desktop titles when the same root is also held by a CLI process.
        processes.sort_by_key(|p| (p.mode == Mode::Tui, p.pid));
        let mut out: HashMap<String, Found> = HashMap::new();
        let mut used = HashSet::new();
        for p in processes {
            // No cwd fallback for servers: their cwd is the app's Resources folder,
            // and historical DB rows do not establish that a chat is loaded.
            let paths = if p.rollouts.is_empty() && p.mode == Mode::Tui {
                thread_for(&p.cwd, p.start).into_iter().collect()
            } else {
                p.rollouts
            };
            let infos: Vec<Rollout> = paths.iter().filter_map(|x| self.rollout_info(x)).collect();
            used.extend(paths);
            if p.mode == Mode::Desktop {
                for r in infos.iter().filter(|r| !r.child) {
                    // A root's task lifecycle is authoritative. Completed root turns
                    // must not be kept busy by an older, unfinished subagent log.
                    let metadata = db.and_then(|db| desktop_thread(db, &r.session));
                    if metadata.as_ref().is_some_and(|(_, _, archived)| *archived) {
                        continue;
                    }
                    let cwd = metadata.as_ref().map_or(r.cwd.as_str(), |(_, cwd, _)| cwd.as_str());
                    let name = metadata
                        .as_ref()
                        .map(|(title, _, _)| title.as_str())
                        .filter(|t| !t.is_empty())
                        .map(|title| title.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(80).collect())
                        .unwrap_or_else(|| session_name(cwd, &r.session));
                    let (state, why, since) = status(r, attention, p.start);
                    let found = Found {
                        orca: None,
                        claude_identity: None,
                        cwd: cwd.to_owned(),
                        active_subagents: Some(active_children(&infos, &r.session)),
                        id: short_id(&r.session),
                        name,
                        kind: Kind::Codex,
                        state,
                        why,
                        since,
                        started: r.started,
                        session_id: r.session.clone(),
                        project: cwd.to_owned(),
                        transcript: Some(r.path.clone()),
                        target: Some(crate::scene::SessionTarget::Codex(r.session.clone())),
                    };
                    insert_session(&mut out, &r.session, found);
                }
                continue;
            }
            // Use the root for identity, status and checkout; a child may have a
            // newer event and a different cwd, but is not the patron itself.
            let root = infos.iter().filter(|r| !r.child).max_by(|a, b| a.since.total_cmp(&b.since));
            let uuid = root.map_or_else(|| format!("{:08x}", p.pid), |r| r.session.clone());
            let (state, why, since) = root.map_or_else(
                || (State::Idle, Why::None, if p.start != 0.0 { p.start } else { now }),
                |r| status(r, attention, p.start),
            );
            let cwd = root.map(|r| r.cwd.as_str()).filter(|s| !s.is_empty()).unwrap_or(&p.cwd);
            let found = Found {
                orca: super::orca::terminal_origin(p.pid),
                claude_identity: None,
                cwd: cwd.to_owned(),
                active_subagents: Some(active_children(&infos, &uuid)),
                id: short_id(&uuid),
                name: session_name(cwd, &uuid),
                kind: Kind::Codex,
                state,
                why,
                since,
                started: p.start,
                session_id: uuid.clone(),
                target: None,
                project: p.cwd.clone(),
                transcript: infos.iter().find(|r| !r.child && r.session == uuid).map(|r| r.path.clone()),
            };
            insert_session(&mut out, &uuid, found);
        }
        self.rollouts.retain(|path, _| used.contains(path));
        out.into_values().collect()
    }
}

/// New desktop versions store the display name separately from the initial
/// prompt (`title`). Fall back for older SQLite schemas without `name`.
fn desktop_thread(db: &Connection, id: &str) -> Option<(String, String, bool)> {
    let read = |row: &rusqlite::Row<'_>| Ok((row.get(0)?, row.get(1)?, row.get(2)?));
    db.query_row("SELECT coalesce(nullif(name, ''), title), cwd, archived FROM threads WHERE id = ?", [id], read)
        .or_else(|_| db.query_row("SELECT title, cwd, archived FROM threads WHERE id = ?", [id], read))
        .ok()
}

fn short_id(uuid: &str) -> String {
    let id = uuid.replace('-', "");
    id.chars().skip(id.chars().count().saturating_sub(8)).collect()
}

fn session_name(cwd: &str, uuid: &str) -> String {
    let dir = basename(cwd);
    let id = short_id(uuid);
    let suffix: String = id.chars().skip(id.chars().count().saturating_sub(2)).collect();
    format!("{}-{suffix}", if dir.is_empty() { "codex" } else { dir })
}

fn insert_session(out: &mut HashMap<String, Found>, uuid: &str, mut found: Found) {
    match out.entry(uuid.to_owned()) {
        std::collections::hash_map::Entry::Vacant(entry) => {
            entry.insert(found);
        }
        std::collections::hash_map::Entry::Occupied(mut entry) => {
            if found.since > entry.get().since {
                if found.target.is_none() {
                    found.target = entry.get().target.clone();
                }
                entry.insert(found);
            } else if entry.get().target.is_none() {
                entry.get_mut().target = found.target;
            }
        }
    }
}

fn active_children(infos: &[Rollout], parent: &str) -> usize {
    infos
        .iter()
        .filter(|r| r.child && r.state == State::Work && r.parent.as_deref() == Some(parent))
        .map(|r| &r.own_id)
        .collect::<HashSet<_>>()
        .len()
}

#[cfg(test)]
mod tests {
    use super::super::TestDir;
    use super::*;
    use std::io::Write;

    fn args(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn cli_keeps_root_identity_when_a_modern_child_has_a_newer_event() {
        let dir = TestDir::new();
        let root = rollout(&dir.0, "root", None, "task_started");
        let child = dir.0.join("rollout-child.jsonl");
        let meta = serde_json::json!({"type":"session_meta", "payload":{
            "id":"child", "source":{"subagent":{"thread_spawn":{"parent_thread_id":"root"}}}
        }});
        fs::write(&child, format!("{meta}\n{}\n", event_line("task_started", "2026-10-12T01:02:00Z"))).unwrap();
        let mut proc = server(&[root, child]);
        proc.mode = Mode::Tui;
        let found = Codex::default().collect(1.0, vec![proc], None, None);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].id, "root");
        assert_eq!(found[0].cwd, "/projects/moon-cafe");
        assert_eq!(found[0].active_subagents, Some(1));
    }

    #[test]
    fn counts_only_observed_working_direct_children_and_deduplicates() {
        let dir = TestDir::new();
        let root = rollout(&dir.0, "root", None, "task_started");
        let child = rollout(&dir.0, "child", Some("root"), "task_started");
        let idle = rollout(&dir.0, "idle", Some("root"), "task_complete");
        let other = rollout(&dir.0, "other", Some("another-root"), "task_started");
        let modern = dir.0.join("rollout-modern.jsonl");
        let meta = serde_json::json!({"type":"session_meta", "payload":{
            "id":"modern", "source":{"subagent":{"thread_spawn":{"parent_thread_id":"root"}}}
        }});
        fs::write(&modern, format!("{meta}\n{}\n", event_line("task_started", "2026-10-12T01:01:00Z"))).unwrap();
        let mut collector = Codex::default();
        let paths = [root.clone(), child.clone(), child.clone(), idle, other, modern];
        let found = collector.collect(1.0, vec![server(&paths)], None, None);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].active_subagents, Some(2));
        let mut file = fs::OpenOptions::new().append(true).open(&child).unwrap();
        writeln!(file, "{}", event_line("task_complete", "2026-10-12T01:02:00Z")).unwrap();
        let found = collector.collect(1.0, vec![server(&paths)], None, None);
        assert_eq!(found[0].active_subagents, Some(1));
        let found = collector.collect(1.0, vec![server(&[root])], None, None);
        assert_eq!(found[0].active_subagents, Some(0));
    }

    #[test]
    fn classifies_servers_after_global_options_and_excludes_helpers() {
        assert_eq!(mode(&args(&["-c", "foo=true", "app-server", "--listen", "stdio://"])), Some(Mode::Desktop));
        assert_eq!(mode(&args(&["--config=foo=true", "app-server"])), Some(Mode::Desktop));
        for command in ["exec-server", "exec", "sandbox", "mcp-server"] {
            assert_eq!(mode(&args(&["--enable", "feature", command])), None);
        }
        assert_eq!(mode(&args(&["--cd", "/a project", "resume"])), Some(Mode::Tui));
        assert_eq!(mode(&args(&["--", "app-server"])), Some(Mode::Tui));
        assert_eq!(mode(&[]), Some(Mode::Tui));
        assert_eq!(mode(&args(&["-c"])), None);
    }

    fn rollout(dir: &Path, id: &str, parent: Option<&str>, event: &str) -> PathBuf {
        let path = dir.join(format!("rollout-{id}.jsonl"));
        let meta = serde_json::json!({"type":"session_meta", "payload": {
            "id": id, "session_id": parent.unwrap_or(id), "cwd": "/projects/moon-cafe",
            "timestamp": "2026-10-12T01:00:00Z", "thread_source": if parent.is_some() { "subagent" } else { "user" }
        }});
        fs::write(&path, format!("{meta}\n{}\n", event_line(event, "2026-10-12T01:01:00Z"))).unwrap();
        path
    }

    fn event_line(event: &str, timestamp: &str) -> String {
        serde_json::json!({"type":"event_msg", "timestamp":timestamp,"payload":{"type":event}}).to_string()
    }

    fn server(paths: &[PathBuf]) -> Process {
        Process {
            mode: Mode::Desktop,
            pid: 1,
            cwd: "/Applications/App.app/Contents/Resources".into(),
            rollouts: paths.to_vec(),
            start: 1.0,
        }
    }

    #[test]
    fn desktop_chats_are_separate_deduplicated_and_follow_their_own_lifecycle() {
        let dir = TestDir::new();
        let a = rollout(&dir.0, "root-00000001", None, "task_started");
        let b = rollout(&dir.0, "root-00000002", None, "task_complete");
        let archived = rollout(&dir.0, "root-00000003", None, "task_started");
        let child = rollout(&dir.0, "child", Some("root-00000002"), "task_started");
        let orphan = rollout(&dir.0, "orphan", Some("absent-root"), "task_started");
        let paths = vec![a.clone(), b.clone(), archived, child, orphan];
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch(
            "CREATE TABLE threads(id TEXT PRIMARY KEY, title TEXT, cwd TEXT, archived INTEGER);
            INSERT INTO threads VALUES('root-00000001','Moon Café','/projects/moon-cafe',0),
            ('root-00000002','Star Charts','/projects/star-charts',0),
            ('root-00000003','Archived','/projects/archive',1);",
        )
        .unwrap();
        let mut collector = Codex::default();
        let found = collector.collect(1.0, vec![server(&paths), server(&paths)], Some(&db), None);
        assert_eq!(found.len(), 2);
        let a_found = found.iter().find(|f| f.name == "Moon Café").unwrap();
        let b_found = found.iter().find(|f| f.name == "Star Charts").unwrap();
        assert_eq!(a_found.state, State::Work);
        assert_eq!(b_found.state, State::Idle); // stale child does not keep parent busy
        assert!(a_found.started > 0.0);
        assert_eq!(a_found.transcript.as_ref(), Some(&a));
        assert_eq!(a_found.session_id, "root-00000001");

        let mut file = fs::OpenOptions::new().append(true).open(&a).unwrap();
        writeln!(file, "{}", event_line("task_complete", "2026-10-12T01:02:00Z")).unwrap();
        let found = collector.collect(1.0, vec![server(std::slice::from_ref(&a))], Some(&db), None);
        assert_eq!(found.len(), 1); // closed logs no longer produce patrons
        assert_eq!(found[0].state, State::Idle);
        assert_eq!(collector.rollouts.len(), 1);
        assert!(collector.collect(1.0, vec![server(&[])], Some(&db), None).is_empty());
        assert!(collector.rollouts.is_empty());
    }

    #[test]
    fn native_permission_alert_only_applies_to_the_live_turn() {
        let dir = TestDir::new();
        let path = rollout(&dir.0, "root", None, "task_started");
        let marker = dir.0.join("root.turn-1");
        let write_marker = || {
            fs::write(&marker, []).unwrap();
            fs::set_permissions(&marker, fs::Permissions::from_mode(0o600)).unwrap();
        };
        let append_event = |kind: &str, turn: &str| {
            let event = serde_json::json!({"type": "event_msg", "payload": {"type": kind, "turn_id": turn}});
            writeln!(fs::OpenOptions::new().append(true).open(&path).unwrap(), "{event}").unwrap();
        };
        let mut collector = Codex::default();
        let mut read_status = |start| {
            let mut process = server(std::slice::from_ref(&path));
            process.start = start;
            let rows = collector.collect(1.0, vec![process], None, Some(&dir.0));
            (rows[0].state, rows[0].why)
        };

        write_marker();
        assert_eq!(read_status(1.0), (State::Work, Why::None)); // Older rollouts have no turn ID.
        append_event("task_started", "turn-1");
        assert_eq!(read_status(1.0), (State::Wait, Why::Perm));
        assert_eq!(read_status(mtime(&fs::metadata(&marker).unwrap()) + 1.0), (State::Work, Why::None));
        fs::remove_file(&marker).unwrap();
        assert_eq!(read_status(1.0), (State::Work, Why::None)); // Codex resumed after a native answer.
        write_marker();
        assert_eq!(read_status(1.0), (State::Wait, Why::Perm));
        append_event("turn_aborted", "turn-1");
        assert_eq!(read_status(1.0), (State::Idle, Why::None)); // No stale alert if a cleanup hook was skipped.
        append_event("task_started", "turn-2");
        assert_eq!(read_status(1.0), (State::Work, Why::None));
    }

    #[test]
    fn desktop_uses_display_name_instead_of_initial_prompt() {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch(
            "CREATE TABLE threads(id TEXT, name TEXT, title TEXT, cwd TEXT, archived INTEGER);
            INSERT INTO threads VALUES('root','Moon Café','A long initial request','/projects/moon',0);",
        )
        .unwrap();
        assert_eq!(desktop_thread(&db, "root").unwrap().0, "Moon Café");
        db.execute("UPDATE threads SET name = ''", []).unwrap();
        assert_eq!(desktop_thread(&db, "root").unwrap().0, "A long initial request");
    }

    #[test]
    fn desktop_falls_back_to_metadata_and_retries_partial_headers() {
        let dir = TestDir::new();
        let path = dir.0.join("rollout-test.jsonl");
        fs::write(&path, "{\"type\":").unwrap();
        let mut collector = Codex::default();
        assert!(collector.collect(1.0, vec![server(std::slice::from_ref(&path))], None, None).is_empty());
        let valid = rollout(&dir.0, "test", None, "task_started");
        assert_eq!(path, valid);
        let found = collector.collect(1.0, vec![server(&[valid])], None, None);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].name, "moon-cafe-st");
    }

    #[test]
    fn cli_and_desktop_same_session_appear_once_with_desktop_title() {
        let dir = TestDir::new();
        let path = rollout(&dir.0, "root", None, "task_started");
        let mut cli = server(std::slice::from_ref(&path));
        cli.mode = Mode::Tui;
        let mut collector = Codex::default();
        let found = collector.collect(1.0, vec![cli, server(&[path])], None, None);
        assert_eq!(found.len(), 1);
        assert!(found[0].target.is_some());
        assert_eq!(found[0].name, "moon-cafe-ot");
    }
}
