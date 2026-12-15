//! The PS2 game's C code the fight runs, ported function by function (engine addition): the fighters, the
//! collision, the camera, the rounds and the HUD as the program does them, on the game's own memory (`Machine::ram`
//! holds it at the game's addresses, so every load and store is the program's).
//!
//! Conventions (every file here follows them, so the functions call each other by address):
//! - A function at address `A` is `Machine::f_AAAAAA` (six hex digits, lower case).
//! - Its arguments are the MIPS argument registers it reads: integers and pointers as `u32` (a0..a3, t0..t3, in that
//!   order, named `a0`..`a7`), then floats as `f32` (f12..f19, named `f12`..). Its result is `u32` (v0) or `f32`
//!   (f0), or none. The signatures were derived from the machine code (`tools/re/sig.py`) and are fixed: callers
//!   pass exactly those.
//! - Signed values are cast where the program compares or shifts them signed (`as i32`, `as i16`, ...).
//! - Doubles (the C library's soft-float helpers at 0x1e9xxx) are `u64` bits (`ext`); ported code may compute them
//!   as native `f64` directly.
//! - A function not ported yet is a stub that counts the call (`not_ported`) and gives 0.
//! - The game's small-data pointer (gp) is 0x213ef0: `gp - 0x6900` is 0x20d5f0.
//! - VU0 macro code (`copFunction(2, ..)` in a decompilation) is ported from the machine code (`tools/re/ee.py` names
//!   the VU0 macro instructions) as plain float arithmetic on four-float vectors.
//!
//! Files: `b125`..`b142` the fight's code by address range (0x125000..0x148000), `bgfx` the 2D drawing the fight
//! calls (0x100000..0x125000), `bsys` other subsystems the fight's ops call (0x148000..), `ext` / `ext_gen` the
//! helpers outside those (the C library, what the port had already), `dispatch` every function by address.
//!
//! State: none (the game's memory)

#![allow(dead_code)]

mod b125;
mod b12b;
mod b131;
mod b135;
mod b138;
mod b13b;
mod b13f;
mod b142;
mod bgfx;
mod bsys;
mod dispatch;
mod ext;
mod ext_gen;
mod w3a;
mod w3b;
mod w3c;
mod w3d;
mod w4a;
mod w4b;
mod w4c;
mod w4d;
mod w4e;
mod w_ai;
mod w_deep;
mod w_ops;
mod w_vm;

use super::Machine;

/// The PS2's division (the FPU's and the VU's): no infinity, a division by zero gives the largest float with the
/// quotient's sign, so that a zero vector normalised stays zero (0 x MAX = 0) where IEEE gives NaN.
pub(crate) fn ps2_div(a: f32, b: f32) -> f32 {
    if b == 0.0 {
        let neg = a.is_sign_negative() != b.is_sign_negative();
        if neg {
            -f32::MAX
        } else {
            f32::MAX
        }
    } else {
        a / b
    }
}

impl Machine {
    /// A call to a function of the program not ported yet: counted (the debug tools list them).
    pub(crate) fn not_ported(&mut self, addr: u32) {
        let n = self.unported_calls.entry(addr).or_insert(0);
        *n += 1;
        if *n == 1 {
            log::debug!("br3: program function {addr:#x} not ported yet");
        }
    }
}
