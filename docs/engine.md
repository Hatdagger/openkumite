# Shared engine services

[The catalog](../crates/kumite_catalog/src/lib.rs) resolves the selected game and installed packs.
[Session::start](../app/src/games/mod.rs) dispatches to a family with a data root and, when a launcher
is open, its window and renderer. On return the launcher takes the renderer back.

[Game code](../crates/kumite_game/src/lib.rs) owns what happens on a simulation tick. Tekken,
Virtua Fighter, Dead or Alive and Bloody Roar compile into this library. Their front ends in
[app/src/games](../app/src/games) translate the result into draw calls, sounds and save requests.
A new device backend belongs in the relevant service below.

| Change | Implementation | What stays with the game |
| --- | --- | --- |
| GPU selection, surface loss, resize or presentation | [Renderer](../crates/kumite_render/src/lib.rs) | Camera, scene and HUD composition |
| Palette blending, ordering tables or PS2 mesh drawing | [ConsolePass](../crates/kumite_render/src/console) | Which models, sprites and effects to draw |
| Device output and generated samples | [Audio output](../crates/kumite_audio/src/output.rs) and [mixers](../crates/kumite_audio/src) | Sound selection, timing and voice commands |
| File overrides, installed browser URLs or streaming | [kumite_fs](../crates/kumite_fs/src/lib.rs) and [asset decoders](../crates/kumite_assets/src) | Required resources and when to request them |
| Controller devices and physical seats | [Input](../app/src/input) | Binding a button to a move |
| Network sockets and WebRTC startup | [Transport](../crates/kumite_net/src/transport.rs) | Which mode to offer |
| Prediction, snapshots and rollback scheduling | [Rollback driver](../crates/kumite_net/src/driver.rs) | [Save, restore, checksum and deterministic step](../app/src/netplay.rs) |
| Lockstep acknowledgements, delays and desync detection | [Lockstep driver](../crates/kumite_net/src/lockstep) | [Session negotiation and state adapter](../app/src/netplay/console) |

## Rendering and sound

A console pass holds the renderer for the session. It keeps the device and queue,
uses gamma-space blending for the palette path and restores the original surface format on exit.
Resizing while the game runs changes the dimensions returned to the launcher. Cold starts and
headless capture use the same renderer initialization. Keep the format-specific pipelines separate
so a palette shader change cannot alter the lighting of a skinned stage.

On native platforms, file players and generated PCM share the active output device. Each generated
stream owns a player so leaving the session stops that source. Offline capture can decode and
mix without opening a device. Browsers use media elements for files and a browser audio stream
for generated samples.

## Players and transport

The rollback driver takes a roster and sends a slice of pads to the frame callback. The callback
can run more than once per displayed frame. Save state and hashes must include every value the
next tick reads. Keep device I/O outside the callback.

The controller allocator accepts a capacity. The current local screens expose four physical ports.
Tests exercise eight controller assignments and the rollback driver with two, four and eight inputs.
A mode still defines its own legal roster, team composition and replay format. The existing room
protocol admits up to four players. The console lockstep protocol has two peers and a fixed packet
layout. Changing either wire layout requires versioning and compatibility tests. Increasing a driver
capacity alone does not add a playable mode.

## Checks

```sh
cargo test --release -p kumite_game --test engine_boundaries --test bloody_roar
cargo test --release -p kumite_render --lib shared_device_survives_console_pass_and_readback
cargo test --release -p kumite_net --lib rollback_preserves_every_players_input
cargo test --release -p openkumite --lib reconnect_eight_devices_without_reordering
cargo test --release -p openkumite --lib netplay::
sh check.sh push
```

The GPU readback test needs a headless adapter. To exercise WebRTC locally, start
`matchbox_server 127.0.0.1:3536` and run `cargo test --release -p openkumite --lib online::tests`.
For disc-backed checks see [the PS2 guide](doa2-br3-ps2.md).
