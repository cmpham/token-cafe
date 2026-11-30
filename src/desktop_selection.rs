//! Read-only local view of the selection in one running café window.
use std::fs::{self, DirBuilder, Permissions};
use std::io::{self, Write};
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::os::unix::net::UnixListener;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};
use token_cafe::scene::{Kind, Scene, State};

fn timestamp() -> u128 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_micros()
}

pub struct DesktopSelection {
    path: PathBuf,
    listener: UnixListener,
    instance: String,
    generation: u64,
    previous: Option<String>,
    last_focus: u64,
}

impl DesktopSelection {
    pub fn start() -> io::Result<Self> {
        let dir = token_cafe::usage::home().join(".token-cafe");
        DirBuilder::new().recursive(true).mode(0o700).create(&dir)?;
        let meta = fs::symlink_metadata(&dir)?;
        if !meta.is_dir() || meta.permissions().mode() & 0o077 != 0 {
            return Err(io::Error::other("Desktop selection needs a private .token-cafe directory"));
        }
        let instance = format!("{}-{}", std::process::id(), timestamp());
        let path = dir.join(format!("desktop-{instance}.sock"));
        let listener = UnixListener::bind(&path)?;
        fs::set_permissions(&path, Permissions::from_mode(0o600))?;
        listener.set_nonblocking(true)?;
        Ok(Self { path, listener, instance, generation: 0, previous: None, last_focus: 0 })
    }

    pub fn focused(&mut self) {
        self.last_focus = timestamp() as u64;
    }

    pub fn publish(&mut self, scene: &Scene) {
        let id = scene.review.as_ref().map(|r| r.request().session.as_str()).or_else(|| scene.selected_id());
        if self.previous.as_deref() != id {
            self.generation += 1;
            self.previous = id.map(str::to_owned);
        }
        // Serve a small, complete record from the UI thread, after the scene has synchronized.
        for _ in 0..8 {
            let Ok((mut client, _)) = self.listener.accept() else { break };
            if client.set_nonblocking(true).is_err() { continue; }
            let selected = id.and_then(|id| scene.sessions().iter().find(|s| s.id == id)).map(|s| {
                let provider = if s.kind == Kind::Codex { "codex" } else { "claude" };
                serde_json::json!({
                    "id": s.id, "provider": provider, "title": s.name.chars().take(96).collect::<String>(),
                    "state": match s.state { State::Work => "Working", State::Idle => "Idle", State::Wait => "Needs you" }
                })
            });
            let record = serde_json::json!({"instance": self.instance, "generation": self.generation,
                                            "focus": self.last_focus, "selected": selected});
            let _ = writeln!(client, "{record}");
        }
    }
}

impl Drop for DesktopSelection {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}
