//! Token Café in a desktop window. A thread reads this machine's Claude Code
//! and Codex sessions every second, another re-counts this month's tokens
//! every minute, and the window animates the café at 30 fps.
//!
//! Usage:
//!   token-cafe              the live café
//!   token-cafe --demo       a fixed list that shows every pose
//!   token-cafe --print      print the sessions and this month's usage, and exit
//!   token-cafe --scale N    start at N times 480x272 (default 1 on macOS, 3 elsewhere)
//!   token-cafe --always-on-top  keep the café above other windows
//! Keys: 1-6 window size, f / F11 fullscreen, Esc leave fullscreen/clear selection, Tab next session, Left/Right select patron, Up/Down task page, t toggle always on top, q quit.

mod app;
mod stream_deck;
mod desktop_selection;

use std::sync::mpsc::{Sender, channel};
use std::thread;
use std::time::Duration;

use token_cafe::collect::Collector;
use token_cafe::scene::{ForcedPose, Kind, Session, SessionDetail, State, Usage, UsageRow, Why};
use token_cafe::usage::{Counter, human};

const POLL: Duration = Duration::from_secs(1); // how often the sessions are read
const USAGE_EVERY: Duration = Duration::from_secs(60); // how often this month's tokens are re-counted

/// What the feeder threads hand the window.
pub enum Update {
    Sessions(Vec<Session>),
    Details(Vec<SessionDetail>),
    Usage(Usage),
    UsageRows(Vec<UsageRow>),
    UsageAccounts(Vec<UsageRow>),
}

fn log(msg: &str) {
    println!("{} {msg}", chrono::Local::now().format("%H:%M:%S"));
}

/// "name=wait/perm"
fn describe(s: &Session) -> String {
    let state = match s.state {
        State::Work => "work",
        State::Idle => "idle",
        State::Wait => "wait",
    };
    let why = match s.why {
        Why::None => "",
        Why::Perm => "/perm",
        Why::Ask => "/ask",
    };
    format!("{}={state}{why}", s.name)
}

fn sessions_feed(tx: Sender<Update>) {
    let mut collector = Collector::new();
    let mut last = None;
    loop {
        let (list, details) = collector.sessions_with_details();
        let seen: Vec<String> = list.iter().map(|s| format!("{}:{}", s.id, describe(s))).collect();
        if last.as_ref() != Some(&seen) {
            let names: Vec<String> = list.iter().map(describe).collect();
            log(&format!("sessions: {}", if names.is_empty() { "none".into() } else { names.join(", ") }));
            last = Some(seen);
        }
        if tx.send(Update::Sessions(list)).is_err() || tx.send(Update::Details(details)).is_err() {
            return;
        }
        thread::sleep(POLL);
    }
}

/// A changed transcript is re-read whole, which takes a moment for a long
/// session, so this runs apart from the session poll.
fn usage_feed(tx: Sender<Update>) {
    let mut counter = Counter::new();
    let mut first = true;
    loop {
        let report = counter.month_report();
        let u = report.total;
        if first {
            log(&format!("this month: {} tokens, ${:.2}", human(u.tokens), u.usd));
            first = false;
        }
        if tx.send(Update::UsageAccounts(report.account_display_rows())).is_err()
            || tx.send(Update::UsageRows(report.display_rows())).is_err()
            || tx.send(Update::Usage(Usage { tokens: u.tokens as f64, usd: u.usd })).is_err()
        {
            return;
        }
        thread::sleep(USAGE_EVERY);
    }
}

fn demo_feed(tx: Sender<Update>) {
    let s = |id: &str, name: &str, kind: Kind, state: State, why: Why, pose: ForcedPose| Session {
        id: id.into(),
        name: name.into(),
        kind,
        state,
        why,
        pose,
        age_s: 0,
        branch: Some("feature/moon-cafe".into()),
        active_subagents: Some(2),
    };
    use {ForcedPose as P, Kind::*, State::*};
    let list = vec![
        s("b07e11a2", "api-server", Claude, Work, Why::None, P::Auto),
        s("24eb1748", "checkout-flow-1c", Claude, Wait, Why::Perm, P::Auto),
        s("516264dc", "docs-8a", Claude, Work, Why::None, P::Think),
        s("1a342e2a", "migrate-34", Claude, Idle, Why::None, P::Sleep),
        s("c0dex9f1", "infra", Codex, Wait, Why::Ask, P::Auto),
        s("01a10a65", "web-app", Codex, Idle, Why::None, P::Sip),
        s("9a7c33d0", "billing", Codex, Idle, Why::None, P::Stretch),
        s("01a11478", "ml-pipeline-6e", Codex, Work, Why::None, P::Auto),
    ];
    let tasks = [
        "Implement request tracing and verify the API handles retries without duplicate operations.",
        "Review the checkout permissions before continuing with the deployment.",
        "Update docs.",
        "Migrate stored settings while keeping existing preferences intact.",
        "Choose which infrastructure region should host the preview environment.",
        "", // Missing transcript fixture.
        "Verify invoice rounding across supported currencies.",
        "Train the evaluation pipeline and compare the results with the previous baseline.",
    ];
    let details = list
        .iter()
        .zip(tasks)
        .map(|(s, task)| SessionDetail {
            unread: None,
            output: None,
            target: None,
            id: s.id.clone(),
            task: task.into(),
        })
        .collect();
    let _ = tx.send(Update::Details(details));
    let _ = tx.send(Update::Usage(Usage { tokens: 1_624_000_000.0, usd: 693.70 }));
    while tx.send(Update::Sessions(list.clone())).is_ok() {
        thread::sleep(POLL);
    }
}

fn print_once() {
    let list = Collector::new().sessions();
    if list.is_empty() {
        println!("no sessions");
    }
    for s in &list {
        let kind = if s.kind == Kind::Codex { "codex" } else { "claude" };
        let a = s.age_s;
        let age = if a < 60 {
            format!("{a}s")
        } else if a < 3600 {
            format!("{}m", a / 60)
        } else {
            format!("{}h{:02}m", a / 3600, a / 60 % 60)
        };
        println!("{:<8}  {:<6}  {:<28}  for {age}", s.id, kind, describe(s));
    }
    let u = Counter::new().month();
    println!("this month: {} tokens ({}), ${:.2}", human(u.tokens), u.tokens, u.usd);
}

fn print_session_info(watch: bool) {
    let mut collector = Collector::new();
    let mut last = None;
    loop {
        let sessions = collector.session_info();
        let snapshot = serde_json::json!({"sessions": sessions.iter().map(|s| s.json()).collect::<Vec<_>>()});
        if last.as_ref() != Some(&snapshot) {
            println!("{snapshot}");
            last = Some(snapshot);
        }
        if !watch {
            break;
        }
        thread::sleep(POLL);
    }
}

fn usage_text() -> &'static str {
    "usage: token-cafe [--demo | --print | --usage-json | --session-info [--watch]] [--scale N] [--always-on-top]\n\
     \n  --weekly-limits  diagnose keypad quota sources without opening the app\
     \n  --usage-json  print monthly usage by saved app and organization as JSON\
     \n  --session-info  print local session tasks and observed activity as JSON\
     \n  --watch    with --session-info, emit snapshots when they change\
     \n  --demo     a fixed list that shows every pose\
     \n  --print    print the sessions and this month's usage, and exit\
     \n  --scale N  start at N times 480x272 (default 1 on macOS, 3 elsewhere)\
     \n  --bluetooth  connect registered semantic companions (TC_BLE_REGISTRY)\
     \n  --bluetooth-key PATH  with --bluetooth: use the legacy framebuffer board instead\
     \n  --patrons STYLE  humans, dragons, pokemon, mixed (default mixed)\
     \n  --seat N=NAME  assign a character to a seat; --list-patrons lists names\
     \n  --always-on-top  keep the café above other windows\
     \n\nkeys: p roster, c character seat, [/] character, 1-6 window size, u monthly usage, f / F11 fullscreen, Esc leave fullscreen/clear selection, Tab next session, Left/Right select patron, Up/Down task page, t toggle always on top, q quit"
}

use token_cafe::patrons::{NAMES, Patrons, ROSTERS};

fn main() {
    let mut roster = "mixed".to_string();
    let mut assignments = Vec::new();
    let default_scale = if cfg!(target_os = "macos") { 1u32 } else { 3u32 };
    let (mut demo, mut print, mut scale) = (false, false, default_scale);
    let (mut session_info, mut watch) = (false, false);
    let mut usage_json = false;
    let mut always_on_top = false;
    let mut bluetooth = false;
    let mut bluetooth_key_path = None;
    #[cfg(feature = "bluetooth")]
    let mut bluetooth_test = None;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            #[cfg(feature = "bluetooth")]
            "--weekly-limits" => return token_cafe::companion::diagnose_weekly_limits(),
            "--list-patrons" => return println!("{}", NAMES.join("\n")),
            "--patrons" => match args.next().filter(|v| ROSTERS.contains(&v.as_str())) {
                Some(v) => roster = v,
                None => {
                    eprintln!("--patrons expects {}", ROSTERS.join(", "));
                    std::process::exit(2);
                }
            },
            "--seat" => match args.next() {
                Some(v) => assignments.push(v),
                None => {
                    eprintln!("--seat expects NUMBER=CHARACTER");
                    std::process::exit(2);
                }
            },
            "--usage-json" => usage_json = true,
            "--session-info" => session_info = true,
            "--watch" => watch = true,
            #[cfg(feature = "bluetooth")]
            "--bluetooth-test" => bluetooth_test = Some(args.next().expect("--bluetooth-test needs an RGB565 file")),
            "--bluetooth-key" => bluetooth_key_path = args.next(),
            "--bluetooth" => bluetooth = true,
            "--always-on-top" => always_on_top = true,
            "--demo" => demo = true,
            "--print" => print = true,
            "--scale" => match args.next().and_then(|v| v.parse().ok()).filter(|&k| (1..=16).contains(&k)) {
                Some(k) => scale = k,
                None => {
                    eprintln!("--scale wants a whole number from 1 to 16\n\n{}", usage_text());
                    std::process::exit(2);
                }
            },
            "-h" | "--help" => return println!("{}", usage_text()),
            other => {
                eprintln!("unknown argument {other}\n\n{}", usage_text());
                std::process::exit(2);
            }
        }
    }
    if (watch && !session_info) || [session_info, demo, print, usage_json].iter().filter(|v| **v).count() > 1 {
        eprintln!(
            "--watch requires --session-info; choose only one of --demo, --print, --usage-json, or --session-info"
        );
        std::process::exit(2);
    }
    #[cfg(feature = "bluetooth")]
    let legacy_test = bluetooth_test.is_some();
    #[cfg(not(feature = "bluetooth"))]
    let legacy_test = false;
    if bluetooth_key_path.is_some() && !bluetooth && !legacy_test {
        eprintln!("--bluetooth-key selects the legacy board only together with --bluetooth\n\n{}", usage_text());
        std::process::exit(2);
    }
    #[cfg(feature = "bluetooth")]
    let bluetooth_key = if bluetooth_test.is_some() || (bluetooth && bluetooth_key_path.is_some()) {
        let Some(path) = bluetooth_key_path.as_deref() else {
            eprintln!("Use --bluetooth-key PATH to authenticate your board");
            std::process::exit(2);
        };
        match token_cafe::companion::read_key(path) {
            Ok(key) => Some(key),
            Err(e) => {
                eprintln!("Pairing key: {e}");
                std::process::exit(2);
            }
        }
    } else {
        None
    };
    #[cfg(not(feature = "bluetooth"))]
    let bluetooth_key: Option<[u8; 32]> = {
        let _ = bluetooth_key_path;
        if bluetooth {
            eprintln!("Built without Bluetooth support");
            std::process::exit(2);
        }
        None
    };
    #[cfg(feature = "bluetooth")]
    if let Some(path) = bluetooth_test {
        if let Err(e) = token_cafe::companion::hardware_test(&path, &bluetooth_key.unwrap()) {
            eprintln!("Bluetooth test failed: {e}");
            std::process::exit(1);
        }
        return;
    }
    if usage_json {
        return println!("{}", Counter::new().month_report().json());
    }
    if session_info {
        return print_session_info(watch);
    }
    if print {
        return print_once();
    }
    let mut patrons = Patrons::roster(&roster).unwrap();
    for spec in assignments {
        if let Err(e) = patrons.assign(&spec) {
            eprintln!("{e}");
            std::process::exit(2);
        }
    }
    let roster_index = ROSTERS.iter().position(|n| *n == roster).unwrap();
    let (tx, rx) = channel();
    if demo {
        thread::spawn(move || demo_feed(tx));
    } else {
        let tx2 = tx.clone();
        thread::spawn(move || sessions_feed(tx));
        thread::spawn(move || usage_feed(tx2));
    }
    if let Err(e) = app::run(
        rx,
        scale,
        always_on_top,
        if bluetooth {
            Some(bluetooth_key.map_or(app::CompanionConfig::Semantic, app::CompanionConfig::Legacy))
        } else {
            None
        },
        patrons,
        roster_index,
        !demo && stream_deck::bundled_helper().is_some(),
    ) {
        eprintln!("token-cafe: {e}");
        std::process::exit(1);
    }
}
