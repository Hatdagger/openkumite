# OpenKumite redesign proposal

**Architecture and code review · 15 December 2026 · [Reviewed source b0ed520](https://github.com/openkumite/openkumite/tree/b0ed5209d294e5b8f35c74d14cb04837836ce5de)**

**Implementation status** · [The catalog](crates/kumite_catalog/src/lib.rs) now supplies game IDs, families and shared launch requirements. [The session host](app/src/games/mod.rs) routes desktop, web and Android launches and returns the window to Game data. All four families compile inside `kumite_game/src`. [Engine services](docs/engine.md) now supply the renderer, audio output, device input, file reads, transport and session drivers. See the [current source map](README.md#working-on-a-game-family) for paths and test commands. The audit below describes the linked baseline. Package counts, source sizes and line references are historical.

## Decision

Build **one application that launches eight games through a common plan**. Let a player pick a game, see exactly what is missing, choose **Automatic**, **Performance** or **Quality**, and play. Keep each game's simulation, timing, input semantics and authored presentation behind a small interface. A graphics change must leave the result of a recorded fight unchanged.

Start with three changes that players can see.

1. **Give one answer to “Can I play?”** Use the same requirements for the launcher, cold start, browser refresh, command line and Android resume. A Tekken 4 player missing Tag Tournament should see **Install Tekken Tag Tournament**, with the reason and a direct action.
2. **Keep the last working install.** Convert into temporary storage, validate and publish only after success. A wrong disc or a cancelled conversion must leave the previous version playable.
3. **Make settings predictable.** Resolve a profile for the selected game, mode, display and graphics backend. Show what actually ran and why. Scale the 3D scene to maintain the game's original pace, leaving input, audio timing and the HUD independent.

**Ease of development is a design requirement.** Someone changing a game's requirements, graphics defaults or combat rules should be able to find one owner, read a small example and run a focused test. A new game should plug into the same launcher on every supported platform.

The highest-value shared code sits around the fight. Replacing the different collision solvers or translating every fighter into a single data format would put replay compatibility and the game's feel at risk. Keep the existing Rust workspace, statically linked modules and separate converters. Introduce small internal interfaces before splitting more crates.

[Findings](#review-findings) · [Game matrix](#game-and-content-matrix) · [Architecture](#target-architecture) · [Source structure](#source-structure-and-developer-workflow) · [Graphics](#performance-and-graphics) · [Delivery](#delivery-plan) · [Evidence](#scope-and-evidence)

## Review findings

**P0** covers risk to existing installations. **P1** covers wrong launch decisions, nondeterminism and settings that do not reach the active renderer. **P2** covers repeated work and code maintenance. A code path marked *risk* was found by inspection. A *reproduction* states what was actually exercised.

### P0 · Failed conversion can remove the previous pack

[Native conversion](https://github.com/openkumite/openkumite/blob/b0ed5209d294e5b8f35c74d14cb04837836ce5de/app/src/packs.rs#L263) opens the destination directly. The T2, CS, arcade, TTT, T4, VF4 and DOA2 error paths can remove that directory after conversion has been attempted. [The browser worker](https://github.com/openkumite/openkumite/blob/b0ed5209d294e5b8f35c74d14cb04837836ce5de/crates/kumite_convert_web/src/lib.rs#L320) can clear and checkpoint the current pack on error for games outside the T3 and BR exceptions. This is an existing replacement risk. No installed user pack was deliberately damaged to demonstrate it.

The [native BR path](https://github.com/openkumite/openkumite/blob/b0ed5209d294e5b8f35c74d14cb04837836ce5de/app/src/packs.rs#L309) already writes a sibling `.part`, checks cancellation and validates it, retains `.old` and restores it if promotion fails. [Browser BR conversion](https://github.com/openkumite/openkumite/blob/b0ed5209d294e5b8f35c74d14cb04837836ce5de/crates/kumite_convert_web/src/lib.rs#L295) appends data and publishes the index after validation. Preserve T3's ability to resume partial work.

**Change** — Give each installation a generation. Stage only the affected part. Validate identity, format, required paths and content references before switching the active generation. On disk, use a same-volume rename with recovery on the next startup. In browser storage, commit a new index last and compact only after publication. Hold the old generation while a running session reads it. Check space first and offer explicit removal separately when space is insufficient. Android's disc picker should supply input to the same transaction.

**Acceptance** — Inject cancellation, wrong region, no space, corrupt output and interruption at each publish step. Reopen the application and compare the old manifest, sampled file hashes, dependent overlays and save files. Include T4 over TTT, T3 with extras, and BR1 over BR2. A remaining `.old` must recover even when the next operation is Play.

### P1 · Startup and the Play button disagree

The identity and requirements for a game appear in [`kumite_packs`](https://github.com/openkumite/openkumite/blob/b0ed5209d294e5b8f35c74d14cb04837836ce5de/crates/kumite_packs/src/lib.rs#L19), [native readiness](https://github.com/openkumite/openkumite/blob/b0ed5209d294e5b8f35c74d14cb04837836ce5de/app/src/packs.rs#L93), [browser Rust](https://github.com/openkumite/openkumite/blob/b0ed5209d294e5b8f35c74d14cb04837836ce5de/app/src/gamedata/web.rs#L11), [Game data](https://github.com/openkumite/openkumite/blob/b0ed5209d294e5b8f35c74d14cb04837836ce5de/app/src/gamedata/mod.rs#L751), [JavaScript mounting](web/index.html#L616), [the UI snapshot](web/index.html#L893) and [the cold-start decision](web/index.html#L1046).

* **UI defect.** `State::playable` requires a TTT manifest, TTT assets and a nonempty T4 fighter list for T4. [Home rows](https://github.com/openkumite/openkumite/blob/b0ed5209d294e5b8f35c74d14cb04837836ce5de/app/src/gamedata/mod.rs#L832) only mark the selected pack and BR1's BR2 dependency as needed. Missing TTT can be labelled **OPTIONAL** for T4. [ChooseMain](https://github.com/openkumite/openkumite/blob/b0ed5209d294e5b8f35c74d14cb04837836ce5de/app/src/gamedata/mod.rs#L753) also directs BR1 to its missing dependency but has no equivalent T4 route.
* **Browser reproduction.** I ran the actual `stored()`, `noData` and `snapshot().playable` expressions from `web/index.html` in Node using in-memory maps and manifest blobs. Server assets were off. The synthetic inputs test branch decisions only. They do not constitute full disc imports or gameplay tests.

| Selected game and supplied inventory | Startup requests Game data | Snapshot enables Play | Required common result |
|---|---|---|---|
| T4, TTT has its assets manifest, no T4 | No | No | Request T4 |
| T4, same TTT, empty T4 fighter list | No | No | Repair T4 |
| T4, same TTT, nonempty fighter list | No | Yes | Pass this dependency check |
| TTT, outer manifest only, no assets manifest | Yes | Yes | Repair TTT |
| BR1, only BR2 present | Yes | No | Request BR1 |
| BR3, recognized European format 2 manifest, no boot or title file | Yes | Yes | Repair BR3 |

[The browser selection handler](https://github.com/openkumite/openkumite/blob/b0ed5209d294e5b8f35c74d14cb04837836ce5de/app/src/gamedata/web.rs#L211) can reload as soon as the selected part exists, with a special case for BR1 and BR2. The TTT branch of `stored()` accepts a Tag root before it knows if T4 has fighters. The BR3 branch checks files which a manifest-only UI flag cannot describe. [Native `checked_manifest`](https://github.com/openkumite/openkumite/blob/b0ed5209d294e5b8f35c74d14cb04837836ce5de/app/src/packs.rs#L93) does extra BR validation. A boolean alone loses the reason and the action. Preserve the distinction between an install that can launch and one needing an optional extras refresh.

**Change** — Pass a normalized inventory into one pure Rust resolver. Have it return requirements, diagnostics, mount order and the next action. Serialize only the small result across the browser boundary. Keep device-specific questions such as folder permission in the host. Put these six cases in one fixture file and run them on desktop, Android and Wasm.

### P1 · The same asset path can resolve differently across platforms

[Native Tag layers](https://github.com/openkumite/openkumite/blob/b0ed5209d294e5b8f35c74d14cb04837836ce5de/app/src/packs.rs#L173) are ordered extras, arcade, T4, base. [The filesystem](https://github.com/openkumite/openkumite/blob/b0ed5209d294e5b8f35c74d14cb04837836ce5de/crates/kumite_fs/src/lib.rs#L32) picks the first existing file. [The page](web/index.html#L662) inserts the Tag base, arcade, T4 and then valid extras into a map. Later writes replace earlier entries.

**Reproduction** — I put different sentinel bytes at `assets/shared.bin` in synthetic arcade and T4 layers with no extras. The native `kumite_fs` reader, supplied with the order from `ttt_layers`, returned arcade. The actual browser `stored()` function returned T4. This proves the precedence difference. It does not establish that a released pack contains a conflicting path.

**Change** — Define precedence per game in the launch plan. Start with the documented native order and test every pair of overlays with sentinel files. Place namespaced manifests outside the conflict set. Warn on unexpected collisions and compare the winning provider and content hash on every target.

### P1 · Launch and return paths have several owners

[Desktop startup](https://github.com/openkumite/openkumite/blob/b0ed5209d294e5b8f35c74d14cb04837836ce5de/app/src/lib.rs#L11730), [browser startup](https://github.com/openkumite/openkumite/blob/b0ed5209d294e5b8f35c74d14cb04837836ce5de/app/src/lib.rs#L11962), [desktop and web switching](https://github.com/openkumite/openkumite/blob/b0ed5209d294e5b8f35c74d14cb04837836ce5de/app/src/datascreen.rs#L95) and [Android startup](https://github.com/openkumite/openkumite/blob/b0ed5209d294e5b8f35c74d14cb04837836ce5de/app/src/android.rs#L41) branch on game selection independently. [`packs::game`](https://github.com/openkumite/openkumite/blob/b0ed5209d294e5b8f35c74d14cb04837836ce5de/app/src/packs.rs#L62), [`beast::selected`](https://github.com/openkumite/openkumite/blob/b0ed5209d294e5b8f35c74d14cb04837836ce5de/app/src/beast.rs#L11) and the save helpers read persisted selection again. [`LaunchSpec`](https://github.com/openkumite/openkumite/blob/b0ed5209d294e5b8f35c74d14cb04837836ce5de/app/src/launch.rs#L21) already describes 13 modes, mainly for the Tekken family. DOA2, VF4, Beast and crossover take other routes.

The main [`App`](https://github.com/openkumite/openkumite/blob/b0ed5209d294e5b8f35c74d14cb04837836ce5de/app/src/lib.rs#L759) has 138 field declarations, 68 of them directly typed `Option<…>`, including conditional fields. Some are legitimate caches. Others represent different active games, movies, online sessions and replay screens. Independent flags make valid combinations and teardown order hard to verify. [`kumite_fs::set_layers`](https://github.com/openkumite/openkumite/blob/b0ed5209d294e5b8f35c74d14cb04837836ce5de/crates/kumite_fs/src/lib.rs#L20) changes a process-wide mount. [Save selection](https://github.com/openkumite/openkumite/blob/b0ed5209d294e5b8f35c74d14cb04837836ce5de/app/src/save.rs#L30) is also derived from global selection. Loading the next title while the previous one has pending reads or save writes is risky.

**Change** — Resolve selection once per launch, give the session a fixed mount and save namespace, and keep one active runtime. Use a session ID on asynchronous results. A late upload or completion from the previous session must be discarded. Retain the current browser reload fallback until every route can safely release its handles.

### P1 · Graphics options reach different subsets of games

| Current path | What the source does | Gap |
|---|---|---|
| [Main graphics](https://github.com/openkumite/openkumite/blob/b0ed5209d294e5b8f35c74d14cb04837836ce5de/app/src/graphics.rs#L198) and [application](https://github.com/openkumite/openkumite/blob/b0ed5209d294e5b8f35c74d14cb04837836ce5de/app/src/lib.rs#L10328) | Fits a GPU-class pixel budget, chooses a scene scale, then applies renderer settings. `--graphics auto` aliases Recommended. | No input for game, stage, number of actors or measured frame cost in the recommendation. |
| [VF4](https://github.com/openkumite/openkumite/blob/b0ed5209d294e5b8f35c74d14cb04837836ce5de/app/src/vf4front.rs#L1225) | Selects filtered textures and requests 4 samples on desktop, 1 on web and Android. The [HUD path](https://github.com/openkumite/openkumite/blob/b0ed5209d294e5b8f35c74d14cb04837836ce5de/app/src/vf4front.rs#L674) separately reads the saved graphics and CLI arguments. | HUD and 3D settings come from different sources. |
| [DOA2](https://github.com/openkumite/openkumite/blob/b0ed5209d294e5b8f35c74d14cb04837836ce5de/app/src/doa2play.rs#L591) and [crossover](https://github.com/openkumite/openkumite/blob/b0ed5209d294e5b8f35c74d14cb04837836ce5de/app/src/crossover.rs#L231) | Both construct their own filtered `RenderSettings` over defaults. | They can bypass the policy exposed by the main graphics menu. |
| [Beast](https://github.com/openkumite/openkumite/blob/b0ed5209d294e5b8f35c74d14cb04837836ce5de/crates/kumite_beast/src/frontend/options.rs#L186) | Has its own preferences and render scales of 0.5, 1, 1.5 and 2. [The host](https://github.com/openkumite/openkumite/blob/b0ed5209d294e5b8f35c74d14cb04837836ce5de/crates/kumite_beast/src/app/host.rs#L55) creates a separate renderer. | The general menu also offers 0.25 and 0.75. BR3 has a separate startup path. Claims of universal support need a per-backend capability check. |

**Change** — Resolve the same intent before creating each renderer. Let each renderer return its effective settings, rejected requests and reasons. Preserve intentional differences such as PS1 pixel filtering, PS2 stage shadows and HUD aspect.

### P1 · Content loading can occur inside rollback

The Tekken 3 Force path [prefetches boss files](https://github.com/openkumite/openkumite/blob/b0ed5209d294e5b8f35c74d14cb04837836ce5de/app/src/lib.rs#L6885). [`force_sim`](https://github.com/openkumite/openkumite/blob/b0ed5209d294e5b8f35c74d14cb04837836ce5de/app/src/lib.rs#L9535) can still call `cached_actor` on a miss from the [rollback callback](https://github.com/openkumite/openkumite/blob/b0ed5209d294e5b8f35c74d14cb04837836ce5de/app/src/lib.rs#L3532). It loads and clones an [`Actor`](https://github.com/openkumite/openkumite/blob/b0ed5209d294e5b8f35c74d14cb04837836ce5de/crates/kumite_game/src/lib.rs#L686), logs a failure and can omit a replacement if the actor count is short. Prefetching bytes does not guarantee a decoded actor. This is a possible stall or peer divergence on a failed load. No live desync was observed. This finding concerns the T3 implementation, independently of T4 Force.

**Change** — Resolve the full actor set before confirming a stage. Give the step a read-only table of validated handles. Fail the session preparation with the missing fighter ID if incomplete. Test that replay, normal execution and re-simulation issue zero filesystem requests in a boss transition and reach the same checksums.

### P1 · Crossover requires games that are not in the matchup

[`Runtime::load`](https://github.com/openkumite/openkumite/blob/b0ed5209d294e5b8f35c74d14cb04837836ce5de/app/src/crossover.rs#L142) checks both TTT and VF4 directories, mounts the Tag base, creates an application and reads the VF4 manifest even for a DOA2 player against a BR3 opponent. [The crossover match](https://github.com/openkumite/openkumite/blob/b0ed5209d294e5b8f35c74d14cb04837836ce5de/crates/kumite_game/src/crossover.rs#L61) has historical seat and stage assumptions. There are real support dependencies, including [HUD and announcer data](docs/crossover.md#L23). Removing the directory checks alone would move the failure later.

**Change** — Describe each selected fighter, arena, HUD, announcer and ruleset as a provider of required data. Report actual dependencies first. Then remove unused seat placeholders one at a time. A DOA2 versus BR3 match on a DOA2 stage should eventually need only those packs plus any explicitly selected presentation pack. Keep crossover offline and opt-in until separate compatibility tests justify expanding it.

## Duplication worth removing

**P2 · Consolidate the parts that can be tested in isolation.**

The scan found 24 repeated sequences in 21 file pairs across 26 files. Ten sequences came from the ten pairings of five BR3 program files with a similar opening. Counting these as ten separate systems would misdirect the work. The more expensive duplication is often behavior expressed differently in Rust and JavaScript.

| Evidence in the reviewed tree | Recommendation | Guardrail |
|---|---|---|
| `kumite_beast/src/fight/fight_data.rs:664–685` and `frontend/mod.rs:482–503` repeat 22 boot page coordinates. | Put a single immutable table next to the VRAM layout. | Compare font, cursor and fight overlays before and after loading. Keep each caller's upload order. |
| Beast `render/frame.rs:659–685,718–737` and `render/ps2.rs:684–709,718–737` repeat copy and readback work. | Share buffer layout, row alignment, mapping and row unpacking first. | Test non-aligned widths, alpha and channel order with both renderers. Never force a synchronous readback in live play. |
| `kumite_game/src/t4.rs:1778–1803` and `t4/brawl.rs:557–582` repeat the round voice, banner, start sound and control handoff. | Have a T4 helper emit ordered cues given the frame, round and timing table. | Compare event ticks for regular and final rounds. Leave camera RNG consumption and winner logic in each mode. |
| Beast `fight/round.rs:533–580` and `fight/team/round.rs:235–282` share 36 retained lines. BR1 and BR2 AI also have overlaps. | Characterize identical transitions first. Extract only where state and event order match. | Singles, team changes, rematches, old saves and replay fixtures must stay identical. |
| [Local T4 selection](https://github.com/openkumite/openkumite/blob/b0ed5209d294e5b8f35c74d14cb04837836ce5de/app/src/t4front.rs#L3828), [network selection](https://github.com/openkumite/openkumite/blob/b0ed5209d294e5b8f35c74d14cb04837836ce5de/app/src/t4net.rs#L30) and [costume mapping](https://github.com/openkumite/openkumite/blob/b0ed5209d294e5b8f35c74d14cb04837836ce5de/crates/kumite_game/src/t4.rs#L167) represent choices at different stages. | Share a pure eligibility function keyed by fighter and resolved outfit. Keep menu navigation, lock timing and peer validation separate. | Different buttons can alias one outfit. Reject a duplicate human pick, preserve the first lock, permit undo and let the player choose again in local and online play. |
| `app/src/gamepad.rs`, `gamepad_android.rs`, `gamepad_web.rs`, Beast input and `web/index.html:268–288` map the same devices to different conventions. | Normalize device identity, connection changes, axes, timestamps and edges once. Map physical inputs to game actions at the runtime boundary. | Preserve player order, touch insets, button aliases, simultaneous inputs and edge consumption across multiple ticks. |
| Desktop, Android and web all host game data and run jobs. `app/src/dataui.rs`, `app/src/packs.rs` and `kumite_convert_web/src/lib.rs` contain overlapping orchestration. | Share job descriptions, progress states, cancellation and validation. Keep the picker, storage and worker implementation platform-specific. | Preserve the web worker boundary, Android document permissions and resumable native installs. |

### Where copying reflects a real boundary

* [Tekken Tag's dialect](https://github.com/openkumite/openkumite/blob/b0ed5209d294e5b8f35c74d14cb04837836ce5de/crates/kumite_sim/src/dialect.rs#L1) translates compatible data at load time. T4, VF4, DOA2 and the BR runtimes have different rules, timing and representation. Preserve those contracts. Share replay diagnostics, contact visualization and fixture runners across them.
* [Crossover contacts](https://github.com/openkumite/openkumite/blob/b0ed5209d294e5b8f35c74d14cb04837836ce5de/crates/kumite_sim/src/crossover.rs#L195) evaluate both players from one snapshot. Keep the units, damage conversion and simultaneous-hit policy in that explicit ruleset. Native fights retain their wall, throw, hit and ring-out semantics.
* The standalone Beast checkout at `f2303d1` has 345 tracked Rust files below `src/`. Of these, **343 have a matching relative path** in `crates/kumite_beast/src/` and **277 are byte-identical**. Treat the integrated code as the proposed home for fixes. If the standalone product continues, have it depend on the same versioned library. Keep its independent build available until a retirement decision. No repository needs to be archived for this design.
* Keep the converters separately versioned. Check their output contracts at the loader boundary. `cargo tree` for the browser game includes the BR1, BR2, BR3, Q3 and VF4 converter packages. The conversion worker also depends on the three BR packages and VF4. Measure linked size separately. Cargo includes dependencies whose unused functions can disappear at link time. [VF4 reads rig types and functions directly](https://github.com/openkumite/openkumite/blob/b0ed5209d294e5b8f35c74d14cb04837836ce5de/crates/kumite_vf4/src/data.rs#L6). Move reusable readers and rig math to small format libraries before testing which converter features can be disabled.

## Game and content matrix

Eight main games are defined by [`Game`](https://github.com/openkumite/openkumite/blob/b0ed5209d294e5b8f35c74d14cb04837836ce5de/crates/kumite_packs/src/lib.rs#L183). Eleven content parts include three T3 add-ons. Crossover is a mode with its own content requirements. D, W and A mean desktop, browser and Android routes in the reviewed code. Individual modes and devices still need testing.

| Entry | Current requirements and route | First profile or compatibility test |
|---|---|---|
| Tekken 3 · D/W/A | T3 base and installed layers. Optional T2 fighters, CS stages and arcade stages. | Test the same match with and without extras. Include Force boss changes, Ball, four-seat play and rollback. |
| Tekken Tag Tournament · D/W/A | TTT `assets/` root. Account for extras freshness and optional stage overlays. | Tag swap, multi-character memory, bowling and a missing optional overlay. |
| Tekken 4 · D/W/A | TTT base plus T4 fighters and arenas. Retain this requirement while real assets are shared. | VS, Team, 2–4 player Force, Tag Brawl team and free-for-all. Compare local, replay and supported online execution. |
| Virtua Fighter 4 Evolution · D/W/A | Standalone VF4 assets, rig data and own front end. | Silhouette quality, cloth, native camera, ring-outs, suspend and rejoin of the local session. |
| Dead or Alive 2 Hardcore · D | Standalone pack on desktop. Conversion and play need separate platform flags. | Floor transitions, danger zones, reflections and native camera. Do not advertise mobile or web play on pack detection alone. |
| Bloody Roar · D/W/A | Both BR1 and BR2. Dedicated four-fighter, eleven-stage entry using the PS1 runtime. | Enforce the dedicated selection, both disc identities and the correct save context. |
| Bloody Roar 2 · D/W/A | BR2 alone, with BR1 data mounted when present. | Compare BR2 alone and with additions. Keep previous simulation versions and optional stage fixtures. |
| Bloody Roar 3 · D/W/A | US or European pack with matching program, title resources and format. | Render the same number of simulated seconds for both regions. Include a transformation, HUD and movie transition. |
| Experimental crossover · D | Offline, selected via the CLI. Dependencies also include presentation and support data described above. | Compare DOA2 versus BR3 on stage 38 with T4 versus VF4. Exercise stage bounds, energy, knockout and replay. |

### Scope of shared audio and video

[Desktop playback](https://github.com/openkumite/openkumite/blob/b0ed5209d294e5b8f35c74d14cb04837836ce5de/app/src/audio.rs#L1) uses rodio, [web playback](https://github.com/openkumite/openkumite/blob/b0ed5209d294e5b8f35c74d14cb04837836ce5de/app/src/audio_web.rs#L1) depends on browser interaction to unlock audio and [Beast](https://github.com/openkumite/openkumite/blob/b0ed5209d294e5b8f35c74d14cb04837836ce5de/crates/kumite_beast/src/audio/mod.rs#L1) mixes its own sound banks. Share the output lifecycle, volume policy, event timestamps and device recovery. Keep bank decoding, channel priority and authored delays in their current runtime. Allow silent playback when no output device exists.

For recording, define a common stream of timestamped video frames and sample ranges. Adapt [native export](https://github.com/openkumite/openkumite/blob/b0ed5209d294e5b8f35c74d14cb04837836ce5de/app/src/video.rs#L1) and [Beast capture](https://github.com/openkumite/openkumite/blob/b0ed5209d294e5b8f35c74d14cb04837836ce5de/crates/kumite_beast/src/app/video.rs#L1) behind it. A bounded offline queue can wait for an encoder. A live session must never stall its simulation on a recording queue. Add tests for dropped video frames, long looping tracks and PAL audio synchronization.

## Target architecture

### One host for every game

```mermaid
flowchart TD
    UI["Game data / CLI / web / Android"] --> R["Resolve launch"]
    C["Game catalog and installed content"] --> R
    R -->|Missing or incompatible| D["Repair action or conversion"]
    D --> C
    R -->|Ready| P["Launch plan"]
    P --> H["OpenKumite session host"]
    H --> T["Tekken"]
    T --> T3["Tekken 3"]
    T --> TTT["Tag Tournament"]
    T --> T4["Tekken 4"]
    H --> B["Bloody Roar"]
    B --> B1["BR1"]
    B --> B2["BR2"]
    B --> B3["BR3"]
    H --> V["Virtua Fighter"]
    V --> VF["VF4 Evolution"]
    H --> A["Dead or Alive"]
    A --> DOA["DOA2 Hardcore"]
    H --> X["Crossover mode"]
    H --> G["Display capabilities and profile"]
    G --> F["Effective render settings"]
    F --> K["Shared renderer or Beast renderer"]
```

The host owns one active session. A series groups related code and gives developers a predictable place to look. Each game remains a separate launcher choice. For example, all three Bloody Roar entries use the same family adapter. Inside it, [Beast's existing runtime selection](https://github.com/openkumite/openkumite/blob/b0ed5209d294e5b8f35c74d14cb04837836ce5de/crates/kumite_beast/src/app/host.rs#L38) routes BR1 and BR2 to PS1 logic and BR3 to PS2 logic. The host never needs to know which console a game came from.

These are proposed responsibilities. Start as modules, with one small dependency-free catalog crate where the game and the conversion worker must share definitions. Keep rendering, windowing and converter code out of the catalog. Avoid a runtime plugin loader.

| Owner | Receives | Produces and guarantees |
|---|---|---|
| Catalog and validation | Stable game, mode, platform, region and part IDs | Requirements, allowed combinations, optional overlays, format policies and repair messages. Converter libraries provide file facts through adapters. |
| Inventory and mounts | Validated files, fingerprints, installed extras and accessible roots | A versioned inventory plus ordered read-only mounts for each live session. Asset cache keys include content identity and generation. |
| Launch resolver | Request, inventory and supported platform features | A launch plan or a typed reason with an action. Same inputs produce the same result without I/O. |
| Session host | Plan, platform events and monotonic time | One live owner for the window, surface lease, device input, audio output, loading jobs, pause and teardown. |
| Game runtime | Validated game data, tick inputs, seed and rules version | State transitions and presentation events. It declares its tick policy, rendering needs and supported modes. |
| Render adapter | View state, runtime-specific drawing data and resolved profile | A rendered frame, effective settings, timing and memory counters. The runtime retains authorship of camera, lighting and effects. |
| Replay and network adapters | Session identity, ordered inputs and compatibility metadata | Existing native replay formats and transports, plus common diagnostics. No automatic assumption that a game supports online play. |

### Data flow and lifecycle

Use a few explicit values at the boundaries. Suggested names below are design sketches.

```text
LaunchRequest = game + mode + platform + seats + selected content + launch intent
Inventory     = pack IDs + identities + versions + capabilities + validated paths
Decision      = Ready(LaunchPlan) | NeedsData(actions) | Unsupported(reason)
LaunchPlan    = runtime + rules + tick policy + mounts + save namespace
              + input mapping + network/replay capabilities + profile request
DisplayPlan   = requested settings + effective settings + reasons + device key
```

1. Resolve the game from the explicit request or saved selection. Keep existing IDs and CLI spellings. Treat screenshots, video export, replay verification, online matches and interactive play as different launch intents. An unsupported combination should fail before a window or save is created.
2. Validate every dependency. Compute a stable ordered mount list, including any extras tied to a particular pack fingerprint. The UI renders actions from the decision. A headless caller receives the same diagnostic and a nonzero exit code. Add a proposed `--explain-launch` command to show the plan without starting a game.
3. Prepare the session with a cancellation token. Open a per-session save store, warm required actors, create or reuse a supported graphics device and show loading progress. Pin a content generation before reading any game files.
4. Run `prepare → ready → running ↔ suspended → draining → closed`. Keep game menus and rounds inside the running state. On device loss, rebuild GPU resources from CPU-side content. On pause or backgrounding, reset wall-clock debt and explicitly handle the network session's pause rules.
5. On return to Game data, stop new jobs, drain audio and pending captures, complete or cancel writes, release surface ownership and unmount. Record errors with a launch ID. The host must recover cleanly if the next runtime fails halfway through preparation.

[Beast's `Player`](https://github.com/openkumite/openkumite/blob/b0ed5209d294e5b8f35c74d14cb04837836ce5de/crates/kumite_beast/src/app/host.rs#L44) and [`datascreen::Root`](https://github.com/openkumite/openkumite/blob/b0ed5209d294e5b8f35c74d14cb04837836ce5de/app/src/datascreen.rs#L35) provide the first transition seam. Initially keep the existing surface handoff and each renderer's device ownership. Share capability reporting, failure handling and capture utilities before attempting device reuse. Android's [Adreno fallback](https://github.com/openkumite/openkumite/blob/b0ed5209d294e5b8f35c74d14cb04837836ce5de/crates/kumite_render/src/lib.rs#L842) and [particle shader](crates/kumite_render/src/shader.wgsl) remain regression requirements.

## Source structure and developer workflow

The reviewed [`app/src/lib.rs`](https://github.com/openkumite/openkumite/blob/b0ed5209d294e5b8f35c74d14cb04837836ce5de/app/src/lib.rs#L759) has 12,826 lines. [`ttt.rs`](https://github.com/openkumite/openkumite/blob/b0ed5209d294e5b8f35c74d14cb04837836ce5de/app/src/ttt.rs) and [`t4front.rs`](https://github.com/openkumite/openkumite/blob/b0ed5209d294e5b8f35c74d14cb04837836ce5de/app/src/t4front.rs) have 7,135 and 6,889. A contributor trying to change a menu can encounter launch routing, match state and networking in the same file. Split by responsibility as features move. Keep related code close enough that a change can be reviewed with its tests.

### Proposed source tree

This is a destination map. Existing simulation and renderer crates stay in place while their application adapters move. The paths below show selected modules only.

```text
app/src/
  main.rs                         Desktop executable entry
  lib.rs                          Public entry points and module wiring
  host/
    session.rs                    Start, suspend, resume and close a session
    clock.rs                      Tick scheduling and presentation timing
    graphics.rs                   Resolve requested and effective profiles
  platform/
    desktop.rs  web.rs  android.rs
  launcher/
    game_data.rs                  Show requirements and repair actions
    cli.rs                        Translate arguments into a launch request
  games/
    mod.rs                        Map each game ID to its adapter
    tekken/
      mod.rs                      Behavior shared across Tekken titles
      t3/  ttt/  t4/
    bloody_roar/
      mod.rs                      Session handoff and presentation
      br1/  br2/  br3/
    virtua_fighter/vf4/
    dead_or_alive/doa2/
    crossover/                    Compose fighter and stage providers
crates/
  kumite_catalog/src/             Shared game definitions and resolver
    games/                        One definition per title, grouped by series
    resolve.rs                    Requirements and ordered mount plan
  kumite_packs/  kumite_fs/       Installation and storage
  kumite_game/
    src/tekken/                   t3, tag, t4 and shared Tekken code
    src/dead_or_alive/doa2/
    src/virtua_fighter/vf4/
    src/crossover/                Cross-game match coordination
    src/bloody_roar/              BR1–3 rules, menus, session state and replays
  kumite_sim/                     Shared simulation primitives and Tekken rules
  kumite_render/  kumite_net/     Shared renderer, network transports and frame drivers
  kumite_assets/  kumite_audio/   Asset codecs, sample playback and mixing
```

Use the same names inside each game folder where they apply. `mod.rs` exposes the adapter, `menu.rs` handles title-specific navigation, `input.rs` maps actions and `presentation.rs` translates game state into drawing and audio requests. A title that only needs a small adapter can start as one file. Add a module when there is a responsibility to put in it.

### Where a change belongs

| Task | First place to edit in the proposed layout | How to check it |
|---|---|---|
| Change the packs T4 needs | `crates/kumite_catalog/src/games/tekken/t4.rs` | Remove TTT from a synthetic inventory. Cold start and Play must give the same repair action. |
| Change the default profile for four-player Force | Mode defaults in `crates/kumite_catalog/src/games/tekken/t4.rs` | Resolve a four-seat request and a duel on the same simulated GPU. Only Force should change. |
| Change how a GPU limit affects every title | `app/src/host/graphics.rs` | Supply an unsupported sample count and check the effective value and explanation. |
| Fix BR3 regional timing | [`crates/kumite_beast/src/fight/br3/mod.rs`](https://github.com/openkumite/openkumite/blob/b0ed5209d294e5b8f35c74d14cb04837836ce5de/crates/kumite_beast/src/fight/br3/mod.rs#L142) and its clock tests | Verify 300 PAL and 360 US ticks in six uninterrupted seconds. |
| Fix a controller reconnect on Android | `app/src/platform/android.rs` | Reconnect the device during a session and check that its seat and bindings survive. |

### Two examples to run today

From the workspace root, run either test without a disc or installed game data. The [pack test](https://github.com/openkumite/openkumite/blob/b0ed5209d294e5b8f35c74d14cb04837836ce5de/app/src/packs.rs#L415) exercises all eight combinations of Bloody Roar packs. The [graphics test](https://github.com/openkumite/openkumite/blob/b0ed5209d294e5b8f35c74d14cb04837836ce5de/app/src/graphics.rs#L581) shows how simulated displays and GPUs affect the recommended settings.

```sh
cargo test --locked --release -p openkumite --lib bloody_roar_game_dependencies
cargo test --locked --release -p openkumite --lib recommended_by_the_screen_and_the_gpu
```

Each command should report one passing test. When a rule moves, move its test with it and update the command in the same pull request.

### Rules for readable code

* **Keep one source of truth.** The catalog owns stable IDs, display names, platform support, content requirements and profile defaults. Game adapters own executable behavior. Generate the launcher list from the catalog and use an exhaustive Rust match to construct adapters. Test that every advertised entry resolves on each supported target.
* **Make dependencies visible.** Pass a launch plan, input frame or asset handle to the code that needs it. Keep filesystem access, saved preferences, OS calls and wall-clock reads outside deterministic simulation. A platform picker returns a selection or cancellation. The catalog decides whether the selection satisfies a game.
* **Use domain names and types.** Distinguish `GameId` from `PartId`, `SimulationTick` from `RenderFrame` and physical pixels from logical units. Prefer named options and enums over positional booleans. Return specific outcomes such as `MissingPack` or `UnsupportedMode` so UI and CLI can explain the same failure.
* **Keep interfaces small.** Expose the minimum public API from each module. Keep private helpers beside their callers. Move code to a family module once two games share a tested rule. Move it into the host only when the behavior is independent of the series.
* **Write down the reason.** Start each module with a short Rustdoc description of what it owns, its units and any compatibility constraints. Keep original program addresses and timing notes beside the code they explain. Document generated files and the command that regenerates them.

### Adding a supported game

1. Add the catalog entry and synthetic inventories for a ready install, a missing dependency and an unsupported platform. Keep the persisted ID stable even if the display name changes.
2. Add the title under its series in `app/src/games/`, reuse the family adapter where possible and register the title in `app/src/games/mod.rs`. Connect its runtime to the host's lifecycle, input, profile and storage services. Declare only the modes the runtime implements.
3. Run a headless launch test, return to Game data and launch a different family. Check that the first game's settings, audio and mounts cannot leak into the second session.
4. Add a short example to the repository's developer guide. Include the entry point, a sample request, expected output and the smallest useful test command. Keep the example runnable with synthetic data.

**Acceptance test for the structure** — Ask a contributor to add a test-only title and change its default graphics profile. They should be able to do it through the catalog, adapter and tests, with zero edits to the desktop, web or Android event loops. The launcher should show the new entry and explain a missing pack without a new JavaScript condition.

## Performance and graphics

### What players should get

Place **Graphics** next to the selected game in Game data and expose the same controls in the pause or options screen. Show the current device, display resolution, internal scene size, game rate, effective sample count and fallback reasons. Offer a global default and a per-game override with **Use global settings** and **Reset this game**. Keep the existing original/enhanced look independent of the performance goal.

| Choice | Starting policy | Runtime adjustment |
|---|---|---|
| Automatic | Start from [`Display::recommended`](https://github.com/openkumite/openkumite/blob/b0ed5209d294e5b8f35c74d14cb04837836ce5de/app/src/graphics.rs#L198), clamp to supported features and the last verified result for this game and mode. | Prefer stable frame delivery. Lower costly optional effects or internal resolution after sustained GPU pressure. |
| Performance | Begin at or below native scene resolution with 1× MSAA and optional glow off. Keep readable UI, stage cues, contact shadows where required and all gameplay effects. | Prefer spare capacity for busy scenes and additional actors. Offer lower supported scales when GPU-bound. |
| Quality | Begin at native resolution. Add supported anti-aliasing, shadows, filtering or supersampling in a measured order. Respect the game's look. | Keep the highest stable tested combination. Report any downgrade. Never trade away simulation steps. |
| Custom | Show the actual controls the selected renderer can honor. Preserve explicit user choices. | Disable automatic changes to locked fields. A hardware limit still wins and appears in the explanation. |

**Precedence** — Start with the game and platform defaults, then apply global preferences, game overrides, explicit command-line choices and hard compatibility limits, in that order. Keep user intent separate from the fitted result so plugging into a smaller display does not destroy the saved choice. Preserve `--graphics recommended`, `--graphics default`, `--look`, `--render-scale` and `--aa`. Add any new switches only after defining the same behavior in the UI. Version the settings independently of simulation and save data.

Example of the proposed explanation, using illustrative numbers rather than benchmark results.

```text
Tekken 4   /   Force   /   4 players   /   Performance
Display      1920 × 1080      HUD at display resolution
3D scene     1440 × 810       75% scale
Simulation   60 Hz            local session
AA           1×               2× unavailable for this target format
Glow         Off              performance preference
```

### Start with a predictable baseline

With today's main renderer, `--graphics recommended --stats` is a useful measurement baseline. [The GPU heuristic](https://github.com/openkumite/openkumite/blob/b0ed5209d294e5b8f35c74d14cb04837836ce5de/app/src/graphics.rs#L134) assigns the integrated tier a budget of 3840 × 2160 scene pixels. At a 1920 × 1080 output, a 2× scale can therefore fit that budget. The same scale can be chosen for a duel and a crowded Force encounter. That choice has no evidence about the cost of those two scenes. The proposal keeps the heuristic for the initial estimate and checks it against real frame times before storing a profile.

### How to choose a profile

1. **Probe capabilities.** Read backend, adapter class, supported color/depth formats and sample counts, maximum texture side, presentation modes, drawable size and the runtime's supported settings. In a browser, tolerate unknown adapter identity and missing timestamp queries. Only use a memory budget when one is available or conservatively estimated.
2. **Reject unsafe combinations before allocation.** Calculate the working set for the scaled scene, depth, MSAA and resolve targets, shadows, post-process surfaces, UI and resident textures. A 3840 × 2160 scene with 4× MSAA and 4-byte color and depth samples uses about **253 MiB** for those two multisampled attachments alone. A 2× scale doubles both dimensions and quadruples that cost. Texture dimension checks alone cannot prevent memory exhaustion.
3. **Fit to the workload.** A two-player duel, four-player Force, Tag Brawl and video export should have separate measurements. Cache successful results by renderer revision, backend, local device class, display size, game and mode. Re-evaluate after a major display, driver or renderer change. Keep measurements local.
4. **Observe before adapting.** Reuse [debug timing](https://github.com/openkumite/openkumite/blob/b0ed5209d294e5b8f35c74d14cb04837836ce5de/app/src/debug.rs#L549), [Beast frame accounting](https://github.com/openkumite/openkumite/blob/b0ed5209d294e5b8f35c74d14cb04837836ce5de/crates/kumite_beast/src/app/perf.rs#L58) and [optional GPU timestamps](https://github.com/openkumite/openkumite/blob/b0ed5209d294e5b8f35c74d14cb04837836ce5de/crates/kumite_beast/src/render/gpu_timer.rs#L14). Record input sampling, simulation, rollback, decode, upload, CPU draw preparation, GPU time, presentation waits, memory and missed deadlines separately. An FPS counter cannot distinguish a GPU bottleneck from VSync or a blocking asset read.
5. **Change one thing at a time.** Start with a two-second rolling window after warm-up. As an initial tuning hypothesis, step down once after two windows over 95% of the presentation budget with GPU pressure or repeated misses. Step up only after ten seconds below 70% with no misses. Ignore loading, pauses, shader compilation and background time. If CPU time dominates, inspect actor decoding, animation, draw submission and cache misses first. Avoid repeatedly lowering resolution for a CPU stall.
6. **Keep expensive changes off the fight path.** [`Renderer::set_settings`](https://github.com/openkumite/openkumite/blob/b0ed5209d294e5b8f35c74d14cb04837836ce5de/crates/kumite_render/src/lib.rs#L1482) clamps MSAA, rebuilds pipelines when samples change, replaces shadow resources and can reconfigure the surface. Apply these at load or between rounds. Only enable live scale changes when targets can be swapped without a visible stall. Bound the number of cached targets. If allocation fails, retry one safe configuration and return an actionable error if that fails.
7. **Keep offline output reproducible.** Pin the capture resolution and presentation settings for screenshots, video, comparison runs and automated tests. Drive export from the game clock, independently of live frame pacing. Log the resolved profile beside the output.

The initial thresholds above are proposals. A stable 60 Hz display has a 16.67 ms presentation interval. A 50 Hz game has a 20 ms simulation interval even on a 60 or 120 Hz screen. Benchmark actual adapters before treating a setting as a default.

### Time, simulation and presentation

| Existing route | Current timing policy | Migration constraint |
|---|---|---|
| [Main application](https://github.com/openkumite/openkumite/blob/b0ed5209d294e5b8f35c74d14cb04837836ce5de/app/src/lib.rs#L10847) | `STEP` is 16,666,667 ns. [Debug stepping](https://github.com/openkumite/openkumite/blob/b0ed5209d294e5b8f35c74d14cb04837836ce5de/app/src/debug.rs#L241) caps accumulated time at ten steps. | Keep debug pause, single-step, online scheduling and visual interpolation distinct. |
| [DOA2](https://github.com/openkumite/openkumite/blob/b0ed5209d294e5b8f35c74d14cb04837836ce5de/app/src/doa2play.rs#L859) and [VF4](https://github.com/openkumite/openkumite/blob/b0ed5209d294e5b8f35c74d14cb04837836ce5de/app/src/vf4front.rs#L2437) | Both compute elapsed time × 60 and cap catch-up at six ticks. | Share the arithmetic, with separate policies for paused, training and result states. |
| [BR1/2](https://github.com/openkumite/openkumite/blob/b0ed5209d294e5b8f35c74d14cb04837836ce5de/crates/kumite_beast/src/app/mod.rs#L136) | 60 Hz session with its own replay and input handling. | Compare saved versions and hashes on each target. |
| [BR3](https://github.com/openkumite/openkumite/blob/b0ed5209d294e5b8f35c74d14cb04837836ce5de/crates/kumite_beast/src/app/br3.rs#L200) | Fractional tick accumulator, elapsed clamped to 100 ms and at most four steps per call. [Machine rate](https://github.com/openkumite/openkumite/blob/b0ed5209d294e5b8f35c74d14cb04837836ce5de/crates/kumite_beast/src/fight/br3/mod.rs#L142) is 50 Hz for Europe, 60 Hz for US. | Preserve regional rates and movie timebases. Six uninterrupted seconds must yield 300 or 360 game ticks respectively. |
| [Crossover](https://github.com/openkumite/openkumite/blob/b0ed5209d294e5b8f35c74d14cb04837836ce5de/app/src/crossover.rs#L1130) | Elapsed clamped to 250 ms, then steps at 60 Hz. | Treat this as a separately versioned ruleset. Do not infer its rate from a participant's native disc. |

Extract an integer or rational clock that proposes the number of due ticks and residual interpolation fraction. Each runtime specifies the rate and existing stall policy. Network synchronization and replay playback decide which ticks are authoritative. Reset presentation debt on resume. Never apply the local slow-frame cap to discard confirmed network inputs. Keep animation samples, hit tests, AI choices, RNG, wall positions, resource meters and event timing entirely independent of display quality.

### Online, replay and persistent state

* Reuse [`NetGame` and GGRS](https://github.com/openkumite/openkumite/blob/b0ed5209d294e5b8f35c74d14cb04837836ce5de/app/src/netplay.rs#L85) for compatible modes. Keep the [T4 series and replay setup](https://github.com/openkumite/openkumite/blob/b0ed5209d294e5b8f35c74d14cb04837836ce5de/app/src/t4net.rs#L488), seat order, match boundaries and costume validation in T4. Keep [Beast's delay-based protocol](https://github.com/openkumite/openkumite/blob/b0ed5209d294e5b8f35c74d14cb04837836ce5de/crates/kumite_beast/src/net/mod.rs#L1) and its handshake distinct. Expose supported modes explicitly, including offline-only ones.
* Preserve [the build fingerprint](https://github.com/openkumite/openkumite/blob/b0ed5209d294e5b8f35c74d14cb04837836ce5de/app/build.rs#L23), content identities, protocol versions and existing save/replay readers. The build hash covers application source and the lockfile. If deterministic code moves into a new crate, update fingerprint coverage in the same change. Profile *values* belong outside gameplay checksums. Do not relax compatibility checks solely to let different builds connect.
* Pin the save location and replay namespace before the first session write. Import legacy display values only when no new profile exists. Keep old saves and replays readable and preserve Beast's card data. Treat a playback or comparison session as read-only unless the user explicitly records a new result.
* Emit audio, camera and presentation events with a session, tick and event identity. Suppress duplicates after a rollback without suppressing legitimate repeated sounds. Test two peers playing at different visual qualities and compare confirmed hashes at every tick.

## Delivery plan

### First four pull requests

| Order | Bounded change | Completion test |
|---|---|---|
| 1 | Add a shared requirements evaluator, starting with T4/TTT and BR1/BR2. Fix the **NEEDED** label. Run the old and proposed decisions side by side in tests. | All six browser cases and the equivalent native cases agree. Every disabled Play state gives a reason and repair action. |
| 2 | Add staged pack replacement to one native and one browser converter. Reuse BR's validation and recovery pattern. Expand to all affected parts before changing storage layout. | Failure injection preserves a usable install, including dependent layers. Resume T3 and test interrupted upgrades across a restart. |
| 3 | Use one ordered mount plan and explicit game identity on every entry path. Keep legacy saved names and mount paths. | The sentinel collision test returns identical bytes. Cold start, Game data, reload and Android resume choose the same runtime. |
| 4 | Add requested/effective graphics reporting before enabling adaptation. Wire it into the main renderer, VF4 and DOA2, then implement Beast capability reporting and crossover. | A test can ask every backend what it actually applied. Unsupported options are explained. No default changes until measurements exist. |

**Make the first change easy to follow.** In PR 1, extract the dependency check from [`State::playable`](https://github.com/openkumite/openkumite/blob/b0ed5209d294e5b8f35c74d14cb04837836ce5de/app/src/packs.rs#L134) and keep the existing callers as thin wrappers. Put the new table-driven cases next to the resolver. Link the new source map from the root README and include a working example. Keep file moves and rule changes in separate commits so reviewers can check each independently.

**Next** — Build on the shared session lifecycle by extracting the scheduler and session-bound assets in small changes. Start with T3 and VF4 as two different front ends, then BR3 as the independent renderer and regional clock test. Migrate the remaining games one at a time. Extract the T4 round cues and Beast readback helper behind parity tests. Remove crossover placeholder dependencies last, after each dependency has an identified owner.

Keep a legacy adapter per route during rollout. Compare plans and state hashes before switching the default. A failed migration should be reversible by selecting the old adapter with the same pack generation. Do not combine a renderer API migration, save migration and gameplay rule change in one release.

### Release gates

| Area | Evidence to require |
|---|---|
| Source structure | Run the test-only title exercise. Check crate dependencies with `cargo metadata` and module boundaries with focused tests, following the [Beast layering test](https://github.com/openkumite/openkumite/blob/b0ed5209d294e5b8f35c74d14cb04837836ce5de/crates/kumite_beast/tests/layering.rs#L1). Keep the catalog independent of converters, platform APIs and GPU libraries. |
| Launcher | One fixture per game plus absent, stale, corrupt and conflicting packs. Test each supported platform and unsupported mode. Switch Tekken → Beast → VF4 → Game data repeatedly and check saves, inputs, handles, audio ownership and memory. |
| Correctness | Replay the same inputs and seed at every profile. Compare simulation hashes, elapsed ticks, audio cue times, transitions, wins and final state. Include both BR3 regions, BR1/2 versions, T4 outfits and offline crossover. |
| Network | Two peers with different render costs, plus two- and four-player Force and Tag Brawl scenarios. Inject stalls and late packets. Require equal confirmed hashes, correct replay boundaries and no duplicate cues. |
| Rendering | Capture a fixed camera, an intro, a busy stage, contact, a transition, knockout and replay. Compare exact state separately from per-backend image tolerances. Test Android GLES and Vulkan on hardware, browser WebGPU and the supported fallback, and desktop integrated and discrete GPUs. |
| Performance | For each scenario record a cold launch and three warm runs of a fixed 60-second input trace. Publish p50/p95/p99 CPU and GPU times, missed presentations, load duration, peak memory, upload bytes, cache misses and rollback cost. Record device, build, mode, region, resolution and actual profile. Compare against the same machine and trace. |
| Distribution | Build the browser game and converter independently. Measure the actual compressed file sent to Cloudflare and check decompression. Keep the 25 MiB static-file budget separate from [R2 release downloads](.github/workflows/cdn.yml#L1). Build and launch the Android APK on renderer and platform changes. |

The [current PR workflow](.github/workflows/ci.yml#L65) runs Linux tests, browser linting and dependency checks. It does not prove a packaged APK starts or that an owned-disc test ran. Report pass, fail, ignored **and missing data** separately. Use synthetic manifests and generated audio in public CI. Run disc-based fixtures privately. Keep a compatibility job for [wgpu and egui](.github/dependabot.yml#L9) with both renderer backends before accepting a graphics upgrade.

## Scope and evidence

### Coverage

This is a repository-wide architecture review with focused source inspection, dependency analysis, targeted tests and reproductions. The findings concern system boundaries and selected execution paths. The audit inventoried **1,164 tracked files** in the reviewed commit. Outside `vendor/` it counted **652 Rust files and 394,344 physical lines**, including comments, tests, generated source and 12 fuzz targets. The line counts cover the 14 workspace packages plus the separate fuzz project. Eight WGSL files, browser scripts, packaging, Android Java, CI, build scripts, manifests and vendored patch boundaries were included in the inventory. Third-party internals and all possible disc/device combinations were outside the manual review.

| Workspace member | Rust lines | Responsibility to retain or narrow |
|---|---:|---|
| `app` | 69,930 | Host, platform adapters and user interfaces. Move launch policy, asset resolution and session-specific state out of the central application. |
| `kumite_beast` | 186,645 | BR runtimes, native rendering, original timing, saves and network protocol. Adapt through `Player`. |
| `kumite_game` | 43,597 | Headless bouts, mode state, presentation events and crossover orchestration. |
| `kumite_sim` | 32,762 | Deterministic simulation, Tekken dialects, contacts and AI. |
| `kumite_doa2` | 32,341 | Native DOA2 simulation, stage logic, camera and motion behavior. |
| `kumite_vf4` | 18,736 | VF4 simulation and rig evaluation. Separate the runtime rig API from converter tooling. |
| `kumite_render` | 4,087 | Shared GPU backend, adapter capability reporting, targets and shaders. |
| `kumite_assets` | 2,932 | Load typed converted content from session mounts. |
| `kumite_net` | 1,319 | Existing packet framing, protocol constraints and input encoding. |
| `kumite_packs` | 456 | Pack semantics and installation. Move pure IDs and dependency rules into the shared catalog. |
| `kumite_convert_web` | 363 | Browser conversion worker and storage adapter. |
| `kumite_fs` | 361 | Native and web asset access. Replace process-wide layers gradually. |
| `serve` | 282 | Local browser server, range requests and compression checks. |
| `kumite_br_packs` | 262 | Shared disc readers and sinks for BR conversion. |

### How to reproduce the review

* Use `git ls-files` at the pinned commit, `cargo metadata --locked --no-deps --format-version 1` and `cargo tree --locked --target wasm32-unknown-unknown -p openkumite -e normal`. Repeat the tree for `kumite_convert_web`. The adjacent BR3 and T4 converter checkouts match the locked revisions `0199e31` and `2b482b1`. Their source was considered at the integration boundary and excluded from the workspace line counts.
* For the duplicate scan, remove `vendor/`, `fuzz/` and paths containing `/tests/`. Trim Rust lines and drop lines shorter than five characters and lines starting with `//` or `#[`. Match windows of 12 identical retained lines in different files, verify equality, merge adjacent matches at the same offset and ignore windows occurring over 24 times. Inline tests, data and generated code remain. This measures literal overlap and misses equivalent algorithms with different names.
* For the browser cases, extract `web/index.html` lines 617–621, 630–701, 899 and 1046. Mock saved selection and `pack(name)` with maps of path to blob. Set server assets off. Evaluate `stored()` and compare the startup path with the snapshot flag for each supplied inventory. Run the overlay test with the same sentinel filenames in both stores.
* During the dependency review, `sh check.sh push` reported **1,806 passed and 85 ignored**. A separate run with local content passed 26 active BR session/music tests. The BR3 arcade test passed. [The wall fixture](https://github.com/openkumite/openkumite/blob/b0ed5209d294e5b8f35c74d14cb04837836ce5de/crates/kumite_beast/src/session/tests.rs#L786) now preserves v27 and v28 behavior. A comparison of six crossover snapshots matched all state reports. Four images matched exactly and two differed at three pixels each by one channel level. Use these checks for correctness. No cross-device performance ranking was measured.
* The production browser game and converter passed WebAssembly validation. The game measured 28,302,611 bytes before compression and 9,629,160 bytes using the [Cloudflare workflow](.github/workflows/pages.yml#L82) gzip settings. The signed arm64 debug APK launched on an Android 15 emulator. Opening and cancelling the BR3 folder picker returned to the same process. Physical Android GPU performance remains unmeasured.

**Recommended starting point** — Make the game catalog and installer trustworthy before changing the renderer. The first milestone is a player selecting any supported title and seeing the correct dependencies, launch route and effective graphics settings, with their existing data and replays intact.
