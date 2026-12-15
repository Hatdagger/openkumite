# Tekken Force in Tekken 4

Install Tekken Tag Tournament and Tekken 4 from your discs in **Game data**.
Reconvert Tekken 4 if your pack predates format 40. The four Force stages now
include the scenery flags, breakable objects, stage cards and music cues.
The European disc (SCES-50878) also supplies the fog settings and ending.
When ending data is absent the game goes straight from the final results to records.

Select **Tekken 4 → Mode Select → Tekken Force**. Start on a second, third or
fourth controller brings another player into the run. Local co-op is an
OpenKumite addition. For a quick desktop check, run these commands separately
with the packs installed.

```sh
openkumite --screen t4 --force --force-stage 1
openkumite --screen t4 --force --force-stage 4 --boss --buttons 3
openkumite --screen t4 --force --force-players 4 --ai 2,3,4
```

In the dojo, check that the floor lights stay flat as the camera turns and
the paper doors are intact before an impact. During the boss entrance the
enemy health bar should disappear and then return when the fight starts.
Check both 4∶3 and widescreen for enemy names that extend past the edge.

## Comparing the camera with the PS2

The optional tests use a local pack and frame traces from the PS2 game
running in PCSX2. Set `OK_T4_PACK` to the directory containing the Tekken 4
manifest. The trace files are local test inputs. Without the corresponding
environment variables the data-dependent tests skip their comparisons.

```sh
export OK_T4_PACK=/path/to/packs/t4
cargo test --release -p kumite_game --lib t4::force:: -- --nocapture
cargo test --release -p openkumite --lib t4front::tests::force_ -- --nocapture

OK_T4_CAM=cam6.jsonl cargo test --release -p kumite_game --lib follow_as_ps2 -- --nocapture
OK_T4_CAM_PHASE=B OK_T4_CAM=cam10_cam.jsonl cargo test --release -p kumite_game --lib follow_as_ps2 -- --nocapture
OK_T4_CAM_PHASE=R OK_T4_CAM=cam13_cam.jsonl cargo test --release -p kumite_game --lib follow_as_ps2 -- --nocapture
OK_T4_CAM13=cam13.jsonl cargo test --release -p kumite_game --lib entrance_as_ps2 -- --nocapture
```

The follow test feeds the recorded player and target positions to the camera.
For each consecutive frame it measures the largest absolute X or Z error
across the eye and look-at point. After a gap the camera restarts from the
next recorded frame. The limits are 15 mm for the median and 50 mm for the
maximum. The European captures gave these results.

| Sequence | Frames | Median (mm) | Maximum (mm) |
| --- | ---: | ---: | ---: |
| Stage 1 opening | 1,498 | 10.145 | 47.900 |
| Stage 4 boss room | 1,361 | 3.285 | 9.713 |
| Stage 4 hall | 1,131 | 3.631 | 37.923 |

The scripted entrance uses a separate check of the 3D distance for the eye
and look-at point. The larger distance stayed within 1.088 mm over 185 sampled
frames against a 5 mm limit. These measurements cover the recorded sequences
only. They do not measure pixel differences or the full combat simulation.

## Local co-op

Co-op uses a separate camera that follows the route and widens as players
spread out. It slides along walls and rises in tight spaces. Boss entrances
still use the scripted view. The test `coop_camera_keeps_the_team_in_frame`
runs four CPU players for 1,800 frames on each of the four stages. At each
step it projects the hips of every living player into a 4∶3 frame and checks
that the camera moves less than half a meter between frames. This catches
abrupt changes of direction near pillars and walls. Players can still briefly
obscure each other.
