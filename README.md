<div align="center">

# ☕ Token Café

**Your AI coding agents, as regulars at a pixel-art night café.**

Claude Code and Codex sessions running on your machine take a seat, including local sessions in their macOS desktop apps and Orca.
They type while they work, nap while you're away, and raise a hand when they need you.

![Rust](https://img.shields.io/badge/Rust-2024-dea584?logo=rust&logoColor=white)
![Linux](https://img.shields.io/badge/Linux-supported-3fb950?logo=linux&logoColor=white)
![macOS](https://img.shields.io/badge/macOS-supported-3fb950?logo=apple&logoColor=white)
![Windows](https://img.shields.io/badge/Windows-help_wanted-8b949e?logo=windows&logoColor=white)

<img src="docs/cafe.png" alt="Current café renderer with eight fictional Claude and Codex patrons and an attention request" width="720">

</div>

> [!NOTE]
> Token Café is a fun project for personal use. Development is driven by AI, using Codex and Claude Code.

> [!TIP]
> **Linux and macOS desktop visualizer supported.** Keypad/OLED integration, native dictation and session focusing are macOS-only. Windows contributors are welcome; see [porting notes](#windows-porting-notes).

## What you're looking at

Each session is a patron. The desktop starts with a mixed dragon/Pokémon roster, with distinct creatures assigned to the eight seats. The human roster retains the original session-derived skin, hair and clothes. What they're doing tells you what your agent is doing:

| Your agent is… | The patron… |
|---|---|
| **Working** | types away; the laptop lid shows Claude's spinning asterisk or Codex's blinking prompt, keys fly off the keyboard, and a `…` thought bubble pops up now and then |
| **Idle** | stretches, fetches a coffee after 2 minutes, and falls asleep on a closed laptop after 10 |
| **Waiting for you** | raises a hand: `!` for a permission prompt, `?` for a question. The nameplate blinks and the message window calls them out by name, cycling through everyone waiting |

New sessions walk in from the door and finished ones walk out. Claude occupies the four seats left of the aisle; Codex occupies the four on the right. Additional sessions wait outside until a seat on their provider’s side frees up.

<div align="center">
<img src="docs/arrivals.gif" alt="Three new patrons walk in from the door and take their seats while one leaves" width="640">
</div>

Up on the wall, **the tab** keeps a running total for the calendar month: tokens used and what they'd cost at the vendors' list prices, Claude and Codex together. (If you're on a subscription, that's a measure of how much you've used, not a bill.) Selection stays where you put it: no timer changes the selected patron or cycles the footer. Permission requests and questions show attention indicators while preserving the session you are reading.

<div align="center">
<img src="docs/night.png" alt="A quiet night at 03:12: one patron working, two asleep, one with a coffee" width="640">
<br><sub>3 a.m.: one agent still working, the rest have dozed off.</sub>
</div>

## Selection and attention

<img src="docs/focus.png" alt="Selected fictional patron highlighted by a gold desk outline" width="720">

<img src="docs/focus.gif" alt="Gold focus outline moving between the eight patrons" width="640">

The gold outline marks the selected patron. Waiting patrons retain attention markers, and the footer offers **VIEW REQUEST** and **NEXT**. Selection follows the session when seats change. The keypad knob skips sessions outside the visible seats.

<img src="docs/attention.gif" alt="An incoming permission request pulses, then settles into a steady reminder" width="640">

These screenshots and GIFs are rendered from the current scene with fictional sessions; they are not captures of private chats or photographs of the hardware. Regenerate them with the commands under [Under the hood](#under-the-hood).

## Getting started

You need [Rust](https://rustup.rs) 1.88 or newer and a C compiler (SQLite is built in), on macOS or a Linux Wayland/X11 desktop. The default build also includes Bluetooth support and needs the Linux native dependencies below. On macOS, install Apple’s Command Line Tools (`xcode-select --install`) for the C compiler.

On Debian/Ubuntu, install the native build and window dependencies:

```sh
sudo apt-get update
sudo apt-get install -y build-essential pkg-config libdbus-1-dev \
  libwayland-dev libxkbcommon-dev libx11-dev libxrandr-dev libxi-dev \
  libxcursor1 libxkbcommon-x11-0
```

On other distributions, install the equivalent packages. A running X11 or Wayland desktop is required for the window. The default build links D-Bus for the optional board connection; physical Linux board/Bluetooth operation has not been verified. The Pipar keypad and its automatic OLED updates are macOS-only. You can build the desktop without companion support using `cargo build --release --no-default-features`.

From a clone of this repository:

```sh
cargo build --release
./target/release/token-cafe
```

On macOS you can also build a local app bundle to launch from Finder or keep in the Dock:

```sh
./tools/build_macos.sh
open "$(sh tools/macos_app_path.sh)"
```

Every worktree builds the bundle into the main repository's `release/Token Café.app`, keeping one stable location for Finder, Dock, and macOS permissions. `tools/run_companion.sh` uses that same bundle. The bundle is for local use; it is not signed for distribution or notarized. Finder launches use the default agent directories; use the terminal command when you need shell environment overrides.

| Command | |
|---|---|
| `token-cafe` | the live café |
| `token-cafe --demo` | a full house showing every pose, no agents needed |
| `token-cafe --session-info` | local task/activity diagnostic as one JSON snapshot |
| `token-cafe --session-info --watch` | emit a snapshot when live session information changes |
| `token-cafe --print` | list the live sessions and this month's usage in the terminal, then exit |
| `token-cafe --usage-json` | monthly token totals by app and recorded account/organization |
| `token-cafe --always-on-top` | keep the café above other windows |
| `token-cafe --scale N` | open at N × 480×272 (default 1 on macOS, 3 elsewhere) |

| Key | |
|---|---|
| `P` | cycle human / dragon / Pokémon / mixed rosters |
| `C` | select the next character seat |
| `[` / `]` | previous / next character for the selected seat |
| `1` – `6` | resize the window to that many times 480×272 |
| `f` / `F11` | fullscreen (nice on a spare monitor) |
| tap a patron / bottom summary / `Tab` | select a session and show its task |
| tap selected patron / empty desk | clear focus |
| tap main bottom banner / `Left` / `Right` | cycle patrons, including overflow |
| `Up` / `Down` / drag the scrollbar | page through the selected request |
| `Esc` | leave fullscreen, or clear session selection |
| `t` | toggle always on top (the title shows whether it is pinned) |
| `u` / click the token chalkboard | open monthly usage, with separate Claude Desktop, CLI, unassigned and Codex totals |
| `a` / click Recorded Org in usage | switch between app totals and recorded organization groups; Up/Down or the page arrows show every group |
| `q` | quit |

On macOS, press `1` then `t` for a small floating café, or launch with `token-cafe --scale 1 --always-on-top`. It stays above ordinary windows when you switch apps in the same desktop Space. Press `t` again to unpin. The mode lasts until you quit; use the launch flag to start pinned.

On Linux X11, pinning depends on window-manager support. Wayland does not expose the window-level API: the title shows “Pin via compositor”, `T` leaves the window unpinned, and `--always-on-top` prints an explanation. Configure a compositor window rule using the `token-cafe` app ID instead.

The café is drawn at 480×272 and scaled by the largest whole number that fits, so the pixels stay crisp at any window size; the rest is letterboxed. Only what changes on screen is repainted, so a live café costs about 1% of a CPU core.

> [!NOTE]
> On a tiling window manager the window gets tiled like any other. Its Wayland app id and X11 class are both `token-cafe`, so you can write a window rule to float or pin it.

## Patron characters

![Dragon and Pokémon collection](docs/patrons.png)

Choose `humans`, `dragons`, `pokemon`, or `mixed` (default). Eight Wings of Fire-inspired dragons and eight Pokémon are bundled, using generated dragon/Dragonite pose sheets and credited PMDCollab Pokémon animations; see [art sources, credits and generation prompt](assets/patrons/SOURCES.md).

```sh
./target/release/token-cafe --demo --patrons dragons
./target/release/token-cafe --patrons mixed --seat 1=winter --seat 4=eevee
./target/release/token-cafe --list-patrons
```

Press **P** to cycle rosters, **C** to select the next character seat, and **[ / ]** to change that seat's character. Seat 1 is initially selected; seats run left-to-right across the top row, then the bottom row. The title shows the selected seat and character, and editing highlights its desk. Selecting a creature already assigned elsewhere swaps the two seats. Humans can repeat, keeping their individual session-derived appearance. Changing rosters resets all seat choices.

`--seat N=NAME` can be repeated; assignments apply in order after `--patrons`, regardless of option position. Choices last for the current run; use startup arguments to reproduce a layout. Assignments belong to seats, including empty seats, and survive session refreshes. Creature portraits match their seat characters. Creatures have separate animated typing, thinking, waving, sipping, sleeping and stretching poses. Seated bodies sit behind the desk; alternating forepaws overlap the keyboard area. Walking uses gait frames and rear views for upward travel. The human roster retains its original animations. With matching semantic firmware, the board follows the desktop roster and per-seat character changes, including startup overrides and keyboard shortcuts. Both desktop and board render the same native 480×272 frame, using shared patron assets with antialiased contours. Patron size and seat positions match; desktop windows enlarge the completed frame with nearest-neighbor scaling.

![Animated mixed café roster](docs/cafe-mixed.gif)

The [visual QA record](docs/qa/REVIEW.md) includes paired pose frames, walking timelines, and native desktop screenshots.

Regenerate the art contact sheet with `python3 tools/build_patrons.py` (Pillow), and café previews with `cargo run --example screenshots -- --patrons`.

## How it knows

Session discovery and monthly token accounting read local files. Optional companion controls can navigate existing sessions or invoke native recording. The keypad’s weekly allowance feature queries the providers using existing logins; see [keypad privacy and permissions](docs/pipar-keypad.md). Board pairing and usage caches are stored locally.

| | Where it looks |
|---|---|
| **Claude Code** sessions | `~/.claude/sessions/<pid>.json`: live CLI and desktop Code-tab sessions, with status and what they are waiting for. On macOS, desktop records in `~/Library/Application Support/Claude/claude-code-sessions/` supply chat titles and archive status |
| **Codex** sessions | running CLI and desktop `app-server` processes → their open rollout logs → whether each chat’s last task started or finished. Desktop chats get separate patrons, titled from `~/.codex/state_5.sqlite`; CLI sessions can also use its cwd fallback |
| **Orca** sessions | the local Orca CLI supplies open Codex and Claude chats and live terminal panes, including waiting states |
| **The tab** | every transcript under `~/.claude/projects/` and `~/.codex/sessions/` written this month; each API response carries its token counts |
| **Cache** | `~/Library/Caches/token-cafe/usage.json` on macOS; `~/.cache/token-cafe/usage.json` on Linux. `XDG_CACHE_HOME` overrides either default |

`CODEX_HOME` is honoured. Claude discovery includes the default `~/.claude`, Token Café's `CLAUDE_CONFIG_DIR`, and overrides found on running Claude processes. For additional profiles, launch with `TOKEN_CAFE_CLAUDE_CONFIG_DIRS="/absolute/personal:/absolute/work"`. This also keeps those profiles' monthly usage included after their Claude processes exit. Paths are deduplicated, including symlink aliases. Discovery refreshes every five seconds.

### Claude Desktop and CLI accounts

Both surfaces can run together, including when they share `~/.claude`. Token Café uses each live record's `entrypoint` to distinguish Desktop from CLI. Account identity includes **both user UUID and organization UUID**: one user can have separate personal and work organizations. The focus panel shows the launch surface and organization prefix; `--session-info` includes a `claude` object with the full config path, surface, PID and account attribution source.

Desktop identity comes from an allowlist of non-secret process environment fields (`CLAUDE_CODE_ACCOUNT_UUID`, `CLAUDE_CODE_ORGANIZATION_UUID`), falling back to the account/organization folders in the Desktop session index. Desktop history only enriches a validated live process. Ambiguous index copies supply no account or archive status, and a CLI resume does not inherit Desktop's archive status.

For CLI processes without identity environment fields, the profile's `.claude.json` `oauthAccount` supplies a **current login hint** (`source: current_config`), shown as `CURRENT ORG`. It cannot prove which account an already-running CLI process authenticated with before a login switch. A missing identity remains unknown. Session attribution does not read Keychain credentials or retain OAuth tokens. The separate weekly allowance poller uses existing credentials only for read-only quota requests; it never logs or saves tokens or changes logins.

Transcripts are looked up within the live session's own config directory. The monthly chalkboard combines local usage across discovered/configured profiles. Press **U** to see Desktop and CLI totals separately, then **A** for recorded organization groups. The breakdown uses each assistant response's saved `entrypoint`; older responses without this evidence stay unassigned. Account groups use consistent `bridge-session` owner metadata for that response's session, including copied parent session IDs. Conflicting or absent ownership remains unknown. A recorded owner is evidence of session ownership, not proof of the account billed for every request; today's CLI login is never used to relabel historical usage.

Claude API responses are deduplicated across forked/copied transcripts by their message/request IDs, keeping the final streamed usage. Responses without IDs remain separate. The top-level total and every breakdown use the same responses. Input, output, cache reads and cache writes are included. Dollars are an API list-price estimate, not subscription utilization or an account billing report. The versioned usage cache is rebuilt once for the new attribution format. `token-cafe --usage-json` prints exact token totals, app totals and full recorded account/organization IDs. Separate `CLAUDE_CONFIG_DIR` profiles are also supported; see [Claude's environment variable documentation](https://code.claude.com/docs/en/env-vars#variables). No login changes are needed for the existing Desktop/CLI setup.

After building, run `python3 tools/test_claude_accounts.py` to check live identities and a temporary second-profile fixture. It checks automatic config discovery, overrides, alias deduplication, transcript isolation and closed-process removal without changing Claude settings or logins. A C compiler is required for the fixture.

On macOS, native `libproc` and `sysctl` calls discover processes, working directories, arguments and open rollout files. Claude session identity is checked against its macOS process-start date, with `startedAt` as a fallback for older files. Processes macOS does not allow us to inspect are skipped.

Desktop discovery is automatic: launch Token Café without `--demo`. Codex gets one patron per loaded root chat with an open rollout log; helper processes, archived chats and subagent-only logs are excluded. CLI and desktop references to the same chat are deduplicated. Closing a chat removes its patron when the server releases the log; the desktop app can keep idle chats loaded in the background. Saved sidebar history alone does not count as a live session.

Claude desktop support covers the **Code tab's local Claude Code sessions**, preserving busy, idle and permission/question states. Ordinary Claude Chat, Cowork VM sessions, and cloud-only chats are not detected. Desktop titles/archive metadata refresh every five seconds; live status still refreshes every second. These local desktop formats can change between app versions.

Orca tracking runs automatically while Orca is open and its CLI is available. It checks the local runtime every three seconds, includes open chat tabs and live terminal panes, and matches native terminal sessions by Orca's terminal handle. SSH and paired-server workspaces are outside the local inventory. Use `--session-info` to see each Orca session's address, surface, and status source. Requests detected by Orca are answered in Orca.

## Under the hood

```
design/cafe.js          the art and the scene's behaviour, as pixel strings and plain JS
tools/gen_assets.mjs    turns it into crates/cafe-ui/src/assets.rs and bg.rgb
crates/cafe-ui/src/scene.rs  the café: seats, walking, poses, particles, message window, the tab
crates/cafe-ui/src/gfx.rs    rectangles, shadows, palette sprites, a 5×7 font
src/collect/            which sessions are live (procfs.rs for Linux, macos.rs for macOS)
src/usage.rs            this month's tokens and list-price dollars
src/app.rs              the window: winit + softbuffer, whole-number scaling, damage tracking
examples/screenshots.rs renders the images in this README
```

Changing the art means editing `design/cafe.js`, then:

```sh
node tools/gen_assets.mjs                          # regenerate the sprites and the room
cargo run --release --example screenshots          # café, night, arrivals
cargo run --release --example screenshots -- --patrons   # roster PNGs and GIFs
cargo run --release --example screenshots -- --focus     # selection PNG and GIF
cargo run --release --example screenshots -- --attention # request PNG and GIF
```

### Attention alerts

A newly waiting patron pulses the full footer background for 30 seconds, then keeps an amber
frame until the request is resolved. A gold outline highlights the selected
patron; waiting patrons keep status badges and highlighted nameplates.
The footer shows the patron, approval/question type, a larger request preview,
and the waiting queue count. Framed VIEW REQUEST and NEXT controls make actions
visible; NEXT disappears when only one patron is waiting.
Tap the patron or footer to acknowledge the pulse; **VIEW REQUEST** opens the
existing review screen without approving anything. **NEXT** moves through waiting
patrons, including those outside the visible seats. Acknowledged requests remain
labeled SEEN - STILL PENDING. Review keeps the patron's name and matching portrait.
When a request ends, a brief REQUEST RESOLVED notice appears; unchanged old text
is labeled LAST REQUEST until fresh task text arrives. New alerts preserve a patron
you are already reading, and refreshes do not restart acknowledged alerts.

On the semantic companion board, a new waiting state or approval identity wakes
the backlight and keeps it awake for at least 60 seconds. Unchanged refreshes do
not extend that window; the usual ten-minute touch idle timer still applies.
Physical wake behavior requires updated board firmware as well as the matching
host build. Preview the new footer and its animation with:

```sh
cargo run --example screenshots -- --attention
```

## Windows porting notes

The renderer and window dependencies are cross-platform, but Windows process discovery is not implemented. A Windows backend needs executable paths (`codex.exe`), arguments, working directories, process start times and open rollout files (or the existing SQLite fallback). It also needs native home/cache paths and validation of Claude's process identity format.

`token-cafe --print` checks live collection without opening a window; `--demo` shows the café without any running agents.

## Credits

The café started life on a 2.8″ ESP32-S3 desk display, as a little JRPG-style net café that sat next to the keyboard. This app brings the same patrons to your desktop.

Desktop and board share a 480×272 framebuffer, 48×48 patron animation cells and 32×32 portraits. Artwork is supersampled at 3× during asset generation, then filtered into the shared native assets with alpha coverage; no separate HD runtime atlas or desktop rendering path is used. Window shortcuts 1–6 enlarge the same completed frame and keep their existing sizes.
### Session information

Click a patron to show its latest request in the bottom panel. Requests wrap into two-line pages, with up to 32 characters per line. Use Up/Down, scroll the mouse wheel over the bottom panel, or click/drag its vertical scrollbar to read the request. Up/Down opens focus on page one when nothing is selected and stops at the first/last page. The scrollbar thumb shows position in the text; its full 44×48 surrounding region accepts taps. Tap the main banner or press Left/Right to switch patrons; the gold focus outline, portrait, and task details change together. Tap the selected patron or an empty desk to clear focus; tap the unfocused bottom panel to open it. Tab cycles all live sessions, including those outside. Escape clears selection when not in fullscreen. Native touch taps are accepted on release, with drags, cancellation and duplicate emulated mouse input filtered. Selection stays with the session through updates; a closed session clears it. Approval/question alerts appear when unfocused; manual focus keeps a waiting count visible without blocking selection. Idle sessions show `LAST` rather than implying ongoing work. Unsupported font characters display as one `?` each.

`--session-info` reads transcripts only for sessions confirmed by the live collectors. It prints identity, project, state, the latest human-request excerpt, public assistant text, and the last observed tool action. Evidence includes its source and timestamp; tool actions also include the tool name. Idle sessions explicitly label the request as historical (`task_scope: last_request`). Missing details stay null with a state-based fallback.

`--session-info --watch` polls once a second and emits a complete JSON snapshot only when it changes, including an empty list when all sessions close. Stop with Ctrl-C. The same collector supplies the café focus panel. It makes no model/network calls. Its output contains local request excerpts, project paths, and transcript paths.

Tool status is conservative: `observed` means a call was logged, `returned` means its tool result arrived (not necessarily that a subprocess finished or tests passed), and `failed` requires an explicit Claude tool-error flag. A turn ending without a result is `ended_without_result`. Opaque wrapper tools show `USING TOOL` with their name. Raw tool arguments, output, and reasoning are not displayed. Request excerpts are limited to 160 characters, not AI-generated summaries; context-only and synthetic messages are skipped conservatively.

Codex details come from the matched root rollout. Claude transcript filenames must match the full live session ID under a top-level project directory in that session's config root; missing or ambiguous matches remain unavailable. Transcript discovery is refreshed every five seconds. On first read, at most the last 8 MiB is scanned, then only appended complete records; records over 1 MiB are skipped. `history_partial` flags truncated history or skipped oversized records, so an older task may be unavailable. File replacement/truncation clears cached evidence, and closed sessions evict it.

The macOS app icon reuses the café patron head. To regenerate it on macOS, run `swift tools/generate_icon.swift`, then `iconutil -c icns assets/TokenCafe.iconset -o assets/TokenCafe.icns`, and rebuild the bundle.

On macOS, **single-click an iTerm-hosted Claude CLI patron to reveal its exact existing terminal pane**. The collector reads only the process's `ITERM_SESSION_ID` (or iTerm's `TERM_SESSION_ID` fallback), and uses iTerm's `iterm2:reveal` URL. This selects the existing pane across tabs/windows without starting Claude, creating a terminal, or sending terminal input. The session identifier is validated before building the URL. `--session-info` exposes the resulting `navigation` URL for diagnostics. Embedded terminals or other terminal apps without a supported session mapping retain ordinary selection; Token Café does not guess by project path or activate an arbitrary terminal window.

Double-click other patrons in the app, or double-tap a patron on the Bluetooth companion screen, to open an identified iTerm pane, Codex chat or Claude Desktop session. On the board, make two short taps at the same spot within 450 ms; slower taps select and clear focus. Desktop-chat single clicks select or clear focus. Claude Desktop navigation uses the installed app's `code/continue` route, which may change between versions. iTerm navigation uses its documented [reveal URL](https://iterm2.com/documentation-url-scheme.html#reveal).

On macOS, a pinned café becomes 60% opaque while unfocused, so the window behind it remains visible. Focusing the café or turning off pinning restores full opacity.

The macOS title bar hides while the café is unfocused and returns when you click back into the window.

### Platform behavior

| Feature | macOS | Linux X11 | Linux Wayland |
|---|---|---|---|
| Patron selection, task scrolling, keyboard and touch input | Yes | Yes | Yes |
| Always on top (`T` / `--always-on-top`) | Yes | Window-manager dependent | Configure a compositor window rule |
| Unfocused translucency and hidden title bar | Yes | Normal opaque window and decorations | Normal opaque window and decorations |
| Double-click to open a desktop session | Yes, with a known desktop session | Regular selection only | Regular selection only |
| Single-click Claude CLI to reveal its iTerm pane | Yes, with a known iTerm session ID | Regular selection only | Regular selection only |
| Patron app-bundle icon | Yes | macOS bundle asset only | macOS bundle asset only |
| Pipar keypad USB/Bluetooth and automatic OLED updates | Yes | Not implemented | Not implemented |
| Focused-app native dictation | Yes | Not implemented | Not implemented |
| Optional ESP32 board Bluetooth connection | Verified on the provisioned board | Compiles; physical operation unverified | Compiles; physical operation unverified |

Wayland does not expose the window-level API used for pinning. The title shows “Pin via compositor” and `T` does not claim to enable pinning there. Use the `token-cafe` app ID for compositor rules. macOS AppKit dependencies and native navigation code are compiled only on macOS. Linux uses `/proc` for live CLI discovery. Linux ARM64 build/tests, synthetic provider discovery, X11 rendering/keyboard input and headless Wayland rendering were verified with Rust 1.88; this does not establish physical touch or Bluetooth hardware support. See the [Linux support verification](docs/qa/linux-support-2026-11-02.md).

## ESP32-S3 display prototype

A QEMU-only ESP32-S3 firmware prototype can display the café on a virtual
480×272 panel without a physical board or screen. See [firmware/README.md](firmware/README.md)
for installation, build/run commands, protocol tests, and hardware limitations.

### Bluetooth companion display

The JC4827W543 ESP32-S3 companion renders the café locally from synchronized
session state. BLE carries authenticated Protobuf state, actions and text blobs;
animations and pressed feedback do not wait for desktop framebuffer updates.
Run `tools/run_companion.sh` after provisioning, or `token-cafe --bluetooth` with
`TC_BLE_REGISTRY` pointing to your private board registry. Connection status stays
in the window title. Selection changes only through user interaction; the footer
no longer cycles through patrons automatically.

See [protocol and payloads](docs/protocol/companion-v2.md),
[setup and rollback](docs/protocol/operations.md), and
[validation results](docs/protocol/validation.md). Legacy framebuffer firmware
remains available for explicit rollback using `--bluetooth --bluetooth-key PATH`.
Never run the legacy and semantic connection paths against the same board.

For the external attention LED and physical button, see the
[hardware recreation guide and schematics](docs/hardware/recreate-approval-controller.md).

### Patron seating

Claude patrons sit on the left; Codex patrons sit on the right. Each side is
numbered 1–2 across the top row and 3–4 across the bottom row. Working patrons and patrons waiting for input take priority, including when
the app starts or a walking patron settles. An active patron swaps into the
lowest-numbered earlier seat occupied by an idle patron on the same side.
Both patrons walk around the desks to exchange seats. Active patrons are never
displaced. Idle patrons keep their seats unless an active patron needs an earlier seat. Selection and
session links follow the patron. Swapping seats temporarily ignore taps until
the walkers settle; overflow sessions remain accessible from the banner.

### Native widescreen layout

The desktop and JC4827W543 companion now share a 480×272 canvas. The board
renders pixels locally at 1:1 scale; the desktop uses uniform integer scaling. Patrons,
font glyphs and icons keep square pixels. Wider desks show longer names, and the
task panel fits 32 characters per line. Touch coordinates map directly to the
rendered scene; update both app and firmware together for the new scrollbar area.

### Pipar Flake keypad

The keypad connects directly to the Mac over USB, with Bluetooth fallback; an optional board mirrors the Mac. The Mac owns session selection and actions.

- **Knob:** browse only the eight visible patrons, in seat order. A single gold outline identifies the current patron across the app and matching board firmware; the OLED shows its name for five seconds after input. Press once to view details and focus the exact supported desktop session. Details return to the café after 30 seconds without navigation input. Desktop banner/Tab navigation still includes overflow sessions.
- **Top up/down keys:** previous/next pinned session in the focused Claude or Codex app, wrapping in sidebar order. Keep its Pinned section expanded. Café selection is independent.
- **Idle OLED:** active-session counts above remaining weekly allowances. Separate Claude CLI and Desktop accounts can show two unlabeled percentages, CLI above Desktop, even when their emails match. `--` means unavailable or stale. Quotas refresh every five minutes and expire after ten minutes; they are separate from monthly token estimates.
- **Bottom-left mic:** start native recording in the currently focused Codex or Claude session, independently of the selected café patron. It preserves app focus and never submits text. macOS Accessibility permission is required; both apps have been physically verified to start with one press.
- **Other keys:** cycle character rosters, select details, toggle apps, or open Claude/Codex. Waiting prompts blink the OLED until acknowledged or resolved; keypad controls do not approve requests.

Build the macOS app with `sh tools/build_macos.sh`; it also packages the native keypad and recording helpers. Start one instance from the stable release bundle. Use `bash tools/run_companion.sh` for an already provisioned optional board. Renderer changes require matching board firmware; changes confined to Mac-side recording or pinned-session navigation do not require board or keypad flashing.

Start with the [keypad setup and recovery guide](docs/pipar-keypad.md) for the layout, both connection architectures, known-good VIA settings, OLED firmware, serial flashing, permissions, and troubleshooting. The former keypad-to-board path is historical, not an automatic fallback.

See the [implementation review](docs/keypad-architecture-review.md) for module ownership and remaining limitations.

### Controller mode

Press **M** to open a six-session touch grid. Tap once to open an identified desktop session; turn the keypad knob to browse, press to open, or use the top keys to switch immediately. Café mode and the bottom-row Dictate / Claude / Codex shortcuts remain available. See the [design and controls](docs/controller-mode.md).

![Controller mode, native 480×272 rendering](docs/controller.png)

### Stream Deck on macOS

The macOS app starts in Stream Deck. The paired screen shows the same Recent apps grid when it connects. Tap one of the six app icons to open or focus that app. With macOS Accessibility enabled, each tile mirrors its app’s Dock badge and refreshes while the grid is open. Slack’s unread dot appears as a dot, and numeric badges show counts up to 99+. **Apps** returns to the grid and **Cafe** opens the café. Swipe down from the top edge in Café or Controller to reopen Stream Deck. On the Mac, **M** cycles Stream Deck → Café → Controller. Launch with `--demo` to start in the café with sample patrons.

Token Café remembers recent foreground apps locally and seeds any empty slots from visible Mac windows at startup. The grid order stays fixed while you choose. For Finder, Safari, Chrome, Edge, Firefox, Arc, Slack, Terminal, iTerm, Notes, Mail, VS Code, Cursor and Orca, the next page lists the app’s windows. **More windows** cycles through additional pages. ChatGPT (Codex) and Claude Code open directly to their pinned sessions in sidebar order. Tap a session title to open it, **More** to see the next page, or **Windows** for the window picker. Window and pinned-session controls require macOS Accessibility access. When an app has no available controls, it opens on the Mac and the Recent apps grid stays in place.

The physical screen needs matching semantic firmware. On first use, the labels appear while the screen fetches each 44×44 Mac icon over Bluetooth. The screen caches the icons in its native 16-bit color format for the return to Recent apps. Window handles and launch targets stay on the Mac.

Controller UI foundations and reusable components: [design system](docs/controller-design-system.md).
