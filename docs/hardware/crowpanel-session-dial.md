# Token Café session dial

Design proposal for the Elecrow CrowPanel 1.46-inch rotary display, model **DHR55146D**. Use the rectangular Controller to survey the room and park the dial on the one Claude or Codex session you want to follow. The useful glance answers these questions. Which session is this? What is it doing? How full is its context window, and which model and effort will it use next?

The [firmware and USB companion guide](../../firmware/crowpanel/README.md) covers the installed implementation, supported live controls, programming and factory recovery.

## Browser simulator

[Open the standalone simulator](crowpanel-session-dial-preview.html) and load it directly in a browser. The simulator uses local session fixtures and a simulated Mac. The 360 × 360 logical face scales with the preview size.

- **Turn and press.** Drag the metal bezel, use the arrow controls or keys, or scroll over the dial. Use **Press** to activate the highlighted action. **Hold** or the H key opens the session picker from Home and goes back elsewhere. Escape goes back.
- **Use the glass.** Trace the inside rim to browse, tap the center to select, and scrub the Effort arc to preview a level. The pin, draft pair, and current-turn settings are separate and visible in their corresponding views.
- **Try a host scenario.** Select **Claude · Working session** to pin the CrowPanel driver, or **Codex · Working session** to pin Parser review. Both providers have idle, unread, disconnected, permission and question presets. Codex also has a read-only fixture. Choose how the Mac will respond and how long it takes. Replace or resolve a request on the Mac while reviewing it, disconnect during a send, or put the display to sleep. **Start next turn** promotes the applied settings to the running turn. The activity log records what the simulated Mac received.
- **Iterate on the design.** Resize or dim the display and adjust the angle required for one glass detent. Enable **Show touch zones** to inspect the rotary areas and center shortcut. Toggle carousel motion to compare immediate and animated selection. Reset returns the simulator to its initial fixtures.

## What the hardware can do

| Part | Published capability | Consequence for the dial |
| --- | --- | --- |
| Display and touch | 1.46-inch round IPS, 360 × 360 pixels, capacitive CST816T touch over I²C. The active diameter is about 37 mm. [Wiki][wiki] · [Product specifications][product] | One title, one status and one primary action fit comfortably as a design target. Put touch targets across the center and lower-middle chords. |
| Knob | Two-phase rotary encoder, clockwise and counterclockwise, with a separate push switch. The wiki maps A/B to GPIO45/42 and push to GPIO41. [Wiki][wiki] | Browse, read and choose with one hand. Measure detents and debounce on the acquired unit before setting scroll speed. |
| Light | Factory code drives eight addressable RGB pixels on GPIO48. LCD backlight is independently controllable on GPIO46. [Factory configuration][factory] · [Wiki][wiki] | The ambient ring can quietly flag the pinned session while the screen is dim. Status also needs a word and a symbol. |
| Compute and storage | ESP32-S3R8, dual-core LX7 up to 240 MHz, 512 KB on-chip SRAM, 8 MB PSRAM, 16 MB flash. [Elecrow repository][repo] | A square RGB565 buffer costs 259,200 bytes before overhead. Start with partial SPI updates and DMA-capable buffers. Measure actual free internal memory alongside BLE. |
| Host connection | Bluetooth LE 5 and 2.4 GHz Wi-Fi. The vendor supplies a USB cable and documents power/programming, UART, expansion I²C and a 12-pin FPC. [Product specifications][product] · [Wiki][wiki] | Use USB power and authenticated BLE to the Mac. Session text and commands travel over the existing companion protocol. Wi-Fi credentials are unnecessary for this design. |
| Physical and development | 5 V / 1 A input rating, 60 × 60 × 27.5 mm enclosure, 60 g. Elecrow publishes schematics, Arduino examples, LVGL projects and factory recovery binaries. [Product specifications][product] · [Elecrow repository][repo] | Plan around a desk-powered device. Battery life, radio range and input latency need measurement on the unit. |

**LCD bring-up has a model-specific discrepancy.** Elecrow’s product comparison identifies the 1.46-inch controller as JD9855. Its factory header actually instantiates LovyanGFX `Panel_ST77961` and configures SPI2 at 80 MHz for writes. Start from that exact vendor configuration. Record the PCB revision, check a color/orientation pattern and touch alignment across the disc, then port the working settings into a dedicated firmware target. The wiki lists Arduino core 2.0.14, while the inspected factory project is explicitly Core 3 / LVGL 9. Keep the chosen example and its bundled dependencies together. [Product comparison][product] · [Factory configuration][factory] · [Wiki][wiki]

## What the user sees

**First use.** After pairing and initial sync, show **Choose session**. Each detent previews one candidate in stable order, with provider, title, branch when known and list position. For duplicate titles, show a short identity suffix and offer the full ID in details. Press to pin. Persist the provider-qualified session ID against the paired host. Changes of desktop focus, other sessions needing attention and Controller reordering leave the pin alone. With zero candidates, show **Waiting for a session** and populate the picker when one arrives.

**Provider colors.** Codex uses a deep blue face with cyan and mint ticks. Claude uses a plum face with coral and rose ticks. The same palette follows the session through its model lens, effort scale, and action buttons. Home spells out the provider alongside the title. Browsing the session picker previews the candidate’s colors. Cancel restores the pinned session’s palette. Both providers use amber and a labeled symbol for a pending request, and a mint dot for the applied effort.

**Claude walkthrough.** Select **Claude · Working session**. The CrowPanel driver fixture starts at **24%** (38.4K of 160K tokens), on **Sonnet / High**. Open Model, turn to **Opus**, continue to Effort, then preview **Max**. Apply stages that pair for the next turn. For an interruption, choose **Claude · Permission request** to review an encoder test, or **Claude · Multiple-choice question** to choose between an encoder-direction test and a touch-release test. Catalogs, capacities and requests are simulator examples.

**Session monitor.** The center shows the percentage of the current context window in use. The same fraction lights the perimeter ticks clockwise from the lower left. A caption gives the used tokens and total capacity, for example **63%** and **126K / 200K tokens**. The pinned session and working, idle or unread state sit above it. The next model and effort remain directly tappable below. If the host omits context usage, show a muted track, a dash and **Usage unavailable**. During a permission request or question, the request takes the center and context moves to a smaller line. Details shows exact token counts and elapsed time in the current state. The simulator uses illustrative capacities for each pinned session. Use **Context used** and **Report context usage** to test a full, empty or unreported window.

**Model selector.** A translucent vertical lens stays fixed at the center while model symbols glide through it. Dimmer neighbors remain visible on both sides. The larger central symbol, full model name and catalog position identify the candidate. The preview assigns original sun, star and orbital symbols to its sample models. Text remains authoritative for models with similar names. Each detent moves exactly one position, with a reduced-motion setting for immediate transitions.

**Effort setting.** A broad spectral band wraps around a second row of fine ticks. The band ends at the previewed level, a pale pointer identifies its precise position, and a mint dot on the inner track marks the applied level. The editor spells out both values. Keeping the lower arc open leaves room for Cancel and Apply.

![Codex and Claude session monitors, model carousels and effort gauges in their respective palettes](crowpanel-session-dial-faces.png)

### Six supplied visual references

The six images below are user-supplied design references. Image 2 labels its display as 1.28 inches. The others do not establish the model of the pictured hardware. The descriptions record what is visible in the stills. The right column describes the proposed behavior of our 1.46-inch dial.

| Reference | What the image shows | How it changes Token Café |
| --- | --- | --- |
| [1 · Watch face](crowpanel-references/01-watch-face.png) | A large time sits in the center, with smaller battery, date and step readouts. Short colored ticks track the perimeter. | Frame the context percentage with radial ticks that show the used fraction. Show a blocking state as the dominant word. Keep the pinned title above both. |
| [2 · Activity face](crowpanel-references/02-activity-face.png) | Distance is prominent, while pace and elapsed time sit side by side under it. Curved bands follow the edge. | Pair **Model** and **Effort** under the central status so both confirmed values are readable in one glance. Give the model more width for its longer name. |
| [3 · Driving gauge](crowpanel-references/03-driving-gauge.png) | A central speed and unit sit inside concentric instrument markings. A separate fuel reading sits below. | Use the outer register for the **candidate effort** and an inward dot for the **applied effort** on the same model. Print the candidate as a word and the applied value below. On a model switch, the old pair stays in the caption and its dot disappears from the new scale. |
| [4 · Thermostat input](crowpanel-references/04-thermostat-input.png) | The illustration labels touch, rotate-to-select and press-to-confirm. A finger and curved arrows show the two input surfaces around one setpoint. | Tap a field to enter it, or focus it with the knob and press. Turning previews a choice. **Continue** stages a model; a fresh press on **Apply** sends the pair. **Cancel** or hold discards the draft. |
| [5 · Appliance carousel](crowpanel-references/05-appliance-carousel.png) | The appliance in a highlighted center slot changes between the two small frames. Neighboring appliances remain visible to the left and right. | Make **Model** a horizontal carousel. A clockwise detent brings the right neighbor into the fixed center slot; counterclockwise brings the left one in. Tap a neighbor or swipe sideways for the same preview. Stop at the ends. Show a distinguishing name in the center before Continue. |
| [6 · Appliance menu and base light](crowpanel-references/06-appliance-menu.png) | Actions surround a central control, with Return consistently low on the face. The montage also depicts a lit base and a downward press. | Reserve the lower opening of the scale for **Cancel** and **Apply**. Keep the hardware ring quiet during browsing. A new actionable request from the pinned session can pulse the base amber while the on-screen selection stays put. |

**Reading the effort gauge.** Clockwise means higher effort. Each long index corresponds to a level advertised by the selected model. Short ticks give the eye a path between levels. Only the long indices accept a detent. Gold marks the preview and a small inward dot marks the applied setting. If both occupy the same angle, the dot is still visible below the long index. The word and the **Applied** caption carry both meanings in monochrome. An inherited **Default** or a fixed setting gets a text label outside the numeric-looking scale.

**Walkthrough.** Pin *Parser review*. Home shows **Working · Context used**, **63%**, and **GPT-6.2 Sol / Medium** underneath. Tap **Effort**, then turn clockwise to **High**. The gold index moves, the applied dot stays at Medium, and **Cancel** returns to the original pair. On **Apply**, the production design waits for the owner’s readback before updating Home. The interactive preview uses a simulated owner. [Try the dial](crowpanel-session-dial-preview.html)

### Designs built for this CrowPanel

| Existing design | What it does on the 1.46-inch screen | What we took from it |
| --- | --- | --- |
| **BerryBase Focus Dial** | Focus and Volume appear as two adjacent cards. Turning the encoder highlights a card, pressing enters it, and a tap enters it directly. The active card changes fill and outline. [Project and controls][berry] · [Home renderer][berry-render] | Keep both confirmed settings in adjacent touch zones below the context readout. The provider accent highlights the focused field. Each zone accepts a direct tap. |
| **Sonocotta Music Assistant remote** | The author photographed the station browser on this board. Five reusable rows cover a list of 46 stations, with the knob moving the selection. [On-device station browser photo][station-photo] · [Build and navigation][sonocotta] | Give Model its own browser. Reuse three positions for the previous, highlighted and next model. The supplied appliance carousel sets their horizontal arrangement. Each detent changes the candidate and position count. Spend the extra space on model suffixes that distinguish similar names. |
| **Elecrow factory rotary demo** | Turning the physical knob moves between menu items or adjusts an arc on the active screen. [Factory sketch][sketch] · [Manufacturer’s device video][device-video] | Give Effort a 252-degree **on-screen arc** with a major index for each supported explicit level. Highlight the candidate index and put the exact level and its ordinal in the center. Leave the bottom opening for Cancel and Apply. The physical LED ring continues to signal session attention. |
| **HermesDisplay** | Its agent-driven card deck uses full-screen faces. Its design guide works through the geometry of a centered 272 × 236 px rectangle and shows how close its corners come to the bezel. [Card examples and project][hermes] · [Layout guide][hermes-guide] | Give each editor one job and keep names, state and controls inward from the rim. The paired Home controls occupy a 194 × 58 px row. Even its lower corners clear the rotary touch band and the painted scale. Check text and target corners against the circle on each face. |

At the native 360 px diameter, the simulator uses a 56 px context percentage, 36 px effort readout and 16 px setting values. The state, percentage and token counts share a vertical stack. The title and footer fit narrower chords, and the model carousel keeps the previous and next touch targets inside the circular glass. Allow two lines for a model name on Home and expose its full distinguishing suffix in the picker before Apply. The two Home touch zones span the wide lower chord. Check tap accuracy and caption legibility on the physical panel. Use white primary text and a provider-colored focus highlight on a dark face. Keep amber for session attention. [Controller design system](../controller-design-system.md)

## Why these controls fit a round dial

| Published pattern | Decision for this screen |
| --- | --- |
| The CrowPanel factory sketch decodes encoder direction and button events as separate inputs and uses rotation to move through a menu or adjust an arc. [Elecrow factory sketch][sketch] | Give each detent one locally rendered step. Use a press as the boundary between navigating fields, previewing values and committing a setting. A turn by itself never sends a provider request. |
| Wear OS uses a centered picker for a finite set and recommends disabling looping when order matters. Apple’s watch picker keeps the selected item central with adjacent values visible. [Wear OS pickers][wear] · [Apple pickers][applepicker] | **Model** has a fixed center slot on the widest chord, with neighboring names on either side. Show the candidate’s position and catalog size above the carousel. A model name has no numeric magnitude. |
| Crown interfaces provide immediate visual feedback and equivalent touch input. Google also demonstrates rotary input for discrete changes. [Apple Digital Crown][crown] · [Wear OS rotary input][rotary] | **Effort** is a stepped scale. Show the level in large type and one selectable major index per supported explicit level. Clamp both ends, suppress acceleration and offer swipe-to-step. A separate **Default** entry appears only if the adapter can restore inheritance. It sits outside the ordered scale. |

| Pinned session | At a glance | Primary action |
| --- | --- | --- |
| Working | **Working**, context percentage and used/capacity token counts. | **Details** shows current task and active subagents when supplied. |
| New public output | **New output** above the context percentage. Merely looking at the dial leaves the unread indicator alone. | **Open on Mac** if a target exists, otherwise **Details**. |
| Waiting for permission | Gold exclamation and **Needs approval**. One gentle amber pulse on arrival, then steady low light. | **Review request** if linked. Otherwise **Open on Mac** or **Details**. |
| Waiting for a reply | Gold question mark and **Question**. An unknown wait reason reads **Needs you**. | **Review question** for supported choices. Free text goes to the owning client. |
| Idle | **Idle** and context usage, ambient light off. | **Details**. |
| Provider disconnected or session removed | **Session disconnected** or **Session unavailable**, with the pinned title retained. | **Choose session**. Resume the pin automatically only when its exact identity reappears. |
| Mac link down | **Mac offline** and last-sync age above the cached title. Suppress the ambient request alert. | **Reconnect** can restart discovery. Disable remote actions until a fresh authenticated snapshot arrives. |

When multiple signals coexist, waiting takes priority, then new output, working and idle. A disconnected link overrides action availability. The ring only calls for attention from the pinned session. It does not imply completion or percent progress. [Current Controller status semantics](../controller-mode.md)

## Touchscreen interactions

**Trace the rim to turn. Lift to park the selection. Make a fresh tap to act.** The glass and the encoder share a cursor, so someone can begin with the knob and finish by touch. The gesture has two meanings dictated by what the face depicts. On a menu, angular travel advances from the current item. On a labeled gauge, the finger points directly at a value. A plain tap on the menu rim leaves the cursor in place.

| Face | Turn on the glass | Tap |
| --- | --- | --- |
| **Home** | Trace the perimeter clockwise to move the highlight from the primary action to Model, Effort and the other available actions in knob order. Counterclockwise walks back. Lifting parks the highlight. | Tap the central readout to open the highlighted action, or tap Model, Effort or the footer directly. Tap the pinned session name to open the session picker. |
| **Session picker** | Each detent previews the next or previous session in stable order. Keep the candidate’s identity visible in the center while browsing. | Tap **Pin** or the center candidate to bind that exact session. **Back** retains the previous pin. |
| **Model** | Turn the rim to carry one model at a time through the center lens. Crossing twelve o’clock continues smoothly. A sideways swipe across the central carousel is a one-step shortcut. | Tap a visible neighbor to preview it. Tap the center lens or **Continue** to stage the centered model and open its Effort face. **Cancel** discards the draft. |
| **Effort** | Touch the lit scale to preview its nearest supported level. Trace clockwise for higher effort or counterclockwise for lower. The pointer and word follow the finger; the applied dot stays still. Release on the arc to park the draft. A vertical swipe over the central value steps once (up increases). | Tap a position on the arc to jump there. Only a separate tap on **Apply** sends the pair. **Done** closes an unchanged pair. **Cancel** discards it. The gap below the scale belongs to the footer. |
| **Details and request text** | Turn the rim or swipe vertically through the text. The simulator advances one page per detent or swipe. Clamp at both ends. | Tap **Back** to return. On a linked request, **Continue** becomes available after the full body has been presented. Reading and scrolling leave the request pending. |
| **Choices and confirmation** | Turn the rim through the allowed answers, beginning on **Back**. On the final confirmation face, a detent cancels the staged answer and returns to choices. | Tap a named choice to stage it. Only the separate **Send** control on confirmation dispatches it. Keep the existing 500 ms released-input guard and exact request binding. [Decision guards](../protocol/companion-v2.md) |

**Gesture geometry.** These are starting values for a 360 × 360 logical face, measured from its center. A menu turn starts at radius 130–180 px; allow drift inward to 116 px once tracking. Measure successive *signed* angle changes. Every 30° of net travel produces one encoder step. Reversing cancels unspent travel, and list ends clamp. A new contact starts at zero travel wherever it lands. The Home shortcut has a 54 px radius centered 42 px above the glass center, leaving 6 px below it before the settings row. Model and Picker use a 65 px radius at the glass center. Explicit buttons win where regions overlap. The Effort scale accepts radius 124–180 px over −126° to +126° from twelve o’clock. Round to the nearest advertised level; the first and last positions are the physical ends of the visible arc. Crossing into the lower gap or off the track restores the draft value from touch-down.

**Release and cancellation.** Give a button a pressed outline on contact. Activate it only when a finger lifts on the same enabled control within 8 px of its starting point and before 500 ms. Holding the glass never submits. A deliberate shortcut swipe starts in the content, travels at least 24 px and has at least 1.5 times as much travel on its intended axis. Consume its release. A second detected contact, lost contact, leaving the disc, or a superseding session/request cancels the gesture. The first input after sleep only wakes the display. A touch that opened Effort cannot apply settings; allow a fresh Apply touch-down at least 350 ms after entry. The longer request guard applies to provider decisions.

**Checks on the real panel.** Try clockwise and counterclockwise turns across twelve o’clock, reversal between detents, tiny movements, fast turns at a list end, and an interrupted drag toward Apply. Repeat with a thumb covering the lower quadrant. Tune radii and thresholds against the actual bezel and touch reports. The browser simulator models Home, session picking, Model, Effort, paged Details, and linked request review and confirmation. [Try the touch preview](crowpanel-session-dial-preview.html)

## One-handed operation

| Where | Turn | Short press or tap | Hold / Back |
| --- | --- | --- | --- |
| Home | From the primary action, move clockwise through **Model**, **Effort**, then **Open on Mac** when available and **Change session**. Skip duplicate actions and clamp at the ends. | Activate the displayed action. | Hold opens the picker. |
| Model editor | Preview one advertised model per detent. | **Continue** stages the model locally and opens Effort for that candidate. | Discard draft and return home. |
| Effort editor | Preview one supported level per detent. Start at the confirmed effort if available. | **Apply** submits the displayed model/effort pair for this session. For an unchanged pair show **Done**. | Discard the whole draft and return home. |
| Picker | Browse one session per detent. Freeze ordering during the gesture. | Pin the highlighted identity and return home. If it disappears, require a fresh choice. | Return home with the previous pin. |
| Details or request | Scroll wrapped text. Keep a page indicator and clamp at both ends. | In Details, return home. In review, continue to choices after the full body has been presented. | Back out without sending. |
| Choices | Highlight a permitted answer. Start on **Back**. | Stage the highlighted answer on a separate confirmation screen. | Cancel the staged answer. |
| Confirmation | Turning cancels the staged answer and returns to choices. | A fresh press or tap on the named **Send** action submits once. | Cancel without sending. |

Give every hold shortcut a visible touch equivalent. A hold consumes its release. The first input after screen sleep only wakes the device. On a new waiting request, show the attention cue and update Home, but never put a decision under a finger already on the screen. In a long review, a full-width central reading column and knob paging keep the reader’s hand off the text. Preserve indentation and significant characters. If the complete content cannot be retrieved or represented faithfully, hand off to the Mac.

**Example.** Pin Claude’s *Review parser tests*. When its hook asks to run `cargo test --lib`, the dial lights amber. Press **Review request**, read the full command and working directory if supplied, turn to **Approve once**, then press to stage it. The confirmation repeats the session and decision. A separate press on **Send approval** sends it. Show **Sending**, then **Delivered to adapter** only after the host receipt. If the Mac answered first, show **Request closed**. If the connection dropped during submission and the outcome is unknown, show **Check on Mac** and suppress retries.

## Changing the pinned session’s model and effort

**Typical use.** The dial reads *Parser review · Working*, **Model: GPT-6.2 Sol**, **Effort: Medium**. Turn two clicks, press, turn once to preview **High**, then press **Apply**. The companion reports **High · Next turn** after the owning client confirms it. The current answer continues at its original settings. The names in this example illustrate the interaction; the owning client supplies the actual catalog.

Changing Model opens Effort for the candidate before either value is sent. Keep the old effort if valid. If it is unavailable, show **Choose effort** and the candidate’s supported choices; require an explicit selection. For a model with fixed effort, show **Fixed by model** and offer **Apply model**. If support is unknown, offer handoff until the owner can validate the change. Display the staged model alongside effort on the Apply screen. Every value change is reversible until Apply. A physical hold or visible **Cancel** discards the draft. A new approval can light the ring during editing without moving keyboard focus or replacing the Apply target.

**What a displayed value means.** Home shows the owner-confirmed configuration for subsequent turns. If ongoing work uses a different known pair, Details labels it **This turn** and Home labels the changed pair **Next turn**. A transcript-only observation may be labeled **Last turn** with its age. An unavailable field shows **Unknown**; a stale value carries **Offline**. A model’s catalog default is distinct from the current session’s effective level. Only show **Default (Medium)** when the owner confirms both inheritance and the resolved level. A read-only session keeps the known values visible and offers **Open on Mac** when available.

| Owning client | Read and enumerate | Proposed write path |
| --- | --- | --- |
| Codex app-server | Use the owning thread’s start/resume result and subsequent settings notifications. Call paginated `model/list` for its provider/account, including each visible model’s `supportedReasoningEfforts`. | Local CLI 0.172.0 exposes experimental `thread/settings/update` with `threadId`, `model` and `effort` for subsequent turns. Its reply is empty; reconcile the matching `thread/settings/updated` values. Negotiate this with the owning client. If unsupported, a cooperating client can stage the pair for its next user-initiated `turn/start`. Label that **Queued for next turn** until confirmed. Never start a dummy turn to apply it. [App-server model catalog][codex] |
| Claude Agent SDK, streaming TypeScript | Use the owning query’s `supportedModels()`, `supportsEffort` and `supportedEffortLevels`. Consume runtime-resolved settings when the SDK version exposes them. | The owner can use the session flag layer via `applyFlagSettings` for model/effort, or the dedicated `setModel` for model. Apply at the next turn boundary, validate both effective values, and surface any partial result. Skip a model switch that would implicitly change permission mode and offer desktop handoff. [SDK methods and ModelInfo][claudesdk] · [SDK runtime readback][claudechanges] |
| Sessions visible only through collectors or an approval hook | Show sourced observations when present. The current board session schema has neither field, and the existing Codex relay handles approvals. | Offer read-only display and identified desktop handoff until a settings-capable owner is linked. Terminal keystrokes and shared settings files cannot provide the required session targeting. Claude’s native commands can save defaults for other sessions. [Board schema](../../protocol/companion.proto) · [Existing relay](../../tools/approval/codex_relay.py) · [Claude settings scope][claudescope] |

Codex evidence can be reproduced offline with `codex app-server generate-ts --experimental --out <temp-dir>`. Inspect `ThreadSettingsUpdateParams`, `ThreadSettingsUpdateResponse`, `ThreadSettingsUpdatedNotification`, `TurnStartParams` and `Model`. The stable-only generation omits the settings update method. Availability in the CLI schema alone does not establish an attachment to a particular open desktop chat.

**Host contract.** Add a negotiated settings capability to the dial profile. Publish the provider-qualified session ID, owner connection identity, settings revision, per-field source and editability, effective pair and catalog revision. On Apply send the draft pair, base revisions and a unique operation ID. Serialize changes per session at the owner. If the Mac changes either setting, the catalog changes, or the pin moves during editing, invalidate the draft and show the latest state. Recheck any queued change when the real next turn starts, including explicit model or collaboration-mode overrides from the desktop composer. On lost acknowledgement, reconcile current state and show **Checking settings**. Scope the operation to the pinned session and deduplicate it across retries. Only a matching owner readback marks a change applied.

**Acceptance.** With two identically titled sessions, change effort on A while B is foregrounded. Verify A’s next real turn uses the selected pair, B and user defaults retain their original values, and the in-flight turn continues. Also exercise a model with a shorter effort list, fixed effort, unavailable catalog, native edit during preview, lost acknowledgement, reconnect, double press, and read-only handoff. On the 37 mm panel, check adjacent finger targets, distinct long model names, focus visibility and single-step control at fast and slow rotation.

## What Token Café already supports

| User intent | Existing source of truth | Dial behavior |
| --- | --- | --- |
| Monitor a Claude or Codex session | The session model carries qualified identity, provider, title, optional branch, state/age, waiting reason, unread flag, bounded task blob, optional subagent count and navigation availability. [Wire schema](../../protocol/companion.proto) | Draw locally from snapshots and deltas. Mark truncated task text. Reserve the full transcript for the desktop. |
| Open a known desktop session | The macOS adapter dispatches an identified target. Some sessions have details only. [Controller navigation](../controller-mode.md) | Offer the action only with a target. Report **Open requested** on dispatch acceptance. |
| Respond to Claude permission requests | A live PermissionRequest hook and broker can expose one-time approval or denial. A wait detected only in a transcript has no reply channel. [Board approvals](../board-approvals.md) | Offer only the decisions carried by the current linked request. Hand off ordinary Claude questions. |
| Respond to Codex | An owning client using the opt-in app-server relay can expose command/file approvals and supported single-choice questions. Existing unwrapped Codex Desktop sessions are monitor/handoff only. [Codex relay and limits](../board-approvals.md#codex-relay-integration-2026-10-16) | For a linked question, show one complete question at a time, with exact labels and descriptions and an explicit submit. Free text, multi-select, secret input and incomplete diffs stay on desktop. |

## Integration and acceptance

1. **Get the board working on its own.** Keep a reproducible vendor recovery image. Verify display color order, all four touch quadrants, one step per detent in both directions, press versus hold, backlight dimming and all eight LEDs. Use a new board target. The existing rectangular image and its pin assignments are specific to different hardware.
2. **Ship monitoring and exact-session opening first.** The host registry already supports up to four distinct board entries. Give the dial its own ID and key. The current handshake checks one renderer asset digest and protocol minor. Introduce an explicit round-display profile with an accepted asset digest and capability set, preserving the rectangular profile. Keep the dial’s pin, picker cursor and scroll anchors device-local. Current select/review/scroll and even desktop-open actions can mutate shared View. Add a negotiated session-targeted open path without those shared cursor side effects. [BLE host and handshake](../../src/companion/semantic.rs) · [Action dispatch](../../crates/companion-core/src/authority.rs)
3. **Enable settings on one owning client.** Start with the Codex per-thread API on a negotiated connection. Verify readback and the next real turn before enabling Claude settings for an SDK-owned session.
4. **Add provider decisions after the read path works.** Reuse verified text blobs, request IDs, digests, host-side allowed decisions and the existing broker. Bind the review and every press to the pinned session, exact request and body hash. Require completed display of the review, released inputs and the existing 500 ms quiet guard before accepting fresh confirmation input. On replacement, native answer, sleep or disconnect, discard staged intent. Use per-device review state for the round profile. [Protocol invariants and decision guards](../protocol/companion-v2.md) · [Current decision handling](../../crates/companion-core/src/authority.rs)
5. **Prove coexistence and usability.** Pin A on the dial, browse B on the rectangular board, then open A from the dial. Verify the Mac receives A and the rectangular board keeps B. Repeat with duplicate titles, removed A, a provider-reported disconnect, simultaneous requests, a native answer during confirmation and a link drop during send. Test actual-size readability and accidental presses on the purchased unit. Verify a supported provider receives exactly one reply and an unwrapped session only offers handoff.

Research and design are based on Elecrow’s published materials and Token Café source at `a736b7c`. Panel revision, physical interaction, BLE coexistence and live provider delivery on this CrowPanel still require bench testing.

[wiki]: https://media-cdn.elecrow.com/wiki/CrowPanel_1.46-inch-HMI_ESP32_Rotary_Display_360x360_IPS_Round_Touch_Knob_Screen.html
[product]: https://www.elecrow.com/crowpanel-1-46inch-hmi-esp32-rotary-display-360-360-ips-round-touch-knob-screen.html
[repo]: https://github.com/Elecrow-RD/CrowPanel-1.46inch-HMI-ESP32-Rotary-Display/tree/3dfdbfe3bc984c1222c511ee055507dfd7feac33
[factory]: https://github.com/Elecrow-RD/CrowPanel-1.46inch-HMI-ESP32-Rotary-Display/blob/3dfdbfe3bc984c1222c511ee055507dfd7feac33/factory_soucecode/RotaryScreen_1_46_Code_Core3_LVGL9/RotaryScreen_1_46.h

[sketch]: https://github.com/Elecrow-RD/CrowPanel-1.46inch-HMI-ESP32-Rotary-Display/blob/3dfdbfe3bc984c1222c511ee055507dfd7feac33/factory_soucecode/RotaryScreen_1_46_Code_Core3_LVGL9/RotaryScreen_1_46_Code_Core3_LVGL9.ino
[wear]: https://developer.android.com/design/ui/wear/guides/components/pickers
[applepicker]: https://developer.apple.com/design/human-interface-guidelines/pickers
[crown]: https://developer.apple.com/design/human-interface-guidelines/digital-crown
[rotary]: https://developer.android.com/training/wearables/compose/rotary-input
[codex]: https://developers.openai.com/codex/app-server#models
[claudesdk]: https://code.claude.com/docs/en/agent-sdk/typescript
[claudechanges]: https://github.com/anthropics/claude-agent-sdk-typescript/blob/main/CHANGELOG.md
[claudescope]: https://code.claude.com/docs/en/settings

[berry]: https://github.com/BerryBase/crowpannel-rotary-display-focusdial
[berry-render]: https://github.com/BerryBase/crowpannel-rotary-display-focusdial/blob/1f7c16ba13356ce2ebedca4e0b33af6ac2a7e5f0/focus-dial/ui_renderer.h#L43
[sonocotta]: https://sonocotta.com/crowpanel-round-knob-remote-music-assistant/
[station-photo]: https://sonocotta.com/wp-content/uploads/2026/11/knob-remote-browse-1024x768.jpg
[device-video]: https://www.youtube.com/watch?v=UwRuYpOPaLo
[hermes]: https://github.com/Incipiens/HermesDisplay-ESP32
[hermes-guide]: https://github.com/Incipiens/HermesDisplay-ESP32/blob/main/skill/hermes-display/references/card-html-guide.md
