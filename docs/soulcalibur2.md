# Soulcalibur II

The native prototype runs a local match from a US PlayStation 2 disc (SLUS-20643). In **Game data → Main game**, choose **Soulcalibur II (prototype)**, select your ISO or 7z archive and choose **Play** when conversion finishes. The converted files use about 1.12 GB. An archive needs extra space while it is unpacked.

The [standalone converter](https://github.com/openkumite/ok_soulcalibur2_converter) also creates an offline gallery. Open its `index.html` to inspect the export. The game only needs the `pack` directory. Keep disc images, extracted data and galleries private.

## Playing

Press Start, choose a mode and select a fighter. On the roster, use the first attack button (Square, or F for player one) to cycle full-detail costumes. Press Start to confirm. Player two defaults to the second costume when available. In Versus, both players can select at once. In Practice and Watch, select both fighters in turn. Choose an arena with the directional controls and press Start to play.

| Mode | Available now |
| --- | --- |
| Arcade | A provisional eight-match ladder against the CPU |
| Versus | Two local players on gamepads or split keyboard |
| Practice | A stationary opponent, replenishing health and damage counters |
| Watch | Two CPU players |

Movement and buttons follow OpenKumite’s controller bindings. The first three attack buttons select different groups of strikes. Forward and down change the selection. The fourth button guards. Hold down with guard to crouch. Start pauses or resumes a match. Back returns to character selection.

## Scope

The game reads 24 fighter entries, their costumes, original compressed motion records, attack timing and damage tables, floor and wall triangles, terrain meshes and ADX music. The arena picker includes 41 stage records, including alternate versions of the same locations. The two narrow bridge variants start along the deck. Record 398 uses the collision and distant corridors from its matching bridge in 370. Record 316 only supplies a platform, so the renderer uses the surrounding hall from 302 while retaining the platform and its effects. These reconstructions still need comparison with the PS2 in the corresponding modes. Four fighters lack an image in the main portrait bank. Their menu portraits are rendered from the corresponding disc models.

This is an early implementation. It has no verified PS2 gameplay parity. The command bindings cover a subset of moves. CPU decisions, attack reach, wall and ring-out behavior, camera, hit effects, music selection and menus are provisional. Some weapon attachments, clothing, transparency, backgrounds and dynamic stage objects render incorrectly. Charade and Inferno rotate through borrowed disciplines with a provisional sequence. Unlock progression, Weapon Master, the complete PS2 mode list, network play and Cross-fight integration remain open.

## Lighting and surfaces

The stage preview and fight use the shared renderer’s PS2 color mode where supported, with filtered mipmaps for tiled surfaces. The decoder now preserves both the upload rectangle and displayed dimensions of rectangular 4-bit textures. Existing packs work without another extraction.

The renderer shades each visible pixel using the animated normals, the arena lights and the camera direction. A fighter crossing a painted pool of light picks up the local brightness from five samples of the floor mesh. Missing light records use a neutral fallback. Gloss maps retain their colors at a distance even on matte areas.

Each frame the GPU projects the posed bodies and weapons along the main light. It keeps the highest and lowest surfaces along each ray. This allows shadows to land on the actual steps and platforms, darkens contact at the feet and lets a weapon cast a shadow on its owner or the opponent. Transparent areas of cutouts let light through. This pass is opt-in for games that animate their meshes in world space.

Eurydice Shrine also uses a softened planar reflection on the two marble tile materials. This is a visual enhancement. The reflection plane, shading, distant haze and lamp selection are estimates. Other arenas keep their baked surfaces and use the same new light and shadow pass.

Use `--look original` to turn off the extra shrine reflection and automatic anti-aliasing. `--aa off|2x|4x` overrides the sample count where supported. The automatic setting requests 4× on desktop hardware up to 1080p and otherwise follows the engine’s GPU recommendation. `--shadows soft` requests the larger shadow map.

## Local checks

A desktop build accepts an existing pack directly.

```sh
cargo run --release -p openkumite --bin openkumite -- --sc2 "$OK_SC2"
target/release/openkumite --sc2 "$OK_SC2" --watch --p1 MITSURUGI --p2 TAKI --arena 48 --frames 267 --shot fight.png
target/release/openkumite --sc2 "$OK_SC2" --practice --p1 MITSURUGI --p2 TAKI --p1-costume 1 --p2-costume 2 --arena 20 --frames 1 --shot practice.png
```

Use `--fight` to bypass the menus in an interactive session. Use `--title`, `--select` or `--stages` with `--shot` to inspect a menu. The `--arena` argument takes an OLK record number. Costume numbers start at one.

The second capture reproduces the setup used for comparison with the US disc running in PCSX2 using software rendering. Check the altar direction, starting distance, framing, costumes, shadow contact and Practice counters. The PS2 reference is a quality target. Differences remain in lighting, weapon placement, materials, stage detail and the interface.

For the private tests set `OK_SC2` to an exported pack and `OK_SC2_DISC` to the source ISO. The installation test uses a temporary folder. It also checks that removing an action bank marks that copy incomplete.

```sh
cargo test --release -p kumite_game --lib soulcalibur2 -- --ignored --nocapture
cargo test --release -p openkumite --lib soulcalibur2_disc_to_playable_session -- --ignored --nocapture
```

The ordinary launch tests use synthetic pack inventories and require no disc.

## Weapon attachments

The motion header identifies which joint drives each weapon track. The renderer follows keyed attachments when switching hands, drawing a sword or moving a linked weapon. Taki’s sheath mounts use her chest and waist keys. Mitsurugi keeps his idle hip mount in motions that omit the sheath track. Unkeyed attachments can still use fallback hand placements. Existing packs already contain the motion headers.
