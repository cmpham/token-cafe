# CrowPanel session dial

The Elecrow DHR55146D runs a native 360 × 360 session dial. The ESP32-S3 renders the face, reads the knob and touchscreen, and keeps the selected pin in NVS. A Mac companion follows the session selected in the Token Café desktop window and streams its display data over USB. The browser prototype and design references are in the [design document](../../docs/hardware/crowpanel-session-dial.md).

## Try the dial

- Click a patron or select a session in the desktop controller list. The dial switches to its Home face and discards any edit for the previous selection. Clearing the selection shows “Select a session.” Switching away from Token Café to another Mac app keeps the café selection.
- Home shows the percentage used and the used/available token counts. Codex uses cyan and green. Claude uses coral over plum. A missing window reads “Usage unavailable.” Open Details for exact counts.
- Tap Model or Effort, or turn to highlight the field and press. In Model, turn the knob or trace the rim to browse the carousel. Press Continue, then turn the knob or scrub the effort arc. Apply commits the displayed pair. Cancel abandons the draft.
- Hold the physical knob for 650 ms on Home to choose a session. Turn to browse, then press to pin it. Four local demos cover Codex, Claude, a question, and a permission request. Demo settings and responses stay on the board and reset on reboot.
- A live “Needs you” alert offers Open on Mac when the collector supplies a matching session link. The local request demos let you read the request, choose a response and confirm with a fresh press. Live approval and question responses take place in the owning application.
- The screen sleeps after five minutes of inactivity. The first input wakes it. A new live attention request also wakes the screen.

## Run the Mac companion

Run these commands from the repository root. The companion uses the existing release build of the Token Café collector. Build it with `cargo build --release --bin token-cafe` if needed.

```sh
python3 -m venv target/crowpanel/bridge
target/crowpanel/bridge/bin/python -m pip install pyserial==3.5 websockets==15.0.1
target/crowpanel/bridge/bin/python tools/crowpanel_bridge.py
```

Run the updated desktop build and the bridge together. The desktop publishes only its selected session over a private local socket. If several café windows are open, the bridge uses the most recently focused one. With no open café or no selection, the dial waits. For a fixed pin, pass `--session codex:YOUR_THREAD_ID` or `--session claude:YOUR_SESSION_ID`. The device receives an opaque identifier, selected display name (or “Pinned session” for a fixed pin), state, measured usage, settings and available controls. Transcript text, filesystem paths and other session entries stay on the Mac.

**Live settings.** With a transcript alone, the face labels the last observed model and effort. For writable Codex sessions, pass `--codex-socket PATH` for the app-server that owns the loaded thread. The bridge checks that server's model catalog and previous settings, sends the update to the selected thread, and reads the result back. A separately launched server cannot control an existing Desktop thread merely by knowing its ID.

A streaming Claude Agent SDK integration can import `attachClaudeDial` from [the adapter](../../tools/crowpanel_claude.mjs). Pass its active `query`, exact `sessionId`, and a `betweenTurns(callback)` implementation that holds the owning application's turn-start lock until the callback finishes. An optional `readUsage()` supplies measured `used`, `capacity` and collector state (`work`, `wait` or `idle`). Start the companion with the returned private `socketPath` as `--claude-socket PATH`. Call the returned `close()` when the query ends. Plain desktop sessions expose observed data only. The adapter was exercised with a simulated SDK query.

## Build and program this unit

Use the [project-local ESP-IDF installation](../README.md) with ESP-IDF 5.4.3. The build script checks out the pinned LovyanGFX 1.2.7 revision under `target/esp`. The panel initialization uses [Elecrow's factory source](https://github.com/Elecrow-RD/CrowPanel-1.46inch-HMI-ESP32-Rotary-Display/tree/3dfdbfe3bc984c1222c511ee055507dfd7feac33).

Stop the CrowPanel USB companion to release the port. This unit's factory partition table has its active application at 0x10000. The hardware serial filter selects the round display even when the rectangular Token Café board is also connected.

```sh
bash tools/build_crowpanel.sh
target/esp/tools/python_env/idf5.4_py3.12_env/bin/python -m esptool \
  --chip esp32s3 --port-filter serial=44:BD:8D:71:D4:04 \
  --before usb_reset --after hard_reset --baud 921600 \
  write_flash 0x10000 target/crowpanel/build/token_cafe_session_dial.bin
```

Restart the Mac companion after flashing. Its USB handshake verifies the application before sending a snapshot. A synchronization receipt confirms that the board accepted the session. The serial diagnostic `status` reports page, live/demo selection, frame count, framebuffer CRC, touch chip ID, encoder steps and touch contacts. The `capture565` diagnostic returns the board's current RGB565 framebuffer.

## Factory recovery for this unit

A complete pre-install 16 MiB image is stored locally at `target/esp/backups/crowpanel-44bd8d71d404-factory.bin`. Its SHA-256 is `5e474d299c0981edd95c8316f05f4778c41b3f52000a641dce980521bf677ce3`. Restoring this file overwrites all flash partitions, including saved preferences. For an intentional factory restore, stop the companion, verify the file hash, then use the same esptool connection options above with `write_flash 0x0 target/esp/backups/crowpanel-44bd8d71d404-factory.bin`.
