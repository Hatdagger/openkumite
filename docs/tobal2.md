# Tobal 2 native port

The first playable target is Chuji and Epon in one arena on desktop, browser
and Android. The engine currently evaluates motion channels and action phases from a
converted disc. There is no playable launcher entry yet.

## Motion playback

The [converter](https://github.com/openkumite/ok_tobal2_converter) reads motion
banks in the third block of ALLBIN groups 2, 6 and 7. The engine uses only
its portable Rust reader. The desktop tools, gallery and media processing
stay outside the runtime.

[The sampler](../crates/kumite_game/src/tobal2/motion.rs) reads a clip at an
integer tick into a reusable buffer. The first frame is zero. A clip with
62 frames ends at tick 61. Implicit constants, static values, linear keys,
eased keys and paired values follow separate paths. A paired value carries
a tangent. The PS1 routine rounds the two contributions to the curve separately.
Only explicitly timed intermediate keys bypass the curve. Seeking, backwards
sampling and sequential playback have the same result.

The active component count comes from the layout flags. Temporary storage
allows 73 components. The final partial byte of a descriptor is padding.

## One clock for action and pose

The [action player](../crates/kumite_game/src/tobal2/action.rs) opens the
second and third blocks of the same bank along with the exported shared
tables. It selects a clip by the disc action ID. Frame 1 samples motion
tick 0. Sampling another valid frame requires no warm-up. The positions,
angles and auxiliary values borrow the caller's buffer.

The three phase markers bound startup, active and recovery periods.
The frame at a boundary belongs to the next period. A marker of 255 keeps
its sentinel value, while finite values are capped at the frame count.
An all-zero record has no phases. Empty intervals are allowed. The phase
alone cannot establish a hit. The attack script, fighter state and
collision volumes still matter.

The archive test compares flags, frame count, starting phase, effective
markers, the associated two-byte table entry and script offsets for all
11,928 actions against the disc loader. A second digest covers phase
transitions over all 23,223 frames of the two initial banks. It uses the
original routine with no interrupting state changes. Hit stop, cancels,
controller input, damage and full fights remain unverified.

## Stage positions and follow-up attacks

[Placement](../crates/kumite_game/src/tobal2/placement.rs) turns the
local targets into stage positions. The PS1 table mirrors each quarter
turn, repeating the sample at either side of the boundary. Each signed
product is shifted before addition. Anchoring the root subtracts its
rotated position after that rounding step. The checks cover all 4,096
facings and both anchor modes over 23,223 frames. They use the same
stage origin and advance the heading by 571 units per frame.

[Links](../crates/kumite_game/src/tobal2/links.rs) reads the static part
of an action script on entry. Once an input slot has been matched, an
unconditional follow-up may start immediately, be buffered for a later
frame or expire. The comparison starts with a fresh slot table for each
action and tests each timed link on every frame of that action. The PS1
routine accepted 1,474 immediately, buffered 3,222 and rejected 6,425.
This tests the timing decision in isolation. It excludes conditional
cancels, timed events and the mapping from a controller to a slot.

## Reproduce the checks

Use your own SLPM-86033 disc. An existing archive export with unpacked `parts/` works for
motion tests. The action test needs the shared `parts/actions.bin` table
from converter PR #4 or later. To make a new export, run the following in the converter repository.

```sh
cargo run --locked --release -- /path/to/disc.cue /path/to/export --archive-only
```

Run the local reference checks and the synthetic unit tests from OpenKumite.

```sh
OK_TOBAL2_EXPORT=/path/to/export cargo test --locked --release -p kumite_game --lib tobal2 -- --include-ignored
```

The reference was collected from the motion evaluation routine in a local
English v1.01b copy of SLPM-86033. It uses the disc's frame count minus one
as the inclusive end tick. The test streams all active components as signed
little-endian 16-bit values in ascending bank, clip, tick and channel order.
Only digests and counts are stored in this repository.

| Coverage | Clips | Poses | Channel values |
| --- | ---: | ---: | ---: |
| Bank 616 | 180 | 11,625 | 732,375 |
| Bank 618 | 195 | 11,598 | 732,738 |
| All 262 banks, including three empty records | 11,928 | 834,609 | 55,197,482 |

These checks end before the skeleton transforms. The next comparisons need
to cover joint placement, movement from controller inputs, contacts and
damage. We will check the first two fighters and arena in each host
before expanding the roster.
