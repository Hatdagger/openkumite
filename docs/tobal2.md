# Tobal 2 native port

The first playable target is Chuji and Epon in one arena on desktop, browser
and Android. The engine currently evaluates motion channels from a converted
disc. There is no playable launcher entry yet.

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

## Reproduce the checks

Use your own SLPM-86033 disc. An existing archive export with unpacked
`parts/` works, including one created before clip counts appeared in the
manifest. To make a new export, run the following in the converter repository.

```sh
cargo run --locked --release -- /path/to/disc.cue /path/to/export --archive-only
```

Run the two local checks and the synthetic unit tests from OpenKumite.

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
to cover joint placement, movement from controller inputs, attack startup
and recovery, contact frames and damage. The first two fighters and arena
must be checked in the native hosts before expanding the roster.
