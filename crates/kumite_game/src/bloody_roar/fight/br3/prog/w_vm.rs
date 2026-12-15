//! The PS2 game's code ported by address (engine addition, `prog`): the functions the script ops of the VM core and
//! of `ops.rs` / `scene3d.rs` call that had no port yet, and their callees.
//!
//! State: none (the game's memory)

#![allow(
    clippy::eq_op,
    clippy::double_comparisons,
    clippy::explicit_counter_loop,
    clippy::manual_range_contains,
    clippy::manual_range_patterns,
    clippy::needless_late_init,
    clippy::neg_cmp_op_on_partial_ord,
    clippy::neg_multiply,
    clippy::redundant_comparisons
)]

#[allow(unused_imports)]
use super::super::Machine;

#[allow(unused_variables, clippy::too_many_arguments)]
impl Machine {
    /// 0x100900: a TTM part's primitives (a0, the part a1's primitive count at +2) made absolute: by kind, every
    /// vertex offset word of each element gets the model's vertex block (0x20df04) added (4 / 6: words 3..5 of 0x18
    /// bytes; 7 / 0x1b: word 1 of 8; 8 / 0xb / 0xe / 0x11: words 3..5 of 0x30; 0xc / 0x12 / 0x20 / 0x26: word 1 of
    /// 0x10; 0x18 / 0x1a: words 1..3 of 0x10; 0x1c / 0x1f / 0x22 / 0x25: words 1..3 of 0x28; 0x28: 0x10 bytes, none).
    /// Another kind: "TTM primitive error" printed (the program's break is left out).
    pub(crate) fn f_100900(&mut self, a0: u32, a1: u32) {
        let layout = |kind: u8| -> Option<(u32, &'static [u32])> {
            match kind {
                4 | 6 => Some((0x18, &[0xc, 0x10, 0x14])),
                7 | 0x1b => Some((8, &[4])),
                8 | 0xb | 0xe | 0x11 => Some((0x30, &[0xc, 0x10, 0x14])),
                0xc | 0x12 | 0x20 | 0x26 => Some((0x10, &[4])),
                0x18 | 0x1a => Some((0x10, &[4, 8, 0xc])),
                0x1c | 0x1f | 0x22 | 0x25 => Some((0x28, &[4, 8, 0xc])),
                0x28 => Some((0x10, &[])),
                _ => None,
            }
        };
        self.tex_prims_relocate(a0, a1, 0x0020_df04, layout, 0x001f_a728);
    }

    /// 0x100ba4: the TTM model a0 made usable once (word 1 set): its offsets (parts 8, vertices 0x10, 0x18, 0x20,
    /// 0x28) made addresses, the vertex block kept at 0x20df04, each part's primitives (0x80 bytes a part, word 1)
    /// made absolute (0x100900). A model of the other layout (word 7 set) goes to 0x108694.
    pub(crate) fn f_100ba4(&mut self, a0: u32) {
        if self.ram.r32(a0 + 0x1c) != 0 {
            self.f_108694(a0);
            return;
        }
        if self.ram.r32(a0 + 4) != 0 {
            return;
        }
        let parts = self.tex_model_offsets(a0, 0x0020_df04);
        let mut part = parts;
        let mut i = 0u32;
        if self.ram.r32(a0 + 0xc) != 0 {
            loop {
                let p = a0.wrapping_add(self.ram.r32(part + 4));
                self.ram.w32(part + 4, p);
                self.f_100900(p, part);
                i += 1;
                if i >= self.ram.r32(a0 + 0xc) {
                    break;
                }
                part += 0x80;
            }
        }
        self.ram.w32(a0 + 4, 1);
    }

    /// 0x100d70: the alpha the models' packets give their vertices (gp - 0x7adc = 0x20c414; 0x105638 sets it, 0x80
    /// otherwise).
    pub(crate) fn f_100d70(&mut self) -> u32 {
        self.ram.r32(0x0020_c414)
    }

    /// 0x100d78: the VIF1 header quadword (a GIF tag template in the data at 0x1f3980..) of a model record type `a0`
    /// (4, 6, 7, 8, 0xb, 0xc, 0xe, 0x11, 0x12) for the full packets; 0 outside 4..0x12, and for the types of that
    /// range without a case the switch's own jump target (0x100e08, as the program's register holds it).
    pub(crate) fn f_100d78(&mut self, a0: u32) -> u32 {
        if a0.wrapping_sub(4) >= 0xf {
            return 0;
        }
        match a0 {
            4 => 0x001f_3990,
            6 => 0x001f_3980,
            7 => 0x001f_39a0,
            8 => 0x001f_39c0,
            0xb => 0x001f_39b0,
            0xc => 0x001f_39d0,
            0xe => 0x001f_39f0,
            0x11 => 0x001f_39e0,
            0x12 => 0x001f_3a00,
            _ => 0x0010_0e08,
        }
    }

    /// 0x100e10: as 0x100d78 for the patched packets (the templates at 0x1f3a10..; the switch's default target is
    /// 0x100ea0).
    pub(crate) fn f_100e10(&mut self, a0: u32) -> u32 {
        if a0.wrapping_sub(4) >= 0xf {
            return 0;
        }
        match a0 {
            4 => 0x001f_3a20,
            6 => 0x001f_3a10,
            7 => 0x001f_3a30,
            8 => 0x001f_3a50,
            0xb => 0x001f_3a40,
            0xc => 0x001f_3a60,
            0xe => 0x001f_3a80,
            0x11 => 0x001f_3a70,
            0x12 => 0x001f_3a90,
            _ => 0x0010_0ea0,
        }
    }

    /// 0x101058: a model's VU1 header packet (the matrices `a1` / `a2` and the constants at 0x1f3e40..0x1f3eb0)
    /// built in the scratchpad and sent to VIF1 (channel `a0`). Kept: the packet pointer at 0x20df00 set to the
    /// scratchpad (0x70000000) and the VIF1 wait; the packet and the DMA send (0x17b534) have no effect for the
    /// engine (it draws the models itself).
    pub(crate) fn f_101058(&mut self, a0: u32, a1: u32, a2: u32) {
        self.ram.w32(0x0020_df00, 0x7000_0000);
        self.f_105c54();
    }

    /// 0x101150: a model's VU1 header packet at `a0` (the matrix `a2`'s rows 0..3, the matrix `a1`'s rows 0..2 and
    /// 4..7, the constants at 0x1f3e60..0x1f3eb0): the packet's end (`a0` + 0x100). The packet itself is only read
    /// by the DMA and is not built (the engine draws the models itself).
    pub(crate) fn f_101150(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        a0.wrapping_add(0x100)
    }

    /// 0x1011e8: the VIF1 packet's start written at the packet cursor `a0` (moved 0x50 on): a DMA tag with the part's
    /// texture scroll (four zero floats at +0x10, which 0x10743c / 0x107510 move later), a DMA REF to the matrix
    /// `a1`, a DMA tag and the quadword at 0x1f3e00. Built byte for byte: the program keeps the part's packet
    /// address and writes into it, so the packet must be as long as the game's.
    pub(crate) fn f_1011e8(&mut self, a0: u32, a1: u32) {
        let v0 = self.ram.r32(a0);
        self.ram.w32(v0, 0x1000_0001);
        self.ram.w32(v0 + 4, 0);
        self.ram.w32(v0 + 8, 0);
        self.ram.w32(v0 + 0xc, 0x6c01_8000);
        for k in 0..4 {
            self.ram.w32(v0 + 0x10 + 4 * k, 0);
        }
        self.ram.w32(v0 + 0x20, 0x3000_0004);
        self.ram.w32(v0 + 0x24, a1);
        self.ram.w32(v0 + 0x28, 0);
        self.ram.w32(v0 + 0x2c, 0x6c04_8001);
        self.ram.w32(v0 + 0x30, 0x1000_0001);
        self.ram.w32(v0 + 0x34, 0);
        self.ram.w32(v0 + 0x38, 0);
        self.ram.w32(v0 + 0x3c, 0);
        self.ram.copy(v0 + 0x40, 0x001f_3e00, 0x10);
        self.ram.w32(a0, v0 + 0x50);
    }

    /// 0x10127c: a model record of type 0x28 (raw quadwords, `a2`'s count byte at +1 of them at `a1`) copied into
    /// the VU1 packet at the cursor `a0`: the record's end (`a1` + count * 0x10). The packet (and its size check's
    /// printf) is not built: only the DMA reads it (the engine draws the models itself).
    pub(crate) fn f_10127c(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        self.mdl_after(a1, a2, 0x10)
    }

    /// 0x10136c: a model record of a triangle list with flat normals (type 0x1a; VU0 picks the winding by the face normal) built into the VU1 packet at the cursor `a0` (the GIF tag template
    /// 0x100d78(0x6), the vertices of the data at `a1`, `a2`'s count byte at +1 of them): the record's end (`a1` +
    /// count * 0x10). The packet (and its size check's printf) is not built: only the DMA reads it and the
    /// engine draws the models itself.
    pub(crate) fn f_10136c(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        self.mdl_after(a1, a2, 0x10)
    }

    /// 0x101664: a model record of a triangle list with flat normals, one vertex colour (type 0x18; winding by the face normal) built into the VU1 packet at the cursor `a0` (the GIF tag template
    /// 0x100d78(0x4), the vertices of the data at `a1`, `a2`'s count byte at +1 of them): the record's end (`a1` +
    /// count * 0x10). The packet (and its size check's printf) is not built: only the DMA reads it and the
    /// engine draws the models itself.
    pub(crate) fn f_101664(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        self.mdl_after(a1, a2, 0x10)
    }

    /// 0x1018d8: a model record of a triangle strip (type 0x1b; the last triangle's winding by its normal) built into the VU1 packet at the cursor `a0` (the GIF tag template
    /// 0x100d78(0x7), the vertices of the data at `a1`, `a2`'s count byte at +1 of them): the record's end (`a1` +
    /// count * 0x8). The packet (and its size check's printf) is not built: only the DMA reads it and the
    /// engine draws the models itself.
    pub(crate) fn f_1018d8(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        self.mdl_after(a1, a2, 0x8)
    }

    /// 0x101b78: a model record of textured triangles with per-vertex UVs (type 0x1f) built into the VU1 packet at the cursor `a0` (the GIF tag template
    /// 0x100d78(0xb), the vertices of the data at `a1`, `a2`'s count byte at +1 of them): the record's end (`a1` +
    /// count * 0x28). The packet (and its size check's printf) is not built: only the DMA reads it and the
    /// engine draws the models itself.
    pub(crate) fn f_101b78(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        self.mdl_after(a1, a2, 0x28)
    }

    /// 0x101d20: a model record of textured triangles, one colour (type 0x1c) built into the VU1 packet at the cursor `a0` (the GIF tag template
    /// 0x100d78(0x8), the vertices of the data at `a1`, `a2`'s count byte at +1 of them): the record's end (`a1` +
    /// count * 0x28). The packet (and its size check's printf) is not built: only the DMA reads it and the
    /// engine draws the models itself.
    pub(crate) fn f_101d20(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        self.mdl_after(a1, a2, 0x28)
    }

    /// 0x101ec8: a model record of textured triangles with flat normals (type 0x25; winding by the face normal) built into the VU1 packet at the cursor `a0` (the GIF tag template
    /// 0x100d78(0x11), the vertices of the data at `a1`, `a2`'s count byte at +1 of them): the record's end (`a1` +
    /// count * 0x28). The packet (and its size check's printf) is not built: only the DMA reads it and the
    /// engine draws the models itself.
    pub(crate) fn f_101ec8(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        self.mdl_after(a1, a2, 0x28)
    }

    /// 0x102220: a model record of textured triangles with flat normals, one colour (type 0x22; winding by the face normal) built into the VU1 packet at the cursor `a0` (the GIF tag template
    /// 0x100d78(0xe), the vertices of the data at `a1`, `a2`'s count byte at +1 of them): the record's end (`a1` +
    /// count * 0x28). The packet (and its size check's printf) is not built: only the DMA reads it and the
    /// engine draws the models itself.
    pub(crate) fn f_102220(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        self.mdl_after(a1, a2, 0x28)
    }

    /// 0x1024a4: a model record of a textured strip (type 0x20) built into the VU1 packet at the cursor `a0` (the GIF tag template
    /// 0x100d78(0xc), the vertices of the data at `a1`, `a2`'s count byte at +1 of them): the record's end (`a1` +
    /// count * 0x10). The packet (and its size check's printf) is not built: only the DMA reads it and the
    /// engine draws the models itself.
    pub(crate) fn f_1024a4(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        self.mdl_after(a1, a2, 0x10)
    }

    /// 0x102608: a model record of a textured strip (type 0x26; the last triangle's winding by its normal) built into the VU1 packet at the cursor `a0` (the GIF tag template
    /// 0x100d78(0x12), the vertices of the data at `a1`, `a2`'s count byte at +1 of them): the record's end (`a1` +
    /// count * 0x10). The packet (and its size check's printf) is not built: only the DMA reads it and the
    /// engine draws the models itself.
    pub(crate) fn f_102608(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        self.mdl_after(a1, a2, 0x10)
    }

    /// 0x1028a0: a model record of colour triangles by vertex index (type 6) built into the VU1 packet at the cursor `a0` (the GIF tag template
    /// 0x100d78(0x6), the vertices of the data at `a1`, `a2`'s count byte at +1 of them): the record's end (`a1` +
    /// count * 0x18). The packet (and its size check's printf) is not built: only the DMA reads it and the
    /// engine draws the models itself.
    pub(crate) fn f_1028a0(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        self.mdl_after(a1, a2, 0x18)
    }

    /// 0x102a44: a model record of one-colour triangles by vertex index (type 4) built into the VU1 packet at the cursor `a0` (the GIF tag template
    /// 0x100d78(0x4), the vertices of the data at `a1`, `a2`'s count byte at +1 of them): the record's end (`a1` +
    /// count * 0x18). The packet (and its size check's printf) is not built: only the DMA reads it and the
    /// engine draws the models itself.
    pub(crate) fn f_102a44(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        self.mdl_after(a1, a2, 0x18)
    }

    /// 0x102be4: a model record of a colour strip by vertex index (type 7) built into the VU1 packet at the cursor `a0` (the GIF tag template
    /// 0x100d78(0x7), the vertices of the data at `a1`, `a2`'s count byte at +1 of them): the record's end (`a1` +
    /// count * 0x8). The packet (and its size check's printf) is not built: only the DMA reads it and the
    /// engine draws the models itself.
    pub(crate) fn f_102be4(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        self.mdl_after(a1, a2, 0x8)
    }

    /// 0x102d1c: a model record of textured triangles by vertex index (type 0xb) built into the VU1 packet at the cursor `a0` (the GIF tag template
    /// 0x100d78(0xb), the vertices of the data at `a1`, `a2`'s count byte at +1 of them): the record's end (`a1` +
    /// count * 0x30). The packet (and its size check's printf) is not built: only the DMA reads it and the
    /// engine draws the models itself.
    pub(crate) fn f_102d1c(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        self.mdl_after(a1, a2, 0x30)
    }

    /// 0x102eb4: a model record of one-colour textured triangles by vertex index (type 8) built into the VU1 packet at the cursor `a0` (the GIF tag template
    /// 0x100d78(0x8), the vertices of the data at `a1`, `a2`'s count byte at +1 of them): the record's end (`a1` +
    /// count * 0x30). The packet (and its size check's printf) is not built: only the DMA reads it and the
    /// engine draws the models itself.
    pub(crate) fn f_102eb4(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        self.mdl_after(a1, a2, 0x30)
    }

    /// 0x10304c: a model record of textured triangles by vertex index (type 0x11) built into the VU1 packet at the cursor `a0` (the GIF tag template
    /// 0x100d78(0x11), the vertices of the data at `a1`, `a2`'s count byte at +1 of them): the record's end (`a1` +
    /// count * 0x30). The packet (and its size check's printf) is not built: only the DMA reads it and the
    /// engine draws the models itself.
    pub(crate) fn f_10304c(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        self.mdl_after(a1, a2, 0x30)
    }

    /// 0x1031e4: a model record of one-colour textured triangles by vertex index (type 0xe) built into the VU1 packet at the cursor `a0` (the GIF tag template
    /// 0x100d78(0xe), the vertices of the data at `a1`, `a2`'s count byte at +1 of them): the record's end (`a1` +
    /// count * 0x30). The packet (and its size check's printf) is not built: only the DMA reads it and the
    /// engine draws the models itself.
    pub(crate) fn f_1031e4(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        self.mdl_after(a1, a2, 0x30)
    }

    /// 0x10337c: a model record of a textured strip by vertex index (type 0xc) built into the VU1 packet at the cursor `a0` (the GIF tag template
    /// 0x100d78(0xc), the vertices of the data at `a1`, `a2`'s count byte at +1 of them): the record's end (`a1` +
    /// count * 0x10). The packet (and its size check's printf) is not built: only the DMA reads it and the
    /// engine draws the models itself.
    pub(crate) fn f_10337c(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        self.mdl_after(a1, a2, 0x10)
    }

    /// 0x1034ac: a model record of a textured strip by vertex index (type 0x12) built into the VU1 packet at the cursor `a0` (the GIF tag template
    /// 0x100d78(0x12), the vertices of the data at `a1`, `a2`'s count byte at +1 of them): the record's end (`a1` +
    /// count * 0x10). The packet (and its size check's printf) is not built: only the DMA reads it and the
    /// engine draws the models itself.
    pub(crate) fn f_1034ac(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        self.mdl_after(a1, a2, 0x10)
    }

    /// 0x1035dc: one model part's records (the part `a1`: +2 the record count, +4 the first record) built record by
    /// record into the two scratchpad buffers (0x70000000 / 0x70002000) and each sent to VIF1 (channel `a0`, the
    /// matrix `a2` unpacked first): the record walk, the builders and the VIF1 waits are kept; the packets and the
    /// DMA sends (0x17b534) have no effect for the engine.
    pub(crate) fn f_1035dc(&mut self, a0: u32, a1: u32, a2: u32) {
        let sp = self.mdl_frame_enter(0x10);
        let mut rec = self.ram.r32(a1 + 4);
        let mut buf = 0u32;
        self.ram.w32(sp, 0x7000_0000);
        self.ram.w32(sp + 4, 0x7000_0000);
        self.f_1011e8(sp, a2);
        self.f_105c54();
        let cur = self.ram.r32(sp);
        self.ram.w32(sp + 4, cur);
        let mut i = 0u32;
        while i < self.ram.r16(a1 + 2) as u32 {
            let head = rec;
            let data = head.wrapping_add(0x10);
            rec = match self.ram.r8(head) {
                4 => self.f_102a44(sp, data, head),
                6 => self.f_1028a0(sp, data, head),
                7 => self.f_102be4(sp, data, head),
                8 => self.f_102eb4(sp, data, head),
                0xb => self.f_102d1c(sp, data, head),
                0xc => self.f_10337c(sp, data, head),
                0xe => self.f_1031e4(sp, data, head),
                0x11 => self.f_10304c(sp, data, head),
                0x12 => self.f_1034ac(sp, data, head),
                0x18 => self.f_101664(sp, data, head),
                0x1a => self.f_10136c(sp, data, head),
                0x1b => self.f_1018d8(sp, data, head),
                0x1c => self.f_101d20(sp, data, head),
                0x1f => self.f_101b78(sp, data, head),
                0x20 => self.f_1024a4(sp, data, head),
                0x22 => self.f_102220(sp, data, head),
                0x25 => self.f_101ec8(sp, data, head),
                0x26 => self.f_102608(sp, data, head),
                0x28 => self.f_10127c(sp, data, head),
                _ => data,
            };
            self.f_105c54();
            buf ^= 1;
            let next = (buf << 13).wrapping_add(0x7000_0000);
            self.ram.w32(sp, next);
            self.ram.w32(sp + 4, next);
            i += 1;
        }
        self.mdl_frame_leave(sp, 0x10);
    }

    /// 0x1038c4: a model (`a1`) drawn through the scratchpad: its header packet (0x101058 with the matrices `a2` /
    /// `a4`), then each part not hidden (flags & 6 clear), last first: 0x1035dc with the part's matrix (`a3` + index
    /// * 0x40) when the model has no skin table (+0x1c), else 0x10a654 with the matrix table `a3`; then the VIF1 wait.
    pub(crate) fn f_1038c4(&mut self, a0: u32, a1: u32, a2: u32, a3: u32, a4: u32) {
        self.f_101058(a0, a2, a4);
        let mut i = self.ram.r32(a1 + 0xc) as i32 - 1;
        while i >= 0 {
            let part = ((i as u32) << 7).wrapping_add(self.ram.r32(a1 + 8));
            if self.ram.r16(part) & 6 == 0 {
                if self.ram.r32(a1 + 0x1c) == 0 {
                    self.f_1035dc(a0, part, a3.wrapping_add((i as u32) << 6));
                } else {
                    self.f_10a654(a0, part, a3);
                }
            }
            i -= 1;
        }
        self.f_105c54();
    }

    /// 0x103978: a TTM part's VU1 packet (from a0; the program's packet pointer pair kept on its stack): the part's
    /// header (0x1011e8 with the template 0x1f41c0), then each primitive by kind through its packet builder (4
    /// 0x102a44, 6 0x1028a0, 7 0x102be4, 8 0x102eb4, 0xb 0x102d1c, 0xc 0x10337c, 0xe 0x1031e4, 0x11 0x10304c, 0x12
    /// 0x1034ac, 0x18 0x101664, 0x1a 0x10136c, 0x1b 0x1018d8, 0x1c 0x101d20, 0x1f 0x101b78, 0x20 0x1024a4, 0x22
    /// 0x102220, 0x25 0x101ec8, 0x26 0x102608, 0x28 0x10127c; each returns the next primitive, another kind is
    /// skipped), closed by the 16 bytes at 0x1f3aa0. The packet's end.
    pub(crate) fn f_103978(&mut self, a0: u32, a1: u32) -> u32 {
        let mut prim = self.ram.r32(a1 + 4);
        let sp = self.tex_frame_enter(0x10);
        self.ram.w32(sp, a0);
        self.ram.w32(sp + 4, a0);
        self.f_1011e8(sp, 0x001f_41c0);
        self.ram.w32(sp + 4, self.ram.r32(sp));
        if self.ram.r16(a1 + 2) != 0 {
            let mut i = 0i32;
            loop {
                let hdr = prim;
                let data = hdr.wrapping_add(0x10);
                prim = match self.ram.r8(hdr) {
                    4 => self.f_102a44(sp, data, hdr),
                    6 => self.f_1028a0(sp, data, hdr),
                    7 => self.f_102be4(sp, data, hdr),
                    8 => self.f_102eb4(sp, data, hdr),
                    0xb => self.f_102d1c(sp, data, hdr),
                    0xc => self.f_10337c(sp, data, hdr),
                    0xe => self.f_1031e4(sp, data, hdr),
                    0x11 => self.f_10304c(sp, data, hdr),
                    0x12 => self.f_1034ac(sp, data, hdr),
                    0x18 => self.f_101664(sp, data, hdr),
                    0x1a => self.f_10136c(sp, data, hdr),
                    0x1b => self.f_1018d8(sp, data, hdr),
                    0x1c => self.f_101d20(sp, data, hdr),
                    0x1f => self.f_101b78(sp, data, hdr),
                    0x20 => self.f_1024a4(sp, data, hdr),
                    0x22 => self.f_102220(sp, data, hdr),
                    0x25 => self.f_101ec8(sp, data, hdr),
                    0x26 => self.f_102608(sp, data, hdr),
                    0x28 => self.f_10127c(sp, data, hdr),
                    _ => data,
                };
                self.ram.w32(sp + 4, self.ram.r32(sp));
                i += 1;
                if i >= self.ram.r16(a1 + 2) as i32 {
                    break;
                }
            }
        }
        let end = self.ram.r32(sp);
        self.ram.copy(end, 0x001f_3aa0, 16);
        let end = end.wrapping_add(0x10);
        self.ram.w32(sp, end);
        self.tex_frame_leave(sp, 0x10);
        end
    }

    /// 0x103bc4: the VU1 packet of the model a0 built at a1: a DMA / VIF header (0x1000000f, 0, 0x11000000,
    /// 0x6c0d0000), then from a1 + 0x130 each part's packet (0x103978, or 0x10a9bc for the other layout, word 7),
    /// the part's packet address (word 3) and size in quadwords (word 2) kept. The packet's end.
    pub(crate) fn f_103bc4(&mut self, a0: u32, a1: u32) -> u32 {
        self.tex_model_packet(a0, a1, a1 + 0x130)
    }

    /// 0x103ccc: as 0x103bc4 with room for a2 0x80-byte blocks after the header (the parts from a1 + a2 x 0x80 +
    /// 0x130), the model's word 1 marked 0x10000. The packet's end.
    pub(crate) fn f_103ccc(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        let at = a1.wrapping_add((a2 << 7).wrapping_add(0x130));
        self.ram.w32(a0 + 4, self.ram.r32(a0 + 4) | 0x10000);
        self.tex_model_packet(a0, a1, at)
    }

    /// 0x103dec: the packet cursor at `a0` moved past a part packet's header (+0x50).
    pub(crate) fn f_103dec(&mut self, a0: u32) {
        let v = self.ram.r32(a0).wrapping_add(0x50);
        self.ram.w32(a0, v);
    }

    /// 0x103dfc: a model record of type 0x1a patched in its part's own VU1 packet at the cursor `a0` (the GIF tag
    /// template 0x100e10(0x6); with `a3` & 0x10 each vertex's alpha set from 0x100d70; the end tag by `a3` & 1):
    /// the record's end (`a1` + `a2`'s count byte at +1 * 0x10). The packet is not patched: only the DMA reads
    /// it and the engine draws the models itself.
    pub(crate) fn f_103dfc(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) -> u32 {
        self.mdl_after(a1, a2, 0x10)
    }

    /// 0x103ef0: a model record of type 0x18 patched in its part's own VU1 packet at the cursor `a0` (the GIF tag
    /// template 0x100e10(0x4); with `a3` & 0x10 each vertex's alpha set from 0x100d70; the end tag by `a3` & 1):
    /// the record's end (`a1` + `a2`'s count byte at +1 * 0x10). The packet is not patched: only the DMA reads
    /// it and the engine draws the models itself.
    pub(crate) fn f_103ef0(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) -> u32 {
        self.mdl_after(a1, a2, 0x10)
    }

    /// 0x103fe8: a model record of type 0x1b patched in its part's own VU1 packet at the cursor `a0` (the GIF tag
    /// template 0x100e10(0x7); with `a3` & 0x10 each vertex's alpha set from 0x100d70; the end tag by `a3` & 1):
    /// the record's end (`a1` + `a2`'s count byte at +1 * 0x8). The packet is not patched: only the DMA reads
    /// it and the engine draws the models itself.
    pub(crate) fn f_103fe8(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) -> u32 {
        self.mdl_after(a1, a2, 0x8)
    }

    /// 0x1040dc: a model record of type 0x1f patched in its part's own VU1 packet at the cursor `a0` (the GIF tag
    /// template 0x100e10(0xb); with `a3` & 0x10 each vertex's alpha set from 0x100d70; the end tag by `a3` & 1):
    /// the record's end (`a1` + `a2`'s count byte at +1 * 0x28). The packet is not patched: only the DMA reads
    /// it and the engine draws the models itself.
    pub(crate) fn f_1040dc(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) -> u32 {
        self.mdl_after(a1, a2, 0x28)
    }

    /// 0x1041c4: a model record of type 0x1c patched in its part's own VU1 packet at the cursor `a0` (the GIF tag
    /// template 0x100e10(0x8); with `a3` & 0x10 each vertex's alpha set from 0x100d70; the end tag by `a3` & 1):
    /// the record's end (`a1` + `a2`'s count byte at +1 * 0x28). The packet is not patched: only the DMA reads
    /// it and the engine draws the models itself.
    pub(crate) fn f_1041c4(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) -> u32 {
        self.mdl_after(a1, a2, 0x28)
    }

    /// 0x1042ac: a model record of type 0x25 patched in its part's own VU1 packet at the cursor `a0` (the GIF tag
    /// template 0x100e10(0x11); with `a3` & 0x10 each vertex's alpha set from 0x100d70; the end tag by `a3` & 1):
    /// the record's end (`a1` + `a2`'s count byte at +1 * 0x28). The packet is not patched: only the DMA reads
    /// it and the engine draws the models itself.
    pub(crate) fn f_1042ac(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) -> u32 {
        self.mdl_after(a1, a2, 0x28)
    }

    /// 0x1043a8: a model record of type 0x22 patched in its part's own VU1 packet at the cursor `a0` (the GIF tag
    /// template 0x100e10(0xe); with `a3` & 0x10 each vertex's alpha set from 0x100d70; the end tag by `a3` & 1):
    /// the record's end (`a1` + `a2`'s count byte at +1 * 0x28). The packet is not patched: only the DMA reads
    /// it and the engine draws the models itself.
    pub(crate) fn f_1043a8(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) -> u32 {
        self.mdl_after(a1, a2, 0x28)
    }

    /// 0x1044a0: a model record of type 0x20 patched in its part's own VU1 packet at the cursor `a0` (the GIF tag
    /// template 0x100e10(0xc); with `a3` & 0x10 each vertex's alpha set from 0x100d70; the end tag by `a3` & 1):
    /// the record's end (`a1` + `a2`'s count byte at +1 * 0x10). The packet is not patched: only the DMA reads
    /// it and the engine draws the models itself.
    pub(crate) fn f_1044a0(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) -> u32 {
        self.mdl_after(a1, a2, 0x10)
    }

    /// 0x104580: a model record of type 0x26 patched in its part's own VU1 packet at the cursor `a0` (the GIF tag
    /// template 0x100e10(0x12); with `a3` & 0x10 each vertex's alpha set from 0x100d70; the end tag by `a3` & 1):
    /// the record's end (`a1` + `a2`'s count byte at +1 * 0x10). The packet is not patched: only the DMA reads
    /// it and the engine draws the models itself.
    pub(crate) fn f_104580(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) -> u32 {
        self.mdl_after(a1, a2, 0x10)
    }

    /// 0x104674: a model record of type 6 patched in its part's own VU1 packet at the cursor `a0` (the GIF tag
    /// template 0x100e10(0x6); with `a3` & 0x10 each vertex's alpha set from 0x100d70; the end tag by `a3` & 1):
    /// the record's end (`a1` + `a2`'s count byte at +1 * 0x18). The packet is not patched: only the DMA reads
    /// it and the engine draws the models itself.
    pub(crate) fn f_104674(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) -> u32 {
        self.mdl_after(a1, a2, 0x18)
    }

    /// 0x104744: a model record of type 4 patched in its part's own VU1 packet at the cursor `a0` (the GIF tag
    /// template 0x100e10(0x4); with `a3` & 0x10 each vertex's alpha set from 0x100d70; the end tag by `a3` & 1):
    /// the record's end (`a1` + `a2`'s count byte at +1 * 0x18). The packet is not patched: only the DMA reads
    /// it and the engine draws the models itself.
    pub(crate) fn f_104744(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) -> u32 {
        self.mdl_after(a1, a2, 0x18)
    }

    /// 0x10480c: a model record of type 7 patched in its part's own VU1 packet at the cursor `a0` (the GIF tag
    /// template 0x100e10(0x7); with `a3` & 0x10 each vertex's alpha set from 0x100d70; the end tag by `a3` & 1):
    /// the record's end (`a1` + `a2`'s count byte at +1 * 0x8). The packet is not patched: only the DMA reads
    /// it and the engine draws the models itself.
    pub(crate) fn f_10480c(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) -> u32 {
        self.mdl_after(a1, a2, 0x8)
    }

    /// 0x1048d0: a model record of type 0xb patched in its part's own VU1 packet at the cursor `a0` (the GIF tag
    /// template 0x100e10(0xb); with `a3` & 0x10 each vertex's alpha set from 0x100d70; the end tag by `a3` & 1):
    /// the record's end (`a1` + `a2`'s count byte at +1 * 0x30). The packet is not patched: only the DMA reads
    /// it and the engine draws the models itself.
    pub(crate) fn f_1048d0(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) -> u32 {
        self.mdl_after(a1, a2, 0x30)
    }

    /// 0x1049a4: a model record of type 8 patched in its part's own VU1 packet at the cursor `a0` (the GIF tag
    /// template 0x100e10(0x8); with `a3` & 0x10 each vertex's alpha set from 0x100d70; the end tag by `a3` & 1):
    /// the record's end (`a1` + `a2`'s count byte at +1 * 0x30). The packet is not patched: only the DMA reads
    /// it and the engine draws the models itself.
    pub(crate) fn f_1049a4(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) -> u32 {
        self.mdl_after(a1, a2, 0x30)
    }

    /// 0x104a6c: a model record of type 0x11 patched in its part's own VU1 packet at the cursor `a0` (the GIF tag
    /// template 0x100e10(0x11); with `a3` & 0x10 each vertex's alpha set from 0x100d70; the end tag by `a3` & 1):
    /// the record's end (`a1` + `a2`'s count byte at +1 * 0x30). The packet is not patched: only the DMA reads
    /// it and the engine draws the models itself.
    pub(crate) fn f_104a6c(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) -> u32 {
        self.mdl_after(a1, a2, 0x30)
    }

    /// 0x104b3c: a model record of type 0xe patched in its part's own VU1 packet at the cursor `a0` (the GIF tag
    /// template 0x100e10(0xe); with `a3` & 0x10 each vertex's alpha set from 0x100d70; the end tag by `a3` & 1):
    /// the record's end (`a1` + `a2`'s count byte at +1 * 0x30). The packet is not patched: only the DMA reads
    /// it and the engine draws the models itself.
    pub(crate) fn f_104b3c(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) -> u32 {
        self.mdl_after(a1, a2, 0x30)
    }

    /// 0x104c04: a model record of type 0xc patched in its part's own VU1 packet at the cursor `a0` (the GIF tag
    /// template 0x100e10(0xc); with `a3` & 0x10 each vertex's alpha set from 0x100d70; the end tag by `a3` & 1):
    /// the record's end (`a1` + `a2`'s count byte at +1 * 0x10). The packet is not patched: only the DMA reads
    /// it and the engine draws the models itself.
    pub(crate) fn f_104c04(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) -> u32 {
        self.mdl_after(a1, a2, 0x10)
    }

    /// 0x104cc8: a model record of type 0x12 patched in its part's own VU1 packet at the cursor `a0` (the GIF tag
    /// template 0x100e10(0x12); with `a3` & 0x10 each vertex's alpha set from 0x100d70; the end tag by `a3` & 1):
    /// the record's end (`a1` + `a2`'s count byte at +1 * 0x10). The packet is not patched: only the DMA reads
    /// it and the engine draws the models itself.
    pub(crate) fn f_104cc8(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) -> u32 {
        self.mdl_after(a1, a2, 0x10)
    }

    /// 0x104d88: a model part's own VU1 packet (`a0`) re-patched record by record (the part `a1`: +2 the record
    /// count, +4 the first record) in the mode `a2` (0x10: the vertices' alpha from 0x100d70, 1: the second end tag
    /// set): the record walk and the cursor are kept, the patching itself is not (packets only).
    pub(crate) fn f_104d88(&mut self, a0: u32, a1: u32, a2: u32) {
        let sp = self.mdl_frame_enter(0x10);
        let mut rec = self.ram.r32(a1 + 4);
        self.ram.w32(sp, a0);
        self.ram.w32(sp + 4, a0);
        self.f_103dec(sp);
        let mut i = 0u32;
        while i < self.ram.r16(a1 + 2) as u32 {
            let cur = self.ram.r32(sp);
            self.ram.w32(sp + 4, cur);
            let head = rec;
            let data = head.wrapping_add(0x10);
            rec = match self.ram.r8(head) {
                4 => self.f_104744(sp, data, head, a2),
                6 => self.f_104674(sp, data, head, a2),
                7 => self.f_10480c(sp, data, head, a2),
                8 => self.f_1049a4(sp, data, head, a2),
                0xb => self.f_1048d0(sp, data, head, a2),
                0xc => self.f_104c04(sp, data, head, a2),
                0xe => self.f_104b3c(sp, data, head, a2),
                0x11 => self.f_104a6c(sp, data, head, a2),
                0x12 => self.f_104cc8(sp, data, head, a2),
                0x18 => self.f_103ef0(sp, data, head, a2),
                0x1a => self.f_103dfc(sp, data, head, a2),
                0x1b => self.f_103fe8(sp, data, head, a2),
                0x1c => self.f_1041c4(sp, data, head, a2),
                0x1f => self.f_1040dc(sp, data, head, a2),
                0x20 => self.f_1044a0(sp, data, head, a2),
                0x22 => self.f_1043a8(sp, data, head, a2),
                0x25 => self.f_1042ac(sp, data, head, a2),
                0x26 => self.f_104580(sp, data, head, a2),
                0x28 => self.f_10ac28(sp, data, head),
                _ => data,
            };
            i += 1;
        }
        self.mdl_frame_leave(sp, 0x10);
    }

    /// 0x1050f8: the DMA chain of a model's (`a0`) visible parts (flags & 6 clear) linked from its header packet
    /// (+0x20, the chain at +0x100 + `a1` * 0x10, an end tag first when `a1` is set), last part first; with the
    /// model's flag 0x10000 a part with flag 0x20 is wrapped in an ALPHA_1 change (0x17b8c0 preset 5 fixed 0x40, then
    /// 0x17b808 preset 5: half-transparent parts). Gives the chain's head after those wraps (+0x80 each). The chain
    /// and its ALPHA packets are only read by the DMA and are not built (the engine draws the models itself).
    pub(crate) fn f_1050f8(&mut self, a0: u32, a1: u32) -> u32 {
        let model = self.ram.r32(a0 + 0x1c);
        let mut head = self.ram.r32(a0 + 0x20).wrapping_add(a1 << 4).wrapping_add(0x100);
        let mut i = self.ram.r32(model + 0xc) as i32 - 1;
        while i >= 0 {
            let part = ((i as u32) << 7).wrapping_add(self.ram.r32(model + 8));
            let flags = self.ram.r16(part);
            if flags & 6 == 0 && self.ram.r32(model + 4) & 0x10000 != 0 && flags & 0x20 != 0 {
                // the ALPHA packet at head + 0x10 (0x30 bytes), the part, the restoring ALPHA packet (0x30 bytes)
                head = head.wrapping_add(0x80);
            }
            i -= 1;
        }
        head
    }

    /// 0x105284: as 0x1050f8 (no end tag first) with the half-transparent parts (model flag 0x10000, part flag 0x20)
    /// chained after the others behind one ALPHA_1 change (0x17b8c0 preset 5, fixed alpha `a1`): gives the chain's
    /// head (+0x100 of the header packet, +0x140 when that ALPHA packet is there). The chain is only read by the DMA
    /// and is not built.
    pub(crate) fn f_105284(&mut self, a0: u32, a1: u32) -> u32 {
        let model = self.ram.r32(a0 + 0x1c);
        let base = self.ram.r32(a0 + 0x20).wrapping_add(0x100);
        if self.ram.r32(model + 4) & 0x10000 != 0 {
            base.wrapping_add(0x40)
        } else {
            base
        }
    }

    /// 0x105424: a model part's (`a0`) own packet (+0xc) re-patched by 0x104d88: mode 0x10 when `a1` (the alpha
    /// from 0x100d70) plus 1 when the part's flag 0x10 is set.
    pub(crate) fn f_105424(&mut self, a0: u32, a1: u32) {
        let mut mode = if a1 == 0 { 0 } else { 0x10 };
        if self.ram.r16(a0) & 0x10 != 0 {
            mode |= 1;
        }
        let packet = self.ram.r32(a0 + 0xc);
        self.f_104d88(packet, a0, mode);
    }

    /// 0x1054a8: as 0x105424 for a skinned model's part, by 0x10b8d0 (`a1` passed on).
    pub(crate) fn f_1054a8(&mut self, a0: u32, a1: u32, a2: u32) {
        let mut mode = if a2 == 0 { 0 } else { 0x10 };
        if self.ram.r16(a0) & 0x10 != 0 {
            mode |= 1;
        }
        let packet = self.ram.r32(a0 + 0xc);
        self.f_10b8d0(packet, a0, a1, mode);
    }

    /// 0x105638: a visible model's (`a0`, flag 1) part `a2` (0 when out of range) given the alpha `a3` & 0xff: the
    /// alpha (gp - 0x7adc) set, the part's packet re-patched (0x105424, or 0x1054a8 with `a1` for a skinned model),
    /// the alpha back to 0x80.
    pub(crate) fn f_105638(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) {
        if self.ram.r32(a0) & 1 == 0 {
            return;
        }
        let model = self.ram.r32(a0 + 0x1c);
        let i = if a2 < self.ram.r32(model + 0xc) { a2 } else { 0 };
        self.ram.w32(0x0020_c414, a3 & 0xff);
        let part = (i << 7).wrapping_add(self.ram.r32(model + 8));
        if self.ram.r32(model + 0x1c) == 0 {
            self.f_105424(part, 1);
        } else {
            self.f_1054a8(part, a1, 1);
        }
        self.ram.w32(0x0020_c414, 0x80);
    }

    /// 0x105774: a model (`a0`) drawn: its textures uploaded (0x10dbe8 of its texture set +0x24, unless flag 2 says
    /// they are in a prebuilt packet at +0x40, whose DMA send is dropped), its header packet (0x101150 with the
    /// matrices `a1` / `a3`) and its parts' chain (0x1050f8). The DMA sends (0x1d2460, 0x105f58) have no effect for
    /// the engine.
    pub(crate) fn f_105774(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) {
        let tex = self.ram.r32(a0 + 0x24);
        if tex != 0 && self.ram.r32(a0) & 2 == 0 {
            self.f_10dbe8(tex);
        }
        let header = self.ram.r32(a0 + 0x20);
        self.f_101150(header, a1, a3);
        self.f_1050f8(a0, 0);
    }

    /// 0x105834: as 0x105774 with the half-transparent parts chained last (0x105284 with the fixed alpha `a2`).
    pub(crate) fn f_105834(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) {
        let tex = self.ram.r32(a0 + 0x24);
        if tex != 0 && self.ram.r32(a0) & 2 == 0 {
            self.f_10dbe8(tex);
        }
        let header = self.ram.r32(a0 + 0x20);
        self.f_101150(header, a1, a3);
        self.f_105284(a0, a2);
    }

    /// 0x105900: as 0x105774 with no parts (the header packet `a1` / `a2` closed by an end tag at +0x100, not
    /// built): the textures and the header only.
    pub(crate) fn f_105900(&mut self, a0: u32, a1: u32, a2: u32) {
        let tex = self.ram.r32(a0 + 0x24);
        if tex != 0 && self.ram.r32(a0) & 2 == 0 {
            self.f_10dbe8(tex);
        }
        let header = self.ram.r32(a0 + 0x20);
        self.f_101150(header, a1, a2);
    }

    /// 0x1059ac: as 0x105774 without the textures (the header packet with the matrices `a1` / `a2`, the parts'
    /// chain).
    pub(crate) fn f_1059ac(&mut self, a0: u32, a1: u32, a2: u32) {
        let header = self.ram.r32(a0 + 0x20);
        self.f_101150(header, a1, a2);
        self.f_1050f8(a0, 0);
    }

    /// 0x1059f4: a model's (`a0`) part `a1` (0 when out of range), when visible (flags & 6 clear), sent alone: its
    /// packet closed by an end tag and sent by DMA. Packet and DMA only (nothing for the engine): no state changes.
    pub(crate) fn f_1059f4(&mut self, a0: u32, a1: u32) {
        let model = self.ram.r32(a0 + 0x1c);
        let i = if self.ram.r32(model + 0xc) <= a1 { 0 } else { a1 };
        let part = (i << 7).wrapping_add(self.ram.r32(model + 8));
        // a visible part's end tag (at its packet +0xc + size +8 * 0x10 - 0x10) and DMA send are not done
        let _visible = self.ram.r16(part) & 6 == 0;
    }

    /// 0x105a70: a model's (`a0`) parts sent: all chained (0x1050f8 with an end tag first) when `a1` is 0, else
    /// each alone (0x1059f4). The DMA send of the chain is dropped.
    pub(crate) fn f_105a70(&mut self, a0: u32, a1: u32) {
        if a1 == 0 {
            self.f_1050f8(a0, 1);
        } else {
            let mut i = 0u32;
            if self.ram.r32(self.ram.r32(a0 + 0x1c) + 0xc) != 0 {
                loop {
                    self.f_1059f4(a0, i);
                    i += 1;
                    if i >= self.ram.r32(self.ram.r32(a0 + 0x1c) + 0xc) {
                        break;
                    }
                }
            }
        }
    }

    /// 0x105b8c: the EE's memory barriers (SYNC, SYNC.P): nothing to do.
    pub(crate) fn f_105b8c(&mut self) {}

    /// 0x105bf4: the VIF1 (`a0` & 1: FBRST) and GS (`a0` & 0x10: CSR) reset after a timeout: hardware registers,
    /// nothing for the engine (the barriers kept).
    pub(crate) fn f_105bf4(&mut self, a0: u32) {
        if a0 & 1 != 0 {
            self.f_105b8c();
        }
        if a0 & 0x10 != 0 {
            self.f_105b8c();
        }
    }

    /// 0x105c54: the wait for the VIF1 DMA channel and the VIF1 to be idle (0 when they are, 1 after a timeout with
    /// a reset): the port has no DMA in flight, so they are idle at once (0).
    pub(crate) fn f_105c54(&mut self) -> u32 {
        0
    }

    /// 0x105d38: waits for the GIF's DMA channel and the GIF to be idle (hardware registers 0x1000a000 /
    /// 0x10003020), a timeout printing "Gif timeout" and resetting (0x105bf4), result 1. There is no hardware: they
    /// are idle, result 0.
    pub(crate) fn f_105d38(&mut self) -> u32 {
        0
    }

    /// 0x1062f0: the interrupt handler 0x106690 of the INTC cause 1 installed once (0x1d1ef0, that cause's
    /// interrupts off around it: 0x1d2ac8 / 0x1d2b30), its id kept at 0x20c418 (-1: none): the id.
    pub(crate) fn f_1062f0(&mut self) -> u32 {
        if self.ram.ri32(0x0020_c418) == -1 {
            self.f_1d2ac8(1);
            let id = self.f_1d1ef0(1, 0x0010_6690, 0xffff_ffff);
            self.ram.w32(0x0020_c418, id);
            self.f_1d2b30(1);
        }
        self.ram.r32(0x0020_c418)
    }

    /// 0x106340: the handler of 0x1062f0 removed (cause 1's interrupts off, 0x1d1f10), its id at 0x20c418 -1: -1.
    pub(crate) fn f_106340(&mut self) -> u32 {
        if self.ram.ri32(0x0020_c418) != -1 {
            self.f_1d2ac8(1);
            let id = self.ram.r32(0x0020_c418);
            self.f_1d1f10(1, id);
            self.ram.wi32(0x0020_c418, -1);
        }
        self.ram.r32(0x0020_c418)
    }

    /// 0x106388: the interrupt handler 0x106760 of the INTC cause 2 installed once (as 0x1062f0), its id kept at
    /// 0x20c41c (-1: none): the id.
    pub(crate) fn f_106388(&mut self) -> u32 {
        if self.ram.ri32(0x0020_c41c) == -1 {
            self.f_1d2ac8(2);
            let id = self.f_1d1ef0(2, 0x0010_6760, 0xffff_ffff);
            self.ram.w32(0x0020_c41c, id);
            self.f_1d2b30(2);
        }
        self.ram.r32(0x0020_c41c)
    }

    /// 0x1063d8: the handler of 0x106388 removed (cause 2's interrupts off, 0x1d1f10), its id at 0x20c41c -1: -1.
    pub(crate) fn f_1063d8(&mut self) -> u32 {
        if self.ram.ri32(0x0020_c41c) != -1 {
            self.f_1d2ac8(2);
            let id = self.ram.r32(0x0020_c41c);
            self.f_1d1f10(2, id);
            self.ram.wi32(0x0020_c41c, -1);
        }
        self.ram.r32(0x0020_c41c)
    }

    /// 0x106ca4: every part of the set record a0's model (word 7) marked (bit 3 of its first halfword).
    pub(crate) fn f_106ca4(&mut self, a0: u32) {
        let m = self.ram.r32(a0 + 0x1c);
        let mut i = 0u32;
        while i < self.ram.r32(m + 0xc) {
            let p = (i << 7).wrapping_add(self.ram.r32(m + 8));
            self.ram.w16(p, self.ram.r16(p) | 8);
            i += 1;
        }
    }

    /// 0x107428: a model part's (`a0`) texture scroll set: its packet's (+0xc) words +0x10 / +0x14 / +0x18 = `f12` /
    /// `f13` / `f14` (the VU1 program's UV offsets, kept in RAM as 0x10745c reads them back).
    pub(crate) fn f_107428(&mut self, a0: u32, f12: f32, f13: f32, f14: f32) {
        let p = self.ram.r32(a0 + 0xc);
        self.ram.wf32(p + 0x10, f12);
        self.ram.wf32(p + 0x14, f13);
        self.ram.wf32(p + 0x18, f14);
    }

    /// 0x10745c: a model part's (`a0`) texture scroll moved by (`f12`, `f13`, `f14`): u and v wrapped by one into
    /// 0..1 (once), the third added.
    pub(crate) fn f_10745c(&mut self, a0: u32, f12: f32, f13: f32, f14: f32) {
        let p = self.ram.r32(a0 + 0xc);
        let mut u = f12 + self.ram.rf32(p + 0x10);
        let mut v = f13 + self.ram.rf32(p + 0x14);
        if u < 0.0 {
            u += 1.0;
        } else if 1.0 < u {
            u -= 1.0;
        }
        if v < 0.0 {
            v += 1.0;
        } else if 1.0 < v {
            v -= 1.0;
        }
        self.ram.wf32(p + 0x10, u);
        self.ram.wf32(p + 0x14, v);
        let w = f14 + self.ram.rf32(p + 0x18);
        self.ram.wf32(p + 0x18, w);
    }

    /// 0x107c78: the texture places in the model a0's primitives moved by a1 + the texture base (0x1f4264): each
    /// kind 0x28 element (0x10 bytes) that sets TEX0_1 (6) gets TBP0 (bits 0..13) and CBP (bits 37..50) moved, the
    /// other kinds skipped by their size (the two layouts' sizes, word 7).
    pub(crate) fn f_107c78(&mut self, a0: u32, a1: u32) {
        let add = a1.wrapping_add(self.ram.r32(0x001f_4264));
        let alt = self.ram.r32(a0 + 0x1c) != 0;
        let mut part = self.ram.r32(a0 + 8);
        if self.ram.r32(a0 + 0xc) == 0 {
            return;
        }
        let mut k = 0u32;
        loop {
            let mut p = self.ram.r32(part + 4);
            if self.ram.r16(part + 2) != 0 {
                let mut i = 0i32;
                loop {
                    let kind = self.ram.r8(p);
                    let n = self.ram.r8(p + 1) as u32;
                    let mut q = p.wrapping_add(0x10);
                    if kind == 0x28 {
                        for _ in 0..n {
                            if self.ram.r32(q + 8) == 6 {
                                let v = self.ram.r64(q);
                                let tbp = (v as u32 & 0x3fff).wrapping_add(add) as u64 & 0x3fff;
                                let v = (v & !0x3fff) | tbp;
                                let cbp = ((v >> 37) as u32 & 0x3fff).wrapping_add(add) as u64 & 0x3fff;
                                let v = (v & 0xfff8_001f_ffff_ffff) | cbp << 37;
                                self.ram.w64(q, v);
                            }
                            q = q.wrapping_add(0x10);
                        }
                    } else {
                        let stride: u32 = if !alt {
                            match kind {
                                4 | 6 => 0x18,
                                8 | 0xb | 0xe | 0x11 => 0x30,
                                7 | 0x1b => 8,
                                0x1c | 0x1f | 0x22 | 0x25 => 0x28,
                                0xc | 0x12 | 0x18 | 0x1a | 0x20 | 0x26 => 0x10,
                                _ => 0,
                            }
                        } else {
                            match kind {
                                6 => 0x20,
                                0xb | 0x11 => 0x38,
                                7 | 0x1b => 0x10,
                                0x1c | 0x1f | 0x25 => 0x30,
                                0xc | 0x12 | 0x18 | 0x1a | 0x20 | 0x26 => 0x18,
                                _ => 0,
                            }
                        };
                        q = q.wrapping_add(stride.wrapping_mul(n));
                    }
                    p = q;
                    i += 1;
                    if i >= self.ram.r16(part + 2) as i32 {
                        break;
                    }
                }
            }
            k += 1;
            if k >= self.ram.r32(a0 + 0xc) {
                break;
            }
            part += 0x80;
        }
    }

    /// 0x1083f0: 0x100900 for the other model layout (0x20df08's vertex block; 6: words 3..5 of 0x20; 7 / 0x1b:
    /// word 1 of 0x10; 0xb / 0x11: words 3..5 of 0x38; 0xc / 0x12 / 0x20 / 0x26: word 1 of 0x18; 0x18 / 0x1a:
    /// words 1..3 of 0x18; 0x1c / 0x1f / 0x25: words 1..3 of 0x30; 0x28: 0x10, none).
    pub(crate) fn f_1083f0(&mut self, a0: u32, a1: u32) {
        let layout = |kind: u8| -> Option<(u32, &'static [u32])> {
            match kind {
                6 => Some((0x20, &[0xc, 0x10, 0x14])),
                7 | 0x1b => Some((0x10, &[4])),
                0xb | 0x11 => Some((0x38, &[0xc, 0x10, 0x14])),
                0xc | 0x12 | 0x20 | 0x26 => Some((0x18, &[4])),
                0x18 | 0x1a => Some((0x18, &[4, 8, 0xc])),
                0x1c | 0x1f | 0x25 => Some((0x30, &[4, 8, 0xc])),
                0x28 => Some((0x10, &[])),
                _ => None,
            }
        };
        self.tex_prims_relocate(a0, a1, 0x0020_df08, layout, 0x001f_b118);
    }

    /// 0x108694: 0x100ba4 for the other model layout (the vertex block kept at 0x20df08, 0x1083f0 per part).
    pub(crate) fn f_108694(&mut self, a0: u32) {
        if self.ram.r32(a0 + 4) != 0 {
            return;
        }
        let mut part = self.tex_model_offsets(a0, 0x0020_df08);
        let mut i = 0u32;
        if self.ram.r32(a0 + 0xc) != 0 {
            loop {
                let p = a0.wrapping_add(self.ram.r32(part + 4));
                self.ram.w32(part + 4, p);
                self.f_1083f0(p, part);
                i += 1;
                if i >= self.ram.r32(a0 + 0xc) {
                    break;
                }
                part += 0x80;
            }
        }
        self.ram.w32(a0 + 4, 1);
    }

    /// 0x10875c: 0x108694 undone: a usable model a0 (word 1) gets its primitives' and offsets' addresses made
    /// offsets again (0x1083f0 with minus the vertex block at 0x20df08), word 1 cleared.
    pub(crate) fn f_10875c(&mut self, a0: u32) {
        if self.ram.r32(a0 + 4) == 0 {
            return;
        }
        self.ram.w32(0x0020_df08, self.ram.r32(a0 + 0x10).wrapping_neg());
        let mut part = self.ram.r32(a0 + 8);
        let mut i = 0u32;
        if self.ram.r32(a0 + 0xc) != 0 {
            loop {
                self.f_1083f0(self.ram.r32(part + 4), part);
                self.ram.w32(part + 4, self.ram.r32(part + 4).wrapping_sub(a0));
                i += 1;
                if i >= self.ram.r32(a0 + 0xc) {
                    break;
                }
                part += 0x80;
            }
        }
        for w in [8, 0x10, 0x18, 0x20, 0x28] {
            self.ram.w32(a0 + w, self.ram.r32(a0 + w).wrapping_sub(a0));
        }
        self.ram.w32(a0 + 4, 0);
    }

    /// 0x108924: the skinned part's VIF1 packet start at the cursor `a0` (moved 0x30 on): the part's texture scroll
    /// (four zero floats after the open DMA tag at a0's +4 word), the quadword at 0x1f3e10, and that tag closed
    /// (its count of quadwords, an UNPACK of it). Built byte for byte, as 0x1011e8.
    pub(crate) fn f_108924(&mut self, a0: u32) {
        let v0 = self.ram.r32(a0) + 0x10;
        for k in 0..4 {
            self.ram.w32(v0 + 4 * k, 0);
        }
        let v0 = v0 + 0x10;
        self.ram.copy(v0, 0x001f_3e10, 0x10);
        let tag = self.ram.r32(a0 + 4);
        let n = (v0.wrapping_sub(tag) as i32 >> 4) as u32;
        self.ram.w32(tag, n.wrapping_add(0x1000_0000));
        self.ram.w32(tag + 4, 0);
        self.ram.w32(tag + 8, 0);
        self.ram.w32(tag + 0xc, (n.wrapping_sub(1) << 16) | 0x6c00_8000);
        self.ram.w32(a0, v0 + 0x10);
    }

    /// 0x1089a8: a skinned model record of type 0x1a built into the VU1 packet at the cursor `a0` (the vertices'
    /// bone matrices unpacked from `a3` + index * 0x40, the GIF tag template 0x100d78(0x6), the vertices of the
    /// data at `a2`, `a1`'s count byte at +1 of them): the record's end (`a2` + count * 0x18). The packet (and its
    /// size check's printf) is not built: only the DMA reads it and the engine draws the models itself.
    pub(crate) fn f_1089a8(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) -> u32 {
        self.mdl_after(a2, a1, 0x18)
    }

    /// 0x108bdc: a skinned model record of type 0x18 built into the VU1 packet at the cursor `a0` (the vertices'
    /// bone matrices unpacked from `a3` + index * 0x40, the GIF tag template 0x100d78(0x4), the vertices of the
    /// data at `a2`, `a1`'s count byte at +1 of them): the record's end (`a2` + count * 0x18). The packet (and its
    /// size check's printf) is not built: only the DMA reads it and the engine draws the models itself.
    pub(crate) fn f_108bdc(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) -> u32 {
        self.mdl_after(a2, a1, 0x18)
    }

    /// 0x108e14: a skinned model record of type 0x1b built into the VU1 packet at the cursor `a0` (the vertices'
    /// bone matrices unpacked from `a3` + index * 0x40, the GIF tag template 0x100d78(0x7), the vertices of the
    /// data at `a2`, `a1`'s count byte at +1 of them): the record's end (`a2` + count * 0x10). The packet (and its
    /// size check's printf) is not built: only the DMA reads it and the engine draws the models itself.
    pub(crate) fn f_108e14(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) -> u32 {
        self.mdl_after(a2, a1, 0x10)
    }

    /// 0x1090e8: a skinned model record of type 0x1f built into the VU1 packet at the cursor `a0` (the vertices'
    /// bone matrices unpacked from `a3` + index * 0x40, the GIF tag template 0x100d78(0xb), the vertices of the
    /// data at `a2`, `a1`'s count byte at +1 of them): the record's end (`a2` + count * 0x30). The packet (and its
    /// size check's printf) is not built: only the DMA reads it and the engine draws the models itself.
    pub(crate) fn f_1090e8(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) -> u32 {
        self.mdl_after(a2, a1, 0x30)
    }

    /// 0x109308: a skinned model record of type 0x1c built into the VU1 packet at the cursor `a0` (the vertices'
    /// bone matrices unpacked from `a3` + index * 0x40, the GIF tag template 0x100d78(0x8), the vertices of the
    /// data at `a2`, `a1`'s count byte at +1 of them): the record's end (`a2` + count * 0x30). The packet (and its
    /// size check's printf) is not built: only the DMA reads it and the engine draws the models itself.
    pub(crate) fn f_109308(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) -> u32 {
        self.mdl_after(a2, a1, 0x30)
    }

    /// 0x109528: a skinned model record of type 0x20 built into the VU1 packet at the cursor `a0` (the vertices'
    /// bone matrices unpacked from `a3` + index * 0x40, the GIF tag template 0x100d78(0xc), the vertices of the
    /// data at `a2`, `a1`'s count byte at +1 of them): the record's end (`a2` + count * 0x18). The packet (and its
    /// size check's printf) is not built: only the DMA reads it and the engine draws the models itself.
    pub(crate) fn f_109528(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) -> u32 {
        self.mdl_after(a2, a1, 0x18)
    }

    /// 0x1096c0: a skinned model record of type 0x25 built into the VU1 packet at the cursor `a0` (the vertices'
    /// bone matrices unpacked from `a3` + index * 0x40, the GIF tag template 0x100d78(0x11), the vertices of the
    /// data at `a2`, `a1`'s count byte at +1 of them): the record's end (`a2` + count * 0x30). The packet (and its
    /// size check's printf) is not built: only the DMA reads it and the engine draws the models itself.
    pub(crate) fn f_1096c0(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) -> u32 {
        self.mdl_after(a2, a1, 0x30)
    }

    /// 0x1098ec: a skinned model record of type 0x26 built into the VU1 packet at the cursor `a0` (the vertices'
    /// bone matrices unpacked from `a3` + index * 0x40, the GIF tag template 0x100d78(0x12), the vertices of the
    /// data at `a2`, `a1`'s count byte at +1 of them): the record's end (`a2` + count * 0x18). The packet (and its
    /// size check's printf) is not built: only the DMA reads it and the engine draws the models itself.
    pub(crate) fn f_1098ec(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) -> u32 {
        self.mdl_after(a2, a1, 0x18)
    }

    /// 0x109bb8: a skinned model record of type 6 built into the VU1 packet at the cursor `a0` (the vertices'
    /// bone matrices unpacked from `a3` + index * 0x40, the GIF tag template 0x100d78(0x6), the vertices of the
    /// data at `a2`, `a1`'s count byte at +1 of them): the record's end (`a2` + count * 0x20). The packet (and its
    /// size check's printf) is not built: only the DMA reads it and the engine draws the models itself.
    pub(crate) fn f_109bb8(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) -> u32 {
        self.mdl_after(a2, a1, 0x20)
    }

    /// 0x109dd4: a skinned model record of type 7 built into the VU1 packet at the cursor `a0` (the vertices'
    /// bone matrices unpacked from `a3` + index * 0x40, the GIF tag template 0x100d78(0x7), the vertices of the
    /// data at `a2`, `a1`'s count byte at +1 of them): the record's end (`a2` + count * 0x10). The packet (and its
    /// size check's printf) is not built: only the DMA reads it and the engine draws the models itself.
    pub(crate) fn f_109dd4(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) -> u32 {
        self.mdl_after(a2, a1, 0x10)
    }

    /// 0x109f44: a skinned model record of type 0xb built into the VU1 packet at the cursor `a0` (the vertices'
    /// bone matrices unpacked from `a3` + index * 0x40, the GIF tag template 0x100d78(0xb), the vertices of the
    /// data at `a2`, `a1`'s count byte at +1 of them): the record's end (`a2` + count * 0x38). The packet (and its
    /// size check's printf) is not built: only the DMA reads it and the engine draws the models itself.
    pub(crate) fn f_109f44(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) -> u32 {
        self.mdl_after(a2, a1, 0x38)
    }

    /// 0x10a15c: a skinned model record of type 0xc built into the VU1 packet at the cursor `a0` (the vertices'
    /// bone matrices unpacked from `a3` + index * 0x40, the GIF tag template 0x100d78(0xc), the vertices of the
    /// data at `a2`, `a1`'s count byte at +1 of them): the record's end (`a2` + count * 0x18). The packet (and its
    /// size check's printf) is not built: only the DMA reads it and the engine draws the models itself.
    pub(crate) fn f_10a15c(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) -> u32 {
        self.mdl_after(a2, a1, 0x18)
    }

    /// 0x10a2c4: a skinned model record of type 0x11 built into the VU1 packet at the cursor `a0` (the vertices'
    /// bone matrices unpacked from `a3` + index * 0x40, the GIF tag template 0x100d78(0x11), the vertices of the
    /// data at `a2`, `a1`'s count byte at +1 of them): the record's end (`a2` + count * 0x38). The packet (and its
    /// size check's printf) is not built: only the DMA reads it and the engine draws the models itself.
    pub(crate) fn f_10a2c4(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) -> u32 {
        self.mdl_after(a2, a1, 0x38)
    }

    /// 0x10a4dc: a skinned model record of type 0x12 built into the VU1 packet at the cursor `a0` (the vertices'
    /// bone matrices unpacked from `a3` + index * 0x40, the GIF tag template 0x100d78(0x12), the vertices of the
    /// data at `a2`, `a1`'s count byte at +1 of them): the record's end (`a2` + count * 0x18). The packet (and its
    /// size check's printf) is not built: only the DMA reads it and the engine draws the models itself.
    pub(crate) fn f_10a4dc(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) -> u32 {
        self.mdl_after(a2, a1, 0x18)
    }

    /// 0x10a654: as 0x1035dc for a skinned model's part `a1` (the bone matrices `a2`, the records' builders of
    /// 0x1089a8..0x10a4dc): the record walk, the builders and the VIF1 waits are kept; the packets and the DMA sends
    /// (0x17b534 on channel `a0`) have no effect for the engine.
    pub(crate) fn f_10a654(&mut self, a0: u32, a1: u32, a2: u32) {
        let sp = self.mdl_frame_enter(0x10);
        let mut rec = self.ram.r32(a1 + 4);
        let mut buf = 0u32;
        self.ram.w32(sp, 0x7000_0000);
        self.ram.w32(sp + 4, 0x7000_0000);
        self.f_108924(sp);
        self.f_105c54();
        let cur = self.ram.r32(sp);
        self.ram.w32(sp + 4, cur);
        let mut i = 0u32;
        while i < self.ram.r16(a1 + 2) as u32 {
            let head = rec;
            let data = head.wrapping_add(0x10);
            rec = match self.ram.r8(head) {
                6 => self.f_109bb8(sp, head, data, a2),
                7 => self.f_109dd4(sp, head, data, a2),
                0xb => self.f_109f44(sp, head, data, a2),
                0xc => self.f_10a15c(sp, head, data, a2),
                0x11 => self.f_10a2c4(sp, head, data, a2),
                0x12 => self.f_10a4dc(sp, head, data, a2),
                0x18 => self.f_108bdc(sp, head, data, a2),
                0x1a => self.f_1089a8(sp, head, data, a2),
                0x1b => self.f_108e14(sp, head, data, a2),
                0x1c => self.f_109308(sp, head, data, a2),
                0x1f => self.f_1090e8(sp, head, data, a2),
                0x20 => self.f_109528(sp, head, data, a2),
                0x25 => self.f_1096c0(sp, head, data, a2),
                0x26 => self.f_1098ec(sp, head, data, a2),
                0x28 => self.f_10127c(sp, data, head),
                _ => data,
            };
            self.f_105c54();
            buf ^= 1;
            let next = (buf << 13).wrapping_add(0x7000_0000);
            self.ram.w32(sp, next);
            self.ram.w32(sp + 4, next);
            i += 1;
        }
        self.mdl_frame_leave(sp, 0x10);
    }

    /// 0x10a9bc: 0x103978 for the other model layout: the header (0x108924), each primitive by kind (6 0x109bb8, 7
    /// 0x109dd4, 0xb 0x109f44, 0xc 0x10a15c, 0x11 0x10a2c4, 0x12 0x10a4dc, 0x18 0x108bdc, 0x1a 0x1089a8, 0x1b
    /// 0x108e14, 0x1c 0x109308, 0x1f 0x1090e8, 0x20 0x109528, 0x25 0x1096c0, 0x26 0x1098ec with the primitive's
    /// header, data and a2; 0x28 0x10127c), closed by 0x1f3aa0's 16 bytes. The packet's end.
    pub(crate) fn f_10a9bc(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        let mut prim = self.ram.r32(a1 + 4);
        let sp = self.tex_frame_enter(0x10);
        self.ram.w32(sp, a0);
        self.ram.w32(sp + 4, a0);
        self.f_108924(sp);
        self.ram.w32(sp + 4, self.ram.r32(sp));
        if self.ram.r16(a1 + 2) != 0 {
            let mut i = 0i32;
            loop {
                let hdr = prim;
                let data = hdr.wrapping_add(0x10);
                prim = match self.ram.r8(hdr) {
                    6 => self.f_109bb8(sp, hdr, data, a2),
                    7 => self.f_109dd4(sp, hdr, data, a2),
                    0xb => self.f_109f44(sp, hdr, data, a2),
                    0xc => self.f_10a15c(sp, hdr, data, a2),
                    0x11 => self.f_10a2c4(sp, hdr, data, a2),
                    0x12 => self.f_10a4dc(sp, hdr, data, a2),
                    0x18 => self.f_108bdc(sp, hdr, data, a2),
                    0x1a => self.f_1089a8(sp, hdr, data, a2),
                    0x1b => self.f_108e14(sp, hdr, data, a2),
                    0x1c => self.f_109308(sp, hdr, data, a2),
                    0x1f => self.f_1090e8(sp, hdr, data, a2),
                    0x20 => self.f_109528(sp, hdr, data, a2),
                    0x25 => self.f_1096c0(sp, hdr, data, a2),
                    0x26 => self.f_1098ec(sp, hdr, data, a2),
                    0x28 => self.f_10127c(sp, data, hdr),
                    _ => data,
                };
                self.ram.w32(sp + 4, self.ram.r32(sp));
                i += 1;
                if i >= self.ram.r16(a1 + 2) as i32 {
                    break;
                }
            }
        }
        let end = self.ram.r32(sp);
        self.ram.copy(end, 0x001f_3aa0, 16);
        let end = end.wrapping_add(0x10);
        self.ram.w32(sp, end);
        self.tex_frame_leave(sp, 0x10);
        end
    }

    /// 0x10ac58: a skinned model record of type 0x1a (header `a1`, its data at +0x10) patched in its part's own VU1
    /// packet at the cursor `a0` (the GIF tag template 0x100e10(0x6); with `a3` & 0x10 each vertex's alpha set
    /// from 0x100d70; the end tag by `a3` & 1): the record's end (`a1` + 0x10 + count byte at +1 * 0x18). The
    /// packet is not patched: only the DMA reads it and the engine draws the models itself.
    pub(crate) fn f_10ac58(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) -> u32 {
        self.mdl_after(a1.wrapping_add(0x10), a1, 0x18)
    }

    /// 0x10ad58: a skinned model record of type 0x18 (header `a1`, its data at +0x10) patched in its part's own VU1
    /// packet at the cursor `a0` (the GIF tag template 0x100e10(0x4); with `a3` & 0x10 each vertex's alpha set
    /// from 0x100d70; the end tag by `a3` & 1): the record's end (`a1` + 0x10 + count byte at +1 * 0x18). The
    /// packet is not patched: only the DMA reads it and the engine draws the models itself.
    pub(crate) fn f_10ad58(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) -> u32 {
        self.mdl_after(a1.wrapping_add(0x10), a1, 0x18)
    }

    /// 0x10ae58: a skinned model record of type 0x1b (header `a1`, its data at +0x10) patched in its part's own VU1
    /// packet at the cursor `a0` (the GIF tag template 0x100e10(0x7); with `a3` & 0x10 each vertex's alpha set
    /// from 0x100d70; the end tag by `a3` & 1): the record's end (`a1` + 0x10 + count byte at +1 * 0x10). The
    /// packet is not patched: only the DMA reads it and the engine draws the models itself.
    pub(crate) fn f_10ae58(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) -> u32 {
        self.mdl_after(a1.wrapping_add(0x10), a1, 0x10)
    }

    /// 0x10af4c: a skinned model record of type 0x1f (header `a1`, its data at +0x10) patched in its part's own VU1
    /// packet at the cursor `a0` (the GIF tag template 0x100e10(0xb); with `a3` & 0x10 each vertex's alpha set
    /// from 0x100d70; the end tag by `a3` & 1): the record's end (`a1` + 0x10 + count byte at +1 * 0x30). The
    /// packet is not patched: only the DMA reads it and the engine draws the models itself.
    pub(crate) fn f_10af4c(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) -> u32 {
        self.mdl_after(a1.wrapping_add(0x10), a1, 0x30)
    }

    /// 0x10b034: a skinned model record of type 0x1c (header `a1`, its data at +0x10) patched in its part's own VU1
    /// packet at the cursor `a0` (the GIF tag template 0x100e10(0x8); with `a3` & 0x10 each vertex's alpha set
    /// from 0x100d70; the end tag by `a3` & 1): the record's end (`a1` + 0x10 + count byte at +1 * 0x30). The
    /// packet is not patched: only the DMA reads it and the engine draws the models itself.
    pub(crate) fn f_10b034(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) -> u32 {
        self.mdl_after(a1.wrapping_add(0x10), a1, 0x30)
    }

    /// 0x10b11c: a skinned model record of type 0x20 (header `a1`, its data at +0x10) patched in its part's own VU1
    /// packet at the cursor `a0` (the GIF tag template 0x100e10(0xc); with `a3` & 0x10 each vertex's alpha set
    /// from 0x100d70; the end tag by `a3` & 1): the record's end (`a1` + 0x10 + count byte at +1 * 0x18). The
    /// packet is not patched: only the DMA reads it and the engine draws the models itself.
    pub(crate) fn f_10b11c(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) -> u32 {
        self.mdl_after(a1.wrapping_add(0x10), a1, 0x18)
    }

    /// 0x10b200: a skinned model record of type 0x25 (header `a1`, its data at +0x10) patched in its part's own VU1
    /// packet at the cursor `a0` (the GIF tag template 0x100e10(0x11); with `a3` & 0x10 each vertex's alpha set
    /// from 0x100d70; the end tag by `a3` & 1): the record's end (`a1` + 0x10 + count byte at +1 * 0x30). The
    /// packet is not patched: only the DMA reads it and the engine draws the models itself.
    pub(crate) fn f_10b200(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) -> u32 {
        self.mdl_after(a1.wrapping_add(0x10), a1, 0x30)
    }

    /// 0x10b300: a skinned model record of type 0x26 (header `a1`, its data at +0x10) patched in its part's own VU1
    /// packet at the cursor `a0` (the GIF tag template 0x100e10(0x12); with `a3` & 0x10 each vertex's alpha set
    /// from 0x100d70; the end tag by `a3` & 1): the record's end (`a1` + 0x10 + count byte at +1 * 0x18). The
    /// packet is not patched: only the DMA reads it and the engine draws the models itself.
    pub(crate) fn f_10b300(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) -> u32 {
        self.mdl_after(a1.wrapping_add(0x10), a1, 0x18)
    }

    /// 0x10b3fc: a skinned model record of type 6 (header `a1`, its data at +0x10) patched in its part's own VU1
    /// packet at the cursor `a0` (the GIF tag template 0x100e10(0x6); with `a3` & 0x10 each vertex's alpha set
    /// from 0x100d70; the end tag by `a3` & 1): the record's end (`a1` + 0x10 + count byte at +1 * 0x20). The
    /// packet is not patched: only the DMA reads it and the engine draws the models itself.
    pub(crate) fn f_10b3fc(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) -> u32 {
        self.mdl_after(a1.wrapping_add(0x10), a1, 0x20)
    }

    /// 0x10b4cc: a skinned model record of type 7 (header `a1`, its data at +0x10) patched in its part's own VU1
    /// packet at the cursor `a0` (the GIF tag template 0x100e10(0x7); with `a3` & 0x10 each vertex's alpha set
    /// from 0x100d70; the end tag by `a3` & 1): the record's end (`a1` + 0x10 + count byte at +1 * 0x10). The
    /// packet is not patched: only the DMA reads it and the engine draws the models itself.
    pub(crate) fn f_10b4cc(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) -> u32 {
        self.mdl_after(a1.wrapping_add(0x10), a1, 0x10)
    }

    /// 0x10b590: a skinned model record of type 0xb (header `a1`, its data at +0x10) patched in its part's own VU1
    /// packet at the cursor `a0` (the GIF tag template 0x100e10(0xb); with `a3` & 0x10 each vertex's alpha set
    /// from 0x100d70; the end tag by `a3` & 1): the record's end (`a1` + 0x10 + count byte at +1 * 0x38). The
    /// packet is not patched: only the DMA reads it and the engine draws the models itself.
    pub(crate) fn f_10b590(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) -> u32 {
        self.mdl_after(a1.wrapping_add(0x10), a1, 0x38)
    }

    /// 0x10b664: a skinned model record of type 0xc (header `a1`, its data at +0x10) patched in its part's own VU1
    /// packet at the cursor `a0` (the GIF tag template 0x100e10(0xc); with `a3` & 0x10 each vertex's alpha set
    /// from 0x100d70; the end tag by `a3` & 1): the record's end (`a1` + 0x10 + count byte at +1 * 0x18). The
    /// packet is not patched: only the DMA reads it and the engine draws the models itself.
    pub(crate) fn f_10b664(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) -> u32 {
        self.mdl_after(a1.wrapping_add(0x10), a1, 0x18)
    }

    /// 0x10b730: a skinned model record of type 0x11 (header `a1`, its data at +0x10) patched in its part's own VU1
    /// packet at the cursor `a0` (the GIF tag template 0x100e10(0x11); with `a3` & 0x10 each vertex's alpha set
    /// from 0x100d70; the end tag by `a3` & 1): the record's end (`a1` + 0x10 + count byte at +1 * 0x38). The
    /// packet is not patched: only the DMA reads it and the engine draws the models itself.
    pub(crate) fn f_10b730(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) -> u32 {
        self.mdl_after(a1.wrapping_add(0x10), a1, 0x38)
    }

    /// 0x10b804: a skinned model record of type 0x12 (header `a1`, its data at +0x10) patched in its part's own VU1
    /// packet at the cursor `a0` (the GIF tag template 0x100e10(0x12); with `a3` & 0x10 each vertex's alpha set
    /// from 0x100d70; the end tag by `a3` & 1): the record's end (`a1` + 0x10 + count byte at +1 * 0x18). The
    /// packet is not patched: only the DMA reads it and the engine draws the models itself.
    pub(crate) fn f_10b804(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) -> u32 {
        self.mdl_after(a1.wrapping_add(0x10), a1, 0x18)
    }

    /// 0x10b8d0: as 0x104d88 for a skinned model's part (`a1`, its packet `a0`, the mode `a3`; `a2` passed to the
    /// patchers): the record walk and the cursor are kept, the patching itself is not (packets only). A record type
    /// without a case is not skipped (the program reads it again for the next count).
    pub(crate) fn f_10b8d0(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) {
        let sp = self.mdl_frame_enter(0x10);
        let mut rec = self.ram.r32(a1 + 4);
        self.ram.w32(sp, a0);
        self.ram.w32(sp + 4, a0);
        self.f_10ac48(sp);
        let cur = self.ram.r32(sp);
        self.ram.w32(sp + 4, cur);
        if self.ram.r16(a1 + 2) != 0 {
            let mut i = 0u32;
            loop {
                rec = match self.ram.r8(rec) {
                    6 => self.f_10b3fc(sp, rec, a2, a3),
                    7 => self.f_10b4cc(sp, rec, a2, a3),
                    0xb => self.f_10b590(sp, rec, a2, a3),
                    0xc => self.f_10b664(sp, rec, a2, a3),
                    0x11 => self.f_10b730(sp, rec, a2, a3),
                    0x12 => self.f_10b804(sp, rec, a2, a3),
                    0x18 => self.f_10ad58(sp, rec, a2, a3),
                    0x1a => self.f_10ac58(sp, rec, a2, a3),
                    0x1b => self.f_10ae58(sp, rec, a2, a3),
                    0x1c => self.f_10b034(sp, rec, a2, a3),
                    0x1f => self.f_10af4c(sp, rec, a2, a3),
                    0x20 => self.f_10b11c(sp, rec, a2, a3),
                    0x25 => self.f_10b200(sp, rec, a2, a3),
                    0x26 => self.f_10b300(sp, rec, a2, a3),
                    0x28 => self.f_10ac28(sp, rec.wrapping_add(0x10), rec),
                    _ => rec,
                };
                let cur = self.ram.r32(sp);
                self.ram.w32(sp + 4, cur);
                i += 1;
                if i >= self.ram.r16(a1 + 2) as u32 {
                    break;
                }
            }
        }
        let cur = self.ram.r32(sp).wrapping_add(0x10);
        self.ram.w32(sp, cur);
        self.mdl_frame_leave(sp, 0x10);
    }

    /// 0x10cfc8: an image sent to the GS's memory by DMA channel 2 (the GS packet a0 built by 0x1cecd8, then the
    /// pixels a1; hardware registers 0x1000a000.., a busy channel's timeout prints and gives -1). There is no GS
    /// memory (the engine draws the textures from its copies of the files): nothing, result 0.
    pub(crate) fn f_10cfc8(&mut self, a0: u32, a1: u32) -> u32 {
        let _ = (a0, a1);
        0
    }

    /// 0x10d384: an image upload to the GS added to the GS packet at `a0`: the LoadImage block (0x1cecd8: the
    /// destination base `a3`, its width in 64-pixel units from the width `a4` (rounded to 128 pixels for the 4- and
    /// 8-bit formats), the format by the index `a2` from 0x1f3ec0, the size `a4` x `a5` at 0, 0) and a DMA reference
    /// to the image data `a1`. As its effect: the block's A+D registers (BITBLTBUF, TRXPOS, TRXREG, TRXDIR) set in
    /// `gs_regs`; the image itself goes to VRAM, which the engine does not have (it draws from the texture files),
    /// and the packet bookkeeping is left out. Gives 0.
    pub(crate) fn f_10d384(&mut self, a0: u32, a1: u32, a2: u32, a3: u32, a4: u32, a5: u32) -> u32 {
        let dbw = if (a2 as i32) < 2 && (a2 as i32) >= 0 { (a4.wrapping_add(0x7f) & !0x7f) as i32 >> 6 } else { a4.wrapping_add(0x3f) as i32 >> 6 };
        let sp = self.mdl_frame_enter(0x60);
        self.ram.fill(sp, 0, 0x60);
        let psm = self.ram.r8(0x001f_3ec0u32.wrapping_add(a2)) as u32;
        let sx = |v: u32| v as i16 as i32 as u32;
        self.f_1cecd8(sp, sx(a3), sx(dbw as u32), psm, 0, 0, sx(a4), sx(a5));
        // the GS reads the block's first GIF tag's NLOOP A+D quadwords (four in the block)
        let n = (self.ram.r64(sp) & 0x7fff).min(4) as u32;
        for i in 0..n {
            let reg = self.ram.r8(sp + 0x18 + i * 0x10) as usize;
            if reg < 0x64 {
                self.gs_regs[reg] = self.ram.r64(sp + 0x10 + i * 0x10);
            }
        }
        self.mdl_frame_leave(sp, 0x60);
        0
    }

    /// 0x10d574: the image a0 (format a1, GS place a2, a3 x a4 pixels) uploaded now: its GS image-transfer packet
    /// built on the stack (0x1cecd8, the buffer width from the format: 128-pixel steps for the 4- and 8-bit ones,
    /// the GS pixel format from 0x1f3ec0), the cache flushed (0x1d2460), sent (0x10cfc8).
    pub(crate) fn f_10d574(&mut self, a0: u32, a1: u32, a2: u32, a3: u32, a4: u32) {
        let f = a1 as i32;
        let bw = if f < 2 && f >= 0 { (a3 as i32).wrapping_add(0x7f) & -0x80 } else { (a3 as i32).wrapping_add(0x3f) } >> 6;
        let sh = |v: u32| v as i16 as i32 as u32;
        let sp = self.tex_frame_enter(0x70);
        let psm = self.ram.r8(0x001f_3ec0u32.wrapping_add(a1)) as u32;
        self.f_1cecd8(sp, sh(a2), sh(bw as u32), psm, 0, 0, sh(a3), sh(a4));
        self.f_1d2460();
        self.f_10cfc8(sp, a0);
        self.tex_frame_leave(sp, 0x70);
    }

    /// 0x10d614: a compressed image (format flag 8) uploaded: the IPU converts a0's macroblocks into the buffer a1
    /// (0x10f684), the GS transfer chain built after the converted pixels (0x10f9d8) and sent (0x10f988), the DMA
    /// waited for (0x1ce850).
    pub(crate) fn f_10d614(&mut self, a0: u32, a1: u32, a2: u32) {
        let w = (self.ram.r16(a2 + 2) as i16 >> 4) as i32;
        let h = (self.ram.r16(a2 + 4) as i16 >> 4) as i32;
        let chain = a1.wrapping_add((w.wrapping_mul(h) << 10) as u32);
        self.f_10f684(a1, a0, a2, 0, 0);
        self.f_10f9d8(chain, a1, a2, 0);
        self.f_10f988(chain);
        self.f_1ce850(0);
    }

    /// 0x10d6ac: a texture set's (`a0`) size in bytes: the header (0x10 + 0x10 per CLUT (+4) and per image (+6)), the
    /// CLUTs' width * height * 4, and each image's width * height * the bytes per pixel of its format (the factors at
    /// 0x1fb710 by the first image's flags: & 8 gives index 5, else & 7) rounded by 0x1e7c38 (float to unsigned).
    pub(crate) fn f_10d6ac(&mut self, a0: u32) -> u32 {
        let nclut = self.ram.ri16(a0 + 4) as i32;
        let images = a0.wrapping_add(((nclut as u32) << 4).wrapping_add(0x10));
        let mut size: u64 = (((nclut as u32) << 4) as u64).wrapping_add(0x10);
        size = size.wrapping_add(((self.ram.ri16(a0 + 6) as i32 as u32) << 4) as u64);
        let mut i = 0;
        while i < nclut {
            let e = ((i as u32) << 4).wrapping_add(a0 + 0x10);
            let n = (self.ram.ri16(e + 2) as i32).wrapping_mul(self.ram.ri16(e + 4) as i32) << 2;
            size = size.wrapping_add(n as i64 as u64);
            i += 1;
        }
        let nimg = self.ram.ri16(a0 + 6) as i32;
        if nimg > 0 {
            let flags = self.ram.r16(images + 6);
            let idx = if flags & 8 != 0 { 5 } else { (flags & 7) as i16 as i32 };
            let mut i = 0;
            while i < nimg {
                let e = ((i as u32) << 4).wrapping_add(images);
                let px = (self.ram.ri16(e + 2) as i32).wrapping_mul(self.ram.ri16(e + 4) as i32) as f32;
                let factor = self.ram.rf32(0x001f_b710u32.wrapping_add((idx as u32) << 2));
                let n = self.f_1e7c38(px * factor);
                size = size.wrapping_add(n);
                i += 1;
            }
        }
        size as u32
    }

    /// 0x10d84c: the .ti file a0's images and CLUTs uploaded to the GS's memory now: the library's direct packet
    /// off (0x1f4320 bit 3) and the PRIM bits' 0x200 set meanwhile, the GIF's DMA channel taken (0x1d2ac8 2) and
    /// waited for (0x105d38); each image sent (0x10d574 with its format, place and size; a compressed one, format
    /// flag 8, through 0x10d614 with the buffer 0x10d6ac gives), each CLUT (format 4, 8 << k by 2 << 3k for its
    /// kind k), the channel given back (0x1d2b30 2), TEXFLUSH (0x1121b4), the immediate packet's mode off and on
    /// (0x11ccd4, 0x11cc80), the two flags restored.
    pub(crate) fn f_10d84c(&mut self, a0: u32) {
        let sh = |v: i16| v as i32 as u32;
        let mut e = a0.wrapping_add(((self.ram.ri16(a0 + 4) as i32) << 4) as u32).wrapping_add(0x10);
        self.ram.w32(0x001f_4320, self.ram.r32(0x001f_4320) & 0xffff_fff7);
        self.ram.w64(0x001f_4e10, self.ram.r64(0x001f_4e10) | 0x200);
        self.f_1d2ac8(2);
        self.f_105d38();
        let mut i = 0i32;
        while i < self.ram.ri16(a0 + 6) as i32 {
            let data = a0.wrapping_add(self.ram.r32(a0 + 8).wrapping_add(self.ram.r32(e + 8)));
            if self.ram.r16(e + 6) & 8 != 0 {
                let off = self.f_10d6ac(a0);
                self.f_10d614(data, a0.wrapping_add(off), e);
            } else {
                let f = (self.ram.r16(e + 6) & 7) as u32;
                self.f_10d574(data, f, sh(self.ram.ri16(e)), sh(self.ram.ri16(e + 2)), sh(self.ram.ri16(e + 4)));
            }
            i += 1;
            e += 0x10;
        }
        let mut c = a0 + 0x10;
        let mut i = 0i32;
        while i < self.ram.ri16(a0 + 4) as i32 {
            let k = (self.ram.r16(c + 6) & 7) as u32;
            let data = a0.wrapping_add(self.ram.r32(a0 + 8).wrapping_add(self.ram.r32(c + 8)));
            self.f_10d574(data, 4, sh(self.ram.ri16(c)), 8u32.wrapping_shl(k), 2u32.wrapping_shl(k * 3));
            i += 1;
            c += 0x10;
        }
        self.f_1d2b30(2);
        self.f_1121b4();
        self.f_11ccd4();
        self.f_11cc80();
        self.ram.w32(0x001f_4320, self.ram.r32(0x001f_4320) | 8);
        self.ram.w64(0x001f_4e10, self.ram.r64(0x001f_4e10) & !0x200);
    }

    /// 0x10dbe8: a texture set (`a0`: +4 the CLUT count, +6 the image count, +8 the data offset, the CLUT entries at
    /// +0x10 then the image entries, 0x10 bytes each: +0 the GS base, +2 / +4 the size, +6 the format flags, +8 the
    /// data offset) uploaded to the GS: each image by 0x10d384 (a compressed one, flag 8, only measured by 0x10d6ac),
    /// then each CLUT (format index 4, 8 << f x 2 << 3f pixels by its flags & 7), then a TEXFLUSH, the packet flushed
    /// (0x11c2d8 before, 0x11c4bc after). The GS packet's bookkeeping is left out (GFX); the TEXFLUSH is set in
    /// `gs_regs`.
    pub(crate) fn f_10dbe8(&mut self, a0: u32) {
        self.f_11c2d8();
        let cursor = if self.ram.r32(0x001f_4320) & 8 != 0 { 0x001f_4328 } else { self.ram.r32(0x001f_4444) };
        let cluts = a0 + 0x10;
        let mut e = a0.wrapping_add(((self.ram.ri16(a0 + 4) as i32 as u32) << 4).wrapping_add(0x10));
        let mut i = 0;
        while i < self.ram.ri16(a0 + 6) as i32 {
            let data = a0.wrapping_add(self.ram.r32(a0 + 8).wrapping_add(self.ram.r32(e + 8)));
            let flags = self.ram.r16(e + 6);
            if flags & 8 != 0 {
                self.f_10d6ac(a0);
            } else {
                let (base, w, h) = (self.ram.ri16(e) as i32 as u32, self.ram.ri16(e + 2) as i32 as u32, self.ram.ri16(e + 4) as i32 as u32);
                self.f_10d384(cursor, data, (flags & 7) as u32, base, w, h);
            }
            i += 1;
            e += 0x10;
        }
        let mut c = cluts;
        let mut i = 0;
        while i < self.ram.ri16(a0 + 4) as i32 {
            let f = (self.ram.r16(c + 6) & 7) as u32;
            let data = a0.wrapping_add(self.ram.r32(a0 + 8).wrapping_add(self.ram.r32(c + 8)));
            let base = self.ram.ri16(c) as i32 as u32;
            self.f_10d384(cursor, data, 4, base, 8u32 << f, 2u32 << (f * 3));
            i += 1;
            c += 0x10;
        }
        // the GIF tag 0x1fb748 with one A+D: TEXFLUSH = 0
        self.gs_regs[0x3f] = 0;
        self.f_11c4bc(0xffff_ffff);
    }

    /// 0x10dfbc: the .ti a0's image a1 (and its CLUT) put in the current packet for upload to the GS's memory,
    /// then TEXFLUSH. No file: nothing; an image past its count: "TI_TransTag ... error" printed. The upload is
    /// packet bookkeeping (the engine draws from its copies of the files, no GS memory) and left out; the TEXFLUSH
    /// register write is kept (`gs_regs`).
    pub(crate) fn f_10dfbc(&mut self, a0: u32, a1: u32) {
        if a0 == 0 {
            return;
        }
        if self.ram.ri16(a0 + 6) as i32 <= a1 as i32 {
            self.f_1ebbd8(0x001f_b758);
            return;
        }
        self.gs_regs[0x3f] = 0;
    }

    /// 0x10e378: the upload packet of the .ti a0 (a DMA chain the program sends later) built in a new heap block
    /// with the packet state a1 ([cursor, start, open DMA tag, open GIF tag]): a DMA cnt tag (VIF 0x06000001 /
    /// 0x13000000), each uncompressed image's and each CLUT's transfer (0x10d384), a cnt tag with TEXFLUSH (A+D,
    /// the GIF tag from 0x1fb748 with its NLOOP counted), the end tag; the block cut to size (0x123788). Its size.
    pub(crate) fn f_10e378(&mut self, a0: u32, a1: u32) -> u32 {
        let pool = 0x001f_4e78;
        let tag = (self.ram.r64(0x001f_b748), self.ram.r64(0x001f_b750));
        let sh = |v: i16| v as i32 as u32;
        let n = self.f_12381c(pool);
        let buf = self.f_123544(pool, n);
        self.ram.w32(a1 + 4, buf);
        self.ram.w32(a1, buf);
        self.ram.w32(a1 + 8, 0);
        self.tex_pkt_close(a1);
        self.ram.w32(a1 + 8, 0);
        self.tex_pkt_close(a1);
        self.tex_pkt_tag(a1, 0x1000_0000, 0x1300_0000_0600_0001);
        self.tex_pkt_close(a1);
        self.ram.w32(a1 + 8, 0);
        let mut e = a0.wrapping_add(((self.ram.ri16(a0 + 4) as i32) << 4) as u32).wrapping_add(0x10);
        let mut i = 0i32;
        while i < self.ram.ri16(a0 + 6) as i32 {
            let data = a0.wrapping_add(self.ram.r32(a0 + 8).wrapping_add(self.ram.r32(e + 8)));
            let f = self.ram.r16(e + 6);
            if f & 8 == 0 {
                self.f_10d384(a1, data, (f & 7) as u32, sh(self.ram.ri16(e)), sh(self.ram.ri16(e + 2)), sh(self.ram.ri16(e + 4)));
            }
            i += 1;
            e += 0x10;
        }
        let mut c = a0 + 0x10;
        let mut i = 0i32;
        while i < self.ram.ri16(a0 + 4) as i32 {
            let k = (self.ram.r16(c + 6) & 7) as u32;
            let data = a0.wrapping_add(self.ram.r32(a0 + 8).wrapping_add(self.ram.r32(c + 8)));
            self.f_10d384(a1, data, 4, sh(self.ram.ri16(c)), 8u32.wrapping_shl(k), 2u32.wrapping_shl(k * 3));
            i += 1;
            c += 0x10;
        }
        self.tex_pkt_close(a1);
        let p = self.ram.r32(a1);
        self.ram.w32(a1 + 8, p);
        self.ram.w64(p, 0x1000_0000);
        self.ram.w64(p + 8, 0x0600_0000);
        let giftag = p + 0x10;
        self.ram.w32(a1, giftag);
        self.ram.w32(a1 + 0xc, giftag);
        self.ram.w64(giftag, tag.0);
        self.ram.w64(giftag + 8, tag.1);
        self.ram.w32(a1, giftag + 0x10);
        self.ram.w64(giftag + 0x10, 0);
        self.ram.w64(giftag + 0x18, 0x3f);
        let end = self.tex_pkt_pad(giftag + 0x20);
        let g = self.ram.r64(giftag);
        let mut regs = ((end.wrapping_sub(giftag) as i32 >> 3) - 2) as u32;
        if g & (0xc000u64 << 44) == 0 {
            regs >>= 1;
        }
        let mut nreg = (g >> 60) as u32;
        if nreg == 0 {
            nreg = 0x10;
        }
        let nloop = regs.wrapping_add(nreg).wrapping_sub(1) / nreg;
        self.ram.w64(giftag, g.wrapping_add(nloop as u64));
        self.ram.w32(a1 + 0xc, 0);
        self.ram.w32(a1, end);
        self.tex_pkt_close(a1);
        self.tex_pkt_tag(a1, 0x7000_0000, 0);
        let start = self.ram.r32(a1 + 4);
        let size = self.ram.r32(a1).wrapping_sub(start);
        self.f_123788(pool, start, size);
        size
    }

    /// 0x10e840: log2 of the GS's texture size for a0 pixels (the power of two at least a0: 1 for up to 2 .. 9 for
    /// up to 0x200, else 10).
    pub(crate) fn f_10e840(&mut self, a0: u32) -> u32 {
        let n = a0 as i32;
        match n {
            _ if n < 3 => 1,
            _ if n < 5 => 2,
            _ if n < 9 => 3,
            _ if n < 0x11 => 4,
            _ if n < 0x21 => 5,
            _ if n < 0x41 => 6,
            _ if n < 0x81 => 7,
            _ if n < 0x101 => 8,
            _ if n < 0x201 => 9,
            _ => 10,
        }
    }

    /// 0x10e8d4: the GS's texture size for a0 pixels (the power of two at least a0, 2 .. 0x400).
    pub(crate) fn f_10e8d4(&mut self, a0: u32) -> u32 {
        1 << self.f_10e840(a0)
    }

    /// 0x10e968: the 64-word blocks an image of format a0, a1 x a2 pixels takes in the GS's memory (its sizes to
    /// powers of two and to the format's page: 0 4-bit 128 x 128 per 0x200, 1 8-bit 128 x 64 per 0x100, 2 64 x 64
    /// per 0x80, others 64 x 32 per 0x40).
    pub(crate) fn f_10e968(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        let w = self.f_10e8d4(a1) as i32;
        let h = self.f_10e8d4(a2) as i32;
        let (mw, mh, d) = match a0 as i32 {
            1 => (0x80, 0x40, 0x100),
            0 => (0x80, 0x80, 0x200),
            2 => (0x40, 0x40, 0x80),
            _ => (0x40, 0x20, 0x40),
        };
        (w.max(mw).wrapping_mul(h.max(mh)) / d) as u32
    }

    /// 0x10eabc: the 64-word blocks a CLUT for the image format a0 takes (0: 1, 1: 4, else 0).
    pub(crate) fn f_10eabc(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        let _ = (a1, a2);
        match a0 {
            0 => 1,
            1 => 4,
            _ => 0,
        }
    }

    /// 0x10eb50: the GS buffer width (in 64 pixels) of an image of format a0, a1 pixels wide (128-pixel steps for
    /// the 4- and 8-bit formats).
    pub(crate) fn f_10eb50(&mut self, a0: u32, a1: u32) -> u32 {
        let w = a1 as i32;
        (if (a0 as i32) < 2 && a0 as i32 >= 0 { w.wrapping_add(0x7f) & -0x80 } else { w.wrapping_add(0x3f) } >> 6) as u32
    }

    /// 0x10eb80: the .ti a0's places moved by a1 + the texture base (0x1f4264): every image's (and its buffer width
    /// set, 0x10eb50), every CLUT's.
    pub(crate) fn f_10eb80(&mut self, a0: u32, a1: u32) {
        let add = a1.wrapping_add(self.ram.r32(0x001f_4264)) as u16;
        let mut e = a0.wrapping_add(((self.ram.ri16(a0 + 4) as i32) << 4) as u32).wrapping_add(0x10);
        let mut i = 0i32;
        while i < self.ram.ri16(a0 + 6) as i32 {
            self.ram.w16(e, self.ram.r16(e).wrapping_add(add));
            let f = (self.ram.r16(e + 6) & 7) as u32;
            let bw = self.f_10eb50(f, self.ram.ri16(e + 2) as i32 as u32);
            self.ram.w16(e + 0xe, bw as u16);
            i += 1;
            e += 0x10;
        }
        let mut c = a0 + 0x10;
        let mut i = 0i32;
        while i < self.ram.ri16(a0 + 4) as i32 {
            self.ram.w16(c, self.ram.r16(c).wrapping_add(add));
            i += 1;
            c += 0x10;
        }
    }

    /// 0x10ec58: the GS memory (64-word blocks) the .ti a0's images and their CLUTs take with the set flags a2 (0x10:
    /// each image alone, its CLUT and image from the start; 0x20 / 0x40: none counted; else all packed); a1 >= 0
    /// stops at that image and gives its own size. No file: 0.
    pub(crate) fn f_10ec58(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        if a0 == 0 {
            return 0;
        }
        let mut s1 = 0u32;
        let mut i = 0i32;
        if self.ram.ri16(a0 + 6) <= 0 {
            return 0;
        }
        loop {
            let (e, clut) = self.tex_ti_image(a0, i);
            if a1 as i32 >= 0 {
                s1 = 0;
            }
            let f = (self.ram.r16(e + 6) & 7) as u32;
            let size = |s: &mut Self| s.f_10e968(f, s.ram.ri16(e + 2) as i32 as u32, s.ram.ri16(e + 4) as i32 as u32);
            if a2 & 0x10 != 0 {
                s1 = 0;
                if clut != 0 {
                    s1 = self.f_10eabc(f, 0, 0);
                }
                s1 = s1.wrapping_add(size(self));
            } else if a2 & 0x20 == 0 && a2 & 0x40 == 0 {
                if clut != 0 {
                    s1 = s1.wrapping_add(self.f_10eabc(f, 0, 0));
                }
                s1 = s1.wrapping_add(size(self));
            }
            if i == a1 as i32 {
                break;
            }
            i += 1;
            if i >= self.ram.ri16(a0 + 6) as i32 {
                break;
            }
        }
        s1
    }

    /// 0x10ed8c: the .ti a0's images and CLUTs placed in the GS's memory by the set flags a2 (8: packed one after
    /// another, each CLUT before its image; 0x10: each from the start), then moved by a1 + the texture base
    /// (0x10eb80).
    pub(crate) fn f_10ed8c(&mut self, a0: u32, a1: u32, a2: u32) {
        let mut s1 = 0u32;
        let mut i = 0i32;
        while i < self.ram.ri16(a0 + 6) as i32 {
            let (e, clut) = self.tex_ti_image(a0, i);
            let f = (self.ram.r16(e + 6) & 7) as u32;
            let size = |s: &mut Self| s.f_10e968(f, s.ram.ri16(e + 2) as i32 as u32, s.ram.ri16(e + 4) as i32 as u32);
            if a2 & 8 != 0 {
                if clut == 0 {
                    self.ram.w16(e, s1 as u16);
                } else {
                    self.ram.w16(clut, s1 as u16);
                    s1 = s1.wrapping_add(self.f_10eabc(f, 0, 0));
                    self.ram.w16(e, s1 as u16);
                }
                s1 = s1.wrapping_add(size(self));
            }
            if a2 & 0x10 != 0 {
                s1 = 0;
                if clut != 0 {
                    self.ram.w16(clut, 0);
                    s1 = self.f_10eabc(f, 0, 0);
                }
                self.ram.w16(e, s1 as u16);
                s1 = s1.wrapping_add(size(self));
            }
            i += 1;
        }
        self.f_10eb80(a0, a1);
    }

    /// 0x10eee0: the .ti a0's image a1's CLUT index (an image past the count: "TI_IsClut ... error" printed, 0).
    pub(crate) fn f_10eee0(&mut self, a0: u32, a1: u32) -> u32 {
        if (a1 as i32) < self.ram.ri16(a0 + 6) as i32 {
            let (e, _) = self.tex_ti_image(a0, a1 as i32);
            self.ram.ri16(e + 0xc) as i32 as u32
        } else {
            self.f_1ebbd8(0x001f_b778);
            0
        }
    }

    /// 0x10ef3c: the texture entry a2 (0x24 bytes) of the .ti a0's image a1: [CLUT entry or 0, .., 0, 0, w, h, u16
    /// place, u16 GS pixel format (0x1f3ec0 by format), u16 buffer width, u8 log2 w, u8 log2 h]; with a CLUT, the
    /// CLUT entry a3 gets its place (+6) and the CLUT's pixel format (+8, 0x1f3ec4). An image past the count:
    /// "TI_SetTexture ... error" printed, 0. Result: the program's last value (the CLUT's format, else log2 h).
    pub(crate) fn f_10ef3c(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) -> u32 {
        if (a1 as i32) >= self.ram.ri16(a0 + 6) as i32 {
            self.f_1ebbd8(0x001f_b798);
            return 0;
        }
        let (e, clut) = self.tex_ti_image(a0, a1 as i32);
        self.ram.w32(a2, 0);
        self.ram.w32(a2 + 0xc, 0);
        self.ram.w32(a2 + 0x10, 0);
        self.ram.w32(a2 + 0x14, self.ram.ri16(e + 2) as i32 as u32);
        self.ram.w32(a2 + 0x18, self.ram.ri16(e + 4) as i32 as u32);
        self.ram.w16(a2 + 0x1c, self.ram.r16(e));
        let psm = self.ram.r8(0x001f_3ec0 + (self.ram.r16(e + 6) & 7) as u32);
        self.ram.w16(a2 + 0x1e, psm as u16);
        self.ram.w16(a2 + 0x20, self.ram.r16(e + 0xe));
        let lw = self.f_10e840(self.ram.ri16(e + 2) as i32 as u32);
        self.ram.w8(a2 + 0x22, lw as u8);
        let lh = self.f_10e840(self.ram.ri16(e + 4) as i32 as u32);
        self.ram.w8(a2 + 0x23, lh as u8);
        if clut == 0 {
            return lh;
        }
        self.ram.w32(a2, a3);
        self.ram.w16(a3 + 6, self.ram.r16(clut));
        let f = self.ram.r8(0x001f_3ec4) as u32;
        self.ram.w16(a3 + 8, f as u16);
        f
    }

    /// 0x10f064: the texture table of the .ti a0 (texture-memory cursor a1, set flags a2): a block from the pool's
    /// top (0x1236a4) of 0x24-byte texture entries then 0xc-byte CLUT entries, the images placed (0x10ed8c) and each
    /// entry made (0x10ef3c). The table.
    pub(crate) fn f_10f064(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        let size = (self.ram.ri16(a0 + 6) as i32).wrapping_mul(0x24).wrapping_add((self.ram.ri16(a0 + 4) as i32).wrapping_mul(0xc));
        let table = self.f_1236a4(0x001f_4e78, size as u32);
        let cluts = table.wrapping_add((self.ram.ri16(a0 + 6) as i32).wrapping_mul(0x24) as u32);
        self.f_10ed8c(a0, a1, a2);
        let mut i = 0i32;
        while i < self.ram.ri16(a0 + 6) as i32 {
            let ent = (i.wrapping_mul(0x24) as u32).wrapping_add(table);
            let c = self.f_10eee0(a0, i as u32);
            self.f_10ef3c(a0, i as u32, ent, c.wrapping_mul(0xc).wrapping_add(cluts));
            i += 1;
        }
        table
    }

    /// 0x10f508: a GIF tag at a0: NLOOP a7, EOP a6, PRE a5, PRIM a4, FLG a3, NREG a2, REGS a1.
    pub(crate) fn f_10f508(&mut self, a0: u32, a1: u64, a2: u32, a3: u32, a4: u32, a5: u32, a6: u32, a7: u32) {
        self.ram.w32(a0, a6 << 15 | a7);
        self.ram.w32(a0 + 4, a5 << 14 | a4 << 15 | a3 << 26 | a2 << 28);
        self.ram.w32(a0 + 8, a1 as u32);
        self.ram.w32(a0 + 0xc, (a1 >> 32) as u32);
    }

    /// 0x10f558: an A+D quadword at a0: the value a2, the register a1.
    pub(crate) fn f_10f558(&mut self, a0: u32, a1: u32, a2: u64) {
        self.ram.w32(a0, a2 as u32);
        self.ram.w32(a0 + 4, (a2 >> 32) as u32);
        self.ram.w32(a0 + 8, a1);
        self.ram.w32(a0 + 0xc, 0);
    }

    /// 0x10f584: a DMA tag doubleword at a0: QWC a6, PCE a5, ID a4, IRQ a3, ADDR a2 (quadword aligned), SPR a1.
    pub(crate) fn f_10f584(&mut self, a0: u32, a1: u32, a2: u32, a3: u32, a4: u32, a5: u32, a6: u32) {
        let v = (a1 as u64) << 63 | ((a2 & 0xffff_fff0) as u64) << 32 | (a3 as u64) << 31 | (a4 as u64) << 28 | (a5 as u64) << 26 | a6 as u64;
        self.ram.w64(a0, v);
    }

    /// 0x10f5d4: BITBLTBUF's destination (DBP a1, DBW a2, DPSM a3) as an A+D quadword at a0.
    pub(crate) fn f_10f5d4(&mut self, a0: u32, a1: u64, a2: u64, a3: u64) {
        let v = a3.wrapping_shl(56) | a2.wrapping_shl(48) | a1.wrapping_shl(32);
        self.f_10f558(a0, 0x50, v);
    }

    /// 0x10f604: TRXPOS's destination (DSAX a2, DSAY a3, DIR a1) as an A+D quadword at a0.
    pub(crate) fn f_10f604(&mut self, a0: u32, a1: u64, a2: u64, a3: u64) {
        let v = a1.wrapping_shl(59) | a3.wrapping_shl(48) | a2.wrapping_shl(32);
        self.f_10f558(a0, 0x51, v);
    }

    /// 0x10f634: TRXREG (width a1, height a2) as an A+D quadword at a0.
    pub(crate) fn f_10f634(&mut self, a0: u32, a1: u64, a2: u64) {
        let v = a2.wrapping_shl(32) | (a1 & 0xffff_ffff);
        self.f_10f558(a0, 0x52, v);
    }

    /// 0x10f660: TRXDIR a1 as an A+D quadword at a0.
    pub(crate) fn f_10f660(&mut self, a0: u32, a1: u64) {
        self.f_10f558(a0, 0x53, a1 & 0xffff_ffff);
    }

    /// 0x10f684: the IPU's colour conversion of the compressed image a1 (the entry a2's size in macroblocks) into
    /// a0 (thresholds a3, a4): the IPU reset and cleared, the two DMA channels to and from it set, SETTH and CSC
    /// sent, its end waited for. The IPU is hardware the port has no model of (its registers 0x10002000.. and the
    /// DMA's are left out; its output only goes to the GS through 0x10f9d8's chain, and none of the game's .ti
    /// files has a compressed image): the program's calls are kept (the IPU waits 0x1e3eb8, the cache flushes
    /// 0x1d2460).
    pub(crate) fn f_10f684(&mut self, a0: u32, a1: u32, a2: u32, a3: u32, a4: u32) {
        let _ = (a0, a1, a2, a3, a4);
        self.f_1e3eb8(0);
        self.f_1e3eb8(0);
        self.f_1d2460();
        self.f_1d2460();
        self.f_1e3eb8(0);
        self.f_1e3eb8(0);
    }

    /// 0x10f988: the DMA chain at a0 sent to the GIF (channel 2): the cache flushed (0x1d2460); the channel's
    /// registers are hardware, left out.
    pub(crate) fn f_10f988(&mut self, a0: u32) {
        let _ = a0;
        self.f_1d2460();
    }

    /// 0x10f9d8: the DMA chain at a0 uploading the converted image a1 (the entry a2's size in 16-pixel blocks, the GS
    /// pixel format a3: 0 32-bit blocks of 0x400 bytes, 0x14 4-bit of 0x80, else 0): a cnt tag with BITBLTBUF (the
    /// entry's place and buffer width) and TRXREG 16 x 16, then per block a cnt tag with TRXPOS and TRXDIR, an image
    /// GIF tag (EOP on the last) and a ref tag to the block's pixels; an end tag.
    pub(crate) fn f_10f9d8(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) {
        let cols = (self.ram.r16(a2 + 2) as i16 >> 4) as i32;
        let rows = (self.ram.r16(a2 + 4) as i16 >> 4) as i32;
        let step: u32 = match a3 {
            0 => 0x400,
            0x14 => 0x80,
            _ => 0,
        };
        let mut p = a0;
        self.f_10f584(p, 0, 0, 0, 1, 0, 3);
        p += 0x10;
        self.f_10f508(p, 0xe, 1, 0, 0, 0, 0, 2);
        p += 0x10;
        let w = self.ram.ri16(a2 + 2) as i32;
        let bw = if w < 0 { w + 0x3f } else { w } >> 6;
        self.f_10f5d4(p, self.ram.ri16(a2) as i64 as u64, bw as i64 as u64, a3 as u64);
        p += 0x10;
        self.f_10f634(p, 0x10, 0x10);
        p += 0x10;
        let mut src = a1;
        for y in 0..rows.max(0) {
            for x in 0..cols.max(0) {
                let eop = (y == rows - 1 && x == cols - 1) as u32;
                self.f_10f584(p, 0, 0, 0, 1, 0, 4);
                p += 0x10;
                self.f_10f508(p, 0xe, 1, 0, 0, 0, 0, 2);
                p += 0x10;
                self.f_10f604(p, 0, (x << 4) as u64, (y << 4) as u64);
                p += 0x10;
                self.f_10f660(p, 0);
                p += 0x10;
                self.f_10f508(p, 0, 0, 2, 0, 0, eop, step >> 4);
                p += 0x10;
                self.f_10f584(p, 0, src, 0, 3, 0, step >> 4);
                p += 0x10;
                src = src.wrapping_add(step);
            }
        }
        self.f_10f584(p, 0, 0, 0, 7, 0, 0);
    }

    /// 0x10fe3c: the halfword 0x1f4c08 cleared, then 0x10fe78 with the halfwords at 0x1f41b8 / 0x1f41ba.
    pub(crate) fn f_10fe3c(&mut self) {
        self.ram.w16(0x001f_4c08, 0);
        let a0 = self.ram.ri16(0x001f_41b8) as i32 as u32;
        let a1 = self.ram.ri16(0x001f_41ba) as i32 as u32;
        self.f_10fe78(a0, a1);
    }

    /// 0x10fe78: a0 into the halfwords 0x1f4c14 and 0x1f4c0a, a1 into 0x1f4c16.
    pub(crate) fn f_10fe78(&mut self, a0: u32, a1: u32) {
        self.ram.w16(0x001f_4c14, a0 as u16);
        self.ram.w16(0x001f_4c0a, a0 as u16);
        self.ram.w16(0x001f_4c16, a1 as u16);
    }

    /// 0x110b68: a 16-colour CLUT at a0 from the font's grey ramp (0x1f3f18) scaled by f12, f13, f14 (r, g, b) and
    /// its alpha ramp (0x1f3f08) by f15, each truncated to a byte.
    pub(crate) fn f_110b68(&mut self, a0: u32, f12: f32, f13: f32, f14: f32, f15: f32) {
        for i in 0..16u32 {
            let g = self.ram.r8(0x001f_3f18 + i) as i32 as f32;
            let d = a0 + 4 * i;
            self.ram.w8(d, (g * f12) as i32 as u8);
            let g = self.ram.r8(0x001f_3f18 + i) as i32 as f32;
            self.ram.w8(d + 1, (g * f13) as i32 as u8);
            let g = self.ram.r8(0x001f_3f18 + i) as i32 as f32;
            self.ram.w8(d + 2, (g * f14) as i32 as u8);
            let a = self.ram.r8(0x001f_3f08 + i) as i32 as f32;
            self.ram.w8(d + 3, (a * f15) as i32 as u8);
        }
    }

    /// 0x110c3c: the font's 16 colour CLUTs (at *0x20c424, 0x40 bytes each, 0x110b68): white, red, green, yellow,
    /// blue, magenta, cyan, grey (0x20bf04's level), then the half-saturated ones and white twice.
    pub(crate) fn f_110c3c(&mut self) {
        let g = self.ram.rf32(0x0020_bf04);
        let colours: [[f32; 3]; 16] = [
            [1.0, 1.0, 1.0],
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [1.0, 1.0, 0.0],
            [0.0, 0.0, 1.0],
            [1.0, 0.0, 1.0],
            [0.0, 1.0, 1.0],
            [g, g, g],
            [1.0, 0.5, 0.5],
            [0.5, 1.0, 0.5],
            [1.0, 1.0, 0.5],
            [0.5, 0.5, 1.0],
            [1.0, 0.5, 1.0],
            [0.5, 1.0, 1.0],
            [1.0, 1.0, 1.0],
            [1.0, 1.0, 1.0],
        ];
        for (i, c) in colours.iter().enumerate() {
            let at = self.ram.r32(0x0020_c424).wrapping_add(0x40 * i as u32);
            self.f_110b68(at, c[0], c[1], c[2], 1.0);
        }
    }

    /// 0x110ee8: the Shift-JIS character a0 (16 bits) as its JIS code.
    pub(crate) fn f_110ee8(&mut self, a0: u32) -> u32 {
        let c = a0 & 0xffff;
        let mut hi = c >> 8;
        let mut lo = c & 0xff;
        if hi.wrapping_sub(0x81) < 0x1f {
            hi = hi.wrapping_sub(0x81);
        } else if hi.wrapping_sub(0xe0) <= 0xf {
            hi = hi.wrapping_sub(0xc1);
        }
        hi <<= 1;
        if lo.wrapping_sub(0x40) < 0x3f {
            lo = lo.wrapping_sub(0x40);
        } else if lo.wrapping_sub(0x80) < 0x1f {
            lo = lo.wrapping_sub(0x41);
        } else if lo.wrapping_sub(0x9f) < 0x5e {
            lo = lo.wrapping_sub(0x9f);
            hi = hi.wrapping_add(1);
        }
        (hi.wrapping_add(1) << 8).wrapping_add(lo).wrapping_add(0x2021) & 0xffff
    }

    /// 0x110f78: the font set up with flags a0 (bit 1: the 24-pixel font, else the 20-pixel one) and a1 glyph slots:
    /// its state at 0x1f3f28 (flags, kind 0, slot 0, slots a1, colour 0, scales 1.0, spacing 0, its GS place the
    /// texture base 0x1f4264, Z 0xffffff, colour 0x40808080), the glyph slots' buffer (a1 x 0x200, 0x20c430) and the
    /// CLUTs' (0x400, 0x20c424) allocated once, the font file loaded once ("cmn/sce24i26.gf" at 0x20c42c or
    /// "cmn/sce20i22.gf" at 0x20c428), the CLUTs made (0x110c3c).
    pub(crate) fn f_110f78(&mut self, a0: u32, a1: u32) {
        let pool = 0x001f_4e78;
        let s = 0x001f_3f28;
        self.ram.w32(s, a0);
        self.ram.w32(s + 4, 0);
        self.ram.w32(s + 0xc, a1);
        self.ram.w32(s + 0x10, 0);
        self.ram.w32(s + 8, 0);
        self.ram.wf32(s + 0x14, 1.0);
        self.ram.wf32(s + 0x18, 1.0);
        self.ram.w32(s + 0x1c, 0);
        self.ram.w32(s + 0x20, 0);
        self.ram.w32(s + 0x24, self.ram.r32(0x001f_4264));
        self.ram.w32(s + 0x28, 0x00ff_ffff);
        self.ram.w32(s + 0x2c, 0x4080_8080);
        if self.ram.r32(0x0020_c430) == 0 {
            let b = self.f_123544(pool, a1 << 9);
            self.ram.w32(0x0020_c430, b);
        }
        if self.ram.r32(0x0020_c424) == 0 {
            let b = self.f_123544(pool, 0x400);
            self.ram.w32(0x0020_c424, b);
        }
        if a0 & 2 != 0 {
            if self.ram.r32(0x0020_c42c) == 0 {
                let f = self.f_11a09c(0x001f_c148);
                self.ram.w32(0x0020_c42c, f);
            }
        } else if self.ram.r32(0x0020_c428) == 0 {
            let f = self.f_11a09c(0x001f_c158);
            self.ram.w32(0x0020_c428, f);
        }
        self.f_110c3c();
    }

    /// 0x111078: the font's blocks freed (the two font files, the CLUTs, the glyph slots: 0x20c428, 0x20c42c,
    /// 0x20c424, 0x20c430) and cleared.
    pub(crate) fn f_111078(&mut self) {
        for at in [0x0020_c428, 0x0020_c42c, 0x0020_c424, 0x0020_c430] {
            let p = self.ram.r32(at);
            if p != 0 {
                self.f_123424(0x001f_4e78, p);
            }
            self.ram.w32(at, 0);
        }
    }

    /// 0x1110fc: the font kind (0x1f3f2c: 0 the 20-pixel font, 1 the 24-pixel one) set to a0.
    pub(crate) fn f_1110fc(&mut self, a0: u32) {
        self.ram.w32(0x001f_3f2c, a0);
    }

    /// 0x111108: the font's CLUTs (*0x20c424, 32-bit, 8 x 32) uploaded to the GS place a0 (0x113e48).
    pub(crate) fn f_111108(&mut self, a0: u32) {
        let c = self.ram.r32(0x0020_c424);
        self.f_113e48(c, 4, a0, 8, 0x20);
    }

    /// 0x111134: the glyph of the character a2 (a3 bit 7: a single-byte one, its row 0x7a; else Shift-JIS, 0x110ee8)
    /// of the font a3 & 0x7f (0: 0xf2 bytes a glyph in *0x20c428, 1: 0x152 in *0x20c42c) copied, a4 rows of a4 / 2
    /// bytes (4-bit pixels), into the current glyph slot (0x1f3f30, 0x200 bytes each in *0x20c430, cleared first,
    /// rows 16 bytes apart), uploaded as a 32 x 32 4-bit image to the GS place a0 (0x113e48); the slot advanced
    /// (wrapping at 0x1f3f34).
    pub(crate) fn f_111134(&mut self, a0: u32, a1: u32, a2: u32, a3: u32, a4: u32) {
        let _ = a1;
        let code = if a3 & 0x80 != 0 { (a2 | 0x7a00) & 0xffff } else { self.f_110ee8(a2 & 0xffff) };
        let glyph = (((code >> 8) & 0xffff) as i32 - 0x21).wrapping_mul(0x5e).wrapping_add((code & 0xff) as i32 - 0x21);
        let font = a3 & 0x7f;
        let slot = |s: &Self| (s.ram.r32(0x001f_3f30) << 9).wrapping_add(s.ram.r32(0x0020_c430));
        let at = slot(self);
        self.f_1ebac8(at, 0, 0x200);
        let n = a4 as i32;
        let half = n / 2;
        for y in 0..n.max(0) {
            for x in 0..half.max(0) {
                let src = match font {
                    0 => glyph.wrapping_mul(0xf2) as u32 + self.ram.r32(0x0020_c428),
                    1 => glyph.wrapping_mul(0x152) as u32 + self.ram.r32(0x0020_c42c),
                    _ => continue,
                };
                let dst = slot(self).wrapping_add((y << 4) as u32).wrapping_add(x as u32);
                let b = self.ram.r8(src.wrapping_add(y.wrapping_mul(half) as u32).wrapping_add(x as u32));
                self.ram.w8(dst, b);
            }
        }
        let at = slot(self);
        self.f_113e48(at, 0, a0, 0x20, 0x20);
        let k = self.ram.r32(0x001f_3f30).wrapping_add(1);
        self.ram.w32(0x001f_3f30, k);
        if k as i32 >= self.ram.ri32(0x001f_3f34) {
            self.ram.w32(0x001f_3f30, 0);
        }
    }

    /// 0x1112f0: the string a0 printed with the font (its kind 0x1f3f2c: 0 the 22-pixel glyphs of the 20-pixel
    /// font, 1 the 26-pixel ones; nothing when that font file is not loaded) at the text cursor 0x1f4c14 / 0x1f4c16
    /// (plus the origin 0x1f4c0c / 0x1f4c0e): the CLUTs uploaded (0x111108); newline: the cursor back to the left
    /// margin (0x1f4c0a) and down a line (scaled height + 0x1f3f48, 2 less for the 24-pixel font); space: half a
    /// glyph on; otherwise the glyph (one byte, or two for Shift-JIS) put in a slot (0x111134) and, when its height
    /// is in range, drawn as a textured rectangle (0x1156c0) with the glyph texture entry at 0x1f4e24 (4-bit, its
    /// CLUT entry 0x1f4e48), in the colour 0x1f3f38 picks (written to 0x1f3f54), Z 0x1f3f50; the cursor on by a
    /// glyph (half for one byte) and the spacing 0x1f3f44. A kind other than 0 / 1 leaves the glyph size as the
    /// caller's registers held it (taken as 0 here).
    pub(crate) fn f_1112f0(&mut self, a0: u32) {
        let kind = self.ram.r32(0x001f_3f2c);
        let (s4, s5): (i32, i32) = match kind {
            0 => {
                if self.ram.r32(0x0020_c428) == 0 {
                    return;
                }
                self.ram.w32(0x001f_3f44, 2);
                (0x16, 0x16)
            }
            1 => {
                if self.ram.r32(0x0020_c42c) == 0 {
                    return;
                }
                self.ram.w32(0x001f_3f44, 0);
                (0x1a, 0x1a)
            }
            _ => (0, 0),
        };
        let s3 = (s5 as f32 * self.ram.rf32(0x001f_3f3c)) as i32;
        let s7 = (s4 as f32 * self.ram.rf32(0x001f_3f40)) as i32;
        self.f_111108(self.ram.r32(0x001f_3f4c));
        let mut s = a0;
        if self.ram.r8(s) == 0 {
            return;
        }
        let mut idx = 0u32;
        let (cx, cy) = (0x001f_4c14, 0x001f_4c16);
        loop {
            let c = self.ram.r8(s) as u32;
            s += 1;
            if c == 10 {
                self.ram.w16(cx, self.ram.r16(0x001f_4c0a));
                let y = (self.ram.r16(cy) as u32).wrapping_add((s7 as u32).wrapping_add(self.ram.r16(0x001f_3f48) as u32));
                self.ram.w16(cy, y as u16);
                if self.ram.r32(0x001f_3f2c) == 1 {
                    self.ram.w16(cy, y.wrapping_sub(2) as u16);
                }
            } else if c == 0x20 {
                let x = (self.ram.r16(cx) as u32).wrapping_add((s3 / 2) as u32).wrapping_add(self.ram.r16(0x001f_3f44) as u32);
                self.ram.w16(cx, x as u16);
            } else {
                let wide = c.wrapping_sub(0x21) >= 0x5e;
                let base = self.ram.r32(0x001f_3f4c).wrapping_add(4);
                if !wide {
                    self.f_111134(base, idx, c, self.ram.r32(0x001f_3f2c).wrapping_add(0x80), s5 as u32);
                } else {
                    let c2 = (c << 8).wrapping_add(self.ram.r8(s) as u32);
                    s += 1;
                    self.f_111134(base, idx, c2 & 0xffff, self.ram.r32(0x001f_3f2c), s5 as u32);
                }
                if (s4 as u32).wrapping_add(0x3f) < 0x21f {
                    self.tex_glyph_draw(s3, s4, s5, s7);
                }
                let adv = if wide { s3 } else { s3 / 2 };
                let x = (self.ram.ri16(cx) as i32).wrapping_add(adv);
                self.ram.w16(cx, x as u16);
                let x = (self.ram.r16(cx) as u32).wrapping_add(self.ram.r16(0x001f_3f44) as u32);
                self.ram.w16(cx, x as u16);
            }
            idx += 1;
            if self.ram.r8(s) == 0 {
                break;
            }
        }
    }

    /// 0x113e48: the image a0 (format a1, GS place a2, a3 x a4) put in the current packet for upload to the GS's
    /// memory (0x10d384), then TEXFLUSH; the "Gif Size Over" check and the packet's DMA kick. The upload and the
    /// packet bookkeeping have no effect for the engine (no GS memory) and are left out; the TEXFLUSH register
    /// write is kept (`gs_regs`).
    pub(crate) fn f_113e48(&mut self, a0: u32, a1: u32, a2: u32, a3: u32, a4: u32) {
        let _ = (a0, a1, a2, a3, a4);
        self.gs_regs[0x3f] = 0;
    }

    /// 0x115ce8: a textured rectangle centred on a1 (x | y << 32, the origin 0x1f4d80 / 0x1f4d84 added), a2 (w | h
    /// << 32) in size, colour a3 (with the RGBAQ's Q, 0x1f4dd0), Z a0's upper word; y halved for the field unless
    /// flag 0x200 or the frame mode; the texture entry at 0x1f4e1c (TCC unless flag 0x1000, CSA 0x1f4e08 with flag
    /// 0x20000) and its rectangle at 0x1f4df8 (flipped by flags 0x20 / 0x40); PRIM the PRIM bits 0x1f4e10 | 0x114.
    /// Registers set: PRIM, TEX0 (context by 0x1f4320 bit 3), RGBAQ, UV, XYZF2; one `Draw2d`. The packet's
    /// bookkeeping (and "Gif Size Over" check, DMA kick) is left out.
    pub(crate) fn f_115ce8(&mut self, a0: u64, a1: u64, a2: u64, a3: u32) {
        let (w, h) = (a2 as i32, (a2 >> 32) as i32);
        let x = (a1 as i32).wrapping_add(self.ram.ri32(0x001f_4d80)).wrapping_sub(w / 2);
        let mut y0 = ((a1 >> 32) as i32).wrapping_add(self.ram.ri32(0x001f_4d84)).wrapping_sub(h / 2);
        let mut y1 = y0.wrapping_add(h);
        let halved = a0 & 0x200 == 0 && self.ram.r8(0x001f_420f) == 0;
        if halved {
            let f = self.ram.ri16(0x001f_41b6) as i32;
            y0 = y0.wrapping_add(f) / 2;
            y1 = y1.wrapping_add(f) / 2;
        }
        let (xa, xb) = (x.wrapping_mul(16), x.wrapping_add(w).wrapping_mul(16));
        let mut u0 = self.ram.ri32(0x001f_4df8).wrapping_mul(16);
        let mut u1 = u0.wrapping_add(self.ram.ri32(0x001f_4e00).wrapping_mul(16)).wrapping_sub(1);
        let mut v0 = self.ram.ri32(0x001f_4dfc).wrapping_mul(16);
        let mut v1 = v0.wrapping_add(self.ram.ri32(0x001f_4e04).wrapping_mul(16)).wrapping_sub(1);
        if a0 & 0x20 != 0 {
            std::mem::swap(&mut u0, &mut u1);
        }
        if a0 & 0x40 != 0 {
            std::mem::swap(&mut v0, &mut v1);
        }
        let z = (((a0 as i64) >> 32) << 32) as u64;
        let xyz = |x16: i32, y: i32| (x16 as i64 as u64) | ((((y << 4) as i64) << 16) as u64) | z;
        let uv = |u: i32, v: i32| (u as i64 as u64) | (((v as i64) << 16) as u64);
        let prim = self.ram.r64(0x001f_4e10) | 0x114;
        let e = self.ram.r32(0x001f_4e1c);
        let mut tex0 = self.ram.r16(e + 0x1c) as u64
            | (self.ram.r16(e + 0x20) as u64) << 14
            | (self.ram.r16(e + 0x1e) as u64) << 20
            | (self.ram.r8(e + 0x22) as u64) << 26
            | (self.ram.r8(e + 0x23) as u64) << 30
            | ((a0 & 0x1000 == 0) as u64) << 34;
        let clut = self.ram.r32(e);
        if clut != 0 {
            let csa = if a0 & 0x20000 != 0 { self.ram.ri32(0x001f_4e08) as i64 as u64 } else { 0 };
            tex0 |= (self.ram.r16(clut + 6) as u64) << 37 | (self.ram.r16(clut + 8) as u64) << 51 | csa << 56 | 0x2000_0000_0000_0000;
        }
        let rgbaq = (a3 as i32 as i64 as u64) | self.ram.r64(0x001f_4dd0);
        let uvs = [uv(u0, v0), uv(u1, v0), uv(u0, v1), uv(u1, v1)];
        let xyzs = [xyz(xa, y0), xyz(xb, y0), xyz(xa, y1), xyz(xb, y1)];
        let ctx1 = self.ram.r32(0x001f_4320) & 8 != 0;
        self.tex_gs_set(0x00, prim);
        self.tex_gs_set(if ctx1 { 0x06 } else { 0x07 }, tex0);
        self.tex_gs_set(0x01, rgbaq);
        self.tex_gs_set(0x03, uvs[3]);
        self.tex_gs_set(0x04, xyzs[3]);
        let tex = if e != 0 { self.tex_ref(e) } else { None };
        self.draws.push(super::super::draw::Draw2d {
            shade: None,
            xy: xyzs.map(|v| [(v & 0xffff) as f32 / 16.0, ((v >> 16) & 0xffff) as f32 / 16.0]),
            uv: uvs.map(|v| [(v & 0x3fff) as f32 / 16.0, ((v >> 16) & 0x3fff) as f32 / 16.0]),
            tex,
            rgba: (rgbaq as u32).to_le_bytes(),
            tex_alpha: a0 & 0x1000 == 0,
            z: xyzs.iter().map(|&v| ((v >> 32) & 0xff_ffff) as u32).max().unwrap_or(0),
            prim: prim as u32,
            alpha: self.gs_alpha,
            halved,
        });
    }

    /// 0x119be8: the file layer's mode (the half word 0x20df0c: 0 the host's file system "host0:", 1 the disc).
    pub(crate) fn f_119be8(&mut self) -> u32 {
        self.ram.ri16(0x0020_df0c) as i32 as u32
    }

    /// 0x119c48: a host file read whole: the path "host0:data\" (0x1fc3e0) + a0 built on the stack (alloca of
    /// strlen + 0xc, 16-byte aligned), "F_Load : %s (0x%x)" printed, opened read only (0x1d55c0; when it fails the
    /// fatal error "%s: file not found"), its size from a seek to the end (0x1d5878 whence 2), back to the start,
    /// read into a1 (0x1d5a60), closed (0x1d5780); "file read error" printed when the read gave another count, then
    /// "%d Ok"; the size. (The open's mode register a2 is whatever printf left in it; 0 here.)
    pub(crate) fn f_119c48(&mut self, a0: u32, a1: u32) -> u32 {
        let n = (((self.f_1ec4d8(a0).wrapping_add(0xc) & 0x1fff_ffff) + 0xf) >> 4) << 4;
        let sp = self.files_frame_enter(n);
        self.ram.copy(sp, 0x001f_c3e0, 8);
        self.ram.copy(sp + 8, 0x001f_c3e8, 4);
        self.f_1ebfc4(sp, a0);
        self.f_1ebbd8(0x001f_c3f0);
        let fd = self.f_1d55c0(sp, 1, 0, 0, 0, 0, 0, 0);
        if (fd as i32) < 0 {
            self.f_11fac8();
        }
        let size = self.f_1d5878(fd, 0, 2);
        self.f_1d5878(fd, 0, 0);
        let r = self.f_1d5a60(fd, a1, size);
        self.f_1d5780(fd);
        if r != size {
            self.f_1ebbd8(0x001f_c420);
        }
        self.f_1ebbd8(0x001f_c438);
        self.files_frame_leave(sp, n);
        size
    }

    /// 0x119db0: a part of a host file read: the path "host0:data\" + a0 on the stack, opened read only (when it
    /// fails the fatal error "%s: file not found" 0x1fc468), a seek to offset a2 (whence 0), a3 bytes read into a1,
    /// closed; the fatal error "file read error" when nothing came; the count read.
    pub(crate) fn f_119db0(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) -> u32 {
        let n = (((self.f_1ec4d8(a0).wrapping_add(0xc) & 0x1fff_ffff) + 0xf) >> 4) << 4;
        let sp = self.files_frame_enter(n);
        self.ram.copy(sp, 0x001f_c3e0, 8);
        self.ram.copy(sp + 8, 0x001f_c3e8, 4);
        self.f_1ebfc4(sp, a0);
        let fd = self.f_1d55c0(sp, 1, 0, 0, 0, 0, 0, 0);
        if (fd as i32) < 0 {
            self.f_11fac8();
        }
        self.f_1d5878(fd, a2, 0);
        let r = self.f_1d5a60(fd, a1, a3);
        self.f_1d5780(fd);
        if r == 0 {
            self.f_11fac8();
        }
        self.files_frame_leave(sp, n);
        r
    }

    /// 0x11a09c: F_LoadMalloc: the file a0's size (0x11a4dc, again from the host's file system in mode 0); none: 0;
    /// else that many bytes from the heap 0x1f4e78 (0x123544; none: "F_LoadMalloc: Not enough memory" printed, 0)
    /// and the file loaded there (0x119bf0): the buffer.
    pub(crate) fn f_11a09c(&mut self, a0: u32) -> u32 {
        let mut size = self.f_11a4dc(a0);
        if self.ram.ri16(0x0020_df0c) == 0 {
            size = self.f_11a5c4(a0);
        }
        if size == 0 {
            return 0;
        }
        let p = self.f_123544(0x001f_4e78, size);
        if p == 0 {
            self.f_1ebbd8(0x001f_c530);
            return 0;
        }
        self.f_119bf0(a0, p);
        p
    }

    /// 0x11a124: the file a0 read into a new 64-byte aligned heap block (its size from 0x11a4dc, or 0x11a5c4 when
    /// the file mode 0x20df0c is 0; 0x123618, 0x119bf0): the block, 0 when the file is missing or there is no
    /// memory ("F_LoadMalloc64: Not enough memory" printed).
    pub(crate) fn f_11a124(&mut self, a0: u32) -> u32 {
        let mut n = self.f_11a4dc(a0);
        if self.ram.ri16(0x0020_df0c) == 0 {
            n = self.f_11a5c4(a0);
        }
        if n == 0 {
            return 0;
        }
        let p = self.f_123618(0x001f_4e78, n);
        if p == 0 {
            self.f_1ebbd8(0x001f_c558);
            return 0;
        }
        self.f_119bf0(a0, p);
        p
    }

    /// 0x11a1ac: F_LoadMallocB: as 0x11a09c from the heap's other end (0x1236a4), "file not found" printed when the
    /// file has no size: the buffer or 0.
    pub(crate) fn f_11a1ac(&mut self, a0: u32) -> u32 {
        let mut size = self.f_11a4dc(a0);
        if self.ram.ri16(0x0020_df0c) == 0 {
            size = self.f_11a5c4(a0);
        }
        if size == 0 {
            self.f_1ebbd8(0x001f_c580);
            return 0;
        }
        let p = self.f_1236a4(0x001f_4e78, size);
        if p == 0 {
            self.f_1ebbd8(0x001f_c5a8);
            return 0;
        }
        self.f_119bf0(a0, p);
        p
    }

    /// 0x11a448: whether the host file "host0:data\" + a0 opens (read only): closed again and 0, or the open's
    /// negative error.
    pub(crate) fn f_11a448(&mut self, a0: u32) -> u32 {
        let n = (((self.f_1ec4d8(a0).wrapping_add(0xc) & 0x1fff_ffff) + 0xf) >> 4) << 4;
        let sp = self.files_frame_enter(n);
        self.ram.copy(sp, 0x001f_c3e0, 8);
        self.ram.copy(sp + 8, 0x001f_c3e8, 4);
        self.f_1ebfc4(sp, a0);
        let mut r = self.f_1d55c0(sp, 1, 0, 0, 0, 0, 0, 0);
        if (r as i32) >= 0 {
            self.f_1d5780(r);
            r = 0;
        }
        self.files_frame_leave(sp, n);
        r
    }

    /// 0x11a5c4: a host file's size: "host0:data\" + a0 opened read only (fails: 0), a seek to the start, the
    /// size from a seek to the end (whence 2), closed.
    pub(crate) fn f_11a5c4(&mut self, a0: u32) -> u32 {
        let n = (((self.f_1ec4d8(a0).wrapping_add(0xc) & 0x1fff_ffff) + 0xf) >> 4) << 4;
        let sp = self.files_frame_enter(n);
        self.ram.copy(sp, 0x001f_c3e0, 8);
        self.ram.copy(sp + 8, 0x001f_c3e8, 4);
        self.f_1ebfc4(sp, a0);
        let fd = self.f_1d55c0(sp, 1, 0, 0, 0, 0, 0, 0);
        let r = if (fd as i32) < 0 {
            0
        } else {
            self.f_1d5878(fd, 0, 0);
            let s = self.f_1d5878(fd, 0, 2);
            self.f_1d5780(fd);
            s
        };
        self.files_frame_leave(sp, n);
        r
    }

    /// 0x11a71c: the file named a0 looked up in the file table (0x11ae64): -1 when it is not there, else its
    /// entry's word (0x11af3c) without bit 31 (the file's size).
    pub(crate) fn f_11a71c(&mut self, a0: u32) -> u32 {
        let i = self.f_11ae64(a0);
        if (i as i32) < 0 {
            return u32::MAX;
        }
        self.f_11af3c(i) & 0x7fff_ffff
    }

    /// 0x11a8dc: the file table (0x20e4e0: +0 on, +2 the files in it, +4 its capacity, +8 the entries of 0xc bytes:
    /// name, sector, size; +0xc the name pool's size, +0x10 the pool, +0x14 its free end) emptied when on: on (1),
    /// no file, every entry cleared, the pool's end back to its start.
    pub(crate) fn f_11a8dc(&mut self) {
        let t = 0x0020_e4e0u32;
        if self.ram.ri16(t) == 0 {
            return;
        }
        self.ram.w16(t, 1);
        self.ram.w16(t + 2, 0);
        let mut i = 0i32;
        while i < self.ram.ri16(t + 4) as i32 {
            let e = (i as u32).wrapping_mul(0xc);
            let b = self.ram.r32(t + 8);
            self.ram.w32(e.wrapping_add(b), 0);
            let b = self.ram.r32(t + 8);
            self.ram.w32(e.wrapping_add(b) + 4, 0);
            let b = self.ram.r32(t + 8);
            self.ram.w32(e.wrapping_add(b) + 8, 0);
            i += 1;
        }
        self.ram.w32(t + 0x14, self.ram.r32(t + 0x10));
    }

    /// 0x11a968: the file a0 entered in the file table (0x20e4e0): its index when already there (-1 when its size
    /// is 0); the table full (count = capacity): emptied (0x11a8dc), -2. Else by the mode (0x119be8): 0 its size from
    /// the host (0x11a5c4; 0: -1) and the next entry's sector word (entry + 0x10, as the program writes it) set to
    /// the size in whole sectors + this entry's sector; 1 its sector and size searched on the disc (0x11bb90 into a
    /// stack local; not found: -1), the size rounded up to whole sectors; 2: -1. Then counted, the name kept (the
    /// pointer a0 when there is no pool, else copied to the pool's end, the table emptied and -2 when the pool is
    /// full): the index, -1 when its size is 0.
    pub(crate) fn f_11a968(&mut self, a0: u32) -> u32 {
        let t = 0x0020_e4e0u32;
        let ent = |m: &Self, i: u32| m.ram.r32(t + 8).wrapping_add(i.wrapping_mul(0xc));
        let mut s1 = 0u32;
        if self.ram.ri16(t + 2) > 0 {
            loop {
                let e = ent(self, s1);
                let name = self.ram.r32(e);
                if self.f_1ebf10(name, a0) == 0 {
                    let e = ent(self, s1);
                    return if self.ram.r32(e + 8) != 0 { s1 } else { u32::MAX };
                }
                s1 += 1;
                if (s1 as i32) >= self.ram.ri16(t + 2) as i32 {
                    break;
                }
            }
        }
        if s1 as i32 == self.ram.ri16(t + 4) as i32 {
            self.f_11a8dc();
            return (-2i32) as u32;
        }
        let m = self.f_119be8() as i32;
        if m == 1 {
            let sp = self.files_frame_enter(0x20);
            let r = self.f_11bb90(a0, sp);
            if r == 0 {
                self.files_frame_leave(sp, 0x20);
                return u32::MAX;
            }
            let e = ent(self, s1);
            self.ram.w32(e + 4, self.ram.r32(sp));
            let e = ent(self, s1);
            self.ram.w32(e + 8, self.ram.r32(sp + 4).wrapping_add(0x7ff) & 0xffff_f800);
            self.files_frame_leave(sp, 0x20);
        } else if m == 0 {
            let size = self.f_11a5c4(a0);
            let e = ent(self, s1);
            self.ram.w32(e + 8, size);
            let e = ent(self, s1);
            if self.ram.r32(e + 8) == 0 {
                return u32::MAX;
            }
            let e = ent(self, s1);
            let v = (self.ram.r32(e + 8).wrapping_add(0x7ff) & 0xffff_f800).wrapping_add(self.ram.r32(e + 4));
            self.ram.w32(e + 0x10, v);
        } else if m == 2 {
            return u32::MAX;
        }
        self.ram.w16(t + 2, self.ram.r16(t + 2).wrapping_add(1));
        if self.ram.r32(t + 0x10) == 0 {
            let e = ent(self, s1);
            self.ram.w32(e, a0);
        } else {
            let e = ent(self, s1);
            self.ram.w32(e, self.ram.r32(t + 0x14));
            let end = self.ram.r32(t + 0x14);
            self.f_1ec3c4(end, a0);
            let n = self.f_1ec4d8(a0).wrapping_add(1);
            let used = n.wrapping_add(self.ram.r32(t + 0x14)).wrapping_sub(self.ram.r32(t + 0x10));
            if used >= self.ram.r32(t + 0xc) {
                self.f_11a8dc();
                return (-2i32) as u32;
            }
            self.ram.w32(t + 0x14, n.wrapping_add(self.ram.r32(t + 0x14)));
        }
        let e = ent(self, s1);
        if self.ram.r32(e + 8) != 0 {
            s1
        } else {
            u32::MAX
        }
    }

    /// 0x11ae64: the file a0's index in the file table (0x20e4e0): -2 when the table is off; a name equal to a0
    /// (case-insensitive, 0x1ebf10): its index, -1 when its size is 0; not there: -1 in the disc mode, else entered
    /// (0x11a968).
    pub(crate) fn f_11ae64(&mut self, a0: u32) -> u32 {
        let t = 0x0020_e4e0u32;
        if self.ram.ri16(t) == 0 {
            return (-2i32) as u32;
        }
        let mut s1 = 0u32;
        if self.ram.ri16(t + 2) > 0 {
            loop {
                let e = self.ram.r32(t + 8).wrapping_add(s1.wrapping_mul(0xc));
                let name = self.ram.r32(e);
                if self.f_1ebf10(name, a0) == 0 {
                    let e = self.ram.r32(t + 8).wrapping_add(s1.wrapping_mul(0xc));
                    return if self.ram.r32(e + 8) != 0 { s1 } else { u32::MAX };
                }
                s1 += 1;
                if (s1 as i32) >= self.ram.ri16(t + 2) as i32 {
                    break;
                }
            }
        }
        if self.f_119be8() == 1 {
            return u32::MAX;
        }
        self.f_11a968(a0)
    }

    /// 0x11af3c: the file table's entry a0's sector (entry + 4).
    pub(crate) fn f_11af3c(&mut self, a0: u32) -> u32 {
        let e = a0.wrapping_mul(0xc).wrapping_add(self.ram.r32(0x0020_e4e8));
        self.ram.r32(e + 4)
    }

    /// 0x11af58: the file table's entry a0's size (entry + 8) rounded up to whole sectors (0x800 bytes).
    pub(crate) fn f_11af58(&mut self, a0: u32) -> u32 {
        let e = a0.wrapping_mul(0xc).wrapping_add(self.ram.r32(0x0020_e4e8));
        self.ram.r32(e + 8).wrapping_add(0x7ff) & 0xffff_f800
    }

    /// 0x11b50c: the disc's name of the file a1 into a0: "\" + the name with '/' made '\' and the letters upper
    /// case (0x1ec7d0) + ";1".
    pub(crate) fn f_11b50c(&mut self, a0: u32, a1: u32) {
        self.ram.w8(a0, 0x5c);
        let mut d = a0 + 1;
        let mut i = 0u32;
        while self.ram.ri8(a1 + i) != 0 {
            let c = self.ram.ri8(a1 + i);
            if c == 0x2f {
                self.ram.w8(d, 0x5c);
            } else {
                let u = self.f_1ec7d0(c as i32 as u32);
                self.ram.w8(d, u as u8);
            }
            i += 1;
            d += 1;
        }
        self.ram.w8(d, 0x3b);
        self.ram.w8(d + 1, 0x31);
        self.ram.w8(d + 2, 0);
    }

    /// 0x11b5c0: the sectors (0x800 bytes) a0 bytes take, rounded up.
    pub(crate) fn f_11b5c0(&mut self, a0: u32) -> u32 {
        let v = a0 >> 11;
        if a0 & 0x7ff == 0 {
            v
        } else {
            v + 1
        }
    }

    /// 0x11b5d4: a0 frames waited: the wait function at 0x20df1c called a0 times (a call by address; counted as not
    /// ported when no ported function is there).
    pub(crate) fn f_11b5d4(&mut self, a0: u32) {
        let mut i = 0i32;
        while i < a0 as i32 {
            i += 1;
            let f = self.ram.r32(0x0020_df1c);
            if self.prog_call(f, [0; 8], [0.0; 8]).is_none() {
                self.not_ported(f);
            }
        }
    }

    /// 0x11b620: a0's a1 bytes read from the disc into a2 (in whole sectors, 0x11b5c0): until it succeeds, the
    /// drive made ready (0x1d9d80), the read (0x1d8fa0, the read mode 0x20df18) issued, waited for (0x1d9818 with a
    /// frame's wait, 0x11b5d4) and its error checked (0x1da180); a failed command or an error printed ("Read cmd
    /// fail", "Disk error code"), the sound driver kept alive (0x1c4ea8), the drive stood by (0x1d9608) and waited
    /// for. The bytes read (sectors * 0x800).
    pub(crate) fn f_11b620(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        let s0 = self.f_11b5c0(a1);
        loop {
            self.f_1d9d80(0);
            if self.f_1d8fa0(a0, s0, a2, 0x0020_df18) == 0 {
                self.f_1ebbd8(0x001f_c728);
                self.f_1c4ea8();
                self.files_standby();
                continue;
            }
            while self.f_1d9818(1) != 0 {
                self.f_11b5d4(1);
            }
            let e = self.f_1da180();
            if e == 0 {
                break;
            }
            self.f_1ebbd8(0x001f_c740);
            self.f_1c4ea8();
            self.files_standby();
        }
        s0 << 11
    }

    /// 0x11b76c: the disc file a0 searched and read into a1: its disc name (0x11b50c) in a stack buffer, then until
    /// it succeeds: the search (0x1d8790 into the 0x20-byte stack record: sector, size, ...; failed: "sceCdSearchFile
    /// cmd fail" printed, the drive stood by), the drive made ready (0x1d9d80), the read (0x1d8fa0) waited for and
    /// its error checked as 0x11b620 does; the drive made ready again before each retry. The bytes read (whole
    /// sectors * 0x800).
    pub(crate) fn f_11b76c(&mut self, a0: u32, a1: u32) -> u32 {
        let n = (((self.f_1ec4d8(a0).wrapping_add(4) & 0x1fff_ffff) + 0xf) >> 4) << 4;
        let s1 = self.files_frame_enter(n + 0x20);
        let fp = s1 + n;
        self.f_11b50c(s1, a0);
        let s0 = loop {
            if self.f_1d8790(fp, s1) == 0 {
                self.f_1ebbd8(0x001f_c760);
                self.files_standby();
            } else {
                let s0 = self.f_11b5c0(self.ram.r32(fp + 4));
                self.f_1d9d80(0);
                if self.f_1d8fa0(self.ram.r32(fp), s0, a1, 0x0020_df18) == 0 {
                    self.f_1ebbd8(0x001f_c728);
                    self.files_standby();
                } else {
                    while self.f_1d9818(1) != 0 {
                        self.f_11b5d4(1);
                    }
                    let e = self.f_1da180();
                    if e == 0 {
                        break s0;
                    }
                    self.f_1ebbd8(0x001f_c740);
                    self.files_standby();
                }
            }
            self.f_1d9d80(0);
        };
        self.files_frame_leave(s1, n + 0x20);
        s0 << 11
    }

    /// 0x11b95c: F_Load from the disc: the sound driver kept alive (0x1c4ea8); a file of the table (0x11ae64 >= 0)
    /// read from its sector (with the top bit cleared) in whole sectors (0x11b620); one the table knows to be missing
    /// (-1): -1; else searched (0x11bb90 into a stack local; not found: -1) and read (0x11b76c). The bytes read.
    pub(crate) fn f_11b95c(&mut self, a0: u32, a1: u32) -> u32 {
        self.f_1c4ea8();
        let s1 = self.f_11ae64(a0);
        if (s1 as i32) >= 0 {
            let s0 = self.f_11af3c(s1) & 0x7fff_ffff;
            let size = self.f_11af58(s1);
            return self.f_11b620(s0, size, a1);
        }
        if s1 == u32::MAX {
            return u32::MAX;
        }
        let sp = self.files_frame_enter(0x20);
        let r = self.f_11bb90(a0, sp);
        self.files_frame_leave(sp, 0x20);
        if r == 0 {
            return u32::MAX;
        }
        self.f_11b76c(a0, a1)
    }

    /// 0x11ba08: whether the disc has the file a0: its disc name (0x11b50c) searched (0x1d8790, the record on the
    /// stack): 0 found, -1 not.
    pub(crate) fn f_11ba08(&mut self, a0: u32) -> u32 {
        let n = (((self.f_1ec4d8(a0).wrapping_add(4) & 0x1fff_ffff) + 0xf) >> 4) << 4;
        let s1 = self.files_frame_enter(n + 0x20);
        let fp = s1 + n;
        self.f_11b50c(s1, a0);
        let r = self.f_1d8790(fp, s1);
        self.files_frame_leave(s1, n + 0x20);
        if r != 0 {
            0
        } else {
            u32::MAX
        }
    }

    /// 0x11ba7c: a disc file's size in whole sectors (bytes): its disc name (0x11b50c) searched (0x1d8790, the
    /// record on the stack; failed: "sceCdSearchFile cmd fail" printed, a frame waited, 0), until the drive reports
    /// no error (0x1da180; an error printed, the drive stood by and made ready before the next search).
    pub(crate) fn f_11ba7c(&mut self, a0: u32) -> u32 {
        let n = (((self.f_1ec4d8(a0).wrapping_add(4) & 0x1fff_ffff) + 0xf) >> 4) << 4;
        let s1 = self.files_frame_enter(n + 0x20);
        let fp = s1 + n;
        self.f_11b50c(s1, a0);
        let r = self.files_search_size(fp, s1);
        self.files_frame_leave(s1, n + 0x20);
        r
    }

    /// 0x11bb90: a disc file searched into the record a1 (sector, size, ...; 0x20 bytes): as 0x11ba7c with the
    /// caller's record: the size in whole sectors (bytes), 0 when the search command fails.
    pub(crate) fn f_11bb90(&mut self, a0: u32, a1: u32) -> u32 {
        let n = (((self.f_1ec4d8(a0).wrapping_add(4) & 0x1fff_ffff) + 0xf) >> 4) << 4;
        let s2 = self.files_frame_enter(n);
        self.f_11b50c(s2, a0);
        let r = self.files_search_size(a1, s2);
        self.files_frame_leave(s2, n);
        r
    }

    /// 0x11c4bc: the direct GS packet (0x1f4328) closed with an end tag and sent by DMA (`a0` the send mode),
    /// restarting at the buffer's start when full: packet bookkeeping and DMA only, nothing for the engine (as
    /// 0x11c2d8; the buffer overflow's VIF1 drain 0x106840 cannot happen without the bookkeeping).
    pub(crate) fn f_11c4bc(&mut self, a0: u32) {}

    /// 0x11eb58: the pad of port a0, slot a1 read into its record a2 (libpad's state machine): +4 the pad's state
    /// (0x1db558; 0 resets the machine +0), +0 the machine's step: 0 the pad's id asked for (0x1db938; 4 goes to
    /// 0x28, 7 to 0x46, the others to 99), 0x28..0x2a / 0x46..0x4d the actuator and mode set up (0x1db938,
    /// 0x1db6f8, 0x1dbbe0 into +0x22, 0x1dbe80, 0x1db670), any other step (99 the ready one) the buttons read
    /// (0x1db4d8 into 0x20e500): +0xa the buttons pressed, the analog sticks (+0x14..+0x1a, a dead zone of
    /// 0x40..0xc0, doubled) and the 12 pressure bytes (+0x28) for the analog modes 5 / 7, +6 the mode (a change
    /// restarts the machine), the actuators (0x1dbb28 from +0x1c) with their timers +0x34 / +0x36. Whenever no
    /// buttons are read, the buttons, the sticks, the pressures and the actuators are cleared.
    pub(crate) fn f_11eb58(&mut self, a0: u32, a1: u32, a2: u32) {
        let (s2, s3, s0) = (a0, a1, a2);
        let st = self.f_1db558(s2, s3);
        self.ram.w16(s0 + 4, st as u16);
        if st as u16 == 0 {
            self.ram.w16(s0, 0);
        }
        let kind_ok = |m: &Self| {
            let k = m.ram.ri16(s0 + 4);
            k == 6 || k == 2
        };
        match self.ram.ri16(s0) as i32 {
            0 => {
                if kind_ok(self) {
                    let v = self.f_1db938(s2, s3, 1, 0);
                    self.ram.w16(s0 + 2, v as u16);
                    if v as u16 != 0 {
                        let v = self.f_1db938(s2, s3, 2, 0);
                        if (v as i32) > 0 {
                            self.ram.w16(s0 + 2, v as u16);
                        }
                        let next = match self.ram.ri16(s0 + 2) {
                            4 => 0x28,
                            7 => 0x46,
                            _ => 0x63,
                        };
                        self.ram.w16(s0, next);
                    }
                }
            }
            st @ (0x28 | 0x29 | 0x2a) => {
                let mut st = st;
                if st == 0x28 {
                    if self.f_1db938(s2, s3, 2, 0) == 0 {
                        self.ram.w16(s0, 0x63);
                        st = 0;
                    } else {
                        let n = self.ram.r16(s0).wrapping_add(1);
                        self.ram.w16(s0, n);
                        st = 0x29;
                    }
                }
                if st == 0x29 {
                    if self.f_1db6f8(s2, s3, u32::MAX, 0) == 0 {
                        self.ram.w16(s0, 0x63);
                    }
                    if self.f_1dbbe0(s2, s3, s0 + 0x22) != 0 {
                        let n = self.ram.r16(s0).wrapping_add(1);
                        self.ram.w16(s0, n);
                    }
                }
                if st != 0 && self.f_1db558(s2, s3) != 5 {
                    self.ram.w16(s0, 0x63);
                }
            }
            0x46 => {
                if self.f_1db6f8(s2, s3, u32::MAX, 0) == 0 {
                    self.ram.w16(s0, 0x63);
                }
                if self.f_1dbbe0(s2, s3, s0 + 0x22) != 0 {
                    let n = self.ram.r16(s0).wrapping_add(1);
                    self.ram.w16(s0, n);
                }
            }
            0x47 => {
                if self.f_1db558(s2, s3) != 5 {
                    self.ram.w16(s0, 0x63);
                }
            }
            0x4c => {
                if self.f_1dbe80(s2, s3) == 1 {
                    let n = self.ram.r16(s0).wrapping_add(1);
                    self.ram.w16(s0, n);
                }
            }
            0x4d => {
                if self.f_1db670(s2, s3) == 1 {
                    let n = self.ram.r16(s0).wrapping_sub(1);
                    self.ram.w16(s0, n);
                }
                if self.f_1db670(s2, s3) == 0 {
                    self.ram.w16(s0, 0x63);
                }
            }
            _ => {
                if kind_ok(self) && self.f_1db4d8(s2, s3, 0x0020_e500) != 0 && self.ram.r8(0x0020_e500) == 0 {
                    let b = ((self.ram.r8(0x0020_e502) as u32) << 8) | self.ram.r8(0x0020_e503) as u32;
                    self.ram.w16(s0 + 0xa, !b as u16);
                    let s1 = (self.ram.r8(0x0020_e501) >> 4) as u32;
                    if s1 != 0 {
                        if self.f_1db6f8(s2, s3, u32::MAX, 0) != 0 {
                            self.f_1dbb28(s2, s3, s0 + 0x1c);
                        }
                        if s1 == 5 || s1 == 7 {
                            for (src, dst) in [(0x0020_e506u32, 0x14u32), (0x0020_e507, 0x16), (0x0020_e504, 0x18), (0x0020_e505, 0x1a)] {
                                let v = self.ram.r8(src) as u32;
                                let s = if v >= 0xc1 {
                                    (v - 0xc0) << 1
                                } else if v < 0x40 {
                                    v.wrapping_sub(0x40) << 1
                                } else {
                                    0
                                };
                                self.ram.w16(s0 + dst, s as u16);
                            }
                            for k in 0..0xcu32 {
                                let v = self.ram.r8(0x0020_e508 + k);
                                self.ram.w8(s0 + 0x28 + k, v);
                            }
                        }
                        let v0 = self.ram.ri16(s0 + 6) as i32 as u32;
                        if v0 != 0 && s1 != v0 {
                            self.ram.w16(s0 + 6, 0);
                            self.ram.w16(s0, 0);
                        }
                        self.ram.w16(s0 + 6, s1 as u16);
                        if self.ram.ri16(s0 + 0x34) == 0 {
                            self.ram.w8(s0 + 0x1c, 0);
                        } else {
                            let n = self.ram.r16(s0 + 0x34).wrapping_sub(1);
                            self.ram.w16(s0 + 0x34, n);
                        }
                        if self.ram.ri16(s0 + 0x36) == 0 {
                            self.ram.w8(s0 + 0x1d, 0);
                        } else {
                            let n = self.ram.r16(s0 + 0x36).wrapping_sub(1);
                            self.ram.w16(s0 + 0x36, n);
                        }
                        return;
                    }
                }
            }
        }
        self.snd_pad_clear(s0);
    }

    /// 0x11f140: the four pads read: for each record (0x1f4c30 + 0x40 * port, used when +0 >= 0) the buttons
    /// before (+8), 0x11eb58, the buttons pressed now (+0xc), released (+0xe), the repeat (+0x10, after 0x10
    /// frames held every 2) and its timer (+0x12); all pads' buttons or-ed and sticks summed into 0x1f4d3a..
    /// 0x1f4d4a: the buttons held (0x1f4d3a).
    pub(crate) fn f_11f140(&mut self) -> u32 {
        let s2 = 0x001f_4d30u32;
        for o in [0x10, 0xe, 0xc, 0xa, 0x1a, 0x18, 0x16, 0x14] {
            self.ram.w16(s2 + o, 0);
        }
        for i in 0..4u32 {
            let s1 = 0x001f_4c30 + (i << 6);
            if self.ram.ri16(s1) < 0 {
                continue;
            }
            let old = self.ram.r16(s1 + 0xa);
            self.ram.w16(s1 + 8, old);
            self.f_11eb58(i, 0, s1);
            let now = self.ram.r16(s1 + 0xa);
            let ch = now ^ old;
            self.ram.w16(s1 + 0xc, now & ch);
            self.ram.w16(s1 + 0x10, now & ch);
            self.ram.w16(s1 + 0xe, old & ch);
            let v1 = self.ram.r16(s1 + 0xa);
            if v1 == 0 || v1 != self.ram.r16(s1 + 8) {
                self.ram.w16(s1 + 0x12, 0x10);
            } else {
                let n = self.ram.r16(s1 + 0x12).wrapping_sub(1);
                self.ram.w16(s1 + 0x12, n);
                if n == 0 {
                    let b = self.ram.r16(s1 + 0xa);
                    self.ram.w16(s1 + 0x10, b);
                    self.ram.w16(s1 + 0x12, 2);
                }
            }
            for o in [0xa, 0xc, 0xe, 0x10] {
                let v = self.ram.r16(s2 + o) | self.ram.r16(s1 + o);
                self.ram.w16(s2 + o, v);
            }
            for o in [0x14, 0x16, 0x18, 0x1a] {
                let v = self.ram.r16(s2 + o).wrapping_add(self.ram.r16(s1 + o));
                self.ram.w16(s2 + o, v);
            }
        }
        self.ram.r16(0x001f_4d3a) as u32
    }

    /// 0x11f4ac: the pads' vibration mode `a0` (signed): 1 vibration on (byte 0x20c474 = 1); 0 off (the byte 0)
    /// and every pad's two actuators stopped (pad blocks of 0x40 at 0x1f4c30: +0x34 / +0x36 the levels, +0x1c /
    /// +0x1d the times); 2 the actuators stopped only; 3 the test's (levels 0x1e, times 1 / 0x40, vibration on).
    pub(crate) fn f_11f4ac(&mut self, a0: u32) {
        let mode = a0 as i32;
        for k in 0..4u32 {
            let p = 0x1f4c30 + (k << 6);
            match mode {
                1 => self.ram.w8(0x20c474, 1),
                0 | 2 => {
                    if mode == 0 {
                        self.ram.w8(0x20c474, 0);
                    }
                    self.ram.w16(p + 0x34, 0);
                    self.ram.w8(p + 0x1c, 0);
                    self.ram.w16(p + 0x36, 0);
                    self.ram.w8(p + 0x1d, 0);
                }
                3 => {
                    self.ram.w16(p + 0x34, 0x1e);
                    self.ram.w8(p + 0x1c, 1);
                    self.ram.w16(p + 0x36, 0x1e);
                    self.ram.w8(p + 0x1d, 0x40);
                    self.ram.w8(0x20c474, 1);
                }
                _ => {}
            }
        }
    }

    /// A stack frame of `n` bytes (a multiple of 16) on the stack buffers near the top of RAM (as `b13b`'s): its
    /// address. For the game's stack locals passed by address.
    pub(crate) fn libc_frame_enter(&mut self, n: u32) -> u32 {
        let mut sp = self.ram.r32(0x01ff_fff0);
        if sp == 0 {
            sp = 0x01ff_f000;
        }
        sp = (sp - n) & !0xf;
        self.ram.w32(0x01ff_fff0, sp);
        sp
    }

    /// The stack frame at `sp` of `n` bytes given back.
    pub(crate) fn libc_frame_leave(&mut self, sp: u32, n: u32) {
        self.ram.w32(0x01ff_fff0, sp + n);
    }

    /// 0x123618: a block of a1 bytes (rounded up to 16) from the pool a0 at a 64-byte boundary: when the first one
    /// (0x123544) is not, it is given back and the block before it grown (0x123788) by the misalignment so that a
    /// second try lands on one. Its data (the program returns that try's result).
    pub(crate) fn f_123618(&mut self, a0: u32, a1: u32) -> u32 {
        let s2 = a1.wrapping_add(0xf) & 0xffff_fff0;
        let v = self.f_123544(a0, s2);
        let s3 = v & 0x3f;
        if s3 == 0 {
            return v;
        }
        let s0 = self.ram.r32(v.wrapping_sub(0xc));
        self.f_123424(a0, v);
        let a2 = self.ram.r32(s0 + 8).wrapping_sub(s3.wrapping_sub(0x30));
        self.f_123788(a0, s0 + 0x10, a2);
        self.f_123544(a0, s2)
    }

    /// 0x123b00: the memory pool `a0`'s block ring checked (from the head at `a0` + 4, each block +0 the next,
    /// +4 the previous, +8 its size, +0xc its flag): the count of blocks in use (flag 1). A flag other than 0 / 1,
    /// a block whose size does not reach the next one, or a next block not linking back are printed (debug
    /// printf); the illegal flag's breakpoint (`break 1`) is dropped.
    pub(crate) fn f_123b00(&mut self, a0: u32) -> u32 {
        let head = a0.wrapping_add(4);
        let mut n = 0u32;
        let mut b = head;
        loop {
            let flag = self.ram.r32(b + 0xc);
            if flag != 0 {
                if flag == 1 {
                    n = n.wrapping_add(1);
                } else {
                    self.f_1ebbd8(0x1fd680);
                }
            }
            let next = self.ram.r32(b);
            if b != head && next != head && b.wrapping_add(self.ram.r32(b + 8)) != next {
                self.f_1ebbd8(0x1fd6a0);
            }
            let next = self.ram.r32(b);
            if self.ram.r32(next + 4) != b {
                self.f_1ebbd8(0x1fd6d8);
            }
            b = self.ram.r32(b);
            if b == head {
                return n;
            }
        }
    }

    /// 0x124cf4: the task with the data `a0` updated once (its update function at `a0` - 8 called with message 0,
    /// when it has one).
    pub(crate) fn f_124cf4(&mut self, a0: u32) {
        if self.ram.r32(a0.wrapping_sub(8)) != 0 {
            self.task_update(a0, 0);
        }
    }

    /// 0x1252a8: the count of tasks in use in the task ring at 0x1f4e90 (0x1252c8).
    pub(crate) fn f_1252a8(&mut self) -> u32 {
        self.f_1252c8(0x1f4e90)
    }

    /// 0x1252c8: the count of the ring `a0`'s nodes (+0 the next) whose +8 word is not 0.
    pub(crate) fn f_1252c8(&mut self, a0: u32) -> u32 {
        let mut n = 0u32;
        let mut p = self.ram.r32(a0);
        while p != a0 {
            let used = self.ram.r32(p + 8);
            p = self.ram.r32(p);
            if used != 0 {
                n = n.wrapping_add(1);
            }
        }
        n
    }

    /// 0x12531c: the count of the nodes following `a0` (by +0) whose +8 word is not 0, up to the first that is 0
    /// (a priority list's used run).
    pub(crate) fn f_12531c(&mut self, a0: u32) -> u32 {
        let mut n = 0u32;
        let mut p = a0;
        loop {
            p = self.ram.r32(p);
            if self.ram.r32(p + 8) == 0 {
                return n;
            }
            n = n.wrapping_add(1);
        }
    }

    /// 0x12a2b4: a stage table entry (12 bytes) cleared: its flags word and its four halfwords.
    pub(crate) fn f_12a2b4(&mut self, a0: u32) {
        self.ram.w32(a0, 0);
        self.ram.w16(a0 + 4, 0);
        self.ram.w16(a0 + 6, 0);
        self.ram.w16(a0 + 8, 0);
        self.ram.w16(a0 + 0xa, 0);
    }

    /// 0x12a2cc: the stage table (12-byte entries at 0x1f52d4: +0 flags, +4 the stage, +6 the music, +8 the
    /// gauge level) built for the entry count at 0x1f52b6: the stage list (0x1f5150, 7), a second list (0x1f5160,
    /// 8) and the music list (0x1f5170, 11) shuffled (0x12a218); entries 0..n-2 take the shuffled stages (stage 8
    /// for the one before the last) and music, gauge levels from the difficulty's row (0x1f5188 + 0x20 *
    /// 0x1f4bb4) times 16; the first entry gets flag 1, entry n-1 flags 6 (only 2 in game mode 5) with stage 9 and
    /// music 9, entry n flags 0x46 with stage 9 and music 0xe.
    pub(crate) fn f_12a2cc(&mut self) {
        let bm = 0x1f5288u32;
        self.f_12a218(0x1f5150, 7);
        self.f_12a218(0x1f5160, 8);
        self.f_12a218(0x1f5170, 0xb);
        let n = |m: &Self| m.ram.ri16(bm + 0x2e) as i32;
        let level = |m: &Self, i: i32| -> u16 {
            let row = (m.ram.ri16(0x1f4bb4) as i32) << 5;
            let at = ((i << 1).wrapping_add(row) as u32).wrapping_add(0x1f5188);
            ((m.ram.ri16(at) as i32) << 4) as u16
        };
        let ent = |i: i32| (i.wrapping_mul(0xc) as u32).wrapping_add(bm);
        let mut i = 0i32;
        if n(self) - 1 > 0 {
            loop {
                let e = ent(i);
                if i == n(self) - 2 {
                    self.ram.w16(e + 0x50, 8);
                } else {
                    let v = self.ram.r16(((i << 1) as u32).wrapping_add(0x1f5150));
                    self.ram.w16(e + 0x50, v);
                }
                let v = self.ram.r16(((i << 1) as u32).wrapping_add(0x1f5170));
                self.ram.w16(e + 0x52, v);
                let l = level(self, i);
                self.ram.w16(e + 0x54, l);
                i += 1;
                if i >= n(self) - 1 {
                    break;
                }
            }
        }
        self.ram.w32(bm + 0x4c, self.ram.r32(bm + 0x4c) | 1);
        let e = ent(n(self) - 1);
        self.ram.w32(e + 0x4c, self.ram.r32(e + 0x4c) | 6);
        self.ram.w16(ent(n(self) - 1) + 0x50, 9);
        self.ram.w16(ent(n(self) - 1) + 0x52, 9);
        let k = n(self) - 1;
        let l = level(self, k);
        self.ram.w16(ent(k) + 0x54, l);
        if self.ram.ri16(bm + 0xc) == 5 {
            let e = ent(n(self) - 1);
            self.ram.w32(e + 0x4c, self.ram.r32(e + 0x4c) & 0xffff_fffb);
        }
        let e = ent(n(self));
        self.ram.w32(e + 0x4c, self.ram.r32(e + 0x4c) | 0x46);
        self.ram.w16(ent(n(self)) + 0x50, 9);
        self.ram.w16(ent(n(self)) + 0x52, 0xe);
        let k = n(self);
        let l = level(self, k);
        self.ram.w16(ent(k) + 0x54, l);
    }

    /// 0x12a894: the stage's gauge level (0x1f52be) taken from the current stage table entry's +8 (0x1f52d0).
    pub(crate) fn f_12a894(&mut self, a0: u32, a1: u32) {
        let e = self.ram.r32(0x1f52d0);
        let v = self.ram.r16(e + 8);
        self.ram.w16(0x1f52be, v);
    }

    /// 0x12aa48: the match settings `a0` (an options block: +0x30 the difficulty, +0x32 the rounds, +0x34 the
    /// time, +0x36 .. +0x3a, +0x3c.. the four players' handicap indexes) applied to the battle manager: rounds
    /// to win / time / +0x3e / +0x40 / +0x42 copied, each player record's +0x1c from the table at 0x1f5d20, the
    /// computer's strength (0x1f52b4 and every record's +0x2c) by the difficulty (0x7d down to 0x50 for 0..7; any
    /// other keeps `a1`, the caller's register the program passes through), then the sound flags 0x24 cleared
    /// (0x1c50e0) and set again by +0x36 (0: 0x24, 1: 0x20, 2: 4).
    pub(crate) fn f_12aa48(&mut self, a0: u32, a1: u32) {
        let bm = 0x1f5288u32;
        self.ram.w16(bm + 0x3c, self.ram.r16(a0 + 0x34));
        self.ram.w16(bm + 0x3a, self.ram.r16(a0 + 0x32));
        self.ram.w16(bm + 0x3e, self.ram.r16(a0 + 0x36));
        self.ram.w16(bm + 0x40, self.ram.r16(a0 + 0x38));
        self.ram.w16(bm + 0x42, self.ram.r16(a0 + 0x3a));
        for (k, off) in [(0x3cu32, 0x128u32), (0x3e, 0x180), (0x40, 0x1d8), (0x42, 0x230)] {
            let i = self.ram.ri16(a0 + k) as i32;
            let v = self.ram.r32(((i << 2) as u32).wrapping_add(0x1f5d20));
            self.ram.w32(bm + off, v);
        }
        let d = self.ram.ri16(a0 + 0x30) as i32 as u32;
        let s = match d {
            0 => 0x7d,
            1 => 0x73,
            2 => 0x69,
            3 => 0x64,
            4 => 0x5f,
            5 => 0x5a,
            6 => 0x55,
            7 => 0x50,
            _ => a1,
        } as u16;
        for off in [0x2cu32, 0x138, 0x190, 0x1e8, 0x240] {
            self.ram.w16(bm + off, s);
        }
        self.f_1c50e0(0x24);
        match self.ram.ri16(a0 + 0x36) {
            0 => self.f_1c50d0(0x24),
            1 => self.f_1c50d0(0x20),
            2 => self.f_1c50d0(4),
            _ => {}
        }
    }

    /// 0x12abd8: the saved match `a0` (a replay / continue block) applied: the gauge level (+0x1a), the two
    /// players' handicaps (+0x14 / +0x16 through 0x1f5d20) and strengths (+0x20 / +0x28).
    pub(crate) fn f_12abd8(&mut self, a0: u32) {
        let bm = 0x1f5288u32;
        self.ram.w16(bm + 0x36, self.ram.r16(a0 + 0x1a));
        let i = self.ram.ri16(a0 + 0x14) as i32;
        let v = self.ram.r32(((i << 2) as u32).wrapping_add(0x1f5d20));
        self.ram.w32(bm + 0x128, v);
        let i = self.ram.ri16(a0 + 0x16) as i32;
        let v = self.ram.r32(((i << 2) as u32).wrapping_add(0x1f5d20));
        self.ram.w32(bm + 0x180, v);
        self.ram.w16(bm + 0x138, self.ram.r16(a0 + 0x20));
        self.ram.w16(bm + 0x190, self.ram.r16(a0 + 0x28));
    }

    /// 0x12ac2c: the battle manager (0x1f5288) reset: its words and halfwords cleared, the defaults (+0x24 0x10,
    /// +0x26 7, +0x2a 1, +0x2c 0x4b strength, +0x2e 9 stage entries, +0x38 4 players), the 16 stage table entries
    /// (0x12a2b4) and the 4 player records (0x12e7e8) cleared, the fighter slots and +0x280.. cleared.
    pub(crate) fn f_12ac2c(&mut self, a0: u32) {
        let bm = 0x1f5288u32;
        self.ram.w32(bm, 0);
        for off in [8u32, 0xa, 0xc, 0xe, 0x10] {
            self.ram.w16(bm + off, 0);
        }
        for off in [0x14u32, 0x18, 0x1c, 0x20] {
            self.ram.w32(bm + off, 0);
        }
        self.ram.w16(bm + 0x24, 0x10);
        self.ram.w16(bm + 0x26, 7);
        self.ram.w16(bm + 0x28, 0);
        self.ram.w16(bm + 0x2a, 1);
        self.ram.w16(bm + 0x2c, 0x4b);
        self.ram.w16(bm + 0x2e, 9);
        self.ram.w16(bm + 0x34, 0);
        self.ram.w16(bm + 0x30, 0);
        self.ram.w16(bm + 0x32, 0);
        self.ram.w16(bm + 0x36, 0);
        self.ram.w16(bm + 0x38, 4);
        self.ram.w32(bm + 0x44, 0);
        self.ram.w32(bm + 0x48, 0);
        for k in 0..0x10u32 {
            self.f_12a2b4(bm + 0x4c + k * 0xc);
        }
        for k in 0..4u32 {
            self.f_12e7e8(bm + 0x10c + k * 0x58, k);
        }
        self.ram.w32(bm + 0x26c, 0);
        for k in 0..4u32 {
            self.ram.w32(bm + 0x270 + k * 4, 0);
        }
        for off in [0x280u32, 0x284, 0x288, 0x28c, 0x290, 0x294] {
            self.ram.w32(bm + off, 0);
        }
    }

    /// 0x12ad84: a match set up: the options' settings (0x12aa48 with the options at 0x1f4bb0; `a1` the caller's
    /// register it passes through), the saved match's (0x1f4b70) in screen mode 9, one round to win in game mode 5,
    /// the counters cleared, the players' records reset for a match (0x12e884), the fighter slots cleared, the
    /// stage table built (0x12a2cc) and its entry chosen (0x12a538), the gauge level from it, +0x290 / +0x294
    /// from the option flags at 0x1f4bd4 (bits 0 / 1).
    pub(crate) fn f_12ad84(&mut self, a0: u32, a1: u32) {
        let bm = 0x1f5288u32;
        self.f_12aa48(0x1f4bb0, a1);
        if self.ram.r8(0x1f4218) == 9 {
            self.f_12abd8(0x1f4b70);
        }
        if self.ram.ri16(bm + 0xc) == 5 {
            self.ram.w16(bm + 0x3a, 1);
        }
        self.ram.w16(bm + 0x34, 0);
        self.ram.w16(bm + 0x30, 0);
        self.ram.w16(bm + 0x32, 0);
        self.ram.w16(bm + 0x36, 0);
        self.ram.w32(bm + 0x44, 0);
        self.ram.w32(bm + 0x48, 0);
        self.ram.w32(bm + 0x26c, 0);
        let mut k = 0i32;
        while k < self.ram.ri16(bm + 0x38) as i32 {
            self.f_12e884(bm + 0x10c + (k as u32) * 0x58);
            k += 1;
        }
        for k in 0..4u32 {
            self.ram.w32(bm + 0x270 + k * 4, 0);
        }
        self.f_12a2cc();
        let _ = a0;
        self.f_12a538();
        self.f_12a894(0, 0);
        for off in [0x280u32, 0x284, 0x288, 0x28c] {
            self.ram.w32(bm + off, 0);
        }
        if self.ram.r32(0x1f4bd4) & 1 != 0 {
            self.ram.w32(bm + 0x290, 1);
        }
        if self.ram.r32(0x1f4bd4) & 2 != 0 {
            self.ram.w32(bm + 0x294, 1);
        }
    }

    /// 0x12aedc: a round's fighters made: the round intro (0x12fc74); each playing record (state 2) gets its
    /// costume (+0xa, at least 1) and its fighter (0x136ad4 with `a0`; the second's colour +0xc changed when both
    /// pick the same character and colour) and its round counters (0x12e8b0); the computer's colour picked (game
    /// mode 4: 0x1f52b0; else by who plays, 2 at random one time in eight; flipped when it equals the last
    /// player's); each side not played by a record gets the computer's fighter (0x136b78: character 0x1f52ae,
    /// stage word +0x24 (0x11 in mode 4), handicap through 0x1f5d20[+0x2a], strength +0x2c); in game mode 4 both
    /// fighters get flag 2 at +0x124.
    pub(crate) fn f_12aedc(&mut self, a0: u32) {
        let bm = 0x1f5288u32;
        let mut chr: i32 = -1;
        let mut col: i32 = -1;
        let mut cpu: i32;
        let mut stage = self.ram.ri16(bm + 0x24) as i32;
        if self.ram.ri16(bm + 0xc) == 4 {
            stage = 0x11;
        }
        self.f_12fc74();
        if self.ram.ri16(bm + 0x112) == 2 {
            if self.ram.ri16(bm + 0x116) == 0 {
                let v = self.ram.r16(bm + 0x116).wrapping_add(1);
                self.ram.w16(bm + 0x116, v);
            }
            self.f_136ad4(bm + 0x10c, a0);
            chr = self.ram.ri16(bm + 0x116) as i32;
            col = self.ram.ri16(bm + 0x118) as i32;
            self.f_12e8b0(bm + 0x10c);
        }
        if self.ram.ri16(bm + 0x16a) == 2 {
            if self.ram.ri16(bm + 0x16e) == 0 {
                let v = self.ram.r16(bm + 0x16e).wrapping_add(1);
                self.ram.w16(bm + 0x16e, v);
            }
            if chr == self.ram.ri16(bm + 0x16e) as i32 && col == self.ram.ri16(bm + 0x170) as i32 {
                if col != 0 {
                    self.ram.w16(bm + 0x170, 0);
                } else {
                    let v = self.ram.r16(bm + 0x170).wrapping_add(1);
                    self.ram.w16(bm + 0x170, v);
                }
            }
            self.f_136ad4(bm + 0x164, a0);
            chr = self.ram.ri16(bm + 0x16e) as i32;
            col = self.ram.ri16(bm + 0x170) as i32;
            self.f_12e8b0(bm + 0x164);
        }
        if self.ram.ri16(bm + 0xc) == 4 {
            cpu = self.ram.ri16(bm + 0x28) as i32;
        } else {
            cpu = -1;
            if self.ram.ri16(bm + 0x112) != 2 {
                cpu = 1;
            }
            if self.ram.ri16(bm + 0x16a) != 2 {
                cpu = 0;
            }
            let r = self.f_1ebc38();
            if ((r as i32) >> 16) & 7 == 7 {
                cpu = 2;
            }
        }
        let cpu_chr = self.ram.ri16(bm + 0x26) as i32;
        if chr == cpu_chr && col == cpu {
            cpu = if cpu == 0 { 1 } else { 0 };
        }
        if self.ram.ri16(bm + 0xc) == 4 {
            self.ram.w16(bm + 0x28, cpu as u16);
        }
        for (side, rec) in [(0u32, 0x112u32), (1, 0x16a)] {
            if self.ram.ri16(bm + rec) != 2 {
                let i = self.ram.ri16(bm + 0x2a) as i32;
                let hc = self.ram.r32(((i << 2) as u32).wrapping_add(0x1f5d20));
                let st = self.ram.ri16(bm + 0x2c) as i32 as u32;
                self.f_136b78(side, stage as u32, cpu_chr as u32, cpu as u32, hc, st, 0);
            }
        }
        if self.ram.ri16(bm + 0xc) == 4 {
            for off in [0x270u32, 0x274] {
                let f = self.ram.r32(bm + off);
                self.ram.w32(f + 0x124, self.ram.r32(f + 0x124) | 2);
            }
        }
    }

    /// 0x12b168: the playing record (the first's +6 not 0, else the second's when its +6 is not 0) entered in the
    /// ranking of kind `a0` (0x12e00c): when it ranks, the name entry task (0x1b55a4, priority 0x1d, 0x1dc bytes:
    /// +0x10 the kind, +8 -1, +0x1c the record) is made; when it does not and `a0` is 0, its rank in table 1 is
    /// entered with the options' name (0x1f4bb0, or the default at 0x20c548 when that is empty) (0x12e1c0). Gives
    /// the rank (-1 none). (When neither record's +6 is set the program uses its caller's s1; the second record
    /// is taken here.)
    pub(crate) fn f_12b168(&mut self, a0: u32) -> u32 {
        let bm = 0x1f5288u32;
        let rec = if self.ram.ri16(bm + 0x112) != 0 { bm + 0x10c } else { bm + 0x164 };
        let rank = self.f_12e00c(rec, a0);
        if (rank as i32) >= 0 {
            let t = self.f_1248ac(0x1d, 0x1b55a4, 0x1dc);
            self.ram.w32(t, 0);
            self.ram.w32(t + 0x10, a0);
            self.ram.w32(t + 8, 0xffff_ffff);
            self.ram.w32(t + 0x1c, rec);
            return rank;
        }
        if a0 != 0 {
            return rank;
        }
        let r1 = self.f_12e00c(rec, 1);
        if self.ram.r8(0x1f4bb0) == 0 {
            if (r1 as i32) >= 0 {
                self.f_12e1c0(r1, rec, 0x20c548, 1);
                return rank;
            }
        } else if (r1 as i32) >= 0 {
            self.f_12e1c0(r1, rec, 0x1f4bb0, 1);
        }
        rank
    }

    /// 0x12b41c: a task (0x1b0410, priority 0x1e, 0x58 bytes: +0 0, +4 -1, +8 `a0`) started: the task (v0 left
    /// from 0x1248ac).
    pub(crate) fn f_12b41c(&mut self, a0: u32) -> u32 {
        let t = self.f_1248ac(0x1e, 0x1b0410, 0x58);
        self.ram.w32(t, 0);
        self.ram.w32(t + 4, 0xffff_ffff);
        self.ram.w32(t + 8, a0);
        t
    }

    /// 0x12b460: the ending's fight set up (flow sub-state +0xe 5, +0x28c 3, the gauge full): a random stage
    /// entry number (1..9) into +0x30 after the round intro (0x12fc74), both fighters the computer's (0x136b78
    /// with stage word 0x10, the playing record's costume (+0xa), colours 0 / 1, strength 0x4b) flagged 2 at
    /// +0x124. (When neither record's +6 is set the program uses its caller's s0; the second record is taken.)
    pub(crate) fn f_12b460(&mut self) {
        let bm = 0x1f5288u32;
        let rec = if self.ram.ri16(bm + 0x112) != 0 { bm + 0x10c } else { bm + 0x164 };
        self.ram.w16(bm + 0xe, 5);
        self.ram.w32(bm + 0x28c, 3);
        self.ram.w16(bm + 0x36, 0xff);
        let r = self.f_1ebc38();
        let v = ((r & 0x7fff) * 9) as i32;
        let v = if v > -1 { v } else { v + 0x7fff };
        let n = (v >> 15) + 1;
        let chr = self.ram.ri16(rec + 0xa) as i32 as u32;
        self.f_12fc74();
        self.ram.w16(bm + 0x30, n as u16);
        self.f_136b78(0, 0x10, chr, 0, 0, 0x4b, 0);
        self.f_136b78(1, 0x10, chr, 1, 0, 0x4b, 0);
        for off in [0x270u32, 0x274] {
            let f = self.ram.r32(bm + off);
            self.ram.w32(f + 0x124, self.ram.r32(f + 0x124) | 2);
        }
    }

    /// 0x12b568: the ending started once (+0x28c set to 1; nothing when already set): only in game mode 2, before
    /// any continue (+0x32), not with two players (0x12be24 gives 2) and when the playing record (+6 == 2) has
    /// fewer than 2 losses (+0x10): sub-state 3 and the ending script ("isshiki_ending", priority 0x18) with its
    /// +0x68 -1, +0x6c the record's costume - 1, +0x70.. 0. Gives 1 when started. (When no record plays the
    /// program uses its caller's s1; the second record is taken.)
    pub(crate) fn f_12b568(&mut self) -> u32 {
        let bm = 0x1f5288u32;
        let rec = if self.ram.ri16(bm + 0x112) == 2 { bm + 0x10c } else { bm + 0x164 };
        if self.ram.r32(bm + 0x28c) != 0 {
            return 0;
        }
        self.ram.w32(bm + 0x28c, 1);
        if self.ram.ri16(bm + 0xc) != 2 {
            return 0;
        }
        if self.ram.ri16(bm + 0x32) != 0 {
            return 0;
        }
        if self.f_12be24(0) == 2 {
            return 0;
        }
        if self.ram.ri16(rec + 0x10) >= 2 {
            return 0;
        }
        self.ram.w16(bm + 0xe, 3);
        let t = self.f_149ce0(0x1fdae8, 0x18, 0);
        if t != 0 {
            let d = self.ram.r32(t + 0x18);
            self.ram.w32(d + 0x68, 0xffff_ffff);
            let c = (self.ram.ri16(rec + 0xa) as i32).wrapping_sub(1);
            let d = self.ram.r32(t + 0x18);
            self.ram.w32(d + 0x6c, c as u32);
            for off in [0x70u32, 0x74, 0x78] {
                let d = self.ram.r32(t + 0x18);
                self.ram.w32(d + off, 0);
            }
        }
        1
    }

    /// 0x12b668: the ending script ("isshiki_ending", priority 0x18) started for the playing record (+0x68 its
    /// costume - 1, +0x6c.. 0), sub-state 5, +0x28c 1. (When neither record's +6 is set the program uses its
    /// caller's s0; the second record is taken.)
    pub(crate) fn f_12b668(&mut self) {
        let bm = 0x1f5288u32;
        let rec = if self.ram.ri16(bm + 0x112) != 0 { bm + 0x10c } else { bm + 0x164 };
        self.ram.w16(bm + 0xe, 5);
        self.ram.w32(bm + 0x28c, 1);
        let t = self.f_149ce0(0x1fdae8, 0x18, 0);
        if t != 0 {
            let c = (self.ram.ri16(rec + 0xa) as i32).wrapping_sub(1);
            let d = self.ram.r32(t + 0x18);
            self.ram.w32(d + 0x68, c as u32);
            for off in [0x6cu32, 0x70, 0x74, 0x78] {
                let d = self.ram.r32(t + 0x18);
                self.ram.w32(d + off, 0);
            }
        }
    }

    /// 0x12b704: the ending movie's fight: sub-state 7, +0x28c 2, the movie "cdrom0:\STR\END.PSS" played
    /// (0x1c9d8c), 0x1ae7f0, then the ending fight set up (0x12b460).
    pub(crate) fn f_12b704(&mut self, a0: u32) {
        let bm = 0x1f5288u32;
        self.ram.w16(bm + 0xe, 7);
        self.ram.w32(bm + 0x28c, 2);
        self.f_1c9d8c(0x1fdb00, 0, 2);
        self.f_1ae7f0();
        let _ = a0;
        self.f_12b460();
    }

    /// 0x12b764: the ending: in game mode 5 its fight (0x12b460), else its script (0x12b668).
    pub(crate) fn f_12b764(&mut self) {
        if self.ram.ri16(0x1f5288 + 0xc) == 5 {
            self.f_12b460();
        } else {
            self.f_12b668();
        }
    }

    /// 0x12b7b8: a player joined (`a1` the flow word): by the flow state: 0 the match set up (0x12ad84), the word
    /// kept, the fade byte 0x1f421a at least 0xf0, screen mode 6 and state 6; 1 screen request 3 and the word
    /// kept; 3 (when the word has 0xc) request 2, word 2 and state 4; 6 (when the word has 0xc) request 2;
    /// +0x18 cleared in each of these.
    pub(crate) fn f_12b7b8(&mut self, a0: u32, a1: u32) {
        let bm = 0x1f5288u32;
        let _ = a0;
        match self.ram.ri16(bm + 0xa) {
            0 => {
                self.f_12ad84(0, a1);
                self.ram.w32(bm, a1);
                if self.ram.r8(0x1f421a) < 0xf0 {
                    self.ram.w8(0x1f421a, 0xf0);
                }
                self.ram.w8(0x1f4218, 6);
                self.ram.w16(bm + 0xa, 6);
                self.ram.w32(bm + 0x18, 0);
            }
            1 => {
                self.f_12fcb4(3);
                self.ram.w32(bm, a1);
                self.ram.w32(bm + 0x18, 0);
            }
            3 => {
                if self.ram.r32(bm) & 0xc == 0 {
                    return;
                }
                self.f_12fcb4(2);
                self.ram.w32(bm, 2);
                self.ram.w16(bm + 0xa, 4);
                self.ram.w32(bm + 0x18, 0);
            }
            6 => {
                if self.ram.r32(bm) & 0xc == 0 {
                    return;
                }
                self.f_12fcb4(2);
                self.ram.w32(bm + 0x18, 0);
            }
            _ => {}
        }
    }

    /// 0x12b8ac: back to the select screen (flow state 6, for states 0..7): the flow word `a0` | 1, +0x18 and
    /// +0x28c cleared; when two tasks run (0x1252a8 gives 2) the select script ("isshiki_select", priority 3) is
    /// started with +0x68 = `a1`.
    pub(crate) fn f_12b8ac(&mut self, a0: u32, a1: u32) {
        let bm = 0x1f5288u32;
        let st = self.ram.ri16(bm + 0xa);
        if st >= 8 || st < 0 {
            return;
        }
        self.ram.w32(bm, a0 | 1);
        self.ram.w16(bm + 0xa, 6);
        self.ram.w32(bm + 0x18, 0);
        self.ram.w32(bm + 0x28c, 0);
        if self.f_1252a8() != 2 {
            return;
        }
        let t = self.f_149ce0(0x1fdb18, 3, 0);
        if t != 0 {
            let d = self.ram.r32(t + 0x18);
            self.ram.w32(d + 0x68, a1);
        }
    }

    /// 0x12b964: the fight flow (state 3) entered: from state 1 with the flow word `a0`; from state 0 or 2..7 with
    /// `a0` | 1 and the round's fighters made (0x12aedc); +0x18 cleared.
    pub(crate) fn f_12b964(&mut self, a0: u32) {
        let bm = 0x1f5288u32;
        let st = self.ram.ri16(bm + 0xa);
        if st == 1 {
            self.ram.w32(bm, a0);
            self.ram.w16(bm + 0xa, 3);
            self.ram.w32(bm + 0x18, 0);
            return;
        }
        if st < 2 {
            if st != 0 {
                return;
            }
        } else if st >= 8 {
            return;
        }
        self.ram.w32(bm, a0 | 1);
        self.ram.w16(bm + 0xa, 3);
        self.ram.w32(bm + 0x18, 0);
        self.f_12aedc(0);
    }

    /// 0x12bb34: the next stage (states 3..7): while the flow is not marked finished (0x12bdbc) the next table
    /// entry (0x12a538) and the fight again (0x12b964 with `a0`), giving 0; else the flow word 1, state 7, then
    /// the flow ended (0x12bbf0) when nobody plays (0x12be24 gives 0) or the ending (0x12b764), giving 1.
    pub(crate) fn f_12bb34(&mut self, a0: u32) -> u32 {
        let bm = 0x1f5288u32;
        let st = self.ram.ri16(bm + 0xa);
        if st < 0 || st < 3 || st >= 8 {
            return 0;
        }
        if self.f_12bdbc(0) == 0 {
            self.f_12a538();
            self.f_12b964(a0);
            return 0;
        }
        self.ram.w32(bm, 1);
        self.ram.w16(bm + 0xa, 7);
        self.ram.w32(bm + 0x18, 0);
        if self.f_12be24(0) == 0 {
            self.f_12bbf0();
        } else {
            self.f_12b764();
        }
        1
    }

    /// 0x12bbf0: the flow ended: the active records closed (0x12bc8c: kind 0 below state 7, kind 2 in state 7),
    /// the fade byte 0x1f421a at least 0xf0, screen mode 0, the flow word, state, +0x18 and the game mode
    /// cleared.
    pub(crate) fn f_12bbf0(&mut self) {
        let bm = 0x1f5288u32;
        let st = self.ram.ri16(bm + 0xa);
        if st >= 0 {
            if st < 7 {
                self.f_12bc8c(0);
            } else if st == 7 {
                self.f_12bc8c(2);
            }
        }
        if self.ram.r8(0x1f421a) < 0xf0 {
            self.ram.w8(0x1f421a, 0xf0);
        }
        self.ram.w8(0x1f4218, 0);
        self.ram.w32(bm, 0);
        self.ram.w16(bm + 0xa, 0);
        self.ram.w32(bm + 0x18, 0);
        self.ram.w16(bm + 0xc, 0);
    }

    /// 0x12bdbc: whether the flow runs (state not 0) and the stage table is finished (+0x44 bit 4).
    pub(crate) fn f_12bdbc(&mut self, a0: u32) -> u32 {
        let _ = a0;
        let bm = 0x1f5288u32;
        if self.ram.ri16(bm + 0xa) == 0 {
            return 0;
        }
        (self.ram.r32(bm + 0x44) & 4 != 0) as u32
    }

    /// 0x12be94: the count of player records in state 3 (left the match).
    pub(crate) fn f_12be94(&mut self) -> u32 {
        let n = self.ram.ri16(0x1f52c0) as i32;
        let mut c = 0u32;
        for k in 0..n.max(0) as u32 {
            if self.ram.ri16(0x1f5394 + k * 0x58 + 6) == 3 {
                c += 1;
            }
        }
        c
    }

    /// 0x12beec: the continue countdown's seconds of the first record in state 3 (its +0x18 / 78), -1 when none.
    pub(crate) fn f_12beec(&mut self) -> u32 {
        let n = self.ram.ri16(0x1f52c0) as i32;
        for k in 0..n.max(0) as u32 {
            let r = 0x1f5394 + k * 0x58;
            if self.ram.ri16(r + 6) == 3 {
                return (self.ram.ri32(r + 0x18) / 0x4e) as u32;
            }
        }
        0xffff_ffff
    }

    /// 0x12c014: every player record's flag 0x40 cleared; gives -1.
    pub(crate) fn f_12c014(&mut self) -> u32 {
        let mut k = 0i32;
        if self.ram.ri16(0x1f52c0) > 0 {
            loop {
                let r = 0x1f5394 + (k as u32) * 0x58;
                self.ram.w16(r, self.ram.r16(r) & 0xffbf);
                k += 1;
                if k >= self.ram.ri16(0x1f5288 + 0x38) as i32 {
                    break;
                }
            }
        }
        0xffff_ffff
    }

    /// 0x12c0c8: the largest score difference (+0x50 minus +0x54, unsigned) of the records in state 2 or 3, at
    /// least `a1`.
    pub(crate) fn f_12c0c8(&mut self, a0: u32, a1: u32) -> u32 {
        let _ = a0;
        let bm = 0x1f5288u32;
        let mut best = 0u32;
        let n = self.ram.ri16(0x1f52c0) as i32;
        if n > 0 {
            let n = self.ram.ri16(bm + 0x38) as i32;
            let mut k = 0i32;
            loop {
                let o = (k as u32) * 0x58;
                if self.ram.r16(bm + o + 0x112).wrapping_sub(2) < 2 {
                    let d = self.ram.r32(0x1f53e4 + o).wrapping_sub(self.ram.r32(0x1f53e8 + o));
                    if best < d {
                        best = d;
                    }
                }
                k += 1;
                if k >= n {
                    break;
                }
            }
        }
        if a1 < best {
            best
        } else {
            a1
        }
    }

    /// 0x12c290: 1 when a fighter (the 0x58-byte entries at 0x1f5394, count 0x1f52c0) is in the state +6 2 with
    /// +0x18 >= 0xb or the state 3 with +0x18 < 0, and its player's pad (0x1f4c30 + 0x40 * i) pressed 0x40 (when
    /// a0) or 0x800 (start); or the mode 0x1f5294 is 6 and that pad pressed start.
    pub(crate) fn f_12c290(&mut self, a0: u32) -> u32 {
        let t8 = 0x001f_5394u32;
        if self.ram.ri16(0x001f_52c0) <= 0 {
            return 0;
        }
        let n = self.ram.ri16(0x001f_52c0) as i32;
        let mut i = 0i32;
        loop {
            let e = t8.wrapping_add((i as u32).wrapping_mul(0x58));
            let mut hit = false;
            if self.ram.ri16(e + 6) == 2 {
                hit = self.ram.ri32(e + 0x18) >= 0xb;
            }
            if self.ram.ri16(e + 6) == 3 && self.ram.ri32(e + 0x18) < 0 {
                hit = true;
            }
            let pressed = 0x001f_4c3c + ((i as u32) << 6);
            if hit {
                if a0 != 0 && self.ram.r16(pressed) & 0x40 != 0 {
                    return 1;
                }
                if self.ram.r16(pressed) & 0x800 != 0 {
                    return 1;
                }
            }
            if self.ram.ri16(0x001f_5294) == 6 && self.ram.r16(pressed) & 0x800 != 0 {
                return 1;
            }
            i += 1;
            if i >= n {
                return 0;
            }
        }
    }

    /// 0x12c908: the pending message (0x1f4270).
    pub(crate) fn f_12c908(&mut self) -> u32 {
        self.ram.r32(0x1f4270)
    }

    /// 0x12c914: the pending message (0x1f4270), cleared first when its timer passed its length + 10.
    pub(crate) fn f_12c914(&mut self) -> u32 {
        let len = self.ram.ri32(0x1f4278).wrapping_add(0xa);
        if len < self.ram.ri32(0x1f4274) {
            self.ram.w32(0x1f4270, 0);
        }
        self.ram.r32(0x1f4270)
    }

    /// 0x12cb04: the pause menu's quit taken (outside game modes 0 and 6, which just end the flow): when two tasks
    /// run (0x1252a8 after the pool check 0x123b00) and no message is pending (0x12c914): vibration stopped
    /// (0x11f4ac 2), the sound slots freed (0x1c4044), the cancel sound (0x303), the flow word's 0x40 cleared;
    /// then, while the screen is shown (0x1f421a 1), by the flow state: 0 the fade started (modes 0 / 1); 1 / 4
    /// back to the select screen (0x12b8ac 8); 2 the flow ended (0x12bbf0); 3 by the game mode (2 / 5 the next
    /// stage 0x12bb34, 3 the continue count +0x32 up, records' 0x40 cleared and the select screen, 4 the fight
    /// again 0x12b964); 6 the ending tried (0x12b568) else sub-state 4 and the fight (0x12b964 8); 7 by +0x28c
    /// (below 2 the ending movie 0x12b704, 2 / 3 the flow ended).
    pub(crate) fn f_12cb04(&mut self) {
        let bm = 0x1f5288u32;
        let mode = self.ram.ri16(bm + 0xc);
        if mode == 0 || self.ram.ri16(bm + 0xc) == 6 {
            self.f_12bbf0();
            return;
        }
        let n = self.f_1252a8();
        self.f_123b00(0x1f4e78);
        if n != 2 {
            return;
        }
        if self.f_12c914() != 0 {
            return;
        }
        self.f_11f4ac(2);
        self.f_1c4044();
        self.f_1c5128(0x303, 0xffff_ffff);
        self.ram.w32(bm, self.ram.r32(bm) & 0xffff_ffbf);
        if self.ram.r8(0x1f421a) != 1 {
            return;
        }
        match self.ram.ri16(bm + 0xa) {
            0 => {
                let m = self.ram.ri16(bm + 0xc);
                if m >= 0 && m < 2 && self.ram.r8(0x1f421a) < 0xf0 {
                    self.ram.w8(0x1f421a, 0xf0);
                }
            }
            1 | 4 => self.f_12b8ac(8, 0),
            2 => self.f_12bbf0(),
            3 => match self.ram.ri16(bm + 0xc) {
                2 | 5 => {
                    self.f_12bb34(8);
                }
                3 => {
                    let v = self.ram.r16(bm + 0x32).wrapping_add(1);
                    self.ram.w16(bm + 0x32, v);
                    self.f_12c014();
                    self.f_12b8ac(8, 0);
                }
                4 => self.f_12b964(0),
                _ => {}
            },
            6 => {
                if self.f_12b568() != 0 {
                    return;
                }
                self.ram.w16(bm + 0xe, 4);
                self.f_12b964(8);
            }
            7 => {
                let k = self.ram.r32(bm + 0x28c);
                if k == 2 || k == 3 {
                    self.f_12bbf0();
                } else if k < 2 {
                    self.f_12b704(0);
                }
            }
            _ => {}
        }
    }

    /// 0x12ccfc: the flow's frame: the quit taken when the flow word has 0x40 (0x12cb04), the statistics' frame
    /// counted (0x12d0e8), +0x18 counted, and +0x14 counted while the screen is shown in states 0..7.
    pub(crate) fn f_12ccfc(&mut self) {
        let bm = 0x1f5288u32;
        if self.ram.r32(bm) & 0x40 != 0 {
            self.f_12cb04();
        }
        let st = self.ram.ri16(bm + 0xa) as i32 as u32;
        self.f_12d0e8(st);
        self.ram.w32(bm + 0x18, self.ram.r32(bm + 0x18).wrapping_add(1));
        if self.ram.r8(0x1f421a) != 1 {
            return;
        }
        let st = self.ram.ri16(bm + 0xa);
        if st >= 8 || st < 0 {
            return;
        }
        self.ram.w32(bm + 0x14, self.ram.r32(bm + 0x14).wrapping_add(1));
    }

    /// 0x12cd9c: the game mode: the demo kind (gp - 0x6900) when set, else the battle manager's (+0xc, signed).
    pub(crate) fn f_12cd9c(&mut self) -> u32 {
        let d = self.ram.r32(0x20d5f0);
        if d != 0 {
            return d;
        }
        self.ram.ri16(0x1f5288 + 0xc) as i32 as u32
    }

    /// 0x12d0e8: the play time statistics: the frames (0x1f5c24) counted, and the frames in a match (0x1f5c28)
    /// when the flow state `a0` is 1..7.
    pub(crate) fn f_12d0e8(&mut self, a0: u32) {
        self.ram.w32(0x1f5c24, self.ram.r32(0x1f5c24).wrapping_add(1));
        let st = a0 as i32;
        if st != 0 && st >= 0 && st < 8 {
            self.ram.w32(0x1f5c28, self.ram.r32(0x1f5c28).wrapping_add(1));
        }
    }

    /// 0x12e7e8: the player record `a0` (0x58 bytes) for pad `a1` reset: +0 1 when the pad is connected (its
    /// block's +0 at 0x1f4c30 not negative), +4 the pad, +0xa the costume (0xc for pad 0, 7 else), +0x2c the
    /// strength 0x4b, every other field 0.
    pub(crate) fn f_12e7e8(&mut self, a0: u32, a1: u32) {
        self.ram.w16(a0, 0);
        if self.ram.ri16(0x1f4c30u32.wrapping_add(a1 << 6)) >= 0 {
            self.ram.w16(a0, 1);
        }
        self.ram.w16(a0 + 4, a1 as u16);
        self.ram.w16(a0 + 6, 0);
        self.ram.w16(a0 + 8, 0);
        self.ram.w16(a0 + 0xa, if a1 != 0 { 7 } else { 0xc });
        self.ram.w16(a0 + 0xc, 0);
        self.ram.w16(a0 + 0xe, 0);
        self.ram.w32(a0 + 0x14, 0);
        self.ram.w32(a0 + 0x18, 0);
        self.ram.w32(a0 + 0x1c, 0);
        self.ram.w16(a0 + 0x10, 0);
        self.ram.w32(a0 + 0x20, 0);
        self.ram.w32(a0 + 0x24, 0);
        self.ram.w32(a0 + 0x28, 0);
        self.ram.w16(a0 + 0x2c, 0x4b);
        self.ram.w16(a0 + 0x2e, 0);
        self.ram.w16(a0 + 0x30, 0);
        for off in (0x34u32..=0x54).step_by(4) {
            self.ram.w32(a0 + off, 0);
        }
    }

    /// 0x12e884: the player record `a0` reset for a match: the costume (+0xa: 0xc for pad 0, 7 else), +0xc / +0xe
    /// and the score +0x50 cleared.
    pub(crate) fn f_12e884(&mut self, a0: u32) {
        let c = if self.ram.ri16(a0 + 4) != 0 { 7 } else { 0xc };
        self.ram.w16(a0 + 0xa, c);
        self.ram.w16(a0 + 0xc, 0);
        self.ram.w16(a0 + 0xe, 0);
        self.ram.w32(a0 + 0x50, 0);
    }

    /// 0x12e8b0: the player record `a0`'s round: +0x3c and +0x54 cleared, the rounds played (+0x44) counted.
    pub(crate) fn f_12e8b0(&mut self, a0: u32) {
        self.ram.w32(a0 + 0x3c, 0);
        self.ram.w32(a0 + 0x44, self.ram.r32(a0 + 0x44).wrapping_add(1));
        self.ram.w32(a0 + 0x54, 0);
    }

    /// 0x12e8c8: the player record `a0` (re)joining: +0x10 1, the counters +0x14.. +0x54 cleared.
    pub(crate) fn f_12e8c8(&mut self, a0: u32) {
        self.ram.w32(a0 + 0x14, 0);
        self.ram.w32(a0 + 0x18, 0);
        self.ram.w16(a0 + 0x10, 1);
        self.ram.w32(a0 + 0x20, 0);
        self.ram.w32(a0 + 0x24, 0);
        self.ram.w32(a0 + 0x28, 0);
        self.ram.w16(a0 + 0x30, 0);
        self.ram.w16(a0 + 0x2e, 0);
        for off in (0x34u32..=0x54).step_by(4) {
            self.ram.w32(a0 + off, 0);
        }
    }

    /// 0x12e914: the player record `a0` continuing: its counters cleared (+0x18, +0x34.. +0x48, +0x50, +0x54),
    /// the continues (+0x4c) and the joins (+0x10, h) counted.
    pub(crate) fn f_12e914(&mut self, a0: u32) {
        self.ram.w32(a0 + 0x18, 0);
        for off in [0x34u32, 0x38, 0x3c, 0x40, 0x44, 0x48] {
            self.ram.w32(a0 + off, 0);
        }
        self.ram.w32(a0 + 0x4c, self.ram.r32(a0 + 0x4c).wrapping_add(1));
        self.ram.w32(a0 + 0x50, 0);
        self.ram.w32(a0 + 0x54, 0);
        let v = self.ram.r16(a0 + 0x10).wrapping_add(1);
        self.ram.w16(a0 + 0x10, v);
    }

    /// 0x12f1c4: the player record `a0` joins (unless it plays already, +6 == 2; `a1` 1 quietly): flag 2 set and
    /// 0x40 cleared, the join sound (0x300 9) unless `a1`, the winner mark (0x12c1c8) when the flow is idle, flag
    /// 8 after a continue (+0x32), +6 1 (2 unless the flow word has 2), its counters reset (0x12e8c8), its score
    /// at least the others' (0x12c0c8) while the flow runs, then the flow told (0x12b7b8 with word 0).
    pub(crate) fn f_12f1c4(&mut self, a0: u32, a1: u32) {
        let bm = 0x1f5288u32;
        if self.ram.ri16(a0 + 6) == 2 {
            return;
        }
        self.f_12cd9c();
        let v = (self.ram.r16(a0) | 2) & 0xffbf;
        self.ram.w16(a0, v);
        if a1 == 0 {
            self.f_1c5128(0x300, 9);
        }
        if self.ram.ri16(bm + 0xa) == 0 {
            self.f_12c1c8(a0, 0);
        }
        if self.ram.ri16(bm + 0x32) != 0 {
            self.ram.w16(a0, self.ram.r16(a0) | 8);
        }
        self.ram.w16(a0 + 6, 1);
        if self.ram.r32(bm) & 2 == 0 {
            self.ram.w16(a0 + 6, 2);
        }
        let score = self.ram.r32(a0 + 0x50);
        self.f_12e8c8(a0);
        if self.ram.ri16(bm + 0xa) != 0 {
            let v = self.f_12c0c8(a0, score);
            self.ram.w32(a0 + 0x50, v);
        }
        let p = self.ram.ri16(a0 + 4) as i32 as u32;
        self.f_12b7b8(p, 0);
    }

    /// 0x12f2cc: the player record `a0` continues (unless it plays already): the join sound, +6 1 (2 unless the
    /// flow word has 2), flag 0x40 cleared, its counters for a continue (0x12e914), its score at least the
    /// others' (0x12c0c8), the flow told (0x12b7b8 with word 0); with fewer than 2 records playing the stage's
    /// gauge drops 20 (0x12a95c).
    pub(crate) fn f_12f2cc(&mut self, a0: u32, a1: u32) {
        let _ = a1;
        if self.ram.ri16(a0 + 6) == 2 {
            return;
        }
        self.f_12cd9c();
        self.f_1c5128(0x300, 9);
        self.ram.w16(a0 + 6, 1);
        self.ram.w16(a0, self.ram.r16(a0) & 0xffbf);
        if self.ram.r32(0x1f5288) & 2 == 0 {
            self.ram.w16(a0 + 6, 2);
        }
        let score = self.ram.r32(a0 + 0x50);
        self.f_12e914(a0);
        let v = self.f_12c0c8(a0, score);
        self.ram.w32(a0 + 0x50, v);
        let p = self.ram.ri16(a0 + 4) as i32 as u32;
        self.f_12b7b8(p, 0);
        if (self.f_12be24(1) as i32) < 2 {
            self.f_12a95c(0xffff_ffec, 1);
        }
    }

    /// 0x12f5f8: the player record `a0`'s frame (connected records only, while the screen is shown and no quit
    /// is pending), by its state (+6): 0 idle: its timer (+0x18) counted (flag 0x10 cleared after 180 frames);
    /// unless the only one left, the pause flag 0x1f4058 or the flow word's bit 0: any button in game mode 1
    /// opens the menu (screen mode 3, the fade at least 0xf0); start / cross (0x840) by the game mode: 1 the menu,
    /// 2 / 4 / 5 a join (0x12f1c4) when the flow allows, 3 both records join, 9 the flow ended and screen mode 5;
    /// 1 joining (+6 2 unless the flow word has 2) and 2 playing: +0x14 and +0x18 counted; 3 the continue
    /// countdown (game mode 2 while the flow runs: cross rounds it to the second, start below 0x2f8 continues
    /// 0x12f2cc, a tick sound each second, closed at 0 by 0x12f4b8 1; else closed at once); 4 closed (0x12f4b8 0)
    /// when +0x18 counts down to 0.
    pub(crate) fn f_12f5f8(&mut self, a0: u32) {
        let bm = 0x1f5288u32;
        if self.ram.r16(a0) & 1 == 0 {
            return;
        }
        let pad_no = self.ram.ri16(a0 + 4) as i32;
        let pad = 0x1f4c30u32.wrapping_add((pad_no << 6) as u32);
        if self.ram.r8(0x1f421a) != 1 {
            return;
        }
        if self.ram.r32(bm) & 0x40 != 0 {
            return;
        }
        match self.ram.ri16(a0 + 6) {
            0 => {
                let t = self.ram.r32(a0 + 0x18).wrapping_add(1);
                self.ram.w32(a0 + 0x18, t);
                let f = self.ram.r16(a0);
                if f & 0x10 != 0 && (t as i32) >= 0xb4 {
                    self.ram.w16(a0, f & 0xffef);
                }
                if self.f_12be94() == 1 {
                    return;
                }
                if self.ram.ri16(0x1f4058) != 0 {
                    return;
                }
                if self.ram.r32(bm) & 1 != 0 {
                    return;
                }
                if self.ram.r16(pad + 0xc) & 0xf9ff != 0 && self.ram.ri16(bm + 0xc) == 1 && self.ram.r8(0x1f4218) != 3 {
                    self.ram.w8(0x1f4218, 3);
                    if self.ram.r8(0x1f421a) < 0xf0 {
                        self.ram.w8(0x1f421a, 0xf0);
                    }
                }
                if self.ram.r16(pad + 0xc) & 0x840 == 0 {
                    return;
                }
                let v = match self.ram.ri16(bm + 0xc) {
                    1 => {
                        if self.ram.r8(0x1f4218) == 3 {
                            return;
                        }
                        self.ram.w8(0x1f4218, 3);
                        if self.ram.r8(0x1f421a) < 0xf0 {
                            self.ram.w8(0x1f421a, 0xf0);
                        }
                        return;
                    }
                    2 => {
                        if self.f_12bd8c(0) != 0 {
                            return;
                        }
                        self.f_12bdbc(a0)
                    }
                    3 => {
                        self.f_12f1c4(a0, 0);
                        let o = ((self.ram.r16(a0 + 4) ^ 1) as i16 as i32).wrapping_mul(0x58);
                        self.f_12f1c4(bm.wrapping_add(o as u32).wrapping_add(0x10c), 1);
                        return;
                    }
                    4 | 5 => self.ram.ri16(bm + 0xa) as i32 as u32,
                    9 => {
                        self.f_12bbf0();
                        self.ram.w8(0x1f4218, 5);
                        return;
                    }
                    _ => return,
                };
                if v == 0 {
                    self.f_12f1c4(a0, 0);
                }
            }
            1 => {
                if self.ram.r32(bm) & 2 == 0 {
                    self.ram.w16(a0 + 6, 2);
                    self.ram.w32(a0 + 0x14, self.ram.r32(a0 + 0x14).wrapping_add(1));
                }
                self.ram.w32(a0 + 0x18, self.ram.r32(a0 + 0x18).wrapping_add(1));
            }
            2 => {
                self.ram.w32(a0 + 0x14, self.ram.r32(a0 + 0x14).wrapping_add(1));
                self.ram.w32(a0 + 0x18, self.ram.r32(a0 + 0x18).wrapping_add(1));
            }
            3 => {
                if self.ram.ri16(bm + 0xc) == 2 && self.f_12bdbc(a0) == 0 {
                    let t = self.ram.ri32(a0 + 0x18);
                    if t < 0 {
                        return;
                    }
                    if self.ram.ri16(0x1f4058) != 0 {
                        return;
                    }
                    if self.ram.r32(bm) & 1 != 0 {
                        return;
                    }
                    let b = self.ram.r16(pad + 0xc);
                    if b & 0x40 != 0 {
                        self.ram.w32(a0 + 0x18, ((t / 0x4e).wrapping_mul(0x4e)) as u32);
                    }
                    if self.ram.ri32(a0 + 0x18) < 0x2f8 && b & 0x800 != 0 {
                        self.f_12f2cc(a0, 0);
                        return;
                    }
                    let t = self.ram.r32(a0 + 0x18);
                    if t != 0 {
                        self.ram.w32(a0 + 0x18, t.wrapping_sub(1));
                    }
                    if self.ram.ri32(a0 + 0x18) % 0x4e == 0x4d {
                        self.f_1c5128(0x300, 4);
                    }
                    if self.ram.r32(a0 + 0x18) != 0 {
                        return;
                    }
                }
                self.f_12f4b8(a0, 1);
            }
            4 => {
                let t = self.ram.r32(a0 + 0x18).wrapping_sub(1);
                self.ram.w32(a0 + 0x18, t);
                if t == 0 {
                    self.f_12f4b8(a0, 0);
                }
            }
            _ => {}
        }
    }

    /// 0x12fc74: the round intro: the flow word's 0x80 set and the common script "cmn_001_0000" (priority 3)
    /// started and run once (0x124cf4).
    pub(crate) fn f_12fc74(&mut self) {
        self.ram.w32(0x1f5288, self.ram.r32(0x1f5288) | 0x80);
        let t = self.f_149ce0(0x1fe508, 3, 0);
        self.f_124cf4(t);
    }

    /// 0x1369d0: a fighter's play block `a0` (the fighter script's data) set up: +0 1, +0x16 100, +0x1c the task
    /// `a2`, the rest cleared; from the player record `a1` (when given): the pad (+4, +0xc), +8, the costume
    /// (+0xa from +0xe), the colour (+0xe from +0xa), +0x10 from +0xc, the handicap (+0x124 from +0x1c), the
    /// strength (+0x16 from +0x2c) and the record itself (+0x18); the four 0x38-byte input slots from +0x30
    /// cleared, +0x10c.. +0x114 and +0x818 cleared.
    pub(crate) fn f_1369d0(&mut self, a0: u32, a1: u32, a2: u32) {
        self.ram.w32(a0, 1);
        self.ram.w16(a0 + 6, 0);
        self.ram.w16(a0 + 8, 0);
        self.ram.w16(a0 + 0x12, 0);
        self.ram.w16(a0 + 0x16, 100);
        self.ram.w32(a0 + 0x18, 0);
        self.ram.w32(a0 + 0x1c, a2);
        self.ram.w32(a0 + 0x20, 0);
        self.ram.w32(a0 + 0x24, 0);
        self.ram.w32(a0 + 0x28, 0);
        if a1 != 0 {
            self.ram.w16(a0 + 4, self.ram.r16(a1 + 4));
            self.ram.w16(a0 + 8, self.ram.r16(a1 + 8));
            self.ram.w16(a0 + 0xa, self.ram.r16(a1 + 0xe));
            self.ram.w16(a0 + 0xc, self.ram.r16(a1 + 4));
            self.ram.w16(a0 + 0xe, self.ram.r16(a1 + 0xa));
            self.ram.w16(a0 + 0x10, self.ram.r16(a1 + 0xc));
            self.ram.w32(a0 + 0x124, self.ram.r32(a1 + 0x1c));
            self.ram.w16(a0 + 0x16, self.ram.r16(a1 + 0x2c));
            self.ram.w32(a0 + 0x18, a1);
        }
        for i in 0..4u32 {
            let s = a0 + i * 0x38;
            for off in [0x30u32, 0x34, 0x44, 0x48, 0x4c, 0x38, 0x3c, 0x40] {
                self.ram.w32(s + off, 0);
            }
        }
        self.ram.w32(a0 + 0x818, 0);
        self.ram.w32(a0 + 0x10c, 0);
        self.ram.w32(a0 + 0x110, 0);
        self.ram.w32(a0 + 0x114, 0);
    }

    /// 0x136ad4: the player record `a0`'s fighter started: its script named from its costume (+0xa) by 0x1c0b78
    /// (area 1, suffix at 0x20cc18) run at priority 0x13 (0x149ce0); its fighter (the task's +0x18 block's +0x50)
    /// into the battle manager's slot of the record's pad (+4) and the record's +0x28, its play block set up from
    /// the record (0x1369d0). Gives the task (0 none). (`a1` is passed on in a3, which 0x1369d0 does not read.)
    pub(crate) fn f_136ad4(&mut self, a0: u32, a1: u32) -> u32 {
        let _ = a1;
        let sp = self.flow_frame_enter(0x100);
        let c = self.ram.ri16(a0 + 0xa) as i32 as u32;
        self.f_1c0b78(sp, 1, c, 0, 0, 0x20cc18);
        let t = self.f_149ce0(sp, 0x13, 0);
        if t != 0 {
            let f = self.ram.r32(self.ram.r32(t + 0x18) + 0x50);
            let slot = ((self.ram.ri16(a0 + 4) as i32) << 2) as u32;
            self.ram.w32(0x1f5288u32.wrapping_add(slot).wrapping_add(0x270), f);
            self.ram.w32(a0 + 0x28, f);
            self.f_1369d0(f, a0, t);
        }
        self.flow_frame_leave(sp, 0x100);
        t
    }

    /// 0x136b78: a computer fighter started for side `a0`: the script named from the costume `a2` by 0x1c0b78
    /// (area 1, suffix at 0x20cc18) run at priority 0x13; its fighter into the battle manager's slot `a0`, its
    /// play block set up empty (0x1369d0) then +4 / +0xc the side, +8 `a6`, +0xa `a1`, +0xe `a2`, +0x10 `a3`,
    /// +0x124 `a4`, +0x16 `a5`. Gives the task (0 none).
    pub(crate) fn f_136b78(&mut self, a0: u32, a1: u32, a2: u32, a3: u32, a4: u32, a5: u32, a6: u32) -> u32 {
        let sp = self.flow_frame_enter(0x100);
        self.f_1c0b78(sp, 1, a2, 0, 0, 0x20cc18);
        let t = self.f_149ce0(sp, 0x13, 0);
        if t != 0 {
            let f = self.ram.r32(self.ram.r32(t + 0x18) + 0x50);
            self.ram.w32(0x1f5288u32.wrapping_add(a0 << 2).wrapping_add(0x270), f);
            self.f_1369d0(f, 0, t);
            self.ram.w16(f + 4, a0 as u16);
            self.ram.w16(f + 8, a6 as u16);
            self.ram.w16(f + 0xa, a1 as u16);
            self.ram.w16(f + 0xc, a0 as u16);
            self.ram.w16(f + 0xe, a2 as u16);
            self.ram.w16(f + 0x10, a3 as u16);
            self.ram.w32(f + 0x124, a4);
            self.ram.w16(f + 0x16, a5 as u16);
        }
        self.flow_frame_leave(sp, 0x100);
        t
    }

    /// 0x149bd8: a script's sub-task made (0x14eecc at priority `a2`, 0x2c bytes: +0 0, +4 `a3`) and its script
    /// state set up from the code `a0` at entry offset `a1` (0x149e48). Gives the task's data (0 none).
    pub(crate) fn f_149bd8(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) -> u32 {
        let t = self.f_1248ac(a2, 0x14eecc, 0x2c);
        if t == 0 {
            return 0;
        }
        self.ram.w32(t, 0);
        self.ram.w32(t + 4, a3);
        self.f_149e48(t, a0, 0, a1);
        t
    }

    /// 0x149e48: a script task `a0`'s VM state set up for the code `a1` (+0x28; `a2` into +0x24) at the header
    /// `a1` + `a3` (three words: threads, stack words per thread, registers): the thread blocks allocated
    /// (0x149f80 into +8..), each thread after the first given its stack top (+0x5c), the first thread's block
    /// cleared (0x17 words) and filled (+0x34 the task, +0x3c.. the state's nine words, +0x2c 0x100), its code
    /// pointer (+0xb8) the header's end (+0x10).
    pub(crate) fn f_149e48(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) {
        let s0 = a0 + 8;
        self.ram.w32(s0 + 0x20, a1);
        self.ram.w32(s0 + 0x1c, a2);
        let h = a1.wrapping_add(a3);
        let (x, y, z) = (self.ram.r32(h), self.ram.r32(h + 4), self.ram.r32(h + 8));
        self.f_149f80(s0, x, y, z);
        let mut i = 1i32;
        let mut n = self.ram.ri32(s0 + 4);
        if i < n {
            loop {
                let b = (i.wrapping_mul(0x60) as u32).wrapping_add(self.ram.r32(s0 + 0x10));
                let v = ((n.wrapping_sub(i) as u32).wrapping_mul(self.ram.r32(s0 + 0xc)) << 2).wrapping_add(self.ram.r32(s0 + 0x18));
                self.ram.w32(b + 0x5c, v);
                i += 1;
                n = self.ram.ri32(s0 + 4);
                if i >= n {
                    break;
                }
            }
        }
        let b = self.ram.r32(s0 + 0x10);
        for k in 0..0x17u32 {
            self.ram.w32(b + k * 4, 0);
        }
        self.ram.w32(b + 0x34, a0);
        for k in 0..9u32 {
            self.ram.w32(b + 0x3c + k * 4, self.ram.r32(s0 + k * 4));
        }
        self.ram.w32(b + 0x2c, 0x100);
        let b = self.ram.r32(s0 + 0x10);
        self.ram.w32(b + 0xb8, h.wrapping_add(0x10));
    }

    /// 0x149f80: a script's thread memory: `a1` + 1 thread blocks (0x60 bytes each), `a2` register words and `a1`
    /// stacks of `a3` words allocated in one block from the pool (0x123544) and the thread blocks cleared; the
    /// state `a0`: +0 the word count, +4 the threads, +8 `a2`, +0xc `a3`, +0x10 the blocks, +0x14 the registers,
    /// +0x18 the stacks.
    pub(crate) fn f_149f80(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) {
        let t = a1.wrapping_add(1);
        self.ram.w32(a0 + 4, t);
        self.ram.w32(a0 + 8, a2);
        self.ram.w32(a0 + 0xc, a3);
        let n = t.wrapping_mul(0x18).wrapping_add(a2).wrapping_add(a1.wrapping_mul(a3));
        self.ram.w32(a0, n);
        let buf = self.f_123544(0x1f4e78, n << 2);
        self.ram.w32(a0 + 0x10, buf);
        let len = self.ram.r32(a0 + 4).wrapping_mul(0x60);
        let regs = len.wrapping_add(buf);
        self.ram.w32(a0 + 0x14, regs);
        self.ram.w32(a0 + 0x18, (self.ram.r32(a0 + 8) << 2).wrapping_add(regs));
        self.f_1ebac8(buf, 0, len);
    }

    /// 0x14a100: the script debugger's stop (empty in the program).
    pub(crate) fn f_14a100(&mut self, a0: u32, a1: u32) {
        let _ = (a0, a1);
    }

    /// 0x14a108: the script debugger's go (empty in the program).
    pub(crate) fn f_14a108(&mut self, a0: u32, a1: u32) {
        let _ = (a0, a1);
    }

    /// 0x16f314: the four-field dot product of the vectors at a0 and a1 (((x x' + y y') + z z') + w w').
    pub(crate) fn f_16f314(&mut self, a0: u32, a1: u32) -> f32 {
        let (a, b) = (self.ram.rv4(a0), self.ram.rv4(a1));
        ((a[0] * b[0] + a[1] * b[1]) + a[2] * b[2]) + a[3] * b[3]
    }

    /// 0x16f33c: the spherical blend of the quaternions at a0 and a1 by f12 into a2: their dot product (0 when
    /// its size is under 0x20c11c / 0x20c120), a0 negated when it is negative (the shorter way), then
    /// a2 = a0 x sin((1 - t) th) / sin th + a1 x sin(t th) / sin th with th = acos(dot) (0x1e58c8, 0x1e57d8), or
    /// the straight blend (1 - t, t) when 1 - dot is not over 0x20c124.
    pub(crate) fn f_16f33c(&mut self, a0: u32, a1: u32, a2: u32, f12: f32) {
        let t = f12;
        let mut d = self.f_16f314(a0, a1);
        if d < 0.0 {
            if -d < self.ram.rf32(0x0020_c11c) {
                d = 0.0;
            }
        } else if d < self.ram.rf32(0x0020_c120) {
            d = 0.0;
        }
        let q = if d < 0.0 {
            d = -d;
            self.ram.rv4(a0).map(|c| c * -1.0)
        } else {
            self.ram.rv4(a0)
        };
        let one = 1.0f32;
        let (k0, k1) = if self.ram.rf32(0x0020_c124) < one - d {
            let th = self.f_1e58c8(d);
            let inv = one / self.f_1e57d8(th);
            let k0 = self.f_1e57d8((one - t) * th) * inv;
            let k1 = self.f_1e57d8(t * th) * inv;
            (k0, k1)
        } else {
            (one - t, t)
        };
        let q = q.map(|c| c * k0);
        let b = self.ram.rv4(a1).map(|c| c * k1);
        self.ram.wv4(a2, b);
        let b = self.ram.rv4(a2);
        self.ram.wv4(a2, std::array::from_fn(|k| b[k] + q[k]));
    }

    /// 0x16f4d8: the rotation matrix a1 of the quaternion at a0 (x, y, z, w): a1 set to the unit matrix, then its
    /// 3 x 3 part from the doubled products (2q, 2q w, 2q x).
    pub(crate) fn f_16f4d8(&mut self, a0: u32, a1: u32) {
        for (r, row) in [[1.0f32, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]].iter().enumerate() {
            self.ram.wv4(a1 + 0x10 * r as u32, *row);
        }
        let q = self.ram.rv4(a0);
        let q2: [f32; 4] = std::array::from_fn(|k| q[k] + q[k]);
        let qw = q2.map(|c| c * q[3]);
        let qx = q2.map(|c| c * q[0]);
        let yy = q[1] * q2[1];
        let yz = q[1] * q2[2];
        let zz = q[2] * q2[2];
        let one = 1.0f32;
        self.ram.wf32(a1, one - (yy + zz));
        self.ram.wf32(a1 + 4, qx[1] + qw[2]);
        self.ram.wf32(a1 + 8, qx[2] - qw[1]);
        self.ram.wf32(a1 + 0x10, qx[1] - qw[2]);
        self.ram.wf32(a1 + 0x14, one - (zz + qx[0]));
        self.ram.wf32(a1 + 0x18, yz + qw[0]);
        self.ram.wf32(a1 + 0x20, qx[2] + qw[1]);
        self.ram.wf32(a1 + 0x24, yz - qw[0]);
        self.ram.wf32(a1 + 0x28, one - (yy + qx[0]));
    }

    /// 0x16fc88: the model object a0's pose copied from the object a1 by the model's part map, then its extra bones
    /// placed: for each mapped part (the i16 list at model + 0x28, model + 0x2c entries; -1 none) a0's bone
    /// matrix (64 bytes) and its part's two vectors (+0x90, +0xa0) are a1's mapped ones, its position less the
    /// offset at 0x1f4810; then for each extra bone (model + 0x20, 32 bytes each, model + 0x24 of them, matrices
    /// from model + 0x1c on) its rotation is the blend of its parts' quaternions (+0xa0; kind +4: 2 one blend by
    /// +0x14, 3 two blends, 0x16f33c) as a matrix (0x16f4d8) and its position the blend kind +6 picks of its parts'
    /// positions (bone rows 3 or the parts' +0x90, weights +0x14 / +0x18 / +0x1c), less the offset at 0x1f4810.
    pub(crate) fn f_16fc88(&mut self, a0: u32, a1: u32) {
        let (s2, t5) = (a0, a1);
        let model = self.ram.r32(self.ram.r32(s2 + 0x10) + 0x1c);
        let mut s3 = (self.ram.r32(model + 0x1c) << 6).wrapping_add(self.ram.r32(s2 + 0x1c));
        if s2 == 0 {
            return;
        }
        let off = 0x001f_4810u32;
        if self.ram.r32(model + 0x2c) != 0 {
            let mut s4 = 0u32;
            loop {
                let m0 = self.ram.r32(self.ram.r32(s2 + 0x10) + 0x1c);
                let a1s = self.ram.ri16(self.ram.r32(m0 + 0x28).wrapping_add(2 * s4)) as i32;
                let m1 = self.ram.r32(self.ram.r32(t5 + 0x10) + 0x1c);
                let a2s = self.ram.ri16(self.ram.r32(m1 + 0x28).wrapping_add(2 * s4)) as i32;
                if a1s >= 0 {
                    let t4 = (a1s as u32) << 6;
                    let a3 = t4.wrapping_add(self.ram.r32(s2 + 0x1c));
                    let src = ((a2s as u32) << 6).wrapping_add(self.ram.r32(t5 + 0x1c));
                    self.ram.copy(a3, src, 0x40);
                    let pa = (a1s as u32).wrapping_mul(0xb0);
                    let t1 = self.ram.r32(s2 + 0x14);
                    let pb = (a2s as u32).wrapping_mul(0xb0);
                    let a2 = self.ram.r32(t5 + 0x14);
                    self.ram.copy(pa.wrapping_add(t1) + 0x90, pb.wrapping_add(a2) + 0x90, 0x10);
                    self.ram.copy(pa.wrapping_add(t1) + 0xa0, pb.wrapping_add(a2) + 0xa0, 0x10);
                    for k in 0..3u32 {
                        let b = t4.wrapping_add(self.ram.r32(s2 + 0x1c)) + 0x30 + 4 * k;
                        let v = self.ram.rf32(b) - self.ram.rf32(off + 4 * k);
                        self.ram.wf32(b, v);
                    }
                }
                s4 += 1;
                let m0 = self.ram.r32(self.ram.r32(s2 + 0x10) + 0x1c);
                if s4 >= self.ram.r32(m0 + 0x2c) {
                    break;
                }
            }
        }
        let m0 = self.ram.r32(self.ram.r32(s2 + 0x10) + 0x1c);
        if self.ram.r32(m0 + 0x24) == 0 {
            return;
        }
        let sp = self.motion_frame_enter(0x10);
        let mut s4 = 0u32;
        loop {
            let m0 = self.ram.r32(self.ram.r32(s2 + 0x10) + 0x1c);
            let s1 = (s4 << 5).wrapping_add(self.ram.r32(m0 + 0x20));
            let part = |m: &Self, k: u32| ((m.ram.ri16(s1 + k) as i32 as u32).wrapping_mul(0xb0)).wrapping_add(m.ram.r32(s2 + 0x14));
            match self.ram.ri16(s1 + 4) {
                2 => {
                    let (x, y) = (part(self, 0xa) + 0xa0, part(self, 8) + 0xa0);
                    let t = self.ram.rf32(s1 + 0x14);
                    self.f_16f33c(x, y, sp, t);
                }
                3 => {
                    let (x, y) = (part(self, 0xa) + 0xa0, part(self, 8) + 0xa0);
                    let f0 = self.ram.rf32(s1 + 0x14);
                    let t = f0 / (f0 + self.ram.rf32(s1 + 0x18));
                    self.f_16f33c(x, y, sp, t);
                    let x = part(self, 0xc) + 0xa0;
                    let t = self.ram.rf32(s1 + 0x14) + self.ram.rf32(s1 + 0x18);
                    self.f_16f33c(x, sp, sp, t);
                }
                _ => {}
            }
            self.f_16f4d8(sp, s3);
            let bone = |m: &Self, k: u32| ((m.ram.ri16(s1 + k) as i32 as u32) << 6).wrapping_add(m.ram.r32(s2 + 0x1c)) + 0x30;
            let pos = |m: &Self, k: u32| part(m, k) + 0x90;
            let out = s3 + 0x30;
            let kind = self.ram.ri16(s1 + 6) as i32 as u32;
            match kind {
                0 | 1 => {
                    let (a, b) = (bone(self, 8), pos(self, 8));
                    self.motion_lerp(out, a, b, self.ram.rf32(s1 + 0x14));
                }
                2 => {
                    let (a, b) = (bone(self, 0xa), pos(self, 0xa));
                    self.motion_lerp(out, a, b, self.ram.rf32(s1 + 0x18));
                }
                4 => {
                    let (a, b) = (bone(self, 0xc), pos(self, 0xc));
                    self.motion_lerp(out, a, b, self.ram.rf32(s1 + 0x1c));
                }
                3 | 5 | 6 => {
                    let (i, j, w0, w1) = match kind {
                        3 => (8, 0xa, 0x14, 0x18),
                        5 => (8, 0xc, 0x14, 0x1c),
                        _ => (0xa, 0xc, 0x18, 0x1c),
                    };
                    let f0 = self.ram.rf32(s1 + w0);
                    let f1 = f0 + self.ram.rf32(s1 + w1);
                    let (a, b) = (bone(self, i), bone(self, j));
                    self.motion_lerp(out, a, b, f0 / f1);
                }
                7 => {
                    let f0 = self.ram.rf32(s1 + 0x14);
                    let f1 = f0 + self.ram.rf32(s1 + 0x18);
                    let (a, b) = (bone(self, 8), bone(self, 0xa));
                    self.motion_lerp(out, a, b, f0 / f1);
                    let b = bone(self, 0xc);
                    self.motion_lerp(out, out, b, f1);
                }
                _ => {}
            }
            for k in 0..3u32 {
                let v = self.ram.rf32(s3 + 0x30 + 4 * k) - self.ram.rf32(off + 4 * k);
                self.ram.wf32(s3 + 0x30 + 4 * k, v);
            }
            s4 += 1;
            s3 = s3.wrapping_add(0x40);
            let m0 = self.ram.r32(self.ram.r32(s2 + 0x10) + 0x1c);
            if s4 >= self.ram.r32(m0 + 0x24) {
                break;
            }
        }
        self.motion_frame_leave(sp, 0x10);
    }

    /// 0x170594: the model objects' pass (when 0x1f427c is set): for each object of the list at 0x1f6cec (node:
    /// +0 the object, +8 the next; the end node's object word is 1) with its flag 1, its pose (0x16eb68), then
    /// with the debug flag 0x1f4b74 bit 0 its extra (0x170688); then with bit 1, each such object's skeleton drawn
    /// (0x170924).
    pub(crate) fn f_170594(&mut self) {
        if self.ram.r32(0x001f_427c) == 0 {
            return;
        }
        let mut s0 = self.ram.r32(0x001f_6cec);
        if self.ram.r32(s0) != 1 {
            let mut a0 = self.ram.r32(s0);
            loop {
                if self.ram.r32(a0) & 1 != 0 {
                    self.f_16eb68(a0);
                    if self.ram.r32(0x001f_4b74) & 1 != 0 {
                        self.f_170688(self.ram.r32(s0));
                    }
                }
                s0 = self.ram.r32(s0 + 8);
                if self.ram.r32(s0) == 1 {
                    break;
                }
                a0 = self.ram.r32(s0);
            }
        }
        if self.ram.r32(0x001f_4b74) & 2 == 0 {
            return;
        }
        let mut s0 = self.ram.r32(0x001f_6cec);
        if self.ram.r32(s0) == 1 {
            return;
        }
        let mut a0 = self.ram.r32(s0);
        loop {
            if self.ram.r32(a0) & 1 != 0 {
                self.f_170924(a0);
            }
            s0 = self.ram.r32(s0 + 8);
            if self.ram.r32(s0) == 1 {
                break;
            }
            a0 = self.ram.r32(s0);
        }
    }

    /// 0x170880: the model object a0 drawn (when 0x1f427c is set): the view x world matrix (0x1f4590 x 0x1f47e0)
    /// built on the stack, then the model (object + 0x10) drawn with its bone matrices (+0x1c) and the light at
    /// 0x1f4760: by 0x105774 with that matrix when the model's flag 1 is set, else by 0x1038c4 (the GS packet
    /// pointer 0x1f4324, the model's data +0x1c); nothing when the model has no data.
    pub(crate) fn f_170880(&mut self, a0: u32) {
        if self.ram.r32(0x001f_427c) == 0 || a0 == 0 {
            return;
        }
        let s0 = a0;
        let sp = self.motion_frame_enter(0x40);
        self.f_16f2c4(sp, 0x001f_4590, 0x001f_47e0);
        let m = self.ram.r32(s0 + 0x10);
        if self.ram.r32(m + 0x1c) != 0 {
            if self.ram.r32(m) & 1 != 0 {
                self.f_105774(m, 0x001f_4760, self.ram.r32(s0 + 0x1c), sp);
            } else {
                let data = self.ram.r32(self.ram.r32(s0 + 0x10) + 0x1c);
                self.f_1038c4(self.ram.r32(0x001f_4324), data, 0x001f_4760, self.ram.r32(s0 + 0x1c), sp);
            }
            // the engine's draw of what the GS got: the model through the shadow's view x projection at sp
            self.model_draw_set(m, self.ram.r32(s0 + 0x1c), sp);
        }
        self.motion_frame_leave(sp, 0x40);
    }

    /// 0x170924: the model object a0's skeleton drawn for debugging (when 0x1f427c is set): with the context bit
    /// (0x1f4320 bit 3) cleared and PRIM bit 0x200 (0x1f4e10) set, AA1 off / FGE on / ABE off (0x111738), the
    /// alpha test 0x11 / 7 (0x111e68), blend 5 (0x11176c): without a skeleton each bone's axes (0x11900c, 12.5)
    /// and a line from the point 0x1f41f0 to it (0x117ac4); with one, the object's turn (+0x70, the length at
    /// 0x20c128), the root bone (125), the other joints (12.5), the extra bones (3.125) and a line from each joint
    /// to its parent (or the point 0x1f41f0); the context bit and PRIM bit restored. The program passes the
    /// flags 0x00ffffff_00000100 and the two colours of a line in 64-bit registers; the 2D library's signatures take
    /// their low words (0x100, 0x80404040 / 0x80808080).
    pub(crate) fn f_170924(&mut self, a0: u32) {
        if self.ram.r32(0x001f_427c) == 0 || a0 == 0 {
            return;
        }
        let s0 = a0;
        const FL: u32 = 0x100;
        const COL1: u32 = 0x8040_4040;
        const COL2: u32 = 0x8080_8080;
        self.ram.w32(0x001f_4320, self.ram.r32(0x001f_4320) & !8);
        self.ram.w64(0x001f_4e10, self.ram.r64(0x001f_4e10) | 0x200);
        self.f_111738(0, 1, 0);
        self.f_111e68(0x11, 7, 0, 0);
        self.f_11176c(0, 5);
        let model = self.ram.r32(self.ram.r32(s0 + 0x10) + 0x1c);
        if model != 0 {
            let s4 = self.ram.r32(model + 0x18);
            let s3 = self.ram.ri32(model + 0x1c);
            let s2 = self.ram.r32(s0 + 0x1c);
            if s3 == 0 {
                let n = self.ram.ri32(model + 0xc);
                let mut s1 = 0;
                while s1 < n {
                    let b = s2.wrapping_add((s1 as u32) << 6);
                    self.f_11900c(FL, b, 12.5);
                    self.f_117ac4(FL, 0x001f_41f0, b + 0x30, COL1);
                    s1 += 1;
                }
            } else {
                self.f_11900c(FL, s0 + 0x70, self.ram.rf32(0x0020_c128));
                self.f_11900c(FL, s2.wrapping_add(self.ram.r32(s4 + 4) << 6), 125.0);
                let mut s1 = 1;
                while s1 < s3 {
                    let j = self.ram.r32(s4.wrapping_add((s1 as u32).wrapping_mul(0x90)) + 4);
                    self.f_11900c(FL, s2.wrapping_add(j << 6), 12.5);
                    s1 += 1;
                }
                let count = |m: &Self| m.ram.r32(m.ram.r32(m.ram.r32(s0 + 0x10) + 0x1c) + 0x24);
                if count(self) != 0 {
                    let mut s1 = 0u32;
                    loop {
                        let first = self.ram.r32(self.ram.r32(self.ram.r32(s0 + 0x10) + 0x1c) + 0x1c);
                        self.f_11900c(FL, s2.wrapping_add(s1.wrapping_add(first) << 6), 3.125);
                        s1 += 1;
                        if s1 >= count(self) {
                            break;
                        }
                    }
                }
                let mut s1 = 0;
                while s1 < s3 {
                    let v = s4.wrapping_add((s1 as u32).wrapping_mul(0x90));
                    let j = self.ram.r32(v + 4);
                    let parent = self.ram.r32(v + 8);
                    if j.wrapping_add(parent) == 0 {
                        self.f_117ac4(FL, 0x001f_41f0, s2.wrapping_add(j << 6) + 0x30, COL2);
                    } else {
                        self.f_117ac4(FL, s2.wrapping_add(parent << 6) + 0x30, s2.wrapping_add(j << 6) + 0x30, COL2);
                    }
                    s1 += 1;
                }
            }
        }
        self.ram.w32(0x001f_4320, self.ram.r32(0x001f_4320) | 8);
        self.ram.w64(0x001f_4e10, self.ram.r64(0x001f_4e10) & !0x200);
    }

    /// 0x171a48: the debug camera's move by the pad record a3 in mode a4, on the camera a0 with its eye a1 and target
    /// a2 (a move vector on the stack, its w 0). Mode 3 (analog): the stick's i16 at +0x18 changes the view angle
    /// (0x1f41bc less it x 0x20c13c, 0x11e1b8); the vector is (-(+0x14), +0x16, +0x1a x 0.03) scaled by 0x20c140
    /// (with button 0x200: x 91, y 0x20c144, z 3.0); nothing (0) when its sum is 0, else it moves both (0x170dc0,
    /// 5.0), or with button 0x400 turns the eye about the target (0x170fa0 on the vector x 0x20c148): 1. Other
    /// modes (digital): with button 4, 0x1000 / 0x4000 z +1 / -1 and 0x8000 / 0x2000 the view angle -0x5b / +0x5b
    /// (0x11e1b8); without, 0x1000 / 0x4000 y -1 / +1, 0x8000 / 0x2000 x -1 / +1; then with any of 0xf000, mode 0
    /// adds the vector x 3 to the eye (button 8) and the target (button 2), mode 1 moves (x -0x20c14c, y
    /// 0x20c14c, z x -3) the eye (button 8, 0x170dc0) and the target (button 2, 0x170fa0): 0.
    pub(crate) fn f_171a48(&mut self, a0: u32, a1: u32, a2: u32, a3: u32, a4: u32) -> u32 {
        let sp = self.motion_frame_enter(0x10);
        for k in 0..4 {
            self.ram.w32(sp + 4 * k, 0);
        }
        let fl = |m: &Self| m.ram.r16(a3 + 0xa) as u32;
        let r = 'done: {
            if a4 == 3 {
                let st = self.ram.ri16(a3 + 0x18) as i32;
                if st != 0 {
                    let ang = self.ram.ri32(0x001f_41bc) as f32;
                    let n = (ang - st as f32 * self.ram.rf32(0x0020_c13c)) as i32;
                    self.ram.wi32(0x001f_41bc, n);
                    self.f_11e1b8(n as u32);
                }
                let x = (self.ram.ri16(a3 + 0x14) as i32).wrapping_neg() as f32;
                let d = if fl(self) & 0x200 == 0 {
                    let k = self.ram.rf32(0x0020_c140);
                    self.ram.wf32(sp, x * k);
                    self.ram.wf32(sp + 4, self.ram.ri16(a3 + 0x16) as i32 as f32 * k);
                    let z = self.f_1e9ac8(self.ram.ri16(a3 + 0x1a) as i32 as u32);
                    let m = self.ram.r64(0x0020_30a8);
                    self.f_1e9550(z, m)
                } else {
                    self.ram.wf32(sp, x * 91.0);
                    self.ram.wf32(sp + 4, self.ram.ri16(a3 + 0x16) as i32 as f32 * self.ram.rf32(0x0020_c144));
                    let z = self.f_1e9ac8(self.ram.ri16(a3 + 0x1a) as i32 as u32);
                    self.f_1e9550(z, 0x4008_0000_0000_0000)
                };
                let z = self.f_1e9d20(d);
                self.ram.wf32(sp + 8, z);
                if (self.ram.rf32(sp) + self.ram.rf32(sp + 4)) + self.ram.rf32(sp + 8) == 0.0 {
                    break 'done 0;
                }
                if fl(self) & 0x400 != 0 {
                    let k = self.ram.rf32(0x0020_c148);
                    let v = self.ram.rv4(sp).map(|c| c * k);
                    self.ram.wv4(sp, v);
                    self.f_170fa0(a0, a2, a1, sp, 5.0);
                } else {
                    self.f_170dc0(a0, a1, a2, sp, 5.0);
                }
                break 'done 1;
            }
            let add = |m: &mut Self, a: u32, d: f32| {
                let v = m.ram.rf32(a) + d;
                m.ram.wf32(a, v);
            };
            if fl(self) & 4 != 0 {
                if fl(self) & 0x1000 != 0 {
                    add(self, sp + 8, 1.0);
                }
                if fl(self) & 0x4000 != 0 {
                    add(self, sp + 8, -1.0);
                }
                if fl(self) & 0x8000 != 0 {
                    let n = self.ram.ri32(0x001f_41bc).wrapping_sub(0x5b);
                    self.ram.wi32(0x001f_41bc, n);
                    self.f_11e1b8(n as u32);
                }
                if fl(self) & 0x2000 != 0 {
                    let n = self.ram.ri32(0x001f_41bc).wrapping_add(0x5b);
                    self.ram.wi32(0x001f_41bc, n);
                    self.f_11e1b8(n as u32);
                }
            } else {
                if fl(self) & 0x1000 != 0 {
                    add(self, sp + 4, -1.0);
                }
                if fl(self) & 0x4000 != 0 {
                    add(self, sp + 4, 1.0);
                }
                if fl(self) & 0x8000 != 0 {
                    add(self, sp, -1.0);
                }
                if fl(self) & 0x2000 != 0 {
                    add(self, sp, 1.0);
                }
            }
            if fl(self) & 0xf000 == 0 {
                break 'done 0;
            }
            if a4 == 0 {
                let v = self.ram.rv4(sp).map(|c| c * 3.0);
                self.ram.wv4(sp, v);
                for (bit, p) in [(8, a1), (2, a2)] {
                    if fl(self) & bit != 0 {
                        let (a, b) = (self.ram.rv4(p), self.ram.rv4(sp));
                        self.ram.wv4(p, std::array::from_fn(|k| a[k] + b[k]));
                    }
                }
            } else if a4 == 1 {
                let k = self.ram.rf32(0x0020_c14c);
                self.ram.wf32(sp, -self.ram.rf32(sp) * k);
                self.ram.wf32(sp + 4, self.ram.rf32(sp + 4) * k);
                let z = self.f_1ea918(-self.ram.rf32(sp + 8));
                let z = self.f_1e9550(z, 0x4008_0000_0000_0000);
                let z = self.f_1e9d20(z);
                self.ram.wf32(sp + 8, z);
                if fl(self) & 8 != 0 {
                    self.f_170dc0(a0, a1, a2, sp, 5.0);
                }
                if fl(self) & 2 != 0 {
                    self.f_170fa0(a0, a2, a1, sp, 5.0);
                }
            }
            0
        };
        self.motion_frame_leave(sp, 0x10);
        r
    }

    /// 0x1723b4: every loaded texture set freed (0x172488) whose flags (their bit 0x100 cleared first) share a bit
    /// with a0 (any set when a0 is 0) and none with a1: the count freed. The set list is the ring at 0x20f280
    /// (walked from its last node, 0x20f288), the record pool's pointer at 0x20f27c (0: no list, 0).
    pub(crate) fn f_1723b4(&mut self, a0: u32, a1: u32) -> u32 {
        if self.ram.r32(0x0020_f27c) == 0 {
            return 0;
        }
        let mut n = 0u32;
        let mut node = self.ram.r32(0x0020_f288);
        if self.ram.r32(node) == 1 {
            return 0;
        }
        loop {
            let next = self.ram.r32(node + 8);
            let rec = self.ram.r32(node);
            let flags = self.ram.r32(rec) & 0xffff_feff;
            self.ram.w32(rec, flags);
            if (a0 == 0 || a0 & flags != 0) && a1 & self.ram.r32(rec) == 0 {
                self.f_172488(rec);
                n += 1;
            }
            node = next;
            if self.ram.r32(node) == 1 {
                break;
            }
        }
        n
    }

    /// 0x172488: the texture set record a0 freed: the set count (0x20f278) down; a copy (flag 0x80) is unlinked from
    /// its original's list and frees its model copy (word 7) and packet (word 8); an original resets its copies'
    /// list and frees its model (7), packet (8), texture file (9), upload packet (0x10) and texture table (0xb). The
    /// record's flags, name and those words are cleared, it leaves the set ring and goes back to the record pool.
    /// Result: the word at the record's ring node's previous link (word 3), as the program reads it (0 for no
    /// record).
    pub(crate) fn f_172488(&mut self, a0: u32) -> u32 {
        if a0 == 0 {
            return 0;
        }
        let pool = 0x001f_4e78;
        self.ram.w16(0x0020_f278, self.ram.r16(0x0020_f278).wrapping_sub(1));
        let mut s1 = self.ram.r32(a0 + 0xc);
        if self.ram.r32(a0) & 0x80 != 0 {
            let node = a0 + 0x10;
            let (v1, v0) = (self.ram.r32(node + 4), self.ram.r32(node + 8));
            self.ram.w32(v1 + 8, v0);
            self.ram.w32(v0 + 4, v1);
            for w in [0x1c, 0x20] {
                let p = self.ram.r32(a0 + w);
                if p != 0 {
                    self.f_123424(pool, p);
                }
            }
        } else {
            let node = a0 + 0x10;
            self.ram.w32(a0 + 0x10, 1);
            self.ram.w32(node + 4, node);
            self.ram.w32(node + 8, node);
            for w in [0x1c, 0x20, 0x24, 0x40, 0x2c] {
                let p = self.ram.r32(a0 + w);
                if p != 0 {
                    self.f_123424(pool, p);
                }
            }
            s1 = self.ram.r32(a0 + 0xc);
        }
        self.ram.w32(a0, 0);
        self.ram.w8(a0 + 0x4c, 0);
        for w in [0x1c, 0x20, 0x24, 0x40, 0x2c] {
            self.ram.w32(a0 + w, 0);
        }
        let node = a0 + 4;
        let (v1, v0) = (self.ram.r32(node + 4), self.ram.r32(node + 8));
        self.ram.w32(v1 + 8, v0);
        self.ram.w32(v0 + 4, v1);
        let free = self.ram.r32(0x0020_f27c);
        self.ram.w32(a0.wrapping_sub(4), self.ram.r32(free));
        self.ram.w32(free, a0.wrapping_sub(4));
        self.ram.r32(s1)
    }

    /// 0x172604: a1 copies of the texture set a0 (flag 0x80 added, flags to 16 bits): each a record from the pool
    /// in the set ring and in a0's copies' list, a0's name, texture file, upload packet, table and sizes shared, a
    /// copy of its model's header and parts (0x80 bytes each) of its own; its parts marked (0x106ca4) and, with flag
    /// 1, its VU1 packet built (0x103bc4) in a block cut to size. The count made.
    pub(crate) fn f_172604(&mut self, a0: u32, a1: u32) -> u32 {
        let pool = 0x001f_4e78;
        let mut made = 0u32;
        let mut k = 0i32;
        if (a1 as i32) <= 0 {
            return 0;
        }
        loop {
            self.ram.w16(0x0020_f278, self.ram.r16(0x0020_f278).wrapping_add(1));
            let s0 = self.tex_record_take();
            let node = s0.wrapping_add(4);
            let head = self.ram.r32(0x0020_f284);
            let prev = self.ram.r32(head + 8);
            self.ram.w32(prev + 4, node);
            self.ram.w32(s0 + 4, s0);
            self.ram.w32(node + 4, head);
            self.ram.w32(node + 8, self.ram.r32(head + 8));
            self.ram.w32(head + 8, node);
            let child = s0 + 0x10;
            let list = self.ram.r32(a0 + 0x14);
            let prev = self.ram.r32(list + 8);
            self.ram.w32(prev + 4, child);
            self.ram.w32(s0 + 0x10, s0);
            self.ram.w32(child + 4, list);
            self.ram.w32(child + 8, self.ram.r32(list + 8));
            self.ram.w32(list + 8, child);
            self.f_17304c(s0 + 0x4c, a0 + 0x4c);
            self.ram.w32(s0, (self.ram.r32(a0) | 0x80) & 0xffff);
            self.ram.w32(s0 + 0x1c, 0);
            self.ram.w32(s0 + 0x20, 0);
            for w in [0x24, 0x40, 0x2c, 0x34, 0x30, 0x38] {
                self.ram.w32(s0 + w, self.ram.r32(a0 + w));
            }
            let src = self.ram.r32(a0 + 0x1c);
            let size = (self.ram.r32(src + 0xc) << 7).wrapping_add(0x30);
            let m = self.f_123544(pool, size);
            self.ram.w32(s0 + 0x1c, m);
            self.ram.w32(m, self.ram.r32(src));
            self.ram.w32(m + 4, self.ram.r32(src + 4));
            self.ram.w32(m + 8, m + 0x30);
            for w in (0xc..0x30).step_by(4) {
                self.ram.w32(m + w, self.ram.r32(src + w));
            }
            let mut i = 0u32;
            while i < self.ram.r32(m + 0xc) {
                let to = self.ram.r32(m + 8).wrapping_add(i << 7);
                let from = self.ram.r32(src + 8).wrapping_add(i << 7);
                self.ram.copy(to, from, 0x80);
                i += 1;
            }
            self.f_106ca4(s0);
            if self.ram.r32(s0) & 1 != 0 {
                let n = self.f_12381c(pool);
                let buf = self.f_123544(pool, n);
                self.ram.w32(s0 + 0x20, buf);
                let end = self.f_103bc4(self.ram.r32(s0 + 0x1c), buf);
                let at = self.ram.r32(s0 + 0x20);
                self.f_123788(pool, at, end.wrapping_sub(at));
            }
            k += 1;
            made += 1;
            if k >= a1 as i32 {
                break;
            }
        }
        made
    }

    /// 0x17298c: the texture set named a0 loaded with flags a1 (found again when loaded already, 0x172f14). The
    /// texture-memory cursor (0x20d2f8) is set by the flags (0x400: 0, 0x800: 0x1000, 0x1000: 0x600, 0x2000: 0x1d00,
    /// 0x4000: kept, else 0); "<a0>.ttm" (the model) and "<a0>.ti" (the textures) are read: none of both gives 0. The
    /// record is made (0x172c08); with a .ti its texture table (0x10f064, word 0xb), its size in blocks (word 0xc,
    /// added to the cursor), its image and CLUT counts (0xd, 0xe); flag 4 uploads the images now (0x10d84c) and frees
    /// the file, else the file is kept (word 9) and flag 2 builds its upload packet (0x10e378, size in word 10).
    /// The engine keeps a copy of the .ti's bytes by its table (`ti_copies`, what it draws the set's images from;
    /// there is no GS memory).
    pub(crate) fn f_17298c(&mut self, a0: u32, a1: u32) -> u32 {
        let found = self.f_172f14(a0);
        if found != 0 {
            return found;
        }
        let cursor = 0x0020_d2f8;
        if a1 & 0x400 != 0 {
            self.ram.w32(cursor, 0);
        } else if a1 & 0x800 != 0 {
            self.ram.w32(cursor, 0x1000);
        } else if a1 & 0x1000 != 0 {
            self.ram.w32(cursor, 0x600);
        } else if a1 & 0x2000 != 0 {
            self.ram.w32(cursor, 0x1d00);
        } else if a1 & 0x4000 == 0 {
            self.ram.w32(cursor, 0);
        }
        let sp = self.tex_frame_enter(0x200);
        let (ttm, ti_name) = (sp, sp + 0x100);
        self.f_1ebd30(ttm, 0x0020_d300, [a0, 0, 0, 0, 0, 0]);
        self.f_1ebd30(ti_name, 0x0020_d308, [a0, 0, 0, 0, 0, 0]);
        let model = self.f_11a09c(ttm);
        if model == 0 && self.f_11a3c0(ti_name) != 0 {
            self.tex_frame_leave(sp, 0x200);
            return 0;
        }
        let rec = self.f_172c08(model, a0, a1);
        let ti = self.f_11a124(ti_name);
        if ti != 0 {
            let table = self.f_10f064(ti, self.ram.r32(cursor), self.ram.r32(rec));
            self.ram.w32(rec + 0x2c, table);
            let size = self.f_10ec58(ti, 0xffff_ffff, self.ram.r32(rec));
            self.ram.w32(rec + 0x30, size);
            self.ram.w32(rec + 0x34, self.ram.ri16(ti + 6) as i32 as u32);
            self.ram.w32(rec + 0x38, self.ram.ri16(ti + 4) as i32 as u32);
            self.ram.w32(cursor, self.ram.r32(cursor).wrapping_add(size));
            self.tex_keep_ti(table, ti);
            if self.ram.r32(rec) & 4 != 0 {
                self.f_10d84c(ti);
                self.f_1ce850(0);
                self.f_123424(0x001f_4e78, ti);
                self.ram.w32(rec + 0x24, 0);
            } else {
                self.ram.w32(rec + 0x24, ti);
                if self.ram.r32(rec) & 2 != 0 {
                    let n = self.f_10e378(ti, rec + 0x3c);
                    self.ram.w32(rec + 0x28, n);
                }
            }
        }
        self.tex_frame_leave(sp, 0x200);
        rec
    }

    /// 0x172b44: the model a1 given to the set record a0 (word 7); a model is made usable (0x100ba4), its parts
    /// marked (0x106ca4), its texture places moved by the texture-memory cursor (0x107c78), and with flag 1 its VU1
    /// packet built (0x103bc4, or 0x103ccc with flag 0x200) in a block cut to its size (word 8). Result 1.
    pub(crate) fn f_172b44(&mut self, a0: u32, a1: u32) -> u32 {
        let pool = 0x001f_4e78;
        self.ram.w32(a0 + 0x1c, a1);
        if a1 != 0 {
            self.f_100ba4(a1);
            self.f_106ca4(a0);
            self.f_107c78(self.ram.r32(a0 + 0x1c), self.ram.r32(0x0020_d2f8));
            if self.ram.r32(a0) & 1 != 0 {
                let n = self.f_12381c(pool);
                let buf = self.f_123544(pool, n);
                self.ram.w32(a0 + 0x20, buf);
                let end = if self.ram.r32(a0) & 0x200 == 0 { self.f_103bc4(self.ram.r32(a0 + 0x1c), self.ram.r32(a0 + 0x20)) } else { self.f_103ccc(self.ram.r32(a0 + 0x1c), buf, 1) };
                let at = self.ram.r32(a0 + 0x20);
                self.f_123788(pool, at, end.wrapping_sub(at));
            }
        }
        1
    }

    /// 0x172c08: a new texture set record for the model a0, named a1 (its last 15 characters, 0x17304c), flags a2:
    /// taken from the record pool, put in the set ring (before the head 0x20f280's next), its copies' list empty, its
    /// words cleared, the model given (0x172b44). The record.
    pub(crate) fn f_172c08(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        self.ram.w16(0x0020_f278, self.ram.r16(0x0020_f278).wrapping_add(1));
        let s0 = self.tex_record_take();
        let node = s0.wrapping_add(4);
        let head = self.ram.r32(0x0020_f284);
        let prev = self.ram.r32(head + 8);
        self.ram.w32(prev + 4, node);
        self.ram.w32(s0 + 4, s0);
        self.ram.w32(node + 4, head);
        self.ram.w32(node + 8, self.ram.r32(head + 8));
        self.ram.w32(head + 8, node);
        let list = s0 + 0x10;
        self.ram.w32(s0 + 0x10, 1);
        self.ram.w32(list + 4, list);
        self.ram.w32(list + 8, list);
        self.f_17304c(s0 + 0x4c, a1);
        self.ram.w32(s0, a2);
        for w in [0x20, 0x24, 0x40, 0x2c, 0x34, 0x30, 0x38] {
            self.ram.w32(s0 + w, 0);
        }
        self.f_172b44(s0, a0);
        s0
    }

    /// 0x172ce4: unless a set named a0 is loaded, a box model (0x173270 with a1, a2, a3) made a set of that name.
    pub(crate) fn f_172ce4(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) {
        if self.f_172f14(a0) == 0 {
            let m = self.f_173270(a1, a2, a3);
            self.f_172c08(m, a0, 0);
        }
    }

    /// 0x172d54: unless a set named a0 is loaded, a checkered plane model (0x1738d0 with a1, a2, a3) made a set of
    /// that name.
    pub(crate) fn f_172d54(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) {
        if self.f_172f14(a0) == 0 {
            let m = self.f_1738d0(a1, a2, a3);
            self.f_172c08(m, a0, 0);
        }
    }

    /// 0x172dc4: unless a set named a0 is loaded, a sphere model (0x173fd0 with a1, a2, a3) made a set of that
    /// name.
    pub(crate) fn f_172dc4(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) {
        if self.f_172f14(a0) == 0 {
            let m = self.f_173fd0(a1, a2, a3);
            self.f_172c08(m, a0, 0);
        }
    }

    /// 0x172e34: unless a set named a0 is loaded, a cylinder model (0x173ff0 with a1, a2, a3) made a set of that
    /// name.
    pub(crate) fn f_172e34(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) {
        if self.f_172f14(a0) == 0 {
            let m = self.f_173ff0(a1, a2, a3);
            self.f_172c08(m, a0, 0);
        }
    }

    /// 0x172ea4: unless a set named a0 is loaded, a cone model (0x174010 with a1, a2, a3) made a set of that name.
    pub(crate) fn f_172ea4(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) {
        if self.f_172f14(a0) == 0 {
            let m = self.f_174010(a1, a2, a3);
            self.f_172c08(m, a0, 0);
        }
    }

    /// 0x172f14: the loaded texture set named a0 (its last 15 characters compared, 0x1730a0), walking the set ring
    /// from its last node (0x20f288): its record, 0 when none.
    pub(crate) fn f_172f14(&mut self, a0: u32) -> u32 {
        let mut node = self.ram.r32(0x0020_f288);
        if self.ram.r32(node) == 1 {
            return 0;
        }
        loop {
            let rec = self.ram.r32(node);
            if self.f_1730a0(rec + 0x4c, a0) == 0 {
                return rec;
            }
            node = self.ram.r32(node + 8);
            if self.ram.r32(node) == 1 {
                return 0;
            }
        }
    }

    /// 0x17304c: strcpy of the string a1's last 15 characters (all of it when shorter) to a0.
    pub(crate) fn f_17304c(&mut self, a0: u32, a1: u32) {
        let n = self.f_1ec4d8(a1);
        let mut s = a1;
        if (n as i32) >= 0x10 {
            s = s.wrapping_add(n.wrapping_sub(0xf));
        }
        self.f_1ec3c4(a0, s);
    }

    /// 0x1730a0: strcmp of a0 with the string a1's last 15 characters (all of it when shorter).
    pub(crate) fn f_1730a0(&mut self, a0: u32, a1: u32) -> u32 {
        let n = self.f_1ec4d8(a1);
        let mut s = a1;
        if (n as i32) >= 0x10 {
            s = s.wrapping_add(n.wrapping_sub(0xf));
        }
        self.f_1ebf10(a0, s)
    }

    /// 0x173270: a box model (TTM in a new heap block of 0x832 bytes) from the corner a0 to the corner a1 (float
    /// vectors), colour a2: one part (identity matrix, its bounds a0..a1 and their middle) of 12 flat triangles
    /// (kind 0x1a, the corner indices from the table at 0x2031d8) over 24 vertices (the six faces' corners, each
    /// with its face's normal). The model.
    pub(crate) fn f_173270(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        let m = self.f_123544(0x001f_4e78, 0x832);
        for (o, v) in [(0, 0x20), (4, 0), (8, 0x30), (0xc, 1), (0x10, 0x230), (0x14, 0x30), (0x18, 0x830), (0x1c, 0), (0x20, 0x830), (0x24, 0), (0x28, 0x830), (0x2c, 1)] {
            self.ram.w32(m + o, v);
        }
        self.ram.w16(m + 0x830, 0);
        let part = m + 0x30;
        let verts = m + 0x230;
        self.tex_part_header(m, part, 0xc);
        for k in 0..3 {
            self.ram.w32(part + 0x50 + 4 * k, self.ram.r32(a0 + 4 * k));
        }
        self.ram.w32(part + 0x5c, 0);
        for k in 0..3 {
            self.ram.w32(part + 0x60 + 4 * k, self.ram.r32(a1 + 4 * k));
        }
        self.ram.w32(part + 0x6c, 0);
        let (lo, hi) = (self.ram.rv4(part + 0x50), self.ram.rv4(part + 0x60));
        let sum: [f32; 4] = std::array::from_fn(|k| lo[k] + hi[k]);
        self.ram.wv4(part + 0x70, sum);
        let mid = self.ram.rv4(part + 0x70).map(|v| v * 0.5);
        self.ram.wv4(part + 0x70, mid);
        let mut prim = m.wrapping_add(self.ram.r32(part + 4));
        for k in 0..0xc {
            self.ram.w8(prim, 0x1a);
            self.ram.w8(prim + 1, 1);
            self.ram.w8(prim + 2, 0);
            self.ram.w8(prim + 3, 0);
            self.ram.w32(prim + 0x10, a2);
            for j in 0..3 {
                let idx = self.ram.ri8(0x0020_31d8 + 3 * k + j) as i32;
                self.ram.w32(prim + 0x14 + 4 * j, (idx << 5) as u32);
            }
            prim += 0x20;
        }
        // the corners (x, y, z from a0 = 0 or a1 = 1) of the 24 vertices, w 1
        const CORNERS: [[u8; 3]; 24] = [
            [0, 0, 0],
            [1, 0, 0],
            [0, 1, 0],
            [1, 1, 0],
            [0, 1, 0],
            [1, 1, 0],
            [0, 1, 1],
            [1, 1, 1],
            [0, 1, 1],
            [1, 1, 1],
            [0, 0, 1],
            [1, 0, 1],
            [0, 0, 1],
            [1, 0, 1],
            [0, 0, 0],
            [1, 0, 0],
            [1, 0, 0],
            [1, 0, 1],
            [1, 1, 0],
            [1, 1, 1],
            [0, 0, 1],
            [0, 0, 0],
            [0, 1, 1],
            [0, 1, 0],
        ];
        for (i, c) in CORNERS.iter().enumerate() {
            let v = verts + 0x20 * i as u32;
            for k in 0..3 {
                let from = if c[k as usize] == 0 { a0 } else { a1 };
                self.ram.w32(v + 0x10 + 4 * k, self.ram.r32(from + 4 * k));
            }
            self.ram.wf32(v + 0x1c, 1.0);
        }
        // the faces' normals, four vertices each
        const NORMALS: [[f32; 4]; 6] = [[0.0, 0.0, 1.0, 0.0], [0.0, -1.0, 0.0, 0.0], [0.0, 0.0, -1.0, 0.0], [0.0, 1.0, 0.0, 0.0], [-1.0, 0.0, 0.0, 0.0], [1.0, 0.0, 0.0, 0.0]];
        for (f, n) in NORMALS.iter().enumerate() {
            for i in 0..4 {
                self.ram.wv4(verts + 0x80 * f as u32 + 0x20 * i, *n);
            }
        }
        m
    }

    /// 0x1738d0: a checkered plane model (TTM in a new heap block): a grid of 2 x a1 cells a side over the extents
    /// a0 (float vector) in the plane a2 picks (0 / 1: y z, normal -x / +x; 2 / 3: x z, normal -y / +y; 4 / 5: x y,
    /// normal -z / +z; other values leave the bounds and vertices unwritten), each cell two flat triangles (kind
    /// 0x1a) coloured 0x80323264 / 0x80326432 alternately. The model.
    pub(crate) fn f_1738d0(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        let n = a1 as i32;
        let s3 = n.wrapping_mul(2);
        let s4 = s3.wrapping_mul(s3).wrapping_mul(2);
        let side = s3.wrapping_add(1);
        let s5 = side.wrapping_mul(side).wrapping_mul(2);
        let colours: [u32; 2] = [0x8032_3264, 0x8032_6432];
        let s1 = (s4 << 5).wrapping_add(0xb0);
        let s0 = s1.wrapping_add(s5 << 5);
        let m = self.f_123544(0x001f_4e78, s0.wrapping_add(2) as u32);
        for (o, v) in [(0, 0x20), (4, 0), (8, 0x30), (0xc, 1), (0x10, s1), (0x14, s5), (0x18, s0), (0x1c, 0), (0x20, s0), (0x24, 0), (0x28, s0), (0x2c, 1)] {
            self.ram.w32(m + o, v as u32);
        }
        self.ram.w16(m.wrapping_add(s0 as u32), 0);
        let part = m.wrapping_add(self.ram.r32(m + 8));
        let verts = m.wrapping_add(self.ram.r32(m + 0x10));
        self.tex_part_header(m, part, s4 as u32);
        let size = |s: &Self, k: u32| s.ram.rf32(a0 + 4 * k);
        let bounds = match a2 {
            0 | 1 => Some([0.0, -size(self, 1), -size(self, 2), 0.0, 0.0, size(self, 1), size(self, 2)]),
            2 | 3 => Some([-size(self, 0), 0.0, -size(self, 2), 0.0, size(self, 0), 0.0, size(self, 2)]),
            4 | 5 => Some([-size(self, 0), -size(self, 1), 0.0, 0.0, size(self, 0), size(self, 1), 0.0]),
            _ => None,
        };
        if let Some(b) = bounds {
            for (k, v) in b.iter().enumerate() {
                self.ram.wf32(part + 0x50 + 4 * k as u32, *v);
            }
            self.ram.w32(part + 0x6c, 0);
        }
        for k in 0..4 {
            self.ram.w32(part + 0x70 + 4 * k, 0);
        }
        // the cells' triangles: the first halves, then the second halves
        let row = s3.wrapping_add(1);
        let base = m.wrapping_add(self.ram.r32(part + 4));
        for half in 0..2 {
            let mut prim = if half == 0 { base } else { base.wrapping_add(((0x20i32.wrapping_mul(s4)) >> 1) as u32) };
            let mut t = 0;
            while t < s4 >> 1 {
                let (r, c) = if s3 == 0 { (0, 0) } else { (t / s3, t % s3) };
                let colour = colours[((c & 1) ^ (r & 1)) as usize];
                self.ram.w8(prim, 0x1a);
                self.ram.w8(prim + 1, 1);
                self.ram.w8(prim + 2, 0);
                self.ram.w8(prim + 3, 0);
                self.ram.w32(prim + 0x10, colour);
                let at = r.wrapping_mul(row).wrapping_add(c);
                let (i0, i1, i2) = if half == 0 { (at, at + 1, at + row) } else { (at + 1, at + row + 1, at + row) };
                self.ram.w32(prim + 0x14, (i0 << 5) as u32);
                self.ram.w32(prim + 0x18, (i1 << 5) as u32);
                self.ram.w32(prim + 0x1c, (i2 << 5) as u32);
                t += 1;
                prim += 0x20;
            }
        }
        // the vertices: the grid's points, then the normals
        let nf = n as f32;
        let count = s5 / 2;
        for t in 0..count.max(0) {
            let (r, c) = if row == 0 { (0, 0) } else { (t / row, t % row) };
            let v = verts + (t << 5) as u32;
            let at = |s: &Self, k: u32, i: i32| {
                let e = s.ram.rf32(a0 + 4 * k);
                -e + e / nf * i as f32
            };
            let p = match a2 {
                0 | 1 => Some([0.0, at(self, 1, c), at(self, 2, r)]),
                2 | 3 => Some([at(self, 0, c), 0.0, at(self, 2, r)]),
                4 | 5 => Some([at(self, 0, c), at(self, 1, r), 0.0]),
                _ => None,
            };
            if let Some(p) = p {
                self.ram.wf32(v + 0x10, p[0]);
                self.ram.wf32(v + 0x14, p[1]);
                self.ram.wf32(v + 0x18, p[2]);
                self.ram.wf32(v + 0x1c, 1.0);
            }
        }
        for t in 0..count.max(0) {
            let v = verts + (t << 5) as u32;
            let nrm = match a2 {
                0 => Some([-1.0, 0.0, 0.0]),
                1 => Some([1.0, 0.0, 0.0]),
                2 => Some([0.0, -1.0, 0.0]),
                3 => Some([0.0, 1.0, 0.0]),
                4 => Some([0.0, 0.0, -1.0]),
                5 => Some([0.0, 0.0, 1.0]),
                _ => None,
            };
            if let Some(q) = nrm {
                self.ram.wf32(v, q[0]);
                self.ram.wf32(v + 4, q[1]);
                self.ram.wf32(v + 8, q[2]);
                self.ram.w32(v + 0xc, 0);
            }
        }
        m
    }

    /// 0x173fd0: a sphere model (0x174030 with the vertex function 0x1745f4).
    pub(crate) fn f_173fd0(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        self.f_174030(a0, a1, a2, 0x0017_45f4)
    }

    /// 0x173ff0: a cylinder model (0x174030 with the vertex function 0x17470c).
    pub(crate) fn f_173ff0(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        self.f_174030(a0, a1, a2, 0x0017_470c)
    }

    /// 0x174010: a cone model (0x174030 with the vertex function 0x1747c8).
    pub(crate) fn f_174010(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        self.f_174030(a0, a1, a2, 0x0017_47c8)
    }

    /// 0x174030: a model of a surface (TTM in a new heap block) from the vertex function a3 (the program's function
    /// pointer: 0x1745f4 sphere, 0x17470c cylinder, 0x1747c8 cone) over a grid of 2 x a1 + 2 points a side, sizes a0
    /// (float vector, the part's bounds -a0..a0), colour a2: two flat triangles (kind 0x1a) a cell, the vertices and
    /// their normals made by 0x17446c. The model.
    pub(crate) fn f_174030(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) -> u32 {
        let n = a1 as i32;
        let s4 = n.wrapping_mul(2).wrapping_add(2);
        let s6 = n.wrapping_mul(n.wrapping_mul(4)).wrapping_mul(2);
        let s2 = s4.wrapping_mul(s4).wrapping_mul(2);
        let s1 = (s6 << 5).wrapping_add(0xb0);
        let s0 = s1.wrapping_add(s2 << 5);
        let m = self.f_123544(0x001f_4e78, s0.wrapping_add(2) as u32);
        for (o, v) in [(0, 0x20), (4, 0), (8, 0x30), (0xc, 1), (0x10, s1), (0x14, s2), (0x18, s0), (0x1c, 0), (0x20, s0), (0x24, 0), (0x28, s0), (0x2c, 1)] {
            self.ram.w32(m + o, v as u32);
        }
        self.ram.w16(m.wrapping_add(s0 as u32), 0);
        let part = m.wrapping_add(self.ram.r32(m + 8));
        let verts = m.wrapping_add(self.ram.r32(m + 0x10));
        self.tex_part_header(m, part, s6 as u32);
        for k in 0..3 {
            self.ram.wf32(part + 0x50 + 4 * k, -self.ram.rf32(a0 + 4 * k));
        }
        self.ram.w32(part + 0x5c, 0);
        for k in 0..3 {
            self.ram.wf32(part + 0x60 + 4 * k, self.ram.rf32(a0 + 4 * k));
        }
        for k in 0..5 {
            self.ram.w32(part + 0x6c + 4 * k, 0);
        }
        let colour = a2.to_le_bytes();
        let cols = n.wrapping_mul(2);
        let base = m.wrapping_add(self.ram.r32(part + 4));
        for half in 0..2 {
            let mut prim = if half == 0 { base } else { base.wrapping_add((0x20i32.wrapping_mul(s6) >> 1) as u32) };
            let mut t = 0;
            while t < s6 >> 1 {
                let (r, c) = if cols == 0 { (0, 1) } else { (t / cols, t % cols + 1) };
                self.ram.w8(prim, 0x1a);
                self.ram.w8(prim + 1, 1);
                self.ram.w8(prim + 2, 0);
                self.ram.w8(prim + 3, 0);
                self.ram.write(prim + 0x10, &colour);
                let (i0, i1, i2) = if half == 0 {
                    let a = r.wrapping_mul(s4).wrapping_add(s4).wrapping_add(c);
                    (a, (r + 2).wrapping_mul(s4).wrapping_add(c), a + 1)
                } else {
                    let a = (r + 2).wrapping_mul(s4).wrapping_add(c);
                    (a, a + 1, r.wrapping_mul(s4).wrapping_add(s4).wrapping_add(c).wrapping_add(1))
                };
                self.ram.w32(prim + 0x14, (i0 << 5) as u32);
                self.ram.w32(prim + 0x18, (i1 << 5) as u32);
                self.ram.w32(prim + 0x1c, (i2 << 5) as u32);
                t += 1;
                prim += 0x20;
            }
        }
        self.f_17446c(verts + 0x10, verts, a1, a0, a3);
        m
    }

    /// 0x1743b4: the vector a1 (xyz) normalized into a0 when its length is above 0 (w left): the length.
    pub(crate) fn f_1743b4(&mut self, a0: u32, a1: u32) -> f32 {
        let (x, y, z) = (self.ram.rf32(a1), self.ram.rf32(a1 + 4), self.ram.rf32(a1 + 8));
        let l2 = x * x + y * y + z * z;
        let mut len = l2.sqrt();
        if len.is_nan() {
            len = self.f_1e59c8(l2);
        }
        if 0.0 < len {
            let k = super::ps2_div(1.0, len);
            let x = k * self.ram.rf32(a1);
            self.ram.wf32(a0, x);
            let y = k * self.ram.rf32(a1 + 4);
            self.ram.wf32(a0 + 4, y);
            let z = k * self.ram.rf32(a1 + 8);
            self.ram.wf32(a0 + 8, z);
        }
        len
    }

    /// 0x17446c: the vertices of a generated surface: for each grid point (row and column from -a2 - 1 to a2) the
    /// vertex function a4 (the program's function pointer, called with column, row, a2, the sizes a3 and the
    /// vertex) writes its position into a0's array (0x20 apart), its normal (a1's array) is the cross product of its
    /// differences to the previous point and to the one a row back, normalized (0x1743b4), the position's direction
    /// when that is zero.
    pub(crate) fn f_17446c(&mut self, a0: u32, a1: u32, a2: u32, a3: u32, a4: u32) {
        let n = a2 as i32;
        let mut s4: i32 = 0;
        let mut row = !n;
        while row <= n {
            let mut col = n.wrapping_neg().wrapping_sub(1);
            while col <= n {
                let at = a0.wrapping_add((s4 << 5) as u32);
                if self.prog_call(a4, [col as u32, row as u32, a2, a3, at, 0, 0, 0], [0.0; 8]).is_none() {
                    self.not_ported(a4);
                }
                let p = self.ram.rv4(at);
                let q = self.ram.rv4(at.wrapping_sub(0x20));
                let d1: [f32; 4] = std::array::from_fn(|k| p[k] - q[k]);
                let back = a0.wrapping_add((s4.wrapping_sub(n.wrapping_mul(2)) << 5) as u32).wrapping_sub(0x40);
                let q = self.ram.rv4(back);
                let d2: [f32; 4] = std::array::from_fn(|k| p[k] - q[k]);
                let nrm = [d1[1] * d2[2] - d2[1] * d1[2], d1[2] * d2[0] - d2[2] * d1[0], d1[0] * d2[1] - d2[0] * d1[1], 0.0];
                let out = a1.wrapping_add((s4 << 5) as u32);
                self.ram.wv4(out, nrm);
                if self.f_1743b4(out, out) == 0.0 {
                    self.f_1743b4(out, at);
                }
                col += 1;
                s4 += 1;
            }
            row += 1;
        }
    }

    /// 0x1775fc: the motion player a0 started on motion a2 of the motion set a1 at the rate f12 (0: the motion's
    /// own): its step and blend (+0x10, +0x1c) set to 0x20c1b0, a pending mirror (flag 0x200) applied (flag 4
    /// toggled), then the set's motion lists (+0x3c, +0x40 of them) tried in turn (0x177c68): the index of the
    /// list that has the motion, -1 when none.
    pub(crate) fn f_1775fc(&mut self, a0: u32, a1: u32, a2: u32, f12: f32) -> u32 {
        let c = self.ram.rf32(0x0020_c1b0);
        self.ram.wf32(a0 + 0x10, c);
        self.ram.wf32(a0 + 0x1c, c);
        let v1 = self.ram.r32(a0);
        if v1 & 0x200 != 0 {
            self.ram.w32(a0, (v1 & !0x200) ^ 4);
        }
        let mut s0 = 0i32;
        while s0 < self.ram.ri32(a1 + 0x40) {
            let list = self.ram.r32(self.ram.r32(a1 + 0x3c).wrapping_add(4 * s0 as u32));
            if self.f_177c68(a0, list, a2, f12) != 0 {
                return s0 as u32;
            }
            s0 += 1;
        }
        -1i32 as u32
    }

    /// 0x177abc: whether the motion set a0 has the motion a1 in one of its motion lists (+0x3c, +0x40 of them;
    /// 0x177c1c): 1 or 0.
    pub(crate) fn f_177abc(&mut self, a0: u32, a1: u32) -> u32 {
        let mut s0 = 0i32;
        while s0 < self.ram.ri32(a0 + 0x40) {
            let list = self.ram.r32(self.ram.r32(a0 + 0x3c).wrapping_add(4 * s0 as u32));
            if self.f_177c1c(list, a1) != 0 {
                return 1;
            }
            s0 += 1;
        }
        0
    }

    /// 0x177c1c: the motion a1 of the motion list a0 (+4 the first number, +6 the count, +8 the motions' table):
    /// its data, 0 when the list is none or a1 is outside it.
    pub(crate) fn f_177c1c(&mut self, a0: u32, a1: u32) -> u32 {
        if a0 == 0 {
            return 0;
        }
        let first = self.ram.ri16(a0 + 4) as i32;
        let n = a1 as i32;
        if n < first || n >= first + self.ram.ri16(a0 + 6) as i32 {
            return 0;
        }
        self.ram.r32(self.ram.r32(a0 + 8).wrapping_add((n.wrapping_sub(self.ram.ri16(a0 + 4) as i32) as u32) << 2))
    }

    /// 0x177c68: the motion player a0 started on the motion a2 of the motion list a1 at the rate f12 (0: the
    /// motion's own, its +8): the motion (+0x20, 0 when not in the list), its number (+0x24), the rate (+0x18);
    /// the channels reset first when not yet (flag 0x80, 0x1782f4), flag 2 cleared, then the channels bound
    /// (0x177d3c): its result, 0 when there is no such motion.
    pub(crate) fn f_177c68(&mut self, a0: u32, a1: u32, a2: u32, f12: f32) -> u32 {
        if a1 == 0 {
            return 0;
        }
        self.ram.w32(a0 + 0x20, 0);
        let first = self.ram.ri16(a1 + 4) as i32;
        let n = a2 as i32;
        if n < first || n >= first + self.ram.ri16(a1 + 6) as i32 {
            return 0;
        }
        let m = self.ram.r32(self.ram.r32(a1 + 8).wrapping_add((n.wrapping_sub(self.ram.ri16(a1 + 4) as i32) as u32) << 2));
        if m == 0 {
            return 0;
        }
        self.ram.w32(a0 + 0x20, m);
        self.ram.w32(a0 + 0x24, a2);
        if f12 == 0.0 {
            self.ram.w32(a0 + 0x18, self.ram.r32(m + 8));
        } else {
            self.ram.wf32(a0 + 0x18, f12);
        }
        if self.ram.r32(a0) & 0x80 == 0 {
            self.f_1782f4(a0);
        }
        self.ram.w32(a0, self.ram.r32(a0) & !2);
        self.f_177d3c(a0)
    }

    /// 0x179a84: the motion players of the list at 0x20f2a0 (node: +0 the player, +8 the next; the end node's
    /// player word is 1) whose flags have one of a0's bits (any when a0 is 0) and none of a1's freed (0x179b44):
    /// their count (0 when the pool 0x20f294 is not set up).
    pub(crate) fn f_179a84(&mut self, a0: u32, a1: u32) -> u32 {
        if self.ram.r32(0x0020_f294) == 0 {
            return 0;
        }
        let mut node = self.ram.r32(0x0020_f2a0);
        let mut n = 0u32;
        if self.ram.r32(node) == 1 {
            return 0;
        }
        loop {
            let next = self.ram.r32(node + 8);
            let pl = self.ram.r32(node);
            let f = self.ram.r32(pl);
            if (a0 == 0 || a0 & f != 0) && a1 & f == 0 {
                n += 1;
                self.f_179b44(pl);
            }
            node = next;
            if self.ram.r32(node) == 1 {
                break;
            }
        }
        n
    }

    /// 0x179b44: the motion player a0 freed: the count at 0x20f290 (u16) less one, its flags and +0x14 (byte)
    /// cleared, its buffer (+0x10) given back to the pool 0x1f4e78, unlinked from its neighbours (+8, +0xc: the
    /// first's +8 takes the second, the second's +4 the first) and its block (a0 - 4) pushed on the free list at
    /// 0x20f294. Its result: the word +0xc pointed at before the unlink (0 for no player: the program leaves its
    /// caller's v0).
    pub(crate) fn f_179b44(&mut self, a0: u32) -> u32 {
        if a0 == 0 {
            return 0;
        }
        let s1 = self.ram.r32(a0 + 0xc);
        let c = self.ram.r16(0x0020_f290).wrapping_sub(1);
        self.ram.w16(0x0020_f290, c);
        self.ram.w32(a0, 0);
        self.ram.w8(a0 + 0x14, 0);
        let b = self.ram.r32(a0 + 0x10);
        if b != 0 {
            self.f_123424(0x001f_4e78, b);
        }
        self.ram.w32(a0 + 0x10, 0);
        let (v1, v0) = (self.ram.r32(a0 + 8), self.ram.r32(a0 + 0xc));
        self.ram.w32(v1 + 8, v0);
        self.ram.w32(v0 + 4, v1);
        let fl = self.ram.r32(0x0020_f294);
        self.ram.w32(a0 - 4, self.ram.r32(fl));
        self.ram.w32(fl, a0 - 4);
        self.ram.r32(s1)
    }

    /// 0x17b534: a DMA channel started (sceDmaSend's last step on the channel registers at a0: its tag address
    /// +0x30 = a1 unless it is -1, QWC 0, D_STAT's bit for the channel, D_PCR for GIF, CHCR in chain mode). Only
    /// hardware registers (0x1000xxxx) are written: the DMA kick has no effect for the engine and is left out.
    /// The signature's a2, a3 and f12 are not the program's (it reads a0 and a1).
    pub(crate) fn f_17b534(&mut self, a0: u32, a1: u32, a2: u32, a3: u64, f12: f32) {
        let _ = (a0, a1, a2, a3, f12);
    }

    /// 0x17b808: a GIF packet setting ALPHA_1 built at a0 (the DMA tag 0x10000002 / 0x11000000 + 0x50000002, the
    /// A+D GIF tag from 0x1f6f40, the register 0x42 at +0x28) with the blend form a2 (0..9: 4, 0x48, 0x42, 0x48,
    /// 0x42, 0x44, 4, 0x49, 0x46, 0x4a at +0x20; another form leaves +0x20 as it was): the address after it
    /// (a0 + 0x30). The packet stays in RAM for the caller to send.
    pub(crate) fn f_17b808(&mut self, a0: u32, a1: u32, a2: u32, a3: u64) -> u32 {
        let _ = (a1, a3);
        self.motion_alpha_packet(a0, 0x001f_6f40);
        const FORMS: [u64; 10] = [4, 0x48, 0x42, 0x48, 0x42, 0x44, 4, 0x49, 0x46, 0x4a];
        if let Some(&v) = FORMS.get(a2 as usize) {
            self.ram.w64(a0 + 0x20, v);
        }
        a0 + 0x30
    }

    /// 0x17b8c0: 0x17b808 with the fixed-alpha forms (GIF tag from 0x1f6f50; +0x20: 0x24, then FIX = a3's low word
    /// << 32 with 0x68, 0x62, 0x68, 0x62, 0x64, 0x24, 0x69, 0x66, and 0x6a): a0 + 0x30.
    pub(crate) fn f_17b8c0(&mut self, a0: u32, a1: u32, a2: u32, a3: u64) -> u32 {
        let _ = a1;
        self.motion_alpha_packet(a0, 0x001f_6f50);
        let fix = a3 << 32;
        const FORMS: [u64; 10] = [0x24, 0x68, 0x62, 0x68, 0x62, 0x64, 0x24, 0x69, 0x66, 0x6a];
        if let Some(&v) = FORMS.get(a2 as usize) {
            let v = if a2 == 0 || a2 == 9 { v } else { fix | v };
            self.ram.w64(a0 + 0x20, v);
        }
        a0 + 0x30
    }

    /// 0x1acc78: a menu / screen element's (`a0`) frame: its command list (+0x1c; +0x18 the loop mark) run
    /// unless it waits (+0x20 / +0x24 counted down) or is not running (+4 must have 0x10000 and not 0x400000),
    /// then its animations stepped. Commands (word codes): 1 the rectangle +0x38.. and a wait (+0x24), stop;
    /// 2 the colour fade to a colour (+0x7c) over n frames (+0x28, flag 0x20000); 4 the scale (+0x70) to a value
    /// over n frames (+0x74, flag 0x40000); 8 the two sizes (+0x60 / +0x68) over n frames (flag 0x80000); 0x10 a
    /// move (+0x90 kind, +0x94 frames, flag 0x100000: see 0x1acc78's `flow_fx_move`); 0x20 a vector copied
    /// between the element's eight vector slots; 0x40 the loop mark; 0x80 back to it; 0x100 a jump into the code
    /// (+8's task's code base); 0x200 a jump taken by chance (percent); 0x400 a wait, stop; 0x800 a random wait,
    /// stop; 0x1000 / 0x2000 flags +4 set / cleared; 0x4000 / 0x8000 flags +0x34 set / cleared; 0x10000 / 0x20000
    /// the element's text (+0x88, the scale +0x5c 1, skipped by words); 0x40000 a jump when pad 0 / 1 / 3's
    /// pressed buttons meet a mask; 0x80000 a spawn point (+0x110.., script +0x8c, flag 0x1000000); 0x100000 the
    /// image (+0x14, +0x10 from +0xc's table +0x2c, 0x24 bytes each); 0x200000 the element stopped (+4 0x400000),
    /// stop; 0x400000 +0 = 0xf0, stop; any other code stops. Then the animations: the colour bytes stepped
    /// toward the target (divided by the frames left), the scale and sizes stepped, the move stepped (by its
    /// kind: a velocity, an ease toward the target, an orbit (the sine table at gp - 0x7a1c) turning or easing),
    /// a fall (+0x104 the speed, the gravity at gp - 0x7c2c), and with flag 0x1000000 once the position passes
    /// the spawn point on every set axis: the script (+8's task's +0x20 code, entry +0x8c, priority 0xc) started
    /// there (0x149bd8, its +0x68.. the position) and run once. (Where the program would loop forever on a list
    /// error, a pad index above 2 or a move kind with no known bit, the list is stopped instead; the copy
    /// command keeps the previous slot for an index above 7 as the program does, slot 0 before any.)
    pub(crate) fn f_1acc78(&mut self, a0: u32, a1: u32) {
        // a1: op 20.0c passes 0; the program never reads it before overwriting it
        let _ = a1;
        let o = a0;
        if self.ram.r32(o + 0x1c) == 0 {
            return;
        }
        'run: {
            let w = self.ram.r32(o + 0x20);
            if w != 0 {
                self.ram.w32(o + 0x20, w.wrapping_sub(1));
                break 'run;
            }
            if self.ram.r32(o + 4) & 0x41_0000 != 0x1_0000 {
                break 'run;
            }
            let w = self.ram.r32(o + 0x24);
            if w != 0 {
                self.ram.w32(o + 0x24, w.wrapping_sub(1));
                break 'run;
            }
            let (mut s5, mut s6) = (o + 0x50, o + 0x50);
            loop {
                let cmd = self.ram.r32(o + 0x1c);
                let arg = |m: &Self, i: u32| m.ram.r32(cmd.wrapping_add(4 * i));
                let next = |m: &mut Self, n: u32| m.ram.w32(o + 0x1c, cmd.wrapping_add(n));
                let base = |m: &Self| m.ram.r32(m.ram.r32(m.ram.r32(o + 8) + 0x10) + 0x5c);
                match self.ram.r32(cmd) {
                    0x800 => {
                        let r = self.f_1ebc38();
                        let (lo, hi) = (arg(self, 1), arg(self, 2));
                        let v = (hi.wrapping_sub(lo).wrapping_mul(r & 0x7fff)) as i32;
                        let v = if v > -1 { v } else { v.wrapping_add(0x7fff) };
                        self.ram.w32(o + 0x20, ((v >> 15) as u32).wrapping_add(lo));
                        next(self, 0xc);
                        break 'run;
                    }
                    1 => {
                        for k in 0..4u32 {
                            let v = arg(self, 1 + k);
                            self.ram.w32(o + 0x38 + 4 * k, v);
                        }
                        let v = arg(self, 5);
                        self.ram.w32(o + 0x24, v);
                        next(self, 0x18);
                        break 'run;
                    }
                    2 => {
                        let n = arg(self, 1);
                        self.ram.w32(o + 0x28, n);
                        let c = arg(self, 2);
                        self.ram.w32(o + 0x7c, c);
                        if n == 0 {
                            self.ram.w32(o + 0x78, c);
                        } else {
                            self.ram.w32(o + 4, self.ram.r32(o + 4) | 0x2_0000);
                        }
                        next(self, 0xc);
                    }
                    4 => {
                        let n = arg(self, 1);
                        self.ram.w32(o + 0x2c, n);
                        let v = arg(self, 2) as i32 as f32;
                        self.ram.wf32(o + 0x74, v / n as i32 as f32);
                        if n == 0 {
                            self.ram.wf32(o + 0x70, arg(self, 2) as i32 as f32);
                        } else {
                            self.ram.w32(o + 4, self.ram.r32(o + 4) | 0x4_0000);
                        }
                        next(self, 0xc);
                    }
                    8 => {
                        let n = arg(self, 1);
                        self.ram.w32(o + 0x30, n);
                        if n == 0 {
                            self.ram.wf32(o + 0x60, self.ram.rf32(cmd + 8));
                            self.ram.wf32(o + 0x68, self.ram.rf32(cmd + 0xc));
                            self.ram.w32(o + 4, self.ram.r32(o + 4) & 0xfff7_ffff);
                        } else {
                            let nf = self.ram.ri32(o + 0x30) as f32;
                            self.ram.wf32(o + 0x64, self.ram.rf32(cmd + 8) / nf);
                            self.ram.wf32(o + 0x6c, self.ram.rf32(cmd + 0xc) / nf);
                            self.ram.w32(o + 4, self.ram.r32(o + 4) | 0x8_0000);
                        }
                        next(self, 0x10);
                    }
                    0x10 => {
                        if !self.flow_fx_move(o, cmd) {
                            break 'run;
                        }
                    }
                    0x20 => {
                        let slot = |i: u32, old: u32| match i {
                            0 => o + 0x50,
                            1..=7 => o + 0x90 + 0x10 * i,
                            _ => old,
                        };
                        s6 = slot(arg(self, 1), s6);
                        s5 = slot(arg(self, 2), s5);
                        self.ram.copy(s6, s5, 16);
                        next(self, 0xc);
                    }
                    0x40 => {
                        let c = cmd.wrapping_add(4);
                        self.ram.w32(o + 0x1c, c);
                        self.ram.w32(o + 0x18, c);
                    }
                    0x80 => {
                        let c = self.ram.r32(o + 0x18);
                        self.ram.w32(o + 0x1c, c);
                    }
                    0x100 => {
                        let to = arg(self, 1).wrapping_add(base(self));
                        self.ram.w32(o + 0x1c, to);
                    }
                    0x200 => {
                        let r = self.f_1ebc38();
                        let v = ((r & 0x7fff).wrapping_mul(100)) as i32;
                        let v = if v > -1 { v } else { v.wrapping_add(0x7fff) };
                        if (v >> 15) < arg(self, 1) as i32 {
                            let to = arg(self, 2).wrapping_add(base(self));
                            self.ram.w32(o + 0x1c, to);
                        } else {
                            next(self, 0xc);
                        }
                    }
                    0x400 => {
                        let v = arg(self, 1);
                        self.ram.w32(o + 0x20, v);
                        next(self, 8);
                        break 'run;
                    }
                    0x1000 => {
                        self.ram.w32(o + 4, self.ram.r32(o + 4) | arg(self, 1));
                        next(self, 8);
                    }
                    0x2000 => {
                        self.ram.w32(o + 4, !arg(self, 1) & self.ram.r32(o + 4));
                        next(self, 8);
                    }
                    0x4000 => {
                        self.ram.w32(o + 0x34, self.ram.r32(o + 0x34) | arg(self, 1));
                        next(self, 8);
                    }
                    0x8000 => {
                        self.ram.w32(o + 0x34, !arg(self, 1) & self.ram.r32(o + 0x34));
                        next(self, 8);
                    }
                    0x1_0000 | 0x2_0000 => {
                        let t = cmd.wrapping_add(4);
                        self.ram.w32(o + 0x1c, t);
                        self.ram.w32(o + 0x88, t);
                        self.ram.wf32(o + 0x5c, 1.0);
                        let full = |w: u32| w & 0xff != 0 && w & 0xff00 != 0 && w & 0xff_0000 != 0 && w & 0xff00_0000 != 0;
                        let mut p = t;
                        while full(self.ram.r32(p)) {
                            p = p.wrapping_add(4);
                            self.ram.w32(o + 0x1c, p);
                        }
                        self.ram.w32(o + 0x1c, p.wrapping_add(4));
                    }
                    0x4_0000 => {
                        let pad = match arg(self, 1) {
                            0 => 0x1f4c3a,
                            1 => 0x1f4c7a,
                            2 => 0x1f4d3a,
                            _ => break 'run,
                        };
                        let b = self.ram.r16(pad) as u32;
                        if b & arg(self, 2) != 0 {
                            let to = arg(self, 3).wrapping_add(base(self));
                            self.ram.w32(o + 0x1c, to);
                        } else {
                            next(self, 0x10);
                        }
                    }
                    0x8_0000 => {
                        let v = arg(self, 1);
                        self.ram.w32(o + 0x8c, v);
                        for k in 0..3u32 {
                            let v = self.ram.rf32(cmd + 8 + 4 * k);
                            self.ram.wf32(o + 0x110 + 4 * k, v);
                        }
                        self.ram.w32(o + 4, self.ram.r32(o + 4) | 0x100_0000);
                        next(self, 0x14);
                    }
                    0x10_0000 => {
                        let i = arg(self, 1);
                        self.ram.w32(o + 0x14, i);
                        let t = self.ram.r32(self.ram.r32(o + 0xc) + 0x2c);
                        self.ram.w32(o + 0x10, i.wrapping_mul(0x24).wrapping_add(t));
                        next(self, 8);
                    }
                    0x20_0000 => {
                        self.ram.w32(o + 4, self.ram.r32(o + 4) | 0x40_0000);
                        break 'run;
                    }
                    0x40_0000 => {
                        self.ram.w32(o, 0xf0);
                        break 'run;
                    }
                    _ => break 'run,
                }
            }
        }
        self.flow_fx_animate(o);
    }

    /// 0x1ae7f0: the shared UI textures loaded: the set "isshiki_cmn"'s file (0x17298c, flags 0x1200c: uploaded and
    /// freed) kept at 0x20dfc8, its texture entries copied to 0x210700 (0x24 bytes each), each one's CLUT entry made
    /// its own 0xc-byte record at 0x210790 + 0xc x i (place and format), then the set freed (0x172488). The engine
    /// keeps the set's .ti copy for the copied table too (`ti_copies` at 0x210700).
    pub(crate) fn f_1ae7f0(&mut self) {
        let rec = self.f_17298c(0x0020_6558, 0x1200c);
        self.ram.w32(0x0020_dfc8, rec);
        let mut i = 0i32;
        while i < self.ram.ri32(rec + 0x34) {
            let dst = 0x0021_0700 + 0x24 * i as u32;
            let src = (0x24 * i as u32).wrapping_add(self.ram.r32(rec + 0x2c));
            self.ram.copy(dst, src, 0x24);
            let c = self.ram.r32(dst);
            if c != 0 {
                let ce = 0x0021_0790 + 0xc * i as u32;
                self.ram.w16(ce + 6, self.ram.r16(c + 6));
                self.ram.w16(ce + 8, self.ram.r16(c + 8));
                self.ram.w32(dst, ce);
            }
            i += 1;
        }
        if let Some(bytes) = self.ti_copies.get(&self.ram.r32(rec + 0x2c)).cloned() {
            if self.ti_copies.get(&0x0021_0700).is_some_and(|b| *b != bytes) {
                self.textures_generation = self.textures_generation.wrapping_add(1);
            }
            self.ti_copies.insert(0x0021_0700, bytes);
        }
        self.f_172488(rec);
    }

    /// 0x1aea04: the string `a0` drawn in a font at (`a1`, `a2`, `a3`) (ints) scaled (`f12`, `f13`) in the colour
    /// `a4` (the program's t0) by the font picked in `a5` (t1: bit 0 the 24-pixel font 0x210700, else bits 1 / 2 /
    /// 3 the 32-pixel fonts 0x210724 / 0x210748 / 0x21076c; bit 0x10000 also leaves the packet open, flags 0x400):
    /// 0x1aebfc's result (the pen's end position), -1 for no font.
    pub(crate) fn f_1aea04(&mut self, a0: u32, a1: u32, a2: u32, a3: u32, a4: u32, a5: u32, f12: f32, f13: f32) -> u32 {
        let (tex, size) = if a5 & 1 != 0 {
            (0x210700u32, 0x18u32)
        } else if a5 & 2 != 0 {
            (0x210724, 0x20)
        } else if a5 & 4 != 0 {
            (0x210748, 0x20)
        } else if a5 & 8 != 0 {
            (0x21076c, 0x20)
        } else {
            return 0xffff_ffff;
        };
        let flags = if a5 & 0x10000 != 0 { 0x80_0400 } else { 0x80_0000 };
        let sp = self.flow_frame_enter(0x40);
        self.ram.wf32(sp + 0x10, a1 as i32 as f32);
        self.ram.wf32(sp + 0x14, a2 as i32 as f32);
        self.ram.wf32(sp + 0x18, a3 as i32 as f32);
        self.ram.wf32(sp + 0x20, f12);
        self.ram.wf32(sp + 0x24, f13);
        let r = self.f_1aebfc(0, 0, tex, a0, sp + 0x10, sp + 0x20, size, size, [a4, flags]);
        self.flow_frame_leave(sp, 0x40);
        r
    }

    /// 0x1aeb30: the width of the string `a0` in the font `a1` (0: the 24-pixel font's widths at 0x1f7768, 1: the
    /// 32-pixel font's at 0x1f79e8): the glyphs' widths (each truncated) summed, colour codes skipped. (Another
    /// font gives the caller's f0 in the program; 0 here.)
    pub(crate) fn f_1aeb30(&mut self, a0: u32, a1: u32) -> f32 {
        let tbl = match a1 {
            0 => 0x1f7768u32,
            1 => 0x1f79e8,
            _ => return 0.0,
        };
        let mut w = 0.0f32;
        let mut p = a0;
        while self.ram.r8(p) != 0 {
            let g = self.f_1af48c(p) as i32;
            if g == -2 {
                p += 1;
            } else if g >= 0 {
                let f = self.ram.rf32(tbl.wrapping_add((g << 2) as u32));
                w += f as i32 as f32;
            }
            p += 1;
        }
        w
    }

    /// 0x1aebfc: the string `a3` drawn with the font texture `a2` (cells `a6` x `a7` pixels: 0x18 the widths at
    /// 0x1f7768, 0x20 at 0x1f79e8, else -1) at the position `a4` (three floats; z + 0xffffff the depth) scaled by
    /// `a5` (two floats); the stack arguments: `stk[0]` the colour, `stk[1]` flags (0x800000: the texture state
    /// 0x10dfbc(`a0`, `a1`) is not set; 0x400: the packet left open with context 1 and PRIM bit 0x200 at
    /// 0x1f4e10). Each glyph is one sprite (0x115ce8) from its cell (u = column * cell + 1, v = row * cell),
    /// centred in its width; colour codes (8 then a digit) take the colour table at 0x1f7b68, newlines go back to
    /// the start x one line down. The pen (0x1f4d78 / 0x1f4d7c) is left at the end: the result is x | y << 16,
    /// screen offsets (0x1f41b8 / 0x1f41ba) taken off.
    pub(crate) fn f_1aebfc(&mut self, a0: u32, a1: u32, a2: u32, a3: u32, a4: u32, a5: u32, a6: u32, a7: u32, stk: [u32; 2]) -> u32 {
        let g = 0x1f4d70u32;
        let tbl = match a6 {
            0x18 => 0x1f7768u32,
            0x20 => 0x1f79e8,
            _ => return 0xffff_ffff,
        };
        if stk[1] & 0x80_0000 == 0 {
            self.f_10dfbc(a0, a1);
        }
        self.ram.w32(g + 0x78, 0);
        self.ram.w32(g + 0x90, a6);
        self.ram.w32(g + 0x94, a7);
        self.ram.w32(g + 0xac, a2);
        let z = self.ram.rf32(a4 + 8) as i32;
        self.ram.w32(g + 0x7c, z.wrapping_add(0xff_ffff) as u32);
        let w = (a6 as i32 as f32 * self.ram.rf32(a5)) as i32;
        self.ram.w32(g + 0x80, w as u32);
        let h = (a7 as i32 as f32 * self.ram.rf32(a5 + 4)) as i32;
        self.ram.w32(g + 0x84, h as u32);
        let x0 = self.ram.rf32(a4) as i32;
        let y0 = self.ram.rf32(a4 + 4) as i32;
        let ox = self.ram.ri16(0x1f41b8) as i32;
        self.ram.w32(g + 8, x0.wrapping_add(ox) as u32);
        let oy = self.ram.ri16(0x1f41ba) as i32;
        self.ram.w32(g + 0xc, y0.wrapping_add(oy) as u32);
        if stk[1] & 0x400 != 0 {
            self.ram.w32(0x1f4320, self.ram.r32(0x1f4320) & 0xffff_fff7);
            self.ram.w64(g + 0xa0, self.ram.r64(g + 0xa0) | 0x200);
        }
        let mut colour = stk[0];
        let mut s = a3;
        while self.ram.r8(s) != 0 {
            let c = self.f_1af48c(s) as i32;
            if c == -2 {
                let d = (self.ram.r8(s + 1) as i8 as i32).wrapping_sub(0x30);
                colour = self.ram.r32(((d << 2) as u32).wrapping_add(0x1f7b68));
                s += 2;
                continue;
            }
            if c == -1 {
                let ox = self.ram.ri16(0x1f41b8) as i32;
                self.ram.w32(g + 8, x0.wrapping_add(ox) as u32);
                let y = self.ram.r32(g + 0xc).wrapping_add(self.ram.r32(g + 0x84));
                self.ram.w32(g + 0xc, y);
            } else {
                let cw = self.ram.rf32(tbl.wrapping_add((c << 2) as u32)) as i32;
                let row = (if c > -1 { c } else { c + 0xf }) >> 4;
                let u = (c.wrapping_sub(row << 4)).wrapping_mul(a6 as i32).wrapping_add(1);
                self.ram.w32(g + 0x88, u as u32);
                self.ram.w32(g + 0x8c, row.wrapping_mul(a7 as i32) as u32);
                let pad = (a6 as i32).wrapping_sub(cw) / 2;
                let x = self.ram.ri32(g + 8) as f32 - pad as f32 * self.ram.rf32(a5);
                self.ram.w32(g + 8, x as i32 as u32);
                let p0 = ((self.ram.r32(g + 0x7c) as u64) << 32) | self.ram.r32(g + 0x78) as u64;
                let p1 = ((self.ram.r32(g + 0xc) as u64) << 32) | self.ram.r32(g + 8) as u64;
                let p2 = ((self.ram.r32(g + 0x84) as u64) << 32) | self.ram.r32(g + 0x80) as u64;
                self.f_115ce8(p0, p1, p2, colour);
                let x = self.ram.ri32(g + 8) as f32 + cw.wrapping_add(pad) as f32 * self.ram.rf32(a5);
                self.ram.w32(g + 8, x as i32 as u32);
            }
            s += 1;
        }
        if stk[1] & 0x400 != 0 {
            self.ram.w32(0x1f4320, self.ram.r32(0x1f4320) & 0xffff_fff7);
            self.ram.w64(g + 0xa0, self.ram.r64(g + 0xa0) | 0x200);
        } else {
            self.f_11c2d8();
        }
        let ox = self.ram.ri16(0x1f41b8) as i32;
        let x = self.ram.ri32(g + 8).wrapping_sub(ox);
        self.ram.w32(g + 8, x as u32);
        let oy = self.ram.ri16(0x1f41ba) as i32;
        let y = self.ram.ri32(g + 0xc).wrapping_sub(oy);
        self.ram.w32(g + 0xc, y as u32);
        (x as u32 & 0xffff) | ((y as u32) << 16)
    }

    /// 0x1aefa8: the string a3 drawn in a bitmap font: unless flag 0x800000 (a12) the .ti a0's image a1 is uploaded
    /// (0x10dfbc); the texture entry a2, each character's cell w = a7 by h = a8 at (column, row) of its index in
    /// the font's character list (0x1f7758, 0x1af4e4) with a6 cells a row, offset by a9 / a10 in the texture; drawn
    /// as textured rectangles (0x115ce8, Z the float a4[2] + 0xffffff, colour a11) from the position a4 (floats, plus
    /// the screen offset 0x1f41b8 / 0x1f41ba), a5's scales (floats) times the cell; the packet flushed (0x11c2d8).
    /// The end position (x | y << 16, the screen offset taken off). a8..a12 are the caller's stack words 0..4.
    pub(crate) fn f_1aefa8(&mut self, a0: u32, a1: u32, a2: u32, a3: u32, a4: u32, a5: u32, a6: u32, a7: u32, a8: u32, a9: u32, a10: u32, a11: u32, a12: u32) -> u32 {
        if a12 & 0x80_0000 == 0 {
            self.f_10dfbc(a0, a1);
        }
        let b = 0x001f_4d70;
        self.ram.w32(b + 0x78, 0);
        self.ram.w32(b + 0x90, a7);
        self.ram.w32(b + 0x94, a8);
        self.ram.w32(b + 0xac, a2);
        let z = (self.ram.rf32(a4 + 8) as i32).wrapping_add(0x00ff_ffff);
        self.ram.wi32(b + 0x7c, z);
        let w = (a7 as i32 as f32 * self.ram.rf32(a5)) as i32;
        self.ram.wi32(b + 0x80, w);
        let h = (a8 as i32 as f32 * self.ram.rf32(a5 + 4)) as i32;
        self.ram.wi32(b + 0x84, h);
        let x = self.ram.rf32(a4) as i32;
        let y = self.ram.rf32(a4 + 4) as i32;
        let ox = self.ram.ri16(0x001f_41b8) as i32;
        self.ram.wi32(b + 8, x.wrapping_add(ox));
        let oy = self.ram.ri16(0x001f_41ba) as i32;
        self.ram.wi32(b + 0xc, y.wrapping_add(oy));
        let mut s = a3;
        while self.ram.ri8(s) != 0 {
            let idx = self.f_1af4e4(s) as i32;
            let cols = a6 as i32;
            let (q, r) = if cols == 0 { (0, 0) } else { (idx.wrapping_div(cols), idx.wrapping_rem(cols)) };
            self.ram.wi32(b + 0x88, r.wrapping_mul(a7 as i32).wrapping_add(a9 as i32));
            self.ram.wi32(b + 0x8c, q.wrapping_mul(a8 as i32).wrapping_add(a10 as i32));
            let lo = |s: &Self, o: u32| s.ram.r32(b + o) as u64;
            let hi = |s: &Self, o: u32| ((s.ram.ri32(b + o) as i64) << 32) as u64;
            let f = (lo(self, 0x7c) << 32) | lo(self, 0x78);
            let pos = hi(self, 0xc) | lo(self, 8);
            let size = hi(self, 0x84) | lo(self, 0x80);
            self.f_115ce8(f, pos, size, a11);
            self.ram.w32(b + 8, self.ram.r32(b + 8).wrapping_add(self.ram.r32(b + 0x80)));
            s += 1;
        }
        self.f_11c2d8();
        let x = self.ram.r32(b + 8).wrapping_sub(self.ram.ri16(0x001f_41b8) as i32 as u32);
        self.ram.w32(b + 8, x);
        let y = self.ram.r32(b + 0xc).wrapping_sub(self.ram.ri16(0x001f_41ba) as i32 as u32);
        self.ram.w32(b + 0xc, y);
        (x & 0xffff) | y << 16
    }

    /// 0x1af48c: the font glyph of the character at `a0`: -2 for 8 (a colour code follows), -1 for a newline,
    /// else its index in the font's character list (0x1f76b8; the list's length when absent).
    pub(crate) fn f_1af48c(&mut self, a0: u32) -> u32 {
        let c = self.ram.r8(a0) as i8;
        if c == 8 {
            return 0xffff_fffe;
        }
        if c == 0xa {
            return 0xffff_ffff;
        }
        let mut i = 0u32;
        let mut p = 0x1f76b8u32;
        loop {
            let v = self.ram.r8(p) as i8;
            if v == 0 || v == self.ram.r8(a0) as i8 {
                return i;
            }
            i += 1;
            p += 1;
        }
    }

    /// 0x1af4e4: the index of the character *a0 in the font's character list (0x1f7758, NUL-ended; its length when
    /// absent).
    pub(crate) fn f_1af4e4(&mut self, a0: u32) -> u32 {
        let c = self.ram.ri8(a0);
        let mut i = 0u32;
        loop {
            let k = self.ram.ri8(0x001f_7758 + i);
            if k == 0 || k == c {
                return i;
            }
            i += 1;
        }
    }

    /// 0x1b3c38: the records screen's line `a0` text (0x80-byte buffers at 0x2107c0) for the record kind `a1` of
    /// the current table (gp - 0x5f20: 0x1c-byte entries): 0 the time (+0xc frames as minutes, seconds and
    /// hundredths), 1 the wins (+0x10: "%2d WIN" / "%2d WINS"), 2 the stages (+0x14: "STAGE" / "STAGES"). Gives
    /// the buffer.
    pub(crate) fn f_1b3c38(&mut self, a0: u32, a1: u32) -> u32 {
        let buf = (a0 << 7).wrapping_add(0x2107c0);
        let e = |m: &Self| m.ram.r32(0x20dfd0).wrapping_add(a0.wrapping_mul(0x1c));
        match a1 as i32 {
            0 => {
                let t = self.ram.ri32(e(self) + 0xc);
                let (q, hs) = self.score_time(t);
                self.f_1ebd30(buf, 0x206778, [(q / 0x3c) as u32, (q % 0x3c) as u32, hs as u32, 0, 0, 0]);
            }
            1 => {
                let n = self.ram.r32(e(self) + 0x10);
                if n == 1 {
                    self.f_1ebd30(buf, 0x20d718, [1, 0, 0, 0, 0, 0]);
                } else {
                    self.f_1ebd30(buf, 0x206788, [n, 0, 0, 0, 0, 0]);
                }
            }
            2 => {
                let n = self.ram.r32(e(self) + 0x14);
                if n == 1 {
                    self.f_1ebd30(buf, 0x206798, [1, 0, 0, 0, 0, 0]);
                } else {
                    self.f_1ebd30(buf, 0x2067a8, [n, 0, 0, 0, 0, 0]);
                }
            }
            _ => {}
        }
        buf
    }

    /// 0x1b4068: the records screen's page `a0` drawn (text by 0x1aea04 in the 24-pixel font, the work buffer
    /// at 0x210cc0): 0..2 the three ranking tables (0x1f5628 / 0x1f5740 / 0x1f5858 made current at gp - 0x5f20,
    /// 0x1c bytes per entry): for each of the ten ranks its label (0x1f8488), its record (0x1b3c38 kind 0 time,
    /// 1 wins, 2 stages), the name (+0) and the character's name (0x1f83f0 by +0x18), rows 0x18 apart from y
    /// 0x50, the x scale from gp - 0x7bbc / 0x7bb8 / 0x7bb4 (the stages' record by gp - 0x7bb0); 3 the characters'
    /// statistics: the playable characters (13, 14 / 15 with the unlock bits 0x1f4bd4 0 / 1: the id lists at
    /// 0x1f84f0 / 0x1f8510 / 0x1f8530) sorted by times picked (0x1f5970, 0x2c bytes each) after the first, the two
    /// header lines, then per character its name centred, its count and percentage of all picks, its versus and
    /// arcade win rates (+4 / +6 and +8 / +0xa, in tenths of a percent) greyed when never played; 4 the versus
    /// table: each character's score (rounded win percentages against every other, a draw counted one less)
    /// sorts them, the column heads (names at x scale 0.375), the corner label, then per row the name, each
    /// pairing's rounded percentage (grey when never met, the diagonal's mark) and the row's total. Other pages
    /// draw nothing.
    pub(crate) fn f_1b4068(&mut self, a0: u32) {
        let buf = 0x210cc0u32;
        let grey = 0x8050_5050u32;
        let white = 0x8080_8080u32;
        match a0 {
            0..=2 => {
                let (table, sx_at, rx, rsx_at) = match a0 {
                    0 => (0x1f5628u32, 0x20c334u32, 0xa6u32, 0x20c334u32),
                    1 => (0x1f5740, 0x20c338, 0xba, 0x20c338),
                    _ => (0x1f5858, 0x20c33c, 0xa2, 0x20c340),
                };
                self.ram.w32(0x20dfd0, table);
                let sx = self.ram.rf32(sx_at);
                for i in 0..10u32 {
                    self.f_1ec3c4(buf, i * 10 + 0x1f8488);
                    let y = i * 0x18 + 0x50;
                    self.f_1aea04(buf, 0x40, y, 0, white, 1, sx, 1.0);
                    let s = self.f_1b3c38(i, a0);
                    self.f_1ec3c4(buf, s);
                    let rsx = self.ram.rf32(rsx_at);
                    self.f_1aea04(buf, rx, y, 0, white, 1, rsx, 1.0);
                    let e = i * 0x1c;
                    let t = self.ram.r32(0x20dfd0);
                    self.f_1ec3c4(buf, e.wrapping_add(t));
                    self.f_1aea04(buf, 0x15d, y, 0, white, 1, sx, 1.0);
                    let t = self.ram.r32(0x20dfd0);
                    let c = self.ram.ri16(e.wrapping_add(t) + 0x18) as i32;
                    self.f_1ec3c4(buf, (c.wrapping_mul(10) as u32).wrapping_add(0x1f83f0));
                    self.f_1aea04(buf, 0x1b0, y, 0, white, 1, sx, 1.0);
                }
            }
            3 => {
                let ids = self.flow_records_chars();
                let n = ids.len();
                let mut order: Vec<u32> = ids.clone();
                let count = |m: &Self, c: u32| m.ram.r16(c.wrapping_mul(0x2c).wrapping_add(0x1f5970));
                let mut s0 = 1usize;
                while s0 + 1 < n {
                    let mut t = 1usize;
                    while t + 1 < n {
                        let (a, b) = (order[t], order[t + 1]);
                        if count(self, a) < count(self, b) {
                            order[t + 1] = a;
                            order[t] = b;
                        }
                        t += 1;
                    }
                    s0 += 1;
                }
                self.ram.copy(buf, 0x2067b8, 0x2c);
                self.f_1aea04(buf, 0x28, 0x5c, 0, white, 1, 0.5, 0.5);
                self.ram.copy(buf, 0x2067e8, 0x2e);
                self.f_1aea04(buf, 0x28, 0x68, 0, white, 1, 0.5, 0.5);
                let mut total = 0u32;
                for i in 1..n as u32 {
                    total = total.wrapping_add(count(self, i) as u32);
                }
                if total == 0 {
                    total = 1;
                }
                for (i, &c) in order.iter().enumerate().skip(1) {
                    let i = i as u32;
                    let st = 0x1f5970u32.wrapping_add(c.wrapping_mul(0x2c));
                    self.f_1ebd30(buf, 0x20d720, [c.wrapping_mul(10).wrapping_add(0x1f83f0), 0, 0, 0, 0, 0]);
                    let w = self.f_1aeb30(buf, 0) * 0.5;
                    let x = ((108.0 - w) + 40.0) as i32 as u32;
                    let y = (i + 2) * 0xc + 0x5c;
                    self.f_1aea04(buf, x, y, 0, white, 1, 0.5, 0.5);
                    self.f_1ebd30(buf, 0x20d728, [self.ram.r16(st) as u32, 0, 0, 0, 0, 0]);
                    let col = if self.ram.r16(st) == 0 { grey } else { white };
                    self.f_1aea04(buf, 0xac, y, 0, col, 1, 0.5, 0.5);
                    let p = ((self.ram.r16(st) as i32).wrapping_mul(1000)).wrapping_div(total as i32);
                    self.f_1ebd30(buf, 0x206818, [(p / 10) as u32, (p % 10) as u32, 0, 0, 0, 0]);
                    let col = if self.ram.r16(st) == 0 { grey } else { white };
                    self.f_1aea04(buf, 0x100, y, 0, col, 1, 0.5, 0.5);
                    for (won, played, fmt, x) in [(4u32, 6u32, 0x206818u32, 0x178u32), (8, 0xa, 0x206828, 0x1f0)] {
                        let mut d = self.ram.r16(st + played) as i32;
                        if d == 0 {
                            d = 1;
                        }
                        let p = (self.ram.r16(st + won) as i32).wrapping_mul(1000) / d;
                        self.f_1ebd30(buf, fmt, [(p / 10) as u32, (p % 10) as u32, 0, 0, 0, 0]);
                        let col = if self.ram.r16(st + played) == 0 { grey } else { white };
                        self.f_1aea04(buf, x, y, 0, col, 1, 0.5, 0.5);
                    }
                }
            }
            4 => {
                let ids = self.flow_records_chars();
                let n = ids.len();
                let stat = |c: u32| 0x1f5970u32.wrapping_add(c.wrapping_mul(0x2c));
                // the rounded win percentages of `a` against `b` (and back), and whether they never met
                let rates = |m: &Self, a: u32, b: u32| -> (i32, i32, bool) {
                    let w = m.ram.r16(stat(a) + 0xe + b * 2) as i32;
                    let l = m.ram.r16(stat(b) + 0xe + a * 2) as i32;
                    let mut t = w + l;
                    let never = t == 0;
                    if t == 0 {
                        t = 1;
                    }
                    ((w * 100 / t + 5) / 10, (l * 100 / t + 5) / 10, never)
                };
                let score_of = |w: i32, l: i32| if w + l < 11 { w } else { w - (w < l) as i32 };
                // the program's stack words: +0.. the ids, +0x40.. the scores by index (the sort reads them
                // by id, as the program does)
                let mut frame = [0i32; 0x24];
                for s0 in 0..n {
                    let mut s = 0i32;
                    for s2 in 1..n {
                        if s0 != s2 {
                            let (w, l, _) = rates(self, s0 as u32, s2 as u32);
                            s = s.wrapping_add(score_of(w, l));
                        }
                    }
                    frame[0x10 + s0] = s;
                }
                let mut order: Vec<u32> = ids.clone();
                let score = |c: u32| frame.get(0x10 + c as usize).copied().unwrap_or(0);
                let mut s0 = 1usize;
                while s0 + 1 < n {
                    let mut t = 1usize;
                    while t + 1 < n {
                        let (a, b) = (order[t], order[t + 1]);
                        if score(a) < score(b) {
                            order[t + 1] = a;
                            order[t] = b;
                        }
                        t += 1;
                    }
                    s0 += 1;
                }
                for (s0, &c) in order.iter().enumerate().skip(1) {
                    self.f_1ebd30(buf, 0x20d730, [c.wrapping_mul(10).wrapping_add(0x1f83f0), 0, 0, 0, 0, 0]);
                    self.f_1aea04(buf, (s0 as u32 - 1) * 0x24 + 0x44, 0x68, 0, white, 1, 0.375, 0.5);
                }
                let last = n.max(1) as u32;
                self.ram.copy(buf, 0x20d738, 5);
                self.f_1aea04(buf, (last - 1).wrapping_mul(0x24).wrapping_add(0x44), 0x68, 0, white, 1, 0.375, 0.5);
                for (s0, &c) in order.iter().enumerate().skip(1) {
                    let s0 = s0 as u32;
                    self.f_1ebd30(buf, 0x20d730, [c.wrapping_mul(10).wrapping_add(0x1f83f0), 0, 0, 0, 0, 0]);
                    let w = self.f_1aeb30(buf, 0) * 0.5;
                    let x = ((108.0 - w) + -36.0) as i32 as u32;
                    let y = (s0 + 2) * 0xc + 0x5c;
                    self.f_1aea04(buf, x, y, 0, white, 1, 0.5, 0.5);
                    let mut total = 0i32;
                    for (s2, &d) in order.iter().enumerate().skip(1) {
                        let s2 = s2 as u32;
                        let x = (s2 - 1) * 0x24 + 0x44;
                        if s0 == s2 {
                            self.ram.copy(buf, 0x20d740, 5);
                            self.f_1aea04(buf, x, y, 0, white, 1, 0.375, 0.5);
                            continue;
                        }
                        let (w, l, never) = rates(self, c, d);
                        let v = score_of(w, l);
                        total = total.wrapping_add(v);
                        self.f_1ebd30(buf, 0x20d748, [v as u32, 0, 0, 0, 0, 0]);
                        self.f_1aea04(buf, x, y, 0, if never { grey } else { white }, 1, 0.375, 0.5);
                    }
                    self.f_1ebd30(buf, 0x20d750, [total as u32, 0, 0, 0, 0, 0]);
                    self.f_1aea04(buf, (last - 1) * 0x24 + 0x44, y, 0, white, 1, 0.375, 0.5);
                }
            }
            _ => {}
        }
    }

    /// 0x1c4044: the five sound slots' handles (0x2113e0) set to -1 (free).
    pub(crate) fn f_1c4044(&mut self) {
        for k in 0..5u32 {
            self.ram.w32(0x2113e0 + k * 4, 0xffff_ffff);
        }
    }

    /// 0x1c47bc: the sound command 0x30e (a volume) with a0 (< 0: the halfword 0x1f4bba) scaled to 127.
    pub(crate) fn f_1c47bc(&mut self, a0: u32) {
        let mut v = a0 as i32;
        if v < 0 {
            v = self.ram.ri16(0x001f_4bba) as i32;
        }
        let a3 = v.wrapping_mul(0x7f) / 100;
        self.f_1c9040(0, 0, 0x30e, a3 as i64 as u64, 0, 0, 0, 0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
    }

    /// 0x1c4808: the sound command 0x105 (the output mode) with a0 ^ 1.
    pub(crate) fn f_1c4808(&mut self, a0: u32) {
        self.f_1c9040(0, 0, 0x105, (a0 ^ 1) as u64, 0, 0, 0, 0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
    }

    /// 0x1c4cd4: the stream file of the track a1 (0..0x16): its name (the table at 0x20dcf0, 8 bytes each)
    /// printed into a0 as `STR\<name>.PCM` (0x208a38): 1; the tracks 11 and 17..20 are voice pairs played instead
    /// (0x1c49d4 kind 0) and, like an unknown track, give 0.
    pub(crate) fn f_1c4cd4(&mut self, a0: u32, a1: u32) -> u32 {
        let s0 = match a1 {
            0..=10 => 0x0020_dcf0 + 8 * a1,
            12..=16 => 0x0020_dd48 + 8 * (a1 - 12),
            21 => 0x0020_dd70,
            22 => 0x0020_dd78,
            11 | 17..=20 => {
                self.f_1c49d4(0, a1);
                0
            }
            _ => 0,
        };
        if s0 == 0 {
            return 0;
        }
        self.f_1ebd30(a0, 0x0020_8a38, [s0, 0, 0, 0, 0, 0]);
        1
    }

    /// 0x1c4e30: the stream track a0 started: its file's name (0x1c4cd4, a stack buffer) streamed (0x1c8e44) with
    /// the volume word 0x20dcd0.
    pub(crate) fn f_1c4e30(&mut self, a0: u32) {
        let sp = self.snd_frame_enter(0x100);
        if self.f_1c4cd4(sp, a0) != 0 {
            let a2 = self.ram.r32(0x0020_dcd0);
            self.f_1c8e44(sp, 0, a2);
        }
        self.snd_frame_leave(sp, 0x100);
    }

    /// 0x1c4ea8: a delay (100000 turns, nothing for the engine), then the sound driver's 0x1c8ed4.
    pub(crate) fn f_1c4ea8(&mut self) {
        self.f_1c8ed4();
    }

    /// 0x1c4f30: a music request a0 (< 8) with a1: 0 the stream track a1 (0x1c4e30, when the music is on: 0x20e000
    /// 0x10 and not 0x20), 1 0x1c4edc, 2 0x1c4ef8, 3 0x1c4e64, 4 0x1c4f14: 1 (done).
    pub(crate) fn f_1c4f30(&mut self, a0: u32, a1: u32) -> u32 {
        if a0 >= 8 {
            return 1;
        }
        match a0 {
            0 => {
                let f = self.ram.r32(0x0020_e000);
                if f & 0x20 == 0 && f & 0x10 != 0 {
                    self.f_1c4e30(a1);
                }
            }
            1 => self.f_1c4edc(),
            2 => self.f_1c4ef8(),
            3 => self.f_1c4e64(),
            4 => self.f_1c4f14(),
            _ => {}
        }
        1
    }

    /// 0x1c4fd4: a sound effect request a0 (< 8) with the sound a1 (bank << 8 | number): 0 plays it (0x1c8d44)
    /// unless the effects are off (0x20e000 0x4, or 0x2 for banks > 0, 0x1 for bank 0), 3 stops it (0x1c8df0; a1 <
    /// 0: all, 0x1c8dc4, the voice pair 0x20dccc -1): 1 (done).
    pub(crate) fn f_1c4fd4(&mut self, a0: u32, a1: u32) -> u32 {
        if a0 >= 8 {
            return 1;
        }
        let hi = |x: u32| {
            let x = x as i32;
            ((if x > -1 { x } else { x + 0xff }) >> 8) as u32
        };
        match a0 {
            0 => {
                let f = self.ram.r32(0x0020_e000);
                if f & 4 != 0 {
                    return 1;
                }
                if hi(a1) != 0 {
                    if f & 2 == 0 {
                        return 1;
                    }
                } else if f & 1 == 0 {
                    return 1;
                }
                self.f_1c8d44(hi(a1), a1 & 0xff);
            }
            3 => {
                if (a1 as i32) < 0 {
                    self.ram.wi32(0x0020_dccc, -1);
                    self.f_1c8dc4();
                } else {
                    self.f_1c8df0(hi(a1), a1 & 0xff);
                }
            }
            _ => {}
        }
        1
    }

    /// 0x1c50d0: the sound flags (gp - 0x5ef0, 0x20e000) get the bits `a0`.
    pub(crate) fn f_1c50d0(&mut self, a0: u32) {
        self.ram.w32(0x20e000, a0 | self.ram.r32(0x20e000));
    }

    /// 0x1c50e0: the sound flags (0x20e000) lose the bits `a0`.
    pub(crate) fn f_1c50e0(&mut self, a0: u32) {
        self.ram.w32(0x20e000, !a0 & self.ram.r32(0x20e000));
    }

    /// 0x1c50f4: the sound flags (0x20e000) masked by a0.
    pub(crate) fn f_1c50f4(&mut self, a0: u32) -> u32 {
        a0 & self.ram.r32(0x0020_e000)
    }

    /// 0x1c5250: the sound request queue run (64 entries of 16 bytes at 0x210fc8: +0 kind 0x100 music / 0x300
    /// effect and request byte, +2 argument, +6 delay): delayed entries counted down, the first due music or
    /// effect request of this turn done (0x1c4f30 / 0x1c4fd4); a done entry freed (its count gp - 0x6228 less one).
    pub(crate) fn f_1c5250(&mut self) {
        let mut busy = false;
        // an entry of another kind before any request is done tests the caller's a0 (unknown): 0
        let mut a0 = 0u32;
        for i in 0..0x40u32 {
            let e = 0x0021_0fc8 + 16 * i;
            if self.ram.ri16(e) == 0 {
                continue;
            }
            if self.ram.ri16(e + 6) != 0 {
                let d = self.ram.r16(e + 6).wrapping_sub(1);
                self.ram.w16(e + 6, d);
                continue;
            }
            let kind = self.ram.r16(e) & 0xf00;
            if kind == 0x100 || kind == 0x300 {
                if busy {
                    continue;
                }
                busy = true;
                let n = self.ram.r8(e) as u32;
                let arg = self.ram.ri16(e + 2) as i32 as u32;
                a0 = if kind == 0x100 { self.f_1c4f30(n, arg) } else { self.f_1c4fd4(n, arg) };
            }
            if a0 != 0 {
                self.ram.w16(e, 0);
                let c = self.ram.r32(0x0020_dcc8).wrapping_sub(1);
                self.ram.w32(0x0020_dcc8, c);
            }
        }
    }

    /// 0x1c5360: nothing (an empty function).
    pub(crate) fn f_1c5360(&mut self) {}

    /// 0x1c5368: nothing (an empty function).
    pub(crate) fn f_1c5368(&mut self) {}

    /// 0x1c7780: the task of the update 0x1c77ec started once (0x1248ac, 0x120 bytes: +0 / +8 0, +0x114 a0,
    /// +0x118 a1; 0x20dd98 0): its data, -1 when it runs already (0x1251f0).
    pub(crate) fn f_1c7780(&mut self, a0: u32, a1: u32) -> u32 {
        if self.f_1251f0(0x001c_77ec) != 0 {
            return u32::MAX;
        }
        let p = self.f_1248ac(0, 0x001c_77ec, 0x120);
        self.ram.w32(p, 0);
        self.ram.w32(p + 8, 0);
        self.ram.w32(p + 0x118, a1);
        self.ram.w32(p + 0x114, a0);
        self.ram.w32(0x0020_dd98, 0);
        p
    }

    /// 0x1c8d44: the sound effect (bank a0, number a1) played: the sound RPC 0x300 with the number and a 12-byte
    /// request on the stack (+0 0x20, +9 the bank); the engine's audio takes it from the RPC (`sound_rpc`).
    pub(crate) fn f_1c8d44(&mut self, a0: u32, a1: u32) {
        let sp = self.snd_frame_enter(0x10);
        self.ram.w32(sp, 0x20);
        self.ram.w8(sp + 9, a0 as u8);
        self.f_1c9040(0, 0, 0x300, a1 as u64, sp as u64, 0, 0, 0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
        self.snd_frame_leave(sp, 0x10);
    }

    /// 0x1c8dc4: every sound effect stopped (the sound RPC 0x301 with 0): its result.
    pub(crate) fn f_1c8dc4(&mut self) -> u32 {
        self.f_1c9040(0, 0, 0x301, 0, 0, 0, 0, 0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0)
    }

    /// 0x1c8df0: the sound effect (bank a0, number a1) stopped: its voice asked for (RPC 0x303), stopped when it
    /// has one (0x301): that result, else 0.
    pub(crate) fn f_1c8df0(&mut self, a0: u32, a1: u32) -> u32 {
        let v = self.f_1c9040(0, 0, 0x303, a1 as u64, a0 as u64, 0, 0, 0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
        if v == 0 {
            return 0;
        }
        self.f_1c9040(0, 0, 0x301, v as u64, 0, 0, 0, 0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0)
    }

    /// 0x1c8e44: the file a0 streamed by the sound driver: a 0x60-byte request on the stack (+0 0x40a, +5 a1, +0xc
    /// a2, +0x10 the file's size 0x11a71c, +0x14 its place 0x11b5c0(0x11a4dc)) sent with the RPC 0x400.
    pub(crate) fn f_1c8e44(&mut self, a0: u32, a1: u32, a2: u32) {
        let sp = self.snd_frame_enter(0x60);
        self.ram.w32(sp, 0x400);
        let size = self.f_11a71c(a0);
        self.ram.w32(sp + 0x10, size);
        let h = self.f_11a4dc(a0);
        let at = self.f_11b5c0(h);
        self.ram.w32(sp + 0x14, at);
        self.ram.w32(sp + 0x18, 0);
        self.ram.w32(sp + 0x1c, 0);
        let v = self.ram.r32(sp) | 0xa;
        self.ram.w32(sp, v);
        self.ram.w8(sp + 5, a1 as u8);
        self.ram.w32(sp + 0xc, a2);
        // the request names the file by its place on the disc: the engine's audio takes its name
        let name = self.ram.cstr(a0);
        self.sound_cmds.push(super::super::sound::SoundCmd::Music { name });
        self.f_1c9040(0, 0, 0x400, 0, sp as u64, 0, 0, 0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
        self.snd_frame_leave(sp, 0x60);
    }

    /// 0x1c9bcc: the movie player's set up: the sound driver restarted (0x1c4e64), the two interrupt handlers of
    /// 0x1062f0 / 0x106388 removed, its buffers taken from the pool at 64-byte boundaries (0x123618): 0x697800
    /// bytes (0x20e028, the decoded frames), 0x323340 (0x20e02c), 0x1010 (0x20e030), 0x17c300 (0x20e034, the
    /// decoder's work), 0x800 (0x20e038), 0x5000c (0x20de2c, the read ring), 0xc000 (0x20e03c, the audio ring),
    /// 0x80000 (0x20e040), 0x4000 (0x20e044), 0x3000 (0x20e048); the free space printed.
    pub(crate) fn f_1c9bcc(&mut self) {
        self.f_1c4e64();
        self.f_106340();
        self.f_1063d8();
        let pool = 0x001f_4e78;
        for (size, at) in [
            (0x0069_7800u32, 0x0020_e028u32),
            (0x0032_3340, 0x0020_e02c),
            (0x1010, 0x0020_e030),
            (0x0017_c300, 0x0020_e034),
            (0x800, 0x0020_e038),
            (0x0005_000c, 0x0020_de2c),
            (0xc000, 0x0020_e03c),
            (0x0008_0000, 0x0020_e040),
            (0x4000, 0x0020_e044),
            (0x3000, 0x0020_e048),
        ] {
            let p = self.f_123618(pool, size);
            self.ram.w32(at, p);
        }
        let _ = self.f_12381c(pool);
        let _ = self.f_12381c(pool);
        self.f_1ebbd8(0x0020_9958);
    }

    /// 0x1c9cdc: the movie player's end: its buffers (0x1c9bcc's) given back to the pool, the volume 0x405 set
    /// again from 0x1f4bbc (0x1c4754(-1)), the interrupt handlers 0x1062f0 / 0x106388 installed again.
    pub(crate) fn f_1c9cdc(&mut self) {
        let pool = 0x001f_4e78;
        for at in [0x0020_e028u32, 0x0020_e02c, 0x0020_e030, 0x0020_e034, 0x0020_e038, 0x0020_de2c, 0x0020_e03c, 0x0020_e040, 0x0020_e044, 0x0020_e048] {
            let p = self.ram.r32(at);
            self.f_123424(pool, p);
        }
        self.f_1c4754(u32::MAX);
        self.f_1062f0();
        self.f_106388();
    }

    /// 0x1c9d8c: the movie a0 played (the MPEG player: 0x1c9bcc set up, a1 0x20de0c loop until skipped, a2
    /// 0x20de10 how it may be skipped, 0x20de08 its sound when the sound flags have 0x10, 0x20de18 the read state
    /// 0; the display set up (0x1ccc90, 720 x 240) and cleared black (0x1cd448) before and after the playing
    /// (0x1c9e64, repeated until it answers 0x40 when looping), 0x1ccecc, 0x1c9cdc): 1 when the player skipped it
    /// (0x20de14).
    pub(crate) fn f_1c9d8c(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        let s2 = a0;
        self.f_1c9bcc();
        self.ram.w32(0x0020_de0c, a1);
        self.ram.w32(0x0020_de10, a2);
        self.ram.w32(0x0020_de14, 0);
        let au = (self.f_1c50f4(0x10) != 0) as u32;
        self.ram.w32(0x0020_de08, au);
        self.ram.w32(0x0020_de18, 0);
        self.f_1ccc90(0x001f_9068, 0x2d0, 0xf0);
        self.f_1cd448(0x001f_9068, 0x8000_0000);
        if self.ram.r32(0x0020_de0c) != 0 {
            while self.f_1c9e64(s2) != 0x40 {}
        } else {
            self.f_1c9e64(s2);
        }
        self.f_1cd448(0x001f_9068, 0x8000_0000);
        self.f_1ccecc();
        self.f_1c9cdc();
        self.ram.r32(0x0020_de14)
    }

    /// 0x1c9e64: the movie a0 played once (the count 0x20de28 printed): the decoder and its threads started
    /// (0x1ca3bc), the play loop (0x1c9ecc on the decoder 0x1f90d0, the read ring 0x20de2c, the file 0x1f90a0),
    /// all stopped again (0x1ca5cc): the player's answer (0x20de3c, 0x40 skipped).
    ///
    /// Engine: the decoder, its threads and its loop (0x1ca3bc, 0x1c9ecc, 0x1ca5cc: the IPU's work and frames of
    /// its own) are the engine's movie player instead (`movie`: the game held while the movie shows, its skip as
    /// 0x1c9ecc's, a looped movie again until skipped), so this gives 0x40 at once (a looped 0x1c9d8c asks once).
    pub(crate) fn f_1c9e64(&mut self, a0: u32) -> u32 {
        let n = self.ram.r32(0x0020_de28);
        self.ram.w32(0x0020_de28, n.wrapping_add(1));
        self.f_1ebbd8(0x0020_9978);
        let path = self.ram.cstr(a0);
        self.movie_start(&path);
        self.ram.w32(0x0020_de3c, 0x40);
        0x40
    }

    /// 0x1c9ecc: the movie's play loop (the MPEG decoder a0, its read ring a1, the file a2 of +4 bytes): each turn,
    /// unless paused, the movie ends when the demultiplexer has fewer than 5 bytes left or the decoder says 3 or
    /// the read state 0x20de18 is -1; the read state 0 checks the drive's error (0x1da180), 1 an error (the drive's
    /// status printed, 0x1daba8, the picture and its sound paused: 0x1cde9c, 0x1cb25c, the volume 0, the state
    /// stepped), 2 waits for the drive (0x1d9608, 0x1d9818, the frame waits 0x1ce7b8) and answers 0x40. A turn
    /// steps the frame count 0x1f4204, runs the sound queue (0x1c5250), the pads (0x11f140) and 0x10fe3c, then
    /// the skip check by 0x20de10 (0: start pauses / resumes, 0x40 skips; 1: any of 0xf9ff skips; 2: 0x12c290; 4:
    /// 0x840 skips; 0..2 only after 0x14 decoded pictures, a0 + 8): a skip ends the decoder (0x1cc470) with
    /// 0x20de3c 0x40 and 0x20de14 1. Then the file read into the ring 64 KiB at a time (0x1caa28, 0x1ce1fc,
    /// 0x1caa58), the thread queue turned (0x1ca370: the decoder's threads run), the ring's data demultiplexed
    /// (0x1caa9c, 0x1dc428, 0x1caae8), the audio fed (0x1ca6ac) and, once the pictures are ready (0x1ccb2c) with
    /// the audio (0x1ca38c), the picture and its sound started (0x1cde60, 0x1cade0). At the end it waits for the
    /// decoder to finish (0x1cc51c, 0x1cc5f4, turning the thread queue) and stops the picture and the sound: 1.
    pub(crate) fn f_1c9ecc(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        let (s1, s2, s6) = (a0, a1, a2);
        let sp = self.snd_frame_enter(0x30);
        // s3: the bytes left to demultiplex, s5: the bytes left to read
        let mut s3 = self.ram.ri32(s6 + 4);
        let mut s5 = s3;
        let mut started = false;
        let mut paused = false;
        let r = loop {
            // 0x1ca298
            let mut v1 = self.ram.ri32(0x0020_de18);
            if !paused {
                if s3 < 5 || self.f_1cc47c(s1) == 3 {
                    break self.snd_movie_finish(s1);
                }
                v1 = self.ram.ri32(0x0020_de18);
                if v1 == -1 {
                    break self.snd_movie_finish(s1);
                }
            }
            // 0x1c9f1c
            let mut error = v1 == 1;
            if v1 == 0 {
                let e = self.f_1da180();
                if e != 0 {
                    self.f_1ebbd8(0x0020_99c0);
                    self.ram.w32(0x0020_de18, 1);
                    error = true;
                }
            } else if v1 == 2 {
                self.f_1ce7b8();
                while self.f_1d9608() == 0 {
                    self.f_1ce7b8();
                }
                while self.f_1d9818(1) != 0 {
                    self.f_1ce7b8();
                }
                let _ = self.f_1d9d80(0);
                self.f_1ebbd8(0x0020_99f0);
                if self.ram.r32(0x0020_de08) != 0 {
                    self.f_1caba0(0x001f_9188);
                }
                self.ram.w32(0x0020_de3c, 0x40);
                break 0x40;
            }
            if error {
                // 0x1c9f70
                let _ = self.f_1da0c8();
                self.f_1ebbd8(0x0020_99d8);
                self.f_1daba8();
                self.f_1cde9c();
                if self.ram.r32(0x0020_de08) != 0 {
                    self.f_1cb25c(0x001f_9188);
                }
                paused = true;
                self.f_1c4754(0);
                let st = self.ram.r32(0x0020_de18).wrapping_add(1);
                self.ram.w32(0x0020_de18, st);
                continue;
            }
            // 0x1ca054: a frame's turn
            let c = self.ram.r32(0x001f_4204).wrapping_add(1);
            self.ram.w32(0x001f_4204, c);
            self.f_1c5250();
            self.f_1c5360();
            self.f_1c5368();
            self.f_11f140();
            self.f_10fe3c();
            let skip: Option<u32> = match self.ram.r32(0x0020_de10) {
                0 => {
                    self.ram.w32(0x0020_de3c, 0);
                    if self.ram.ri32(s1 + 8) < 0x15 {
                        None
                    } else {
                        if self.ram.r16(0x001f_4d3c) & 0x800 != 0 {
                            if paused {
                                self.f_1cde60(1);
                                if self.ram.r32(0x0020_de08) != 0 {
                                    self.f_1cb298(0x001f_9188);
                                }
                            } else {
                                self.f_1cde9c();
                                if self.ram.r32(0x0020_de08) != 0 {
                                    self.f_1cb25c(0x001f_9188);
                                }
                            }
                            paused = !paused;
                        }
                        Some((self.ram.r16(0x001f_4d3c) & 0x40) as u32)
                    }
                }
                1 => {
                    self.ram.w32(0x0020_de3c, 0);
                    if self.ram.ri32(s1 + 8) < 0x15 {
                        None
                    } else {
                        Some((self.ram.r16(0x001f_4d3c) & 0xf9ff) as u32)
                    }
                }
                2 => {
                    self.ram.w32(0x0020_de3c, 0);
                    if self.ram.ri32(s1 + 8) < 0x15 {
                        None
                    } else {
                        Some(self.f_12c290(1))
                    }
                }
                4 => Some((self.ram.r16(0x001f_4d3c) & 0x840) as u32),
                _ => None,
            };
            if skip.is_some_and(|v| v != 0) {
                self.f_1cc470(0x001f_90d0);
                self.ram.w32(0x0020_de3c, 0x40);
                self.ram.w32(0x0020_de14, 1);
            }
            // 0x1ca1a8: the file read into the ring
            let free = self.f_1caa28(s2, sp + 0x20) as i32;
            if s5 > 0 && free > 0xffff {
                let at = self.ram.r32(sp + 0x20);
                let got = self.f_1ce1fc(s6, at, 0x1_0000);
                if self.ram.r32(0x0020_de18) != 0 {
                    continue;
                }
                self.f_1caa58(s2, got);
                s5 = s5.wrapping_sub(got as i32);
            }
            // 0x1ca1f4
            self.f_1ca370();
            let n = self.f_1caa9c(s2, sp + 0x24) as i32;
            if n > 0 {
                let at = self.ram.r32(sp + 0x24);
                let end = self.ram.r32(s2.wrapping_add(0x5_0008));
                let used = self.f_1dc428(s1, at, n as u32, s2, end);
                self.f_1caae8(s2, used);
                s3 = s3.wrapping_sub(used as i32);
            }
            self.f_1ca6ac();
            if !started && self.f_1ccb2c(0x001f_9050) != 0 && self.f_1ca38c() != 0 {
                self.f_1cde60(1);
                started = true;
                if self.ram.r32(0x0020_de08) != 0 {
                    self.f_1cade0(0x001f_9188);
                }
            }
        };
        self.snd_frame_leave(sp, 0x30);
        r
    }

    /// 0x1ca370: the thread ready queue of priority 1 turned (0x1d2090): the other threads at that priority run.
    pub(crate) fn f_1ca370(&mut self) {
        self.f_1d2090(1);
    }

    /// 0x1ca38c: 1 when the movie has no sound (0x20de08), else whether its audio ring is full (0x1cadcc).
    pub(crate) fn f_1ca38c(&mut self) -> u32 {
        if self.ram.r32(0x0020_de08) == 0 {
            return 1;
        }
        self.f_1cadcc(0x001f_9188)
    }

    /// 0x1ca3bc: the movie player started for the file a0: the DMA controller's D_CTRL |= 3 / D_STAT 4 (hardware
    /// registers: the engine has none, dropped); the read ring 0x20de2c emptied (0x1caa08), the decoder 0x1f90d0
    /// created (0x1dcf78, 0x1cc2c0 on 0x1c9bcc's buffers), the audio 0x1f9188 (0x1cab10), the decoder's callbacks
    /// (0x1cc3dc: 0x1ca6d0, and 0x1ca7f0 for the sound), the picture queue 0x1f9050 (0x1ccac8, 5 pictures); the
    /// audio thread 0x1ca66c and the decoder thread 0x1cc63c created and started (0x1d1fe0 / 0x1d2000, priority 1,
    /// the thread ids at 0x20de34 / 0x20de30); the file opened (0x1cdea8, retried until it opens); the DMA
    /// handler 0x1cdcfc (0x1d1ec0, id 0x1f9184) and the interrupt handler 0x1cde24 (0x1d1ef0, id 0x1f9180) of
    /// the cause / channel 2 added and enabled.
    pub(crate) fn f_1ca3bc(&mut self, a0: u32) {
        let s2 = a0;
        let ring = self.ram.r32(0x0020_de2c);
        self.f_1caa08(ring);
        self.f_1dcf78();
        let (work, b40, b30, b48) = (self.ram.r32(0x0020_e034), self.ram.r32(0x0020_e040), self.ram.r32(0x0020_e030), self.ram.r32(0x0020_e048));
        self.f_1cc2c0(0x001f_90d0, work, 0x0017_c300, b40, b30, 0x100, b48, 0x200);
        let b3c = self.ram.r32(0x0020_e03c);
        self.f_1cab10(0x001f_9188, b3c, 0xc000, 0x6000);
        let ring = self.ram.r32(0x0020_de2c);
        self.f_1cc3dc(0x001f_90d0, 0, 0, 0x001c_a6d0, ring);
        if self.ram.r32(0x0020_de08) != 0 {
            let ring = self.ram.r32(0x0020_de2c);
            self.f_1cc3dc(0x001f_90d0, 2, 0, 0x001c_a7f0, ring);
        }
        let pics = (self.ram.r32(0x0020_e028) & 0x0fff_ffff) | 0x2000_0000;
        let b2c = self.ram.r32(0x0020_e02c);
        self.f_1ccac8(0x001f_9050, pics, b2c, 5);
        let sp = self.snd_frame_enter(0x30);
        self.ram.w32(sp + 4, 0x001c_a66c);
        let stack = self.ram.r32(0x0020_e038);
        self.ram.w32(sp + 8, stack);
        self.ram.w32(sp + 0xc, 0x800);
        self.ram.w32(sp + 0x14, 1);
        self.ram.w32(sp + 0x10, 0x0021_3ef0);
        self.ram.w32(sp + 0x20, 0);
        let t = self.f_1d1fe0(sp);
        self.ram.w32(0x0020_de34, t);
        self.f_1d2000(t, 0);
        self.ram.w32(sp + 4, 0x001c_c63c);
        let stack = self.ram.r32(0x0020_e044);
        self.ram.w32(sp + 8, stack);
        self.ram.w32(sp + 0xc, 0x4000);
        self.ram.w32(sp + 0x14, 1);
        self.ram.w32(sp + 0x10, 0x0021_3ef0);
        self.ram.w32(sp + 0x20, 0);
        let t = self.f_1d1fe0(sp);
        self.ram.w32(0x0020_de30, t);
        self.f_1d2000(t, 0x001f_90d0);
        while self.f_1cdea8(0x001f_90a0, s2) == 0 {
            self.f_1ebbd8(0x0020_9a08);
        }
        let h = self.f_1d1ec0(2, 0x001c_dcfc, 0);
        self.ram.w32(0x001f_9184, h);
        self.f_1d2a60(2);
        let h = self.f_1d1ef0(2, 0x001c_de24, 0);
        self.ram.w32(0x001f_9180, h);
        self.f_1d2b30(2);
        self.snd_frame_leave(sp, 0x30);
    }

    /// 0x1ca5cc: the movie player stopped: the read ring (0x1caa20), the picture queue (0x1ccb14), the decoder and
    /// audio threads terminated and deleted (0x1d2030 / 0x1d1ff0), the interrupt and DMA handlers of 0x1ca3bc
    /// removed (with their sources disabled), the decoder deleted (0x1cc43c), the audio (0x1cabf8), the file
    /// closed (0x1ce1ac).
    pub(crate) fn f_1ca5cc(&mut self) {
        let ring = self.ram.r32(0x0020_de2c);
        self.f_1caa20(ring);
        self.f_1ccb14(0x001f_9050);
        let t = self.ram.r32(0x0020_de30);
        self.f_1d2030(t);
        let t = self.ram.r32(0x0020_de30);
        self.f_1d1ff0(t);
        let t = self.ram.r32(0x0020_de34);
        self.f_1d2030(t);
        let t = self.ram.r32(0x0020_de34);
        self.f_1d1ff0(t);
        self.f_1d2ac8(2);
        let h = self.ram.r32(0x001f_9180);
        self.f_1d1f10(2, h);
        self.f_1d29f8(2);
        let h = self.ram.r32(0x001f_9184);
        self.f_1d1ee0(2, h);
        self.f_1cc43c(0x001f_90d0);
        self.f_1cabf8(0x001f_9188);
        self.f_1ce1ac(0x001f_90a0);
    }

    /// 0x1ca6ac: the movie's audio fed (0x1cae40 on 0x1f9188): its result.
    pub(crate) fn f_1ca6ac(&mut self) -> u32 {
        self.f_1cae40(0x001f_9188)
    }

    /// 0x1caa08: the read ring a0 (0x50000 bytes then +0 the write offset, +4 the bytes held, +8 the size) emptied.
    pub(crate) fn f_1caa08(&mut self, a0: u32) {
        let b = a0.wrapping_add(0x5_0000);
        self.ram.w32(b + 4, 0);
        self.ram.w32(b, 0);
        self.ram.w32(b + 8, 0x5_0000);
    }

    /// 0x1caa20: nothing (the read ring's end, an empty function).
    pub(crate) fn f_1caa20(&mut self, a0: u32) {
        let _ = a0;
    }

    /// 0x1caa28: the read ring a0's free bytes; when there are some, where to write into *a1.
    pub(crate) fn f_1caa28(&mut self, a0: u32, a1: u32) -> u32 {
        let b = a0.wrapping_add(0x5_0000);
        let free = self.ram.r32(b + 8).wrapping_sub(self.ram.r32(b + 4));
        if free != 0 {
            let at = a0.wrapping_add(self.ram.r32(b));
            self.ram.w32(a1, at);
        }
        free
    }

    /// 0x1caa58: a1 bytes (at most the free ones) written into the read ring a0: its write offset and count
    /// advanced.
    pub(crate) fn f_1caa58(&mut self, a0: u32, a1: u32) {
        let b = a0.wrapping_add(0x5_0000);
        let size = self.ram.ri32(b + 8);
        let held = self.ram.ri32(b + 4);
        let mut n = size.wrapping_sub(held);
        if (a1 as i32) < n {
            n = a1 as i32;
        }
        let w = n.wrapping_add(self.ram.ri32(b));
        let w = if size == 0 { 0 } else { w.wrapping_rem(size) };
        self.ram.wi32(b, w);
        self.ram.wi32(b + 4, n.wrapping_add(held));
    }

    /// 0x1caa9c: the read ring a0's bytes held; when there are some, where they start into *a1.
    pub(crate) fn f_1caa9c(&mut self, a0: u32, a1: u32) -> u32 {
        let b = a0.wrapping_add(0x5_0000);
        let held = self.ram.ri32(b + 4);
        if held != 0 {
            let size = self.ram.ri32(b + 8);
            let v = self.ram.ri32(b).wrapping_sub(held).wrapping_add(size);
            let v = if size == 0 { 0 } else { v.wrapping_rem(size) };
            self.ram.w32(a1, a0.wrapping_add(v as u32));
        }
        self.ram.r32(b + 4)
    }

    /// 0x1caae8: a1 bytes (at most the held ones) taken from the read ring a0.
    pub(crate) fn f_1caae8(&mut self, a0: u32, a1: u32) {
        let b = a0.wrapping_add(0x5_0000);
        let held = self.ram.ri32(b + 4);
        let n = if (a1 as i32) < held { a1 as i32 } else { held };
        self.ram.wi32(b + 4, held.wrapping_sub(n));
    }

    /// 0x1cab10: the movie's audio a0 set up: the sound driver's buffer asked for (RPC 0x108 into a stack buffer:
    /// its +0x14 the IOP buffer, +0x44), the ring a1 of a2 bytes (+0x30, +0x3c), a3 the IOP buffer's size (+0x48),
    /// the state +0 and the counters 0: 1.
    pub(crate) fn f_1cab10(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) -> u32 {
        let buf = self.snd_frame_enter(0x40);
        self.f_1c9040(0, 0, 0x108, buf as u64, 0, 0, 0, 0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
        let s0 = a0;
        self.ram.w32(s0, 0);
        self.ram.w32(s0 + 0x2c, 0);
        self.ram.w32(s0 + 0x30, a1);
        self.ram.w32(s0 + 0x34, 0);
        self.ram.w32(s0 + 0x38, 0);
        self.ram.w32(s0 + 0x3c, a2);
        self.ram.w32(s0 + 0x40, 0);
        self.ram.w32(s0 + 0x54, 0);
        self.ram.w32(s0 + 0x48, a3);
        self.ram.w32(s0 + 0x4c, 0);
        self.ram.w32(s0 + 0x50, 0);
        let v = self.ram.r32(buf + 0x14);
        self.ram.w32(s0 + 0x44, v);
        self.snd_frame_leave(buf, 0x40);
        1
    }

    /// 0x1caba0: the movie's audio a0 stopped (the sound command 0x401 with 1), its state and counters 0.
    pub(crate) fn f_1caba0(&mut self, a0: u32) {
        self.f_1c9040(0, 0, 0x401, 1, 0, 0, 0, 0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
        for o in [0, 0x2c, 0x34, 0x38, 0x40, 0x54, 0x4c, 0x50] {
            self.ram.w32(a0 + o, 0);
        }
    }

    /// 0x1cabf8: 1 (the movie audio's end, nothing to do).
    pub(crate) fn f_1cabf8(&mut self, a0: u32) -> u32 {
        let _ = a0;
        1
    }

    /// 0x1cadcc: whether the movie audio a0 has sent its whole IOP buffer (+0x54 >= +0x48).
    pub(crate) fn f_1cadcc(&mut self, a0: u32) -> u32 {
        (self.ram.ri32(a0 + 0x54) >= self.ram.ri32(a0 + 0x48)) as u32
    }

    /// 0x1cade0: the movie audio a0 started: a 0x60-byte stream request on the stack (+0 0xb, +4 1, +5 0, +0xc its
    /// IOP buffer's size +0x48) sent with the RPC 0x400, its state 2: 1.
    pub(crate) fn f_1cade0(&mut self, a0: u32) -> u32 {
        let sp = self.snd_frame_enter(0x60);
        self.ram.w32(sp, 0xb);
        self.ram.w8(sp + 4, 1);
        self.ram.w8(sp + 5, 0);
        let v = self.ram.r32(a0 + 0x48);
        self.ram.w32(sp + 0xc, v);
        self.f_1c9040(0, 0, 0x400, 0, sp as u64, 0, 0, 0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
        self.ram.w32(a0, 2);
        self.snd_frame_leave(sp, 0x60);
        1
    }

    /// 0x1cae40: the movie audio a0 fed: by its state (0: nothing; 1 prefilling: the IOP buffer's rest at +0x54;
    /// 2 playing: the free part behind the IOP's play position, RPC 0x407, 0x1caffc; 3: nothing) the IOP side's
    /// free space, filled in 1 KiB steps from the audio ring (+0x30, +0x3c bytes, +0x34 written, +0x38 held) when
    /// both have at least 1 KiB (0x1cb0a4); the counters advanced (+0x38, +0x54, +0x4c mod +0x48): the bytes sent.
    pub(crate) fn f_1cae40(&mut self, a0: u32) -> u32 {
        let s0 = a0;
        let sp = self.snd_frame_enter(0x10);
        let state = self.ram.ri32(s0);
        match state {
            0 | 3 => {
                self.snd_frame_leave(sp, 0x10);
                return 0;
            }
            1 => {
                let n = self.ram.ri32(s0 + 0x48);
                let sent = self.ram.ri32(s0 + 0x54);
                let r = if n == 0 { 0 } else { sent.wrapping_rem(n) };
                let v = r.wrapping_add(self.ram.ri32(s0 + 0x44));
                self.ram.wi32(sp, v);
                let v = self.ram.ri32(s0 + 0x48).wrapping_sub(self.ram.ri32(s0 + 0x54));
                self.ram.wi32(sp + 4, v);
                self.ram.w32(sp + 8, 0);
                self.ram.w32(sp + 0xc, 0);
            }
            2 => {
                let v = self.f_1c9040(0, 0, 0x407, 1, 0, 0, 0, 0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0) & 0x00ff_ffff;
                let t1 = v.wrapping_sub(self.ram.r32(s0 + 0x44));
                self.f_1caffc(sp, sp + 4, sp + 8, sp + 0xc, s0, t1);
            }
            // other states: the stack's four words as they are (zero here)
            _ => {}
        }
        // 0x1caf28
        let wr = self.ram.ri32(s0 + 0x34);
        let held = self.ram.ri32(s0 + 0x38);
        let size = self.ram.ri32(s0 + 0x3c);
        let v = wr.wrapping_sub(held).wrapping_add(size);
        let rd = if size == 0 { 0 } else { v.wrapping_rem(size) };
        let base = self.ram.r32(s0 + 0x30);
        let whole = ((if held > -1 { held } else { held.wrapping_add(0x3ff) }) >> 10) << 10;
        let t0 = (rd as u32).wrapping_add(base);
        let mut t1 = size.wrapping_sub(rd);
        if whole < t1 {
            t1 = whole;
        }
        let t3 = whole.wrapping_sub(t1);
        let a1 = self.ram.ri32(sp + 4);
        let a3 = self.ram.ri32(sp + 0xc);
        let mut s1 = 0u32;
        if a1.wrapping_add(a3) >= 0x400 && t1.wrapping_add(t3) >= 0x400 {
            let (d0, d2) = (self.ram.r32(sp), self.ram.r32(sp + 8));
            s1 = self.f_1cb0a4(d0, a1 as u32, d2, a3 as u32, t0, t1 as u32, base, t3 as u32);
        }
        let v = self.ram.r32(s0 + 0x38).wrapping_sub(s1);
        self.ram.w32(s0 + 0x38, v);
        let v = s1.wrapping_add(self.ram.r32(s0 + 0x54));
        self.ram.w32(s0 + 0x54, v);
        let v = s1.wrapping_add(self.ram.r32(s0 + 0x4c)) as i32;
        let n = self.ram.ri32(s0 + 0x48);
        self.ram.wi32(s0 + 0x4c, if n == 0 { 0 } else { v.wrapping_rem(n) });
        self.snd_frame_leave(sp, 0x10);
        s1
    }

    /// 0x1caffc: the free part of the movie audio a4's IOP buffer (+0x48 bytes at +0x44, written up to +0x4c)
    /// behind the play position a5, less 1 KiB, in whole KiB: its first piece into *a0 / *a1, the wrapped piece
    /// into *a2 / *a3 (0 / 0 when it does not wrap).
    pub(crate) fn f_1caffc(&mut self, a0: u32, a1: u32, a2: u32, a3: u32, a4: u32, a5: u32) {
        let t0 = a4;
        let n = self.ram.ri32(t0 + 0x48);
        let wr = self.ram.ri32(t0 + 0x4c);
        let v = (a5 as i32).wrapping_add(n).wrapping_sub(wr).wrapping_sub(0x400);
        let v = if n == 0 { 0 } else { v.wrapping_rem(n) };
        let free = ((if v > -1 { v } else { v.wrapping_add(0x3ff) }) >> 10) << 10;
        let base = self.ram.r32(t0 + 0x44);
        if n.wrapping_sub(wr) >= free {
            self.ram.w32(a0, base.wrapping_add(wr as u32));
            self.ram.wi32(a1, free);
            self.ram.w32(a2, 0);
            self.ram.w32(a3, 0);
        } else {
            let at = base.wrapping_add(self.ram.r32(t0 + 0x4c));
            self.ram.w32(a0, at);
            let first = self.ram.ri32(t0 + 0x48).wrapping_sub(self.ram.ri32(t0 + 0x4c));
            self.ram.wi32(a1, first);
            let b = self.ram.r32(t0 + 0x44);
            self.ram.w32(a2, b);
            let first = self.ram.ri32(t0 + 0x48).wrapping_sub(self.ram.ri32(t0 + 0x4c));
            self.ram.wi32(a3, free.wrapping_sub(first));
        }
    }

    /// 0x1cb0a4: the source pieces (t0, t1 bytes) and (t2, t3 bytes) sent into the destination pieces (a0, a1
    /// bytes) and (a2, a3 bytes) (0x1cb1ec, the IOP's memory), the source cut to what fits: the bytes sent.
    pub(crate) fn f_1cb0a4(&mut self, a0: u32, a1: u32, a2: u32, a3: u32, a4: u32, a5: u32, a6: u32, a7: u32) -> u32 {
        let (d1, l1, d2, l2) = (a0, a1 as i32, a2, a3 as i32);
        let (src1, src2) = (a4, a6);
        let mut n1 = a5 as i32;
        let mut n2 = a7 as i32;
        let cap = l1.wrapping_add(l2);
        let tot = n1.wrapping_add(n2);
        if cap < tot {
            let over = tot.wrapping_sub(cap);
            if over < n2 {
                n2 = n2.wrapping_sub(over);
            } else {
                n1 = n1.wrapping_sub(over.wrapping_sub(n2));
                n2 = 0;
            }
        }
        let s3 = l1.wrapping_sub(n1);
        if n1 >= l1 {
            self.f_1cb1ec(d1, src1, l1 as u32);
            self.f_1cb1ec(d2, src1.wrapping_add(l1 as u32), n1.wrapping_sub(l1) as u32);
            self.f_1cb1ec(d2.wrapping_add(n1 as u32).wrapping_sub(l1 as u32), src2, n2 as u32);
        } else if n2 >= s3 {
            self.f_1cb1ec(d1, src1, n1 as u32);
            self.f_1cb1ec(d1.wrapping_add(n1 as u32), src2, s3 as u32);
            self.f_1cb1ec(d2, src2.wrapping_add(l1 as u32).wrapping_sub(n1 as u32), n2.wrapping_sub(s3) as u32);
        } else {
            self.f_1cb1ec(d1, src1, n1 as u32);
            self.f_1cb1ec(d1.wrapping_add(n1 as u32), src2, n2 as u32);
        }
        n1.wrapping_add(n2) as u32
    }

    /// 0x1cb1ec: a2 bytes at a1 sent to the IOP's memory at a0 by the SIF DMA (the data cache flushed, a transfer
    /// record {source, destination, size, 0} on the stack, 0x1d25a0, waiting while 0x1d2580 says it runs): a2
    /// (0 when a2 <= 0).
    pub(crate) fn f_1cb1ec(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        if (a2 as i32) <= 0 {
            return 0;
        }
        let sp = self.snd_frame_enter(0x10);
        self.ram.w32(sp, a1);
        self.ram.w32(sp + 4, a0);
        self.ram.w32(sp + 8, a2);
        self.ram.w32(sp + 0xc, 0);
        self.f_1d2460();
        let id = self.f_1d25a0(sp, 1);
        while (self.f_1d2580(id) as i32) >= 0 {}
        self.snd_frame_leave(sp, 0x10);
        a2
    }

    /// 0x1cb25c: the movie audio a0 paused (state 3, the sound command 0x406 with 1, 1, 0): 1.
    pub(crate) fn f_1cb25c(&mut self, a0: u32) -> u32 {
        self.ram.w32(a0, 3);
        self.f_1c9040(0, 0, 0x406, 1, 1, 0, 0, 0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
        1
    }

    /// 0x1cb298: the movie audio a0 resumed (state 2, the sound command 0x406 with 1, 2, 0x64): 1.
    pub(crate) fn f_1cb298(&mut self, a0: u32) -> u32 {
        self.ram.w32(a0, 2);
        self.f_1c9040(0, 0, 0x406, 1, 2, 0x64, 0, 0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
        1
    }

    /// 0x1cb384: a0 written into the IPU's input DMA channel's CHCR (0x1000b400) with the DMA suspended and the
    /// interrupts off around it: hardware registers, the engine has no DMA: nothing done.
    pub(crate) fn f_1cb384(&mut self, a0: u32) {
        let _ = a0;
    }

    /// 0x1cb3f4: a DMA tag (a1 the address, a2 the id, a3 the quadword count, each its low 32 bits) stored at a0.
    pub(crate) fn f_1cb3f4(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) {
        let v = ((a1 as u64) << 32) | ((a2 as u64) << 28) | a3 as u64;
        self.ram.w64(a0, v);
    }

    /// 0x1cb418: the decoder's input ring a0 set up: +0 the buffer a1 (a3 sectors of 2 KiB, +8, +0x18 its bytes),
    /// +4 the DMA tags a2 (uncached), +0x50 / +0x54 the a5 time stamp slots at a4, +0x40 a semaphore (0x1d21e0,
    /// 1 of 1), then emptied (0x1cb490) and +0x48 (64 bits) 0: 1.
    pub(crate) fn f_1cb418(&mut self, a0: u32, a1: u32, a2: u32, a3: u32, a4: u32, a5: u32) -> u32 {
        let s0 = a0;
        self.ram.w32(s0, a1);
        self.ram.w32(s0 + 4, (a2 & 0x0fff_ffff) | 0x2000_0000);
        self.ram.w32(s0 + 8, a3);
        self.ram.w32(s0 + 0x18, a3 << 11);
        self.ram.w32(s0 + 0x50, a4);
        self.ram.w32(s0 + 0x54, a5);
        let sp = self.snd_frame_enter(0x20);
        self.ram.w32(sp + 8, 1);
        self.ram.w32(sp + 4, 1);
        let sema = self.f_1d21e0(sp);
        self.ram.w32(s0 + 0x40, sema);
        self.snd_frame_leave(sp, 0x20);
        self.f_1cb490(s0);
        self.ram.w64(s0 + 0x48, 0);
        1
    }

    /// 0x1cb490: the decoder's input ring a0 emptied: its counts (+0xc, +0x10, +0x14, +0x58, +0x5c 0, +0x44 1),
    /// its time stamp slots (+0x50, +0x54 of 0x18 bytes: -1, -1, 0, 0), its DMA tag chain rebuilt (+4: one REF tag
    /// of 0x80 quadwords per 2 KiB sector of +0, then a NEXT tag back to the chain's start, 0x1cb3f4). The IPU
    /// input DMA's registers (D4_QWC / MADR / TADR, 0x1cb384(5)) are hardware: not written. 1.
    pub(crate) fn f_1cb490(&mut self, a0: u32) -> u32 {
        let s1 = a0;
        self.ram.w32(s1 + 0xc, 0);
        self.ram.w32(s1 + 0x10, 0);
        self.ram.w32(s1 + 0x14, 0);
        self.ram.w32(s1 + 0x44, 1);
        self.ram.w32(s1 + 0x58, 0);
        self.ram.w32(s1 + 0x5c, 0);
        let mut i = 0i32;
        while i < self.ram.ri32(s1 + 0x54) {
            let o = (i as u32).wrapping_mul(0x18);
            let e = o.wrapping_add(self.ram.r32(s1 + 0x50));
            self.ram.w64(e, u64::MAX);
            let e = o.wrapping_add(self.ram.r32(s1 + 0x50));
            self.ram.w64(e + 8, u64::MAX);
            let e = o.wrapping_add(self.ram.r32(s1 + 0x50));
            self.ram.w32(e + 0x10, 0);
            let e = o.wrapping_add(self.ram.r32(s1 + 0x50));
            self.ram.w32(e + 0x14, 0);
            i += 1;
        }
        let mut i = 0i32;
        while i < self.ram.ri32(s1 + 8) {
            let tag = ((i as u32) << 4).wrapping_add(self.ram.r32(s1 + 4));
            let at = ((i as u32) << 11).wrapping_add(self.ram.r32(s1)) & 0x0fff_ffff;
            self.f_1cb3f4(tag, at, 3, 0x80);
            i += 1;
        }
        let tags = self.ram.r32(s1 + 4);
        let tag = ((i as u32) << 4).wrapping_add(tags);
        self.f_1cb3f4(tag, tags & 0x0fff_ffff, 2, 0);
        self.f_1cb384(5);
        1
    }

    /// 0x1cb5f4: the decoder's input ring a0's free space (under its semaphore +0x40): its first piece's address
    /// and size into *a1 / *a2, the wrapped piece's into *a3 / *a4 (0 / 0 when it does not wrap); the ring holds
    /// +8 sectors of 2 KiB (+0x18 bytes) at +0, +0xc / +0x10 sectors read / held, +0x14 bytes written.
    pub(crate) fn f_1cb5f4(&mut self, a0: u32, a1: u32, a2: u32, a3: u32, a4: u32) {
        let s0 = a0;
        let sema = self.ram.r32(s0 + 0x40);
        self.f_1d2220(sema);
        let held = self.ram.ri32(s0 + 0x10);
        let pos = (self.ram.ri32(s0 + 0xc).wrapping_add(held) << 11).wrapping_add(self.ram.ri32(s0 + 0x14));
        let size = self.ram.ri32(s0 + 0x18);
        let at = if size == 0 { 0 } else { pos.wrapping_rem(size) };
        let free = (self.ram.ri32(s0 + 8).wrapping_sub(held.wrapping_add(2)) << 11).wrapping_sub(self.ram.ri32(s0 + 0x14));
        if size.wrapping_sub(at) >= free {
            let v = (at as u32).wrapping_add(self.ram.r32(s0));
            self.ram.w32(a1, v);
            self.ram.wi32(a2, free);
            self.ram.w32(a3, 0);
            self.ram.w32(a4, 0);
        } else {
            let v = (at as u32).wrapping_add(self.ram.r32(s0));
            self.ram.w32(a1, v);
            let first = self.ram.ri32(s0 + 0x18).wrapping_sub(at);
            self.ram.wi32(a2, first);
            let b = self.ram.r32(s0);
            self.ram.w32(a3, b);
            let first = self.ram.ri32(s0 + 0x18).wrapping_sub(at);
            self.ram.wi32(a4, free.wrapping_sub(first));
        }
        let sema = self.ram.r32(s0 + 0x40);
        self.f_1d2200(sema);
    }

    /// 0x1cb6e8: a1 bytes written into the decoder's input ring a0 (under its semaphore): +0x14 and the 64-bit
    /// total +0x48 advanced.
    pub(crate) fn f_1cb6e8(&mut self, a0: u32, a1: u32) {
        let s0 = a0;
        let sema = self.ram.r32(s0 + 0x40);
        self.f_1d2220(sema);
        let v = a1.wrapping_add(self.ram.r32(s0 + 0x14));
        self.ram.w32(s0 + 0x14, v);
        let v = (a1 as i32 as i64 as u64).wrapping_add(self.ram.r64(s0 + 0x48));
        self.ram.w64(s0 + 0x48, v);
        let sema = self.ram.r32(s0 + 0x40);
        self.f_1d2200(sema);
    }

    /// 0x1cbd70: the decoder's input ring a0 deleted: 0x1cb384(5) and the IPU input DMA's registers cleared
    /// (hardware: not written), its semaphore deleted (0x1d21f0): 1.
    pub(crate) fn f_1cbd70(&mut self, a0: u32) -> u32 {
        self.f_1cb384(5);
        let sema = self.ram.r32(a0 + 0x40);
        self.f_1d21f0(sema);
        1
    }

    /// 0x1cbe08: the bytes the decoder's input ring a0 holds (+0x10 sectors << 11 + +0x14, under its semaphore).
    pub(crate) fn f_1cbe08(&mut self, a0: u32) -> u32 {
        let s0 = a0;
        let sema = self.ram.r32(s0 + 0x40);
        self.f_1d2220(sema);
        let v = (self.ram.r32(s0 + 0x10) << 11).wrapping_add(self.ram.r32(s0 + 0x14));
        let sema = self.ram.r32(s0 + 0x40);
        self.f_1d2200(sema);
        v
    }

    /// 0x1cbe54: the decoder's input ring a0's written bytes +0x14 rounded up to a whole 2 KiB sector (under its
    /// semaphore).
    pub(crate) fn f_1cbe54(&mut self, a0: u32) {
        let s0 = a0;
        let sema = self.ram.r32(s0 + 0x40);
        self.f_1d2220(sema);
        let x = self.ram.ri32(s0 + 0x14);
        let v = x.wrapping_add(0x7ff);
        let v = if v > -1 { v } else { x.wrapping_add(0xffe) };
        self.ram.wi32(s0 + 0x14, (v >> 11) << 11);
        let sema = self.ram.r32(s0 + 0x40);
        self.f_1d2200(sema);
    }

    /// 0x1cc2c0: the MPEG decoder a0 created (0x1dd020 with the work area a1 of a2 bytes), its callbacks 0..3 and
    /// 5 (0x1cc8b8, 0x1cc8e0, 0x1cc90c, 0x1cc930, 0x1cc954 by 0x1dd480), its state 0 (0x1cc434), its input ring
    /// (+0x48, 0x1cb418 with a3 .. a7): 1.
    pub(crate) fn f_1cc2c0(&mut self, a0: u32, a1: u32, a2: u32, a3: u32, a4: u32, a5: u32, a6: u32, a7: u32) -> u32 {
        let s0 = a0;
        self.f_1dd020(s0, a1, a2);
        self.f_1dd480(s0, 0, 0x001c_c8b8, 0);
        self.f_1dd480(s0, 1, 0x001c_c8e0, 0);
        self.f_1dd480(s0, 2, 0x001c_c90c, 0);
        self.f_1dd480(s0, 3, 0x001c_c930, 0);
        self.f_1dd480(s0, 5, 0x001c_c954, 0);
        self.f_1cc434(s0);
        self.f_1cb418(s0 + 0x48, a3, a4, a5, a6, a7);
        1
    }

    /// 0x1cc3dc: a decoder callback added (0x1dc738 with a0 .. a4 as they are): 1.
    pub(crate) fn f_1cc3dc(&mut self, a0: u32, a1: u32, a2: u32, a3: u32, a4: u32) -> u32 {
        self.f_1dc738(a0, a1, a2, a3, a4);
        1
    }

    /// 0x1cc3fc: the decoder a0's input ring's free space (0x1cb5f4 on a0 + 0x48 into *a1 .. *a4).
    pub(crate) fn f_1cc3fc(&mut self, a0: u32, a1: u32, a2: u32, a3: u32, a4: u32) {
        self.f_1cb5f4(a0 + 0x48, a1, a2, a3, a4);
    }

    /// 0x1cc418: a1 bytes written into the decoder a0's input ring (0x1cb6e8 on a0 + 0x48).
    pub(crate) fn f_1cc418(&mut self, a0: u32, a1: u32) {
        self.f_1cb6e8(a0 + 0x48, a1);
    }

    /// 0x1cc434: the decoder a0's state (+0xa8) 0.
    pub(crate) fn f_1cc434(&mut self, a0: u32) {
        self.ram.w32(a0 + 0xa8, 0);
    }

    /// 0x1cc43c: the decoder a0 deleted: its input ring (0x1cbd70 on a0 + 0x48), 0x1dd260: 1.
    pub(crate) fn f_1cc43c(&mut self, a0: u32) -> u32 {
        self.f_1cbd70(a0 + 0x48);
        self.f_1dd260(a0, 0, 0);
        1
    }

    /// 0x1cc470: the decoder a0's state (+0xa8) 1 (stopped by the player).
    pub(crate) fn f_1cc470(&mut self, a0: u32) {
        self.ram.w32(a0 + 0xa8, 1);
    }

    /// 0x1cc47c: the decoder a0's state (+0xa8).
    pub(crate) fn f_1cc47c(&mut self, a0: u32) -> u32 {
        self.ram.r32(a0 + 0xa8)
    }

    /// 0x1cc4cc: the bytes the decoder a0's input ring holds (0x1cbe08 on a0 + 0x48).
    pub(crate) fn f_1cc4cc(&mut self, a0: u32) -> u32 {
        self.f_1cbe08(a0 + 0x48)
    }

    /// 0x1cc51c: the end code (the 4 bytes at 0x20de48) put into the decoder a0's input ring when it has room
    /// for it (0x1cc3fc, 0x1cc998 into the uncached ring, 0x1cc418 on 0x1f90d0, the sector padded: 0x1cbe54), the
    /// state 2 when it was 0: 1; 0 when there is no room.
    pub(crate) fn f_1cc51c(&mut self, a0: u32) -> u32 {
        let s0 = a0;
        let sp = self.snd_frame_enter(0x20);
        let code = self.ram.r32(0x0020_de48);
        self.ram.w32(sp, code);
        self.f_1cc3fc(s0, sp + 0x10, sp + 0x14, sp + 0x18, sp + 0x1c);
        let (n1, n2) = (self.ram.ri32(sp + 0x14), self.ram.ri32(sp + 0x1c));
        if n1.wrapping_add(n2) < 4 {
            self.snd_frame_leave(sp, 0x20);
            return 0;
        }
        let d1 = (self.ram.r32(sp + 0x10) & 0x0fff_ffff) | 0x2000_0000;
        let d2 = (self.ram.r32(sp + 0x18) & 0x0fff_ffff) | 0x2000_0000;
        let v = self.f_1cc998(d1, n1 as u32, d2, n2 as u32, sp, 4, 0, 0);
        self.f_1cc418(0x001f_90d0, v);
        self.f_1cbe54(s0 + 0x48);
        if self.ram.r32(s0 + 0xa8) == 0 {
            self.ram.w32(s0 + 0xa8, 2);
        }
        self.snd_frame_leave(sp, 0x20);
        1
    }

    /// 0x1cc5f4: 1 when the decoder a0's input ring is empty (0x1cc4cc) and the decoder is done (0x1dd3c8).
    pub(crate) fn f_1cc5f4(&mut self, a0: u32) -> u32 {
        if self.f_1cc4cc(a0) != 0 {
            return 0;
        }
        (self.f_1dd3c8(a0) != 0) as u32
    }

    /// 0x1cc998: the source pieces (t0, t1 bytes) and (t2, t3 bytes) copied (0x1eb914) into the destination
    /// pieces (a0, a1 bytes) and (a2, a3 bytes): the bytes copied, 0 when they do not fit.
    pub(crate) fn f_1cc998(&mut self, a0: u32, a1: u32, a2: u32, a3: u32, a4: u32, a5: u32, a6: u32, a7: u32) -> u32 {
        let (d1, l1, d2, l2) = (a0, a1 as i32, a2, a3 as i32);
        let (src1, n1, src2, n2) = (a4, a5 as i32, a6, a7 as i32);
        if l1.wrapping_add(l2) < n1.wrapping_add(n2) {
            return 0;
        }
        let s2 = l1.wrapping_sub(n1);
        if n1 >= l1 {
            self.f_1eb914(d1, src1, l1 as u32);
            self.f_1eb914(d2, src1.wrapping_add(l1 as u32), n1.wrapping_sub(l1) as u32);
            self.f_1eb914(d2.wrapping_add(n1 as u32).wrapping_sub(l1 as u32), src2, n2 as u32);
        } else if n2 >= s2 {
            self.f_1eb914(d1, src1, n1 as u32);
            self.f_1eb914(d1.wrapping_add(n1 as u32), src2, s2 as u32);
            self.f_1eb914(d2, src2.wrapping_add(l1 as u32).wrapping_sub(n1 as u32), n2.wrapping_sub(s2) as u32);
        } else {
            self.f_1eb914(d1, src1, n1 as u32);
            self.f_1eb914(d1.wrapping_add(n1 as u32), src2, n2 as u32);
        }
        n1.wrapping_add(n2) as u32
    }

    /// 0x1ccac8: the picture queue a0 set up: +0 a1, +4 the pictures a2 (a3 of 0xa0a40 bytes, each's first word
    /// 0), +0x10 a3, +8 / +0xc 0.
    pub(crate) fn f_1ccac8(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) {
        self.ram.w32(a0, a1);
        self.ram.w32(a0 + 4, a2);
        self.ram.w32(a0 + 0x10, a3);
        self.ram.w32(a0 + 0xc, 0);
        self.ram.w32(a0 + 8, 0);
        let mut i = 0i32;
        while i < a3 as i32 {
            let p = (i as u32).wrapping_mul(0xa_0a40).wrapping_add(self.ram.r32(a0 + 4));
            self.ram.w32(p, 0);
            i += 1;
        }
    }

    /// 0x1ccb14: nothing (the picture queue's end, an empty function).
    pub(crate) fn f_1ccb14(&mut self, a0: u32) {
        let _ = a0;
    }

    /// 0x1ccb2c: 1 when the picture queue a0 is full (+0xc == +0x10).
    pub(crate) fn f_1ccb2c(&mut self, a0: u32) -> u32 {
        (self.ram.r32(a0 + 0xc) == self.ram.r32(a0 + 0x10)) as u32
    }

    /// 0x1ccc90: the movie's display a0 set up for a1 x a2 pixels: the picture counters 0x20de54..0x20de64 and
    /// +0x28 0, +0x2c the frame's size in 64 x 32 pages, +0x30 / +0x34 the size; its display environment (0x1ce488
    /// 640 x 448, then DISPFB / DISPLAY adjusted) put out (0x1ce6f8), the paths reset (0x1ce420), the drawing
    /// context set (the GS packet at 0x212ac0: PRMODECONT 1, FRAME_1 (width a1), TEST_1 0, SCISSOR_1, XYOFFSET_1
    /// 0, CLAMP_1, 0x1cd708..0x1cdbb4 setting `gs_regs`; its DMA kick to the GIF is dropped), the paths waited for
    /// (0x1ce850).
    pub(crate) fn f_1ccc90(&mut self, a0: u32, a1: u32, a2: u32) {
        let s0 = a0;
        for at in [0x0020_de54u32, 0x0020_de58, 0x0020_de5c, 0x0020_de60, 0x0020_de64] {
            self.ram.w32(at, 0);
        }
        self.ram.w32(s0 + 0x28, 0);
        let (w, h) = (a1 as i32, a2 as i32);
        let pw = (if w.wrapping_add(0x3f) > -1 { w.wrapping_add(0x3f) } else { w.wrapping_add(0x7e) }) >> 6;
        let ph = ((if h.wrapping_add(0x1f) > -1 { h.wrapping_add(0x1f) } else { h.wrapping_add(0x3e) }) >> 5) << 11;
        self.ram.wi32(s0 + 0x2c, pw.wrapping_mul(ph) >> 11);
        self.ram.w32(s0 + 0x30, a1);
        self.ram.w32(s0 + 0x34, a2);
        self.f_1ce488(s0, 0, 0x280, 0x1c0, 0, 0);
        let v = ((self.ram.r32(s0 + 0x14) & 0xffff_f800 | 0x28) & 0xffc0_07ff) | 0x4000;
        self.ram.w32(s0 + 0x14, v);
        let v = (self.ram.r32(s0 + 0x10) & 0xffff_81ff) | 0x1800;
        self.ram.w32(s0 + 0x10, v);
        self.f_1ce6f8(s0);
        self.f_1ce420();
        let pkt = (0x0021_2ac0 & 0x0fff_ffff) | 0x2000_0000;
        let p = self.f_1cd708(pkt, 0xe, 1, 0, 0, 0, 1, 6);
        let p = self.f_1cdb18(p, 1);
        let w = self.ram.ri32(s0 + 0x30);
        let fbw = (if w.wrapping_add(0x3f) > -1 { w.wrapping_add(0x3f) } else { w.wrapping_add(0x7e) }) >> 6;
        let p = self.f_1cd9f0(p, 0, fbw as u32, 0, 0);
        let sp = self.snd_frame_enter(0x10);
        self.ram.w32(sp, 0);
        let p = self.f_1cda34(p, 0, 0, 0, 0, 0, 0, 0);
        self.snd_frame_leave(sp, 0x10);
        let x1 = self.ram.r32(s0 + 0x30).wrapping_sub(1);
        let h = self.ram.ri32(s0 + 0x34);
        let y1 = (((if h.wrapping_add(0x1f) > -1 { h.wrapping_add(0x1f) } else { h.wrapping_add(0x3e) }) >> 5) << 6).wrapping_add(h.wrapping_mul(3));
        let p = self.f_1cdaac(p, 0, x1, 0, y1 as u32);
        let p = self.f_1cdaec(p, 0, 0);
        self.f_1cdbb4(p, 1, 1, 0, 0, 0, 0);
        self.f_1ce850(0);
    }

    /// 0x1ccecc: the movie's display ended: the paths reset (0x1ce420), CLAMP_1 0 (the GS packet at 0x212ac0 by
    /// 0x1cd708 / 0x1cdbb4: `gs_regs`; its DMA kick to the GIF is dropped), the paths waited for (0x1ce850).
    pub(crate) fn f_1ccecc(&mut self) {
        self.f_1ce420();
        let pkt = (0x0021_2ac0 & 0x0fff_ffff) | 0x2000_0000;
        let p = self.f_1cd708(pkt, 0xe, 1, 0, 0, 0, 1, 1);
        self.f_1cdbb4(p, 0, 0, 0, 0, 0, 0);
        self.f_1ce850(0);
    }

    /// 0x1cd448: the movie's display a0 cleared to the colour a1: a sprite over its +0x30 x (its height in pages
    /// x 64 + 3 x its height) pixels (the GS packet at 0x212c00: 0x1cd708, 0x1cd604; its DMA kick to the GIF is
    /// dropped), the paths waited for (0x1ce850).
    pub(crate) fn f_1cd448(&mut self, a0: u32, a1: u32) {
        let sp = self.snd_frame_enter(0x10);
        self.ram.w32(sp, 0);
        self.ram.w32(sp + 4, 0);
        let w = self.ram.r32(a0 + 0x30) << 4;
        self.ram.w32(sp + 8, w);
        let h = self.ram.ri32(a0 + 0x34);
        let y = (((if h.wrapping_add(0x1f) > -1 { h.wrapping_add(0x1f) } else { h.wrapping_add(0x3e) }) >> 5) << 6).wrapping_add(h.wrapping_mul(3));
        self.ram.wi32(sp + 0xc, y << 4);
        let pkt = (0x0021_2c00 & 0x0fff_ffff) | 0x2000_0000;
        let p = self.f_1cd708(pkt, 0xe, 1, 0, 0, 0, 1, 4);
        self.f_1cd604(p, sp, a1);
        self.snd_frame_leave(sp, 0x10);
        self.f_1ce850(0);
    }

    /// 0x1cd604: a sprite of the colour a2 (RGBA bytes) over the rectangle a1 (x, y, width, height in 1/16
    /// pixels) put into the GS packet at a0: PRIM 0x106, XYZ2, RGBAQ, XYZ2 (`gs_regs`, 0x1cd8b4 / 0x1cd9b8 /
    /// 0x1cd968) and drawn: one `Draw2d` at the GS's coordinates (the movie's XYOFFSET is 0). The packet's end.
    pub(crate) fn f_1cd604(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        let sp = self.snd_frame_enter(0x10);
        self.ram.w32(sp, 0);
        self.ram.w32(sp + 4, 0);
        let p = self.f_1cd8b4(a0, 6, 0, 0, 0, 0, 0, 1);
        self.snd_frame_leave(sp, 0x10);
        let (x0, y0) = (self.ram.r32(a1), self.ram.r32(a1 + 4));
        let p = self.f_1cd9b8(p, x0, y0, 0);
        let p = self.f_1cd968(p, a2 & 0xff, (a2 >> 8) & 0xff, (a2 >> 16) & 0xff, a2 >> 24, 0);
        let x1 = self.ram.r32(a1).wrapping_add(self.ram.r32(a1 + 8));
        let y1 = self.ram.r32(a1 + 4).wrapping_add(self.ram.r32(a1 + 0xc));
        let p = self.f_1cd9b8(p, x1, y1, 0);
        let fx = |v: u32| (v & 0xffff) as f32 / 16.0;
        let (ax, ay, bx, by) = (fx(x0), fx(y0), fx(x1), fx(y1));
        self.draws.push(super::super::draw::Draw2d {
            shade: None,
            xy: [[ax, ay], [bx, ay], [ax, by], [bx, by]],
            uv: [[0.0; 2]; 4],
            tex: None,
            rgba: a2.to_le_bytes(),
            tex_alpha: false,
            z: 0,
            prim: self.gs_regs[0] as u32,
            alpha: self.gs_alpha,
            halved: false,
        });
        p
    }

    /// 0x1cd708: a GIF tag (a1 the registers, a2 NREG, a3 FLG, a4 PRIM, a5 PRE, a6 EOP, a7 NLOOP) at the packet
    /// a0: packet bookkeeping for the GS (not written: the engine sets `gs_regs` as the registers are put in):
    /// the packet's next quadword.
    pub(crate) fn f_1cd708(&mut self, a0: u32, a1: u64, a2: u32, a3: u32, a4: u32, a5: u32, a6: u32, a7: u32) -> u32 {
        let _ = (a1, a2, a3, a4, a5, a6, a7);
        a0 + 0x10
    }

    /// 0x1cd75c: the GS register a1 set to a2 (an A+D quadword of the packet at a0): `gs_regs` (ALPHA_1 / _2 also
    /// `gs_alpha`, TEST_1 / _2 also `gs_test`): the packet's next quadword.
    pub(crate) fn f_1cd75c(&mut self, a0: u32, a1: u32, a2: u64) -> u32 {
        let r = (a1 & 0xff) as usize;
        if r < self.gs_regs.len() {
            self.gs_regs[r] = a2;
        }
        if r == 0x42 || r == 0x43 {
            self.gs_alpha = a2;
        }
        if r == 0x47 || r == 0x48 {
            self.gs_test = a2;
        }
        a0 + 0x10
    }

    /// 0x1cd8b4: PRIM (0) set (0x1cd75c at a0): a1 the primitive, a2 IIP, a3 TME, a4 FGE, a5 ABE, a6 AA1, a7 FST,
    /// the stack arguments CTXT and FIX (the caller's frame).
    pub(crate) fn f_1cd8b4(&mut self, a0: u32, a1: u32, a2: u32, a3: u32, a4: u32, a5: u32, a6: u32, a7: u32) -> u32 {
        let (ctxt, fix) = (self.snd_stack_arg(0), self.snd_stack_arg(1));
        let v = a1 as u64 | (a2 as u64) << 3 | (a3 as u64) << 4 | (a4 as u64) << 5 | (a5 as u64) << 6 | (a6 as u64) << 7 | (a7 as u64) << 8 | (ctxt as u64) << 9 | (fix as u64) << 10;
        self.f_1cd75c(a0, 0, v)
    }

    /// 0x1cd968: RGBAQ (1) set (0x1cd75c at a0): a1 R, a2 G, a3 B, a4 A, a5 Q.
    pub(crate) fn f_1cd968(&mut self, a0: u32, a1: u32, a2: u32, a3: u32, a4: u32, a5: u32) -> u32 {
        let v = a1 as u64 | (a2 as u64) << 8 | (a3 as u64) << 16 | (a4 as u64) << 24 | (a5 as u64) << 32;
        self.f_1cd75c(a0, 1, v)
    }

    /// 0x1cd9b8: XYZ2 (5) set (0x1cd75c at a0): a1 X, a2 Y, a3 Z.
    pub(crate) fn f_1cd9b8(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) -> u32 {
        let v = a1 as u64 | (a2 as u64) << 16 | (a3 as u64) << 32;
        self.f_1cd75c(a0, 5, v)
    }

    /// 0x1cd9f0: FRAME_1 (0x4c) set (0x1cd75c at a0): a1 FBP, a2 FBW, a3 PSM, a4 FBMSK.
    pub(crate) fn f_1cd9f0(&mut self, a0: u32, a1: u32, a2: u32, a3: u32, a4: u32) -> u32 {
        let v = a1 as u64 | (a2 as u64) << 16 | (a3 as u64) << 24 | (a4 as u64) << 32;
        self.f_1cd75c(a0, 0x4c, v)
    }

    /// 0x1cda34: TEST_1 (0x47) set (0x1cd75c at a0): a1 ATE, a2 ATST, a3 AREF, a4 AFAIL, a5 DATE, a6 DATM, a7 ZTE,
    /// the stack argument ZTST (the caller's frame).
    pub(crate) fn f_1cda34(&mut self, a0: u32, a1: u32, a2: u32, a3: u32, a4: u32, a5: u32, a6: u32, a7: u32) -> u32 {
        let ztst = self.snd_stack_arg(0);
        let v = a1 as u64 | (a2 as u64) << 1 | (a3 as u64) << 4 | (a4 as u64) << 12 | (a5 as u64) << 14 | (a6 as u64) << 15 | (a7 as u64) << 16 | (ztst as u64) << 17;
        self.f_1cd75c(a0, 0x47, v)
    }

    /// 0x1cdaac: SCISSOR_1 (0x40) set (0x1cd75c at a0): a1 X0, a2 X1, a3 Y0, a4 Y1.
    pub(crate) fn f_1cdaac(&mut self, a0: u32, a1: u32, a2: u32, a3: u32, a4: u32) -> u32 {
        let v = a1 as u64 | (a2 as u64) << 16 | (a3 as u64) << 32 | (a4 as u64) << 48;
        self.f_1cd75c(a0, 0x40, v)
    }

    /// 0x1cdaec: XYOFFSET_1 (0x18) set (0x1cd75c at a0): a1 X, a2 Y.
    pub(crate) fn f_1cdaec(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        let v = a1 as u64 | (a2 as u64) << 32;
        self.f_1cd75c(a0, 0x18, v)
    }

    /// 0x1cdb18: PRMODECONT (0x1a) set to a1 (0x1cd75c at a0).
    pub(crate) fn f_1cdb18(&mut self, a0: u32, a1: u32) -> u32 {
        self.f_1cd75c(a0, 0x1a, a1 as u64)
    }

    /// 0x1cdbb4: CLAMP_1 (8) set (0x1cd75c at a0): a1 WMS, a2 WMT, a3 MINU, a4 MAXU, a5 MINV, a6 MAXV.
    pub(crate) fn f_1cdbb4(&mut self, a0: u32, a1: u32, a2: u32, a3: u32, a4: u32, a5: u32, a6: u32) -> u32 {
        let v = a1 as u64 | (a2 as u64) << 2 | (a3 as u64) << 4 | (a4 as u64) << 14 | (a5 as u64) << 24 | (a6 as u64) << 34;
        self.f_1cd75c(a0, 8, v)
    }

    /// 0x1cde60: the movie's picture started: the frame waits (0x1ce7b8) while the field is a0, then the picture
    /// counters 0x20de38 0, 0x20de54 1 (showing), 0x20de58 0.
    pub(crate) fn f_1cde60(&mut self, a0: u32) {
        while self.f_1ce7b8() == a0 {}
        self.ram.w32(0x0020_de38, 0);
        self.ram.w32(0x0020_de54, 1);
        self.ram.w32(0x0020_de58, 0);
    }

    /// 0x1cde9c: the movie's picture stopped (0x20de54 and 0x20de38 0).
    pub(crate) fn f_1cde9c(&mut self) {
        self.ram.w32(0x0020_de54, 0);
        self.ram.w32(0x0020_de38, 0);
    }

    /// 0x1cdea8: the movie file a1 opened into the file record a0: a name `cdrom0:<path>` is read from the disc
    /// (+0 1; the path upper-cased with '\' for '/', ";1" added unless it has a ';' (0x20de88 / 0x20de78 /
    /// 0x20de80); the drive set up once (0x20de68), a 0x28010-byte stream buffer (+0x28, 0x1d60b8) for the
    /// stream (0x1da938), the file searched (0x1d8790 into +8, retried until found), +4 its size, the stream
    /// started at its sector (0x1da968)): 1; any other name (a device prefix kept, none: 0x20de98's) is opened
    /// by the file system (+0 0, 0x1d55c0 into +0x2c, +4 its size by seeking to its end, 0x1d5878): 1, 0 when
    /// it cannot (closed again, 0x1d5780).
    pub(crate) fn f_1cdea8(&mut self, a0: u32, a1: u32) -> u32 {
        let (s3, s4) = (a0, a1);
        let sp = self.snd_frame_enter(0x150);
        let mut s2 = self.f_1eac58(s4, 0x3a);
        if s2 == 0 {
            let w = self.ram.r32(0x0020_de98);
            self.ram.w32(sp + 0x100, w);
            let h = self.ram.r16(0x0020_de9c);
            self.ram.w16(sp + 0x104, h);
            self.ram.w32(s3, 0);
            self.f_1ebd30(sp, 0x0020_de90, [sp + 0x100, s4, 0, 0, 0, 0]);
        } else {
            let s0 = s2.wrapping_sub(s4);
            let s1 = sp + 0x100;
            self.f_1ec610(s1 as u64, s4, s0);
            self.ram.w8(s1.wrapping_add(s0), 0);
            s2 = s2.wrapping_add(1);
            if self.f_1ec280(s1 as u64, 0x0020_de70) != 0 {
                self.ram.w32(s3, 0);
                self.f_1ebd30(sp, 0x0020_de90, [sp + 0x100, s2, 0, 0, 0, 0]);
            } else {
                let n = self.f_1ec4d8(s2) as i32;
                self.ram.w32(s3, 1);
                let mut i = 0i32;
                while i < n {
                    let p = s2.wrapping_add(i as u32);
                    if self.ram.ri8(p) == 0x2f {
                        self.ram.w8(p, 0x5c);
                    }
                    let c = self.ram.ri8(p);
                    let f = self.ram.r8((c as i32 as u32).wrapping_add(0x0020_b9a9));
                    let c = if f & 2 != 0 { c.wrapping_sub(0x20) } else { c };
                    i += 1;
                    self.ram.w8(p, c as u8);
                }
                let a3 = if self.f_1eac58(s4, 0x3b) != 0 { 0x0020_de78 } else { 0x0020_de80 };
                self.f_1ebd30(sp, 0x0020_de88, [s2, a3, 0, 0, 0, 0]);
            }
        }
        self.f_1ebbd8(0x0020_9c90);
        let r = if self.ram.r32(s3) != 0 {
            if self.ram.r32(0x0020_de68) == 0 {
                self.f_1d9a98(0);
                self.f_1da3d8(1);
                let _ = self.f_1d9d80(0);
                self.ram.w32(0x0020_de68, 1);
            }
            let m = self.f_1d60b8(0x2_8010);
            self.ram.w32(s3 + 0x28, m);
            self.f_1da938(0x50, 5, (m.wrapping_add(0xf) >> 4) << 4);
            while self.f_1d8790(s3 + 8, sp) == 0 {
                let _ = self.f_1d9d80(0);
                self.f_1ebbd8(0x0020_9ca0);
            }
            self.f_1ebbd8(0x0020_9cc8);
            let size = self.ram.r32(s3 + 0xc);
            self.ram.w32(s3 + 4, size);
            self.ram.w8(sp + 0x140, 0);
            self.ram.w8(sp + 0x141, 1);
            self.ram.w8(sp + 0x142, 0);
            let lsn = self.ram.r32(s3 + 8);
            self.f_1da968(lsn, sp + 0x140);
            1
        } else {
            // the open's mode register a2 is the printf's leftover (unknown): 0
            let fd = self.f_1d55c0(sp, 1, 0, 0, 0, 0, 0, 0);
            self.ram.w32(s3 + 0x2c, fd);
            if (fd as i32) < 0 {
                self.f_1ebbd8(0x0020_9ce0);
                0
            } else {
                let fd = self.ram.r32(s3 + 0x2c);
                let size = self.f_1d5878(fd, 0, 2);
                self.ram.w32(s3 + 4, size);
                let mut ok = false;
                if (size as i32) < 0 {
                    self.f_1ebbd8(0x0020_9d00);
                } else {
                    let fd = self.ram.r32(s3 + 0x2c);
                    if (self.f_1d5878(fd, 0, 0) as i32) >= 0 {
                        ok = true;
                    } else {
                        self.f_1ebbd8(0x0020_9d20);
                    }
                }
                if ok {
                    1
                } else {
                    let fd = self.ram.r32(s3 + 0x2c);
                    self.f_1d5780(fd);
                    0
                }
            }
        };
        self.snd_frame_leave(sp, 0x150);
        r
    }

    /// 0x1ce1ac: the movie file a0 closed: the disc stream stopped (0x1daa00) and its buffer freed (0x1d6128), or
    /// the file closed (0x1d5780): 1.
    pub(crate) fn f_1ce1ac(&mut self, a0: u32) -> u32 {
        if self.ram.r32(a0) != 0 {
            self.f_1daa00();
            let m = self.ram.r32(a0 + 0x28);
            self.f_1d6128(m);
        } else {
            let fd = self.ram.r32(a0 + 0x2c);
            self.f_1d5780(fd);
        }
        1
    }

    /// 0x1ce1fc: a2 bytes of the movie file a0 read into a1: from the disc stream (0x1daa38 by 2 KiB sectors; an
    /// error printed and the read state 0x20de18 1) or the file (0x1d5a60): the bytes read.
    pub(crate) fn f_1ce1fc(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        if self.ram.r32(a0) != 0 {
            let sectors = ((a2 as i32) >> 11) as u32;
            let sp = self.snd_frame_enter(0x10);
            let n = self.f_1daa38(sectors, a1, 1, sp);
            let got = n << 11;
            if self.ram.r32(sp) != 0 {
                self.f_1ebbd8(0x0020_9d38);
                self.ram.w32(0x0020_de18, 1);
            }
            self.snd_frame_leave(sp, 0x10);
            got
        } else {
            let fd = self.ram.r32(a0 + 0x2c);
            self.f_1d5a60(fd, a1, a2)
        }
    }

    /// 0x1ce6f8: sceGsPutDispEnv: the display environment a0 written into the GS's privileged registers (PMODE,
    /// SMODE2, DISPFB1 / 2, DISPLAY1 / 2, BGCOLOR at 0x12000000..): hardware registers, the engine has none (its
    /// display is its own): nothing written.
    pub(crate) fn f_1ce6f8(&mut self, a0: u32) {
        let _ = a0;
        let _ = self.f_1ce410();
    }

    /// 0x1ce7b8: sceGsSyncV: the frame waited for (sync mode 0: 0x1d2660; else 0x1d26a0, its CSR): in interlace
    /// mode the field shown (CSR bit 13; the engine has no GS: its CSR reads 0, the even field), else 1.
    pub(crate) fn f_1ce7b8(&mut self) -> u32 {
        let s0 = self.f_1ce410();
        if self.ram.r32(s0 + 8) == 0 {
            self.f_1d2660();
            if self.ram.ri16(s0) != 1 {
                return 1;
            }
            // the GS's CSR (0x12001000) FIELD bit
            0
        } else {
            let v = self.f_1d26a0();
            if self.ram.ri16(s0) != 1 {
                return 1;
            }
            ((v as i32) >> 13) as u32 & 1
        }
    }

    /// 0x1ce850: sceGsSyncPath: a0 0 waits until the DMA channels 1 / 2, VIF1, VU1 and the GIF are idle (a time
    /// out printing their registers: -1), else gives their busy bits: the engine has no DMA, VIF or GIF in flight
    /// (every status register reads idle): 0.
    pub(crate) fn f_1ce850(&mut self, a0: u32) -> u32 {
        let _ = a0;
        0
    }

    /// 0x1cecd8: sceGsSetDefLoadImage: the image transfer packet at a0 for the destination base a1, width a2, pixel
    /// format a3, rectangle a4, a5, a6 x a7 (all i16): the size in quadwords by the format (0 / 0x30: w h / 4,
    /// 1 / 0x31: 3 w h / 16, 2 / 0xa / 0x32 / 0x3a: / 8, 0x13 / 0x1b: / 16, 0x14 / 0x24 / 0x2c: / 32, else 0);
    /// over 0x7fff: the error printed, 0; else the GIF tag (A+D, 4 registers), BITBLTBUF, TRXPOS, TRXREG, TRXDIR
    /// 0 and the image GIF tag (+0x50, the size, EOP, IMAGE) written as the program does: 6. The packet stays in
    /// RAM for the caller to send.
    pub(crate) fn f_1cecd8(&mut self, a0: u32, a1: u32, a2: u32, a3: u32, a4: u32, a5: u32, a6: u32, a7: u32) -> u32 {
        let s = |v: u32| v as i16 as i64;
        let (dbp, dbw, psm, x, y, w, h) = (s(a1), s(a2), s(a3), s(a4), s(a5), s(a6), s(a7));
        let wh = (w as i32).wrapping_mul(h as i32);
        let size = if (psm as u64) < 0x3b {
            match psm {
                0 | 0x30 => wh >> 2,
                1 | 0x31 => wh.wrapping_mul(2).wrapping_add(wh) >> 4,
                2 | 0xa | 0x32 | 0x3a => wh >> 3,
                0x13 | 0x1b => wh >> 4,
                0x14 | 0x24 | 0x2c => wh >> 5,
                _ => 0,
            }
        } else {
            0
        };
        if size > 0x7fff {
            self.f_1ebbd8(0x0020_9f50);
            return 0;
        }
        let tag0 = (0x4u64 & (u64::MAX >> 4)) | 0x1000_0000_0000_0000;
        let image = (((size & 0x7fff) as u64 | 0x8000) & 0xf3ff_ffff_ffff_ffff) | 0x0800_0000_0000_0000;
        let bitbltbuf = ((dbp << 48) >> 16) | (dbw << 48) | (psm << 56);
        let trxpos = ((x << 48) >> 16) | (y << 48);
        let trxreg = ((w << 48) >> 48) | ((h << 48) >> 16);
        let words: [u64; 12] = [tag0, 0xe, bitbltbuf as u64, 0x50, trxpos as u64, 0x51, trxreg as u64, 0x52, 0, 0x53, image, 0];
        for (k, v) in words.iter().enumerate() {
            self.ram.w64(a0 + 8 * k as u32, *v);
        }
        6
    }

    /// 0x1d1e20: the kernel call LoadExecPS2 (6): the program a0 (a1 arguments a2) loaded and run in place of this
    /// one. There is no kernel nor another program in the engine: nothing (logged).
    pub(crate) fn f_1d1e20(&mut self, a0: u32, a1: u32, a2: u32) {
        let _ = (a1, a2);
        log::warn!("br3: the program asks to run {} (LoadExecPS2): not done", self.ram.cstr(a0));
    }

    /// 0x1d1ec0: AddIntcHandler (kernel call 0x10, interrupt cause a0, handler a1, next a2: registers the
    /// signature does not carry). There is no kernel in the engine: no handler is installed (the engine runs the
    /// frame itself) and the id given is 0.
    pub(crate) fn f_1d1ec0(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        let _ = (a0, a1, a2);
        0
    }

    /// 0x1d1ee0: RemoveIntcHandler (kernel call 0x11): nothing for the engine (no kernel, no handler installed).
    pub(crate) fn f_1d1ee0(&mut self, a0: u32, a1: u32) {
        let _ = (a0, a1);
    }

    /// 0x1d1ef0: the kernel call AddDmacHandler (0x12): the handler a1 for the DMA channel a0's interrupt (a2 the
    /// position). No kernel and no DMA interrupts in the engine (the handler is never called): the handler's id 1.
    pub(crate) fn f_1d1ef0(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        let _ = (a0, a1, a2);
        1
    }

    /// 0x1d1f10: the kernel call RemoveDmacHandler (0x13): the handler a1 of the DMA channel a0 removed. No kernel:
    /// nothing, 0.
    pub(crate) fn f_1d1f10(&mut self, a0: u32, a1: u32) -> u32 {
        let _ = (a0, a1);
        0
    }

    /// 0x1d1f20: _EnableIntc (kernel call 0x14, the interrupt cause in a0): nothing for the engine (no interrupt
    /// controller).
    pub(crate) fn f_1d1f20(&mut self, a0: u32) {
        let _ = a0;
    }

    /// 0x1d1f30: _DisableIntc (kernel call 0x15, the interrupt cause in a0): nothing for the engine (no interrupt
    /// controller).
    pub(crate) fn f_1d1f30(&mut self, a0: u32) {
        let _ = a0;
    }

    /// 0x1d1f40: the kernel call _EnableDmac (0x16): the DMA channel a0's interrupt enabled. No kernel: nothing, 0.
    pub(crate) fn f_1d1f40(&mut self, a0: u32) -> u32 {
        let _ = a0;
        0
    }

    /// 0x1d1f50: the kernel call _DisableDmac (0x17): the DMA channel a0's interrupt disabled. No kernel: nothing,
    /// 0.
    pub(crate) fn f_1d1f50(&mut self, a0: u32) -> u32 {
        let _ = a0;
        0
    }

    /// 0x1d1f60: the kernel call SetAlarm (0x18): the handler a1 (argument a2) called after a0 horizontal lines. No
    /// kernel and no timer in the engine (the handler is never called): the alarm's id 1.
    pub(crate) fn f_1d1f60(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        let _ = (a0, a1, a2);
        1
    }

    /// 0x1d1f70: the kernel call ReleaseAlarm (0x19): the alarm a0 cancelled. No kernel: nothing, 0.
    pub(crate) fn f_1d1f70(&mut self, a0: u32) -> u32 {
        let _ = a0;
        0
    }

    /// 0x1d1f80: the kernel call iEnableIntc (-0x1a, from an interrupt handler): the interrupt a0 enabled. No
    /// kernel: nothing, 0.
    pub(crate) fn f_1d1f80(&mut self, a0: u32) -> u32 {
        let _ = a0;
        0
    }

    /// 0x1d1f90: the kernel call iDisableIntc (-0x1b, from an interrupt handler): the interrupt a0 disabled. No
    /// kernel: nothing, 0.
    pub(crate) fn f_1d1f90(&mut self, a0: u32) -> u32 {
        let _ = a0;
        0
    }

    /// 0x1d1fe0: the kernel call CreateThread (0x20): a thread from the parameters a0 (function, stack, priority).
    /// No kernel and no other thread in the engine (the thread never runs): the thread's id 2 (the program's main
    /// thread being 1).
    pub(crate) fn f_1d1fe0(&mut self, a0: u32) -> u32 {
        let _ = a0;
        2
    }

    /// 0x1d1ff0: DeleteThread (kernel call 0x21, the thread id in a0): nothing for the engine (no kernel threads).
    pub(crate) fn f_1d1ff0(&mut self, a0: u32) {
        let _ = a0;
    }

    /// 0x1d2000: the kernel call StartThread (0x22): the thread a0 started with the argument a1. No kernel (the
    /// thread never runs): its id a0.
    pub(crate) fn f_1d2000(&mut self, a0: u32, a1: u32) -> u32 {
        let _ = a1;
        a0
    }

    /// 0x1d2020: the kernel call ExitDeleteThread (0x24): the calling thread ended and deleted. Only the program's
    /// main thread runs in the engine: nothing.
    pub(crate) fn f_1d2020(&mut self) {}

    /// 0x1d2030: TerminateThread (kernel call 0x25, the thread id in a0): nothing for the engine (no kernel
    /// threads).
    pub(crate) fn f_1d2030(&mut self, a0: u32) {
        let _ = a0;
    }

    /// 0x1d2070: the kernel call ChangeThreadPriority (0x29): the thread a0's priority made a1. No kernel: nothing,
    /// 0.
    pub(crate) fn f_1d2070(&mut self, a0: u32, a1: u32) -> u32 {
        let _ = (a0, a1);
        0
    }

    /// 0x1d2090: RotateThreadReadyQueue (kernel call 0x2b, the priority in a0): nothing for the engine (no kernel
    /// threads).
    pub(crate) fn f_1d2090(&mut self, a0: u32) {
        let _ = a0;
    }

    /// 0x1d20d0: the kernel call GetThreadId (0x2f): the calling thread's id: the program's main thread, 1.
    pub(crate) fn f_1d20d0(&mut self) -> u32 {
        1
    }

    /// 0x1d20e0: the kernel call ReferThreadStatus (0x30): the thread a0's status into the record a1. No kernel:
    /// the record left as it is (the program only passes it), the id a0.
    pub(crate) fn f_1d20e0(&mut self, a0: u32, a1: u32) -> u32 {
        let _ = a1;
        a0
    }

    /// 0x1d21e0: the kernel call CreateSema (0x40): a semaphore from the parameters a0 (count, maximum, initial
    /// count). No kernel and only one thread in the engine, so a semaphore is never contended: the id 1 for every
    /// semaphore (WaitSema / PollSema then never block or fail).
    pub(crate) fn f_1d21e0(&mut self, a0: u32) -> u32 {
        let _ = a0;
        1
    }

    /// 0x1d21f0: the kernel call DeleteSema (0x41): the semaphore a0 deleted. No kernel: its id a0.
    pub(crate) fn f_1d21f0(&mut self, a0: u32) -> u32 {
        a0
    }

    /// 0x1d2200: the kernel call SignalSema (0x42): the semaphore a0 signalled. No kernel (never contended, see
    /// 0x1d21e0): its id a0.
    pub(crate) fn f_1d2200(&mut self, a0: u32) -> u32 {
        a0
    }

    /// 0x1d2210: the kernel call iSignalSema (-0x43, from an interrupt handler): the semaphore a0 signalled. No
    /// kernel: its id a0.
    pub(crate) fn f_1d2210(&mut self, a0: u32) -> u32 {
        a0
    }

    /// 0x1d2220: the kernel call WaitSema (0x44): the semaphore a0 taken, waiting for it. No kernel and one thread
    /// (see 0x1d21e0): taken at once, its id a0.
    pub(crate) fn f_1d2220(&mut self, a0: u32) -> u32 {
        a0
    }

    /// 0x1d2230: the kernel call PollSema (0x45): the semaphore a0 taken if free (its id), else a negative error.
    /// No kernel and one thread (see 0x1d21e0): always free, its id a0.
    pub(crate) fn f_1d2230(&mut self, a0: u32) -> u32 {
        a0
    }

    /// 0x1d2550: SetVSyncFlag (kernel call 0x73, the two flag words a0 / a1 the kernel sets at the next vertical
    /// blank): nothing for the engine (no kernel; the words are left as they are).
    pub(crate) fn f_1d2550(&mut self) {}

    /// 0x1d2580: sceSifDmaStat (kernel call 0x76, the transfer id in a0): negative when the transfer to the IOP is
    /// over. There is no SIF DMA in the engine, so every transfer is over: -1 (the program's waits for it end at
    /// once).
    pub(crate) fn f_1d2580(&mut self, a0: u32) -> u32 {
        let _ = a0;
        0xffff_ffff
    }

    /// 0x1d25a0: the kernel call sceSifSetDma (0x77): the a1 transfers of the table a0 (source, destination, size,
    /// mode) to the IOP queued. There is no IOP: nothing is sent; the transfer's id 1 (not 0: queued).
    pub(crate) fn f_1d25a0(&mut self, a0: u32, a1: u32) -> u32 {
        let _ = (a0, a1);
        1
    }

    /// 0x1d25b0: the kernel call isceSifSetDma (-0x77, from an interrupt handler): as 0x1d25a0, the id 1.
    pub(crate) fn f_1d25b0(&mut self, a0: u32, a1: u32) -> u32 {
        let _ = (a0, a1);
        1
    }

    /// 0x1d25c0: the kernel call sceSifSetDChain (0x78): the SIF's receiving DMA channel restarted. No IOP: nothing.
    pub(crate) fn f_1d25c0(&mut self) {}

    /// 0x1d25d0: the kernel call isceSifSetDChain (-0x78, from an interrupt handler): as 0x1d25c0, nothing.
    pub(crate) fn f_1d25d0(&mut self) {}

    /// 0x1d25e0: the kernel call sceSifSetReg (0x79): the SIF register a0 set to a1. No IOP: nothing, 0.
    pub(crate) fn f_1d25e0(&mut self, a0: u32, a1: u32) -> u32 {
        let _ = (a0, a1);
        0
    }

    /// 0x1d25f0: the kernel call sceSifGetReg (0x7a): the SIF register a0. No IOP: every register 0.
    pub(crate) fn f_1d25f0(&mut self, a0: u32) -> u32 {
        let _ = a0;
        0
    }

    /// 0x1d2660: the wait for the vertical blank: the interrupt controller's V-blank start bit (INTC_STAT
    /// 0x1000f000 bit 2) cleared, waited for, and cleared again. Hardware only: there is no interrupt controller in
    /// the engine (its frame loop paces the game), so it does nothing.
    pub(crate) fn f_1d2660(&mut self) {}

    /// 0x1d26a0: the wait for the vertical blank through the kernel's V-sync flag: SetVSyncFlag (0x1d2550) on two
    /// stack words, the first cleared, then the V-blank bit of INTC_STAT (0x1000f000) or the kernel's flag waited
    /// for, the bit cleared, and the second word (the kernel's 64-bit field count) given. No kernel and no
    /// interrupt controller in the engine: the wait ends at once and the count the kernel would write is 0.
    pub(crate) fn f_1d26a0(&mut self) -> u32 {
        self.f_1d2550();
        0
    }

    /// 0x1d29f8: DisableIntc: _DisableIntc (0x1d1f30) with the interrupts off around it (the Status register's
    /// EIE bit, restored after). The interrupt enable is the CPU's: only the call remains.
    pub(crate) fn f_1d29f8(&mut self, a0: u32) {
        self.f_1d1f30(a0);
    }

    /// 0x1d2a60: EnableIntc: _EnableIntc (0x1d1f20) with the interrupts off around it (the Status register's EIE
    /// bit, restored after). The interrupt enable is the CPU's: only the call remains.
    pub(crate) fn f_1d2a60(&mut self, a0: u32) {
        self.f_1d1f20(a0);
    }

    /// 0x1d2ac8: sceDisableDmac: the DMA channel a0's interrupt disabled (0x1d1f50) with the interrupts off around
    /// the call when they were on (the DI / EI and the COP0 status checks are the console's: dropped); its result.
    pub(crate) fn f_1d2ac8(&mut self, a0: u32) -> u32 {
        self.f_1d1f50(a0)
    }

    /// 0x1d2b30: sceEnableDmac: the DMA channel a0's interrupt enabled (0x1d1f40), the interrupts off around the call
    /// as 0x1d2ac8 (dropped); its result.
    pub(crate) fn f_1d2b30(&mut self, a0: u32) -> u32 {
        self.f_1d1f40(a0)
    }

    /// 0x1d2b98: SetAlarm: the handler a1 (argument a2) after a0 (16 bits) horizontal lines (0x1d1f60), the
    /// interrupts off around the call as 0x1d2ac8 (dropped); the alarm's id.
    pub(crate) fn f_1d2b98(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        self.f_1d1f60(a0 & 0xffff, a1, a2)
    }

    /// 0x1d3cc0: sceSifGetSreg: the SIF software register a0 (the words at 0x213380, the IOP sets them).
    pub(crate) fn f_1d3cc0(&mut self, a0: u32) -> u32 {
        self.ram.r32((a0 << 2).wrapping_add(0x0021_3380))
    }

    /// 0x1d3d08: sceSifInitCmd: once (0x1f930c): the SIF command layer's data (0x213258: the receive buffer
    /// 0x213180, the send buffer 0x213200, the system handlers 0x213280 (32 of 8 bytes, cleared), the user handlers
    /// none, the software registers 0x213380 (32 words, cleared), the handlers of commands 0 and 1 0x1d3cb0 /
    /// 0x1d3c90), the data cache flushed (0x1d2460), the SIF's DMA channel 5 handler added (0x1d1ef0 with 0x1d4220,
    /// its id at 0x213254) and enabled (0x1d2b30); then the IOP's buffer address from the SIF register 0x80000000
    /// (0x1d25f0, kept at 0x213260): known: the "change address" command 0x80000000 sent (0x1d41a0 with the record
    /// 0x213240: +0x10 0x213180); else (after the wait for the IOP's ready flag) the address from the register 2,
    /// the SIF registers 0x80000000 / 0x80000001 set, and the "init" command 0x80000002 sent. The interrupts' DI / EI
    /// are dropped; the DMA hardware registers (0x1000e010 D_STAT, 0x1000c000 D5_CHCR) read as 0 (no hardware: the
    /// SIF receive chain restarted, 0x1d25c0); the wait for the IOP's SIF flag 0x20000 (register 4) is dropped (no
    /// IOP: it would never come; the flag is read once).
    pub(crate) fn f_1d3d08(&mut self) {
        if self.ram.r32(0x001f_930c) != 0 {
            return;
        }
        let d = 0x0021_3258u32;
        self.ram.w32(0x001f_930c, 1);
        self.ram.w32(d, 0x0021_3180 | 0x2000_0000);
        self.ram.w32(d + 0x1c, 0x0021_3380);
        self.ram.w32(d + 4, 0x0021_3200 | 0x2000_0000);
        self.ram.w32(d + 0x10, 0x20);
        self.ram.w32(d + 8, 0);
        self.ram.w32(d + 0xc, 0x0021_3280);
        self.ram.w32(d + 0x14, 0);
        self.ram.w32(d + 0x18, 0);
        for i in 0..32u32 {
            self.ram.w32(0x0021_3280 + 8 * i, 0);
            self.ram.w32(0x0021_3280 + 8 * i + 4, 0);
        }
        for i in 0..32u32 {
            self.ram.w32(0x0021_3380 + 0x7c - 4 * i, 0);
        }
        self.ram.w32(0x0021_3280, 0x001d_3cb0);
        self.ram.w32(0x0021_3280 + 8, 0x001d_3c90);
        self.ram.w32(0x0021_3280 + 0xc, d);
        self.ram.w32(0x0021_3280 + 4, d);
        self.f_1d2460();
        // D_STAT (0x1000e010) & 0x20 would be acknowledged; D5_CHCR (0x1000c000) & 0x100 not set: no hardware, 0.
        self.f_1d25c0();
        let id = self.f_1d1ef0(5, 0x001d_4220, 0);
        self.ram.w32(0x0021_3254, id);
        self.f_1d2b30(5);
        let v = self.f_1d25f0(0x8000_0000);
        self.ram.w32(d + 8, v);
        if v != 0 {
            self.ram.w32(0x0021_3240 + 0x10, 0x0021_3180);
            self.f_1d41a0(0x8000_0000, 0x0021_3240, 0x14, 0, 0, 0);
            return;
        }
        let _ = self.f_1d25f0(4) & 0x2_0000;
        let v = self.f_1d25f0(2);
        self.ram.w32(d + 8, v);
        self.f_1d25e0(0x8000_0000, v);
        self.f_1d25e0(0x8000_0001, d);
        self.ram.w32(0x0021_3240 + 0x10, 0x0021_3180);
        self.ram.w32(0x0021_3240 + 0xc, 0);
        self.f_1d41a0(0x8000_0002, 0x0021_3240, 0x14, 0, 0, 0);
    }

    /// 0x1d3fa8: sceSifExitCmd: the SIF's DMA channel 5 interrupt disabled (0x1d2ac8), its handler (id at 0x213254)
    /// removed, the command layer marked not initialised (0x1f930c 0).
    pub(crate) fn f_1d3fa8(&mut self) {
        self.f_1d2ac8(5);
        let id = self.ram.r32(0x0021_3254);
        self.f_1d1f10(5, id);
        self.ram.w32(0x001f_930c, 0);
    }

    /// 0x1d4010: sceSifAddCmdHandler: the handler a1 (data a2) of the SIF command a0 into the system table
    /// (*0x213264, a0 with the top bit set) or the user table (*0x21326c), 8 bytes per command (a0 << 3).
    pub(crate) fn f_1d4010(&mut self, a0: u32, a1: u32, a2: u32) {
        let base = if (a0 as i32) >= 0 { self.ram.r32(0x0021_326c) } else { self.ram.r32(0x0021_3264) };
        let e = (a0 << 3).wrapping_add(base);
        self.ram.w32(e + 4, a2);
        self.ram.w32(e, a1);
    }

    /// 0x1d4068: sceSifSendCmd's body: the command a0 with the packet a2 (a3 bytes, 0x10..0x70; otherwise 0) sent
    /// to the IOP, with a6 bytes of extra data from a4 to the IOP's a5 first when a6 > 0 (the packet's header: +0
    /// size | extra size << 8, +4 the IOP's address, +8 the command); the DMA table on the stack (the extra data,
    /// then the packet to the IOP's buffer *0x213260, mode 0x44), the data cache written back (0x1d4340), queued
    /// by sceSifSetDma (0x1d25a0, or 0x1d25b0 from an interrupt handler when a1 & 1): its id, 0 when not queued.
    pub(crate) fn f_1d4068(&mut self, a0: u32, a1: u32, a2: u32, a3: u32, a4: u32, a5: u32, a6: u32) -> u32 {
        if a3.wrapping_sub(0x10) >= 0x61 {
            return 0;
        }
        let sp = self.files_frame_enter(0x20);
        let mut s2 = 0u32;
        let off;
        if (a6 as i32) > 0 {
            let v = self.ram.r8(a2) as u32;
            self.ram.w32(a2 + 4, a5);
            s2 = 1;
            self.ram.w32(sp, a4);
            self.ram.w32(a2, v | a6 << 8);
            self.ram.w32(sp + 4, a5);
            self.ram.w32(sp + 8, a6);
            self.ram.w32(sp + 0xc, 0);
            if a1 & 4 != 0 {
                self.f_1d4340(a4, a6);
            }
            off = s2 << 4;
        } else {
            let v = self.ram.r8(a2) as u32;
            self.ram.w32(a2 + 4, 0);
            self.ram.w32(a2, v);
            off = 0;
        }
        self.ram.w32(sp + off, a2);
        self.ram.w32(sp + 4 + off, self.ram.r32(0x0021_3260));
        self.ram.w32(sp + 8 + off, a3);
        self.ram.w32(a2 + 8, a0);
        self.ram.w8(a2, a3 as u8);
        self.ram.w32(sp + 0xc + off, 0x44);
        self.f_1d4340(a2, a3);
        s2 += 1;
        let r = if a1 & 1 != 0 { self.f_1d25b0(sp, s2) } else { self.f_1d25a0(sp, s2) };
        self.files_frame_leave(sp, 0x20);
        r
    }

    /// 0x1d41a0: sceSifSendCmd: the command a0 with the packet a1 (a2 bytes) and a5 bytes of extra data from a3 to
    /// the IOP's a4 (0x1d4068, from a thread): the DMA id, 0 when not queued.
    pub(crate) fn f_1d41a0(&mut self, a0: u32, a1: u32, a2: u32, a3: u32, a4: u32, a5: u32) -> u32 {
        self.f_1d4068(a0, 0, a1, a2, a3, a4, a5)
    }

    /// 0x1d43f0: sceSifInitRpc: once (0x1f9310): the command layer initialised (0x1d3d08), the RPC data (0x214c00:
    /// +0 the packet counter 1, +4 / +8 the 0x20 packets of 0x40 bytes at 0x213400 (uncached), +0x14 / +0x18 the
    /// 0x20 receive buffers at 0x213c00, +0x1c 0x214400, +0x20 0x20, +0xc / +0x10 / +0x24 0), the RPC command
    /// handlers (0x80000008 end 0x1d4710, 0x80000009 bind 0x1d49d0, 0x8000000a call 0x1d4bc0, 0x8000000c rdata
    /// 0x1d47c8) added (0x1d4010); unless the IOP's RPC layer is up (SIF register 0x80000002, 0x1d25f0), the "init"
    /// command 0x80000002 sent (0x1d41a0 with the packet 0x213440: +0xc 1), and the register 0x80000002 set to 1.
    /// The interrupts' DI / EI are dropped; the wait for the IOP's answer (the software register 0 not 0, 0x1d3cc0)
    /// is dropped (no IOP: it would never come; the register is read once).
    pub(crate) fn f_1d43f0(&mut self) {
        if self.ram.r32(0x001f_9310) != 0 {
            return;
        }
        self.ram.w32(0x001f_9310, 1);
        self.f_1d3d08();
        let s0 = 0x0021_4c00u32;
        self.ram.w32(s0 + 0x20, 0x20);
        self.ram.w32(s0, 1);
        self.ram.w32(s0 + 0x1c, 0x0021_4400 | 0x2000_0000);
        self.ram.w32(s0 + 4, 0x0021_3400 | 0x2000_0000);
        self.ram.w32(s0 + 0x14, 0x0021_3c00 | 0x2000_0000);
        self.ram.w32(s0 + 8, 0x20);
        self.ram.w32(s0 + 0xc, 0);
        self.ram.w32(s0 + 0x10, 0);
        self.ram.w32(s0 + 0x18, 0x20);
        self.ram.w32(s0 + 0x24, 0);
        self.f_1d4010(0x8000_0008, 0x001d_4710, s0);
        self.f_1d4010(0x8000_0009, 0x001d_49d0, s0);
        self.f_1d4010(0x8000_000a, 0x001d_4bc0, s0);
        self.f_1d4010(0x8000_000c, 0x001d_47c8, s0);
        if self.f_1d25f0(0x8000_0002) != 0 {
            return;
        }
        self.ram.w32(0x0021_3440 + 0xc, 1);
        self.f_1d41a0(0x8000_0002, 0x0021_3440, 0x10, 0, 0, 0);
        let _ = self.f_1d3cc0(0);
        self.f_1d25e0(0x8000_0002, 1);
    }

    /// 0x1d45d8: an RPC packet taken from the pool a0 (+4 the packets of 0x40 bytes, +8 their count, +0 the id
    /// counter): the first free one (+0x10 bit 0 clear) marked used (+0x10 its index << 16 | 5), given the next id
    /// (+0x18; the counter skips 0) and itself as its address (+0x14): the packet, 0 when all are used. (The
    /// interrupts' DI / EI around it are dropped.)
    pub(crate) fn f_1d45d8(&mut self, a0: u32) -> u32 {
        let mut p = self.ram.r32(a0 + 4);
        let n = self.ram.ri32(a0 + 8);
        let mut i = 0i32;
        while i < n {
            if self.ram.r32(p + 0x10) & 1 == 0 {
                self.ram.w32(p + 0x10, (i as u32) << 16 | 5);
                let c = self.ram.r32(a0);
                let mut id = c.wrapping_add(1);
                self.ram.w32(a0, id);
                if id == 1 {
                    self.ram.w32(a0, c.wrapping_add(2));
                    id = 1;
                }
                self.ram.w32(p + 0x18, id);
                self.ram.w32(p + 0x14, p);
                return p;
            }
            i += 1;
            p = p.wrapping_add(0x40);
        }
        0
    }

    /// 0x1d4680: the RPC packet a0 given back: its id (+0x18) 0, its used bit (+0x10 bit 0) cleared.
    pub(crate) fn f_1d4680(&mut self, a0: u32) {
        self.ram.w32(a0 + 0x18, 0);
        self.ram.w32(a0 + 0x10, self.ram.r32(a0 + 0x10) & 0xffff_fffe);
    }

    /// 0x1d4a80: sceSifBindRpc: the client a0 bound to the IOP's RPC server a1 (mode a2): its +0x10 / +0x24 (the
    /// server) cleared, a packet taken (0x1d45d8 from 0x214c00; none: -1) and filled (+0x20 the server's number,
    /// +0x14 itself, +0x1c the client; the client's +0 the packet, +4 its id), the bind command 0x80000009 sent
    /// (0x1d41a0, 0x40 bytes); waiting (a2 bit 0 clear): on a semaphore (0x1d21e0 from the parameters on the stack,
    /// at the client's +8; failed: the packet given back, -3) signalled by the IOP's answer (0x1d2220), deleted;
    /// not sent: the packet given back (and the semaphore deleted), -2; else 0. Not waiting: +8 -1, -2 when not
    /// sent, else 0.
    pub(crate) fn f_1d4a80(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        self.ram.w32(a0 + 0x10, 0);
        self.ram.w32(a0 + 0x24, 0);
        let s0 = self.f_1d45d8(0x0021_4c00);
        if s0 == 0 {
            return u32::MAX;
        }
        self.ram.w32(a0, s0);
        self.ram.w32(a0 + 4, self.ram.r32(s0 + 0x18));
        self.ram.w32(s0 + 0x20, a1);
        self.ram.w32(s0 + 0x14, s0);
        self.ram.w32(s0 + 0x1c, a0);
        if a2 & 1 == 0 {
            let sp = self.files_frame_enter(0x20);
            self.ram.w32(sp + 8, 0);
            self.ram.w32(sp + 4, 1);
            let sem = self.f_1d21e0(sp);
            self.files_frame_leave(sp, 0x20);
            self.ram.w32(a0 + 8, sem);
            if (sem as i32) < 0 {
                self.f_1d4680(s0);
                return (-3i32) as u32;
            }
            if self.f_1d41a0(0x8000_0009, s0, 0x40, 0, 0, 0) == 0 {
                self.f_1d4680(s0);
                self.f_1d21f0(self.ram.r32(a0 + 8));
                return (-2i32) as u32;
            }
            self.f_1d2220(self.ram.r32(a0 + 8));
            self.f_1d21f0(self.ram.r32(a0 + 8));
            0
        } else {
            self.ram.w32(a0 + 8, u32::MAX);
            if self.f_1d41a0(0x8000_0009, s0, 0x40, 0, 0, 0) != 0 {
                return 0;
            }
            self.f_1d4680(s0);
            (-2i32) as u32
        }
    }

    /// 0x1d4e40: sceSifCheckStatRpc: 1 while the client a0's last request is pending (its packet +0 still has the
    /// client's id +4 and is in use, +0x10 bit 0), else 0.
    pub(crate) fn f_1d4e40(&mut self, a0: u32) -> u32 {
        let p = self.ram.r32(a0);
        if p == 0 || self.ram.r32(a0 + 4) != self.ram.r32(p + 0x18) || self.ram.r32(p + 0x10) & 1 == 0 {
            return 0;
        }
        1
    }

    /// 0x1d5a60: the file system's read of a2 bytes of the handle a0 into a1: checked as 0x1d5780, the request (2:
    /// file, buffer, size, the alignment record 0x2158c0 at 0x214c40; the end record 0x215a80: the record, the
    /// semaphore -1 or *0x1f9318 when not waiting) with the data cache written back over the buffer (unless the
    /// file has flag 0x20000000), the record and the request (0x1d4340), sent to the file server (0x1d4c50 with the
    /// end function 0x1d59c8 that copies the unaligned ends); -1 when that fails, 0 when not waiting, else the IOP's
    /// answer (the bytes read).
    pub(crate) fn f_1d5a60(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        let s0 = self.f_1d5388(a0);
        if self.ram.r32(0x001f_9314) == 0 {
            return u32::MAX;
        }
        if self.f_1d53c0() != 0 {
            return (-0x10i32) as u32;
        }
        if s0 == 0 || self.ram.r32(s0 + 4) == 0 {
            self.f_1d53c8();
            return (-9i32) as u32;
        }
        let s2 = 0x0021_4c40u32;
        let s3 = 0x0021_5a80u32;
        let s1 = 0x0021_58c0u32;
        self.ram.w32(s3 + 4, u32::MAX);
        self.ram.w32(s3, s1);
        self.ram.w32(s2 + 4, a1);
        self.ram.w32(s2, self.ram.r32(s0));
        self.ram.w32(s2 + 8, a2);
        self.ram.w32(s2 + 0xc, s1);
        let mut f = self.ram.r32(s0 + 4);
        let mut nowait = 0;
        if f & 0x8000 != 0 {
            nowait = 1;
            self.ram.w32(s3 + 4, self.ram.r32(0x001f_9318));
            f = self.ram.r32(s0 + 4);
        }
        if f & 0x2000_0000 == 0 {
            self.f_1d4340(a1, a2);
        }
        self.f_1d4340(s1, 0x90);
        self.f_1d4340(s2, 0x10);
        if (self.f_1d4c50(0x0021_5a50, 2, nowait, s2, 0x10, 0x0021_5880, 4, 0x001d_59c8) as i32) < 0 {
            self.f_1d53c8();
            return u32::MAX;
        }
        if self.ram.r32(s0 + 4) & 0x8000 != 0 {
            return 0;
        }
        let r = self.ram.r32(0x0021_5880 | 0x2000_0000);
        self.f_1d53c8();
        r
    }

    /// 0x1d60b8: an IOP memory call (the client 0x215ac0, function 1): 0 when the library is not bound (0x1f9320
    /// negative); else a0 into the send word 0x215b40, the call made (4 bytes out, 4 back into 0x215b00) and the
    /// IOP's answer (0x215b00) given, 0 when the call fails.
    pub(crate) fn f_1d60b8(&mut self, a0: u32) -> u32 {
        if (self.ram.r32(0x001f_9320) as i32) < 0 {
            return 0;
        }
        self.ram.w32(0x0021_5b40, a0);
        let r = self.f_1d4c50(0x0021_5ac0, 1, 0, 0x0021_5b40, 4, 0x0021_5b00, 4, 0);
        if (r as i32) < 0 {
            return 0;
        }
        self.ram.r32(0x0021_5b00)
    }

    /// 0x1d6128: an IOP memory call (the client 0x215ac0, function 2, the free of a0): 0 when the library is not
    /// bound (0x1f9320 negative); else a0 into the send word 0x215b80, the call made (4 bytes out, 4 back into
    /// 0x215b00) and the IOP's answer (0x215b00) given, -1 when the call fails.
    pub(crate) fn f_1d6128(&mut self, a0: u32) -> u32 {
        if (self.ram.r32(0x001f_9320) as i32) < 0 {
            return 0;
        }
        self.ram.w32(0x0021_5b80, a0);
        let r = self.f_1d4c50(0x0021_5ac0, 2, 0, 0x0021_5b80, 4, 0x0021_5b00, 4, 0);
        if (r as i32) < 0 {
            return 0xffff_ffff;
        }
        self.ram.r32(0x0021_5b00)
    }

    /// 0x1d6290: the IOP module loader's RPC bound (sceSifLoadModule's library, server 0x80000006, client
    /// 0x215ec0): 0 at once when already bound (0x1f9324 not negative). Else the bind (0x1d4a80; -1 when it
    /// fails); the program then spins (a 0x100000 count delay) and binds again until the IOP has set the client's
    /// server (+0x24): that wait is the IOP's, and there is no IOP, so the client counts as bound at once. Then
    /// 0x1f9324 0, the first call (function 0xff, 4 bytes back into 0x215cc0; 0xfffeffff when it fails), the IOP's
    /// version tag copied into 0x215ee8, and 0.
    pub(crate) fn f_1d6290(&mut self) -> u32 {
        if (self.ram.r32(0x001f_9324) as i32) >= 0 {
            return 0;
        }
        let r = self.f_1d4a80(0x0021_5ec0, 0x8000_0006, 0);
        if (r as i32) < 0 {
            return 0xffff_ffff;
        }
        self.ram.w32(0x001f_9324, 0);
        let r = self.f_1d4c50(0x0021_5ec0, 0xff, 0, 0, 0, 0x0021_5cc0, 4, 0);
        if (r as i32) < 0 {
            return 0xfffe_ffff;
        }
        self.ram.copy(0x0021_5ee8, 0x0021_5cc0, 4);
        0
    }

    /// 0x1d6390: 1 when the module loader's IOP version tag (0x215ee8) is neither of the library's two tags
    /// (0x1f92f8, *0x1f9328), compared with memcmp (0x1eb880) over 4 bytes; else 0.
    pub(crate) fn f_1d6390(&mut self) -> u32 {
        if self.f_1eb880(0x0021_5ee8, 0x001f_92f8, 4) == 0 {
            return 0;
        }
        let other = self.ram.r32(0x001f_9328);
        (self.f_1eb880(0x0021_5ee8, other, 4) != 0) as u32
    }

    /// 0x1d6620: sceSifLoadModule's request (path a0, argument bytes a1 at a2, the loader's function a3): bound
    /// first (0x1d6290; 0xffff0000 when it fails), the IOP's version checked (0x1d6390; 0xfffefffc when it does
    /// not match); the path into the request 0x215cc0 (+8, strncpy of 0xfc bytes, +0x103 the NUL), the arguments'
    /// size (+0, at most 0xfc: larger ones are cut to 0xfc) and bytes (+0x104), or none when a2 is 0 (+0 and +0x104
    /// 0); the call made (0x200 bytes out, 4 back into 0x215cc0) and the IOP's answer (+0) given, 0xfffeffff when
    /// the call fails.
    pub(crate) fn f_1d6620(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) -> u32 {
        if (self.f_1d6290() as i32) < 0 {
            return 0xffff_0000;
        }
        if self.f_1d6390() != 0 {
            return 0xfffe_fffc;
        }
        let req = 0x0021_5cc0u32;
        self.f_1ec610(req as u64 + 8, a0, 0xfc);
        self.ram.w8(req + 0x103, 0);
        if a2 == 0 {
            self.ram.w8(req + 0x104, 0);
            self.ram.w32(req, 0);
        } else if (a1 as i32) < 0xfd {
            self.f_1eb914(req + 0x104, a2, a1);
            self.ram.w32(req, a1);
        } else {
            // the size over 0xfc: 0xfc bytes copied (doublewords, then the last 0x1c bytes)
            self.ram.copy(req + 0x104, a2, 0xfc);
            self.ram.w32(req, 0xfc);
        }
        let r = self.f_1d4c50(0x0021_5ec0, a3, 0, req, 0x200, req, 4, 0);
        if (r as i32) < 0 {
            return 0xfffe_ffff;
        }
        self.ram.r32(req)
    }

    /// 0x1d6820: sceSifLoadModule (path a0, argument bytes a1 at a2): the loader's request 0x1d6620 with function
    /// 0; its result (negative on failure).
    pub(crate) fn f_1d6820(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        self.f_1d6620(a0, a1, a2, 0)
    }

    /// 0x1d8088: the disc library's delay: a semaphore (0x1d21e0, the parameters on the stack: maximum 1, initial
    /// 0), an alarm after a0 (16 bits) lines whose handler (0x1d8080) signals it (0x1d2b98), the semaphore waited
    /// for (0x1d2220) and deleted.
    pub(crate) fn f_1d8088(&mut self, a0: u32) {
        let s1 = a0 & 0xffff;
        let sp = self.files_frame_enter(0x20);
        self.ram.w32(sp + 4, 1);
        self.ram.w32(sp + 8, 0);
        self.ram.w32(sp + 0x14, 0);
        let s0 = self.f_1d21e0(sp);
        self.files_frame_leave(sp, 0x20);
        self.f_1d2b98(s1, 0x001d_8080, s0);
        self.f_1d2220(s0);
        self.f_1d21f0(s0);
    }

    /// 0x1d8420: the disc library's semaphores made when either of the first two is missing (-1): 0x1f9380 (the
    /// N commands) and 0x1f9384 (the S commands) with an initial count 1, 0x1f9388 (the callback's) with 0
    /// (0x1d21e0, the parameters on the stack, maximum 1); 0x1f938c (an N command running) 0.
    pub(crate) fn f_1d8420(&mut self) {
        if self.ram.r32(0x001f_9380) != u32::MAX && self.ram.r32(0x001f_9384) != u32::MAX {
            return;
        }
        let sp = self.files_frame_enter(0x20);
        self.ram.w32(sp + 0x14, 0);
        self.ram.w32(sp + 4, 1);
        self.ram.w32(sp + 8, 1);
        let a = self.f_1d21e0(sp);
        self.ram.w32(0x001f_9380, a);
        let b = self.f_1d21e0(sp);
        self.ram.w32(0x001f_9384, b);
        self.ram.w32(sp + 8, 0);
        let c = self.f_1d21e0(sp);
        self.ram.w32(0x001f_9388, c);
        self.ram.w32(0x001f_938c, 0);
        self.files_frame_leave(sp, 0x20);
    }

    /// 0x1d84b8: the disc library's semaphores deleted (0x1d21f0: 0x1f9380, 0x1f9384, 0x1f9388), the callback's
    /// first signalled with 0x1f93c0 -1 when a callback thread exists (0x1f937c).
    pub(crate) fn f_1d84b8(&mut self) {
        if self.ram.r32(0x001f_937c) != 0 {
            self.ram.w32(0x001f_93c0, u32::MAX);
            self.f_1d2200(self.ram.r32(0x001f_9388));
        }
        self.f_1d21f0(self.ram.r32(0x001f_9380));
        self.f_1d21f0(self.ram.r32(0x001f_9384));
        self.f_1d21f0(self.ram.r32(0x001f_9388));
    }

    /// 0x1d8648: the disc's power-off callback registered with the IOP: the RPC initialised (0x1d43f0), the client
    /// 0x2168a0 bound to the server 0x80000596 once (0x1f9394; the program tries 0x12 times for the IOP's answer,
    /// see `files_bind`), then the request 0xb (0x2168c8) sent without waiting (0x1d4c50 function 1, the end
    /// function 0x1d8130): whether it was sent.
    pub(crate) fn f_1d8648(&mut self) -> u32 {
        self.f_1d43f0();
        if self.ram.ri32(0x001f_9394) < 0 {
            self.files_bind(0x0021_68a0, 0x8000_0596, 0x0020_a610);
            self.ram.w32(0x001f_9394, 0);
        }
        self.ram.w32(0x0021_68c8, 0xb);
        let r = self.f_1d4c50(0x0021_68a0, 1, 1, 0, 0, 0, 0, 0x001d_8130);
        ((r as i32) > -1) as u32
    }

    /// 0x1d8790: sceCdSearchFile: the disc file a1 (its ISO name) searched into the record a0 (0x20 bytes: sector,
    /// size, name, date): 0 when the N-command semaphore is taken (0x1d2230) or an N command runs (0x1d9818,
    /// signalled back then); else the client 0x216ae8 bound to 0x80000597 once (0x1f9398, `files_bind`), the name
    /// copied (at most 0x100 bytes, cut at 0x216a5f) into the request 0x216940 (+0x20; +0x120 the request's
    /// address), the request sent (0x1d4c50 function 0, 0x124 bytes, the answer at 0x216a80), its first 0x20 bytes
    /// (read uncached) copied to a0, the debug prints, the semaphore signalled: the IOP's answer (1 found), 0 when
    /// the call fails. 0x1f9378 is the command (1), the thread's status refreshed (0x1d20e0).
    pub(crate) fn f_1d8790(&mut self, a0: u32, a1: u32) -> u32 {
        self.f_1d8420();
        let sem = self.ram.r32(0x001f_9380);
        let r = self.f_1d2230(sem);
        if self.ram.r32(0x001f_9380) != r {
            return 0;
        }
        self.ram.w32(0x001f_9378, 1);
        self.f_1d20e0(self.ram.r32(0x0021_67c0), 0x0021_67c8);
        if self.f_1d9818(1) != 0 {
            self.f_1d2200(self.ram.r32(0x001f_9380));
            return 0;
        }
        self.f_1d43f0();
        if self.ram.ri32(0x001f_9398) < 0 {
            self.files_bind(0x0021_6ae8, 0x8000_0597, 0x0020_a630);
            self.ram.w32(0x001f_9398, 0);
        }
        let s0 = 0x0021_6940u32;
        let c = self.ram.r8(a1);
        self.ram.w8(s0 + 0x20, c);
        let mut i = 0u32;
        if c != 0 {
            i = 1;
            while i < 0x100 {
                let c = self.ram.r8(a1 + i);
                self.ram.w8(s0 + 0x20 + i, c);
                if c == 0 {
                    break;
                }
                i += 1;
            }
        }
        if i == 0x100 {
            self.ram.w8(s0 + 0x11f, 0);
        }
        self.ram.w32(s0 + 0x120, s0);
        if self.ram.ri32(0x001f_9370) > 0 {
            self.f_1ebbd8(0x0020_a650);
        }
        self.f_1d4340(s0, 0x124);
        if (self.f_1d4c50(0x0021_6ae8, 0, 0, s0, 0x124, 0x0021_6a80, 4, 0) as i32) < 0 {
            self.f_1d2200(self.ram.r32(0x001f_9380));
            return 0;
        }
        self.ram.copy(a0, s0 | 0x2000_0000, 0x20);
        if self.ram.ri32(0x001f_9370) > 0 {
            self.f_1ebbd8(0x0020_a668);
            if self.ram.ri32(0x001f_9370) > 0 {
                self.f_1ebbd8(0x0020_a678);
                if self.ram.ri32(0x001f_9370) > 0 {
                    self.f_1ebbd8(0x0020_a688);
                }
            }
        }
        let r = self.ram.r32(0x0021_6a80 | 0x2000_0000);
        self.f_1d2200(self.ram.r32(0x001f_9380));
        r
    }

    /// 0x1d8a80: the start of an N command a0 of the disc library: the N-command semaphore taken (0x1d2230; not:
    /// "Ncmd fail sema" printed at debug level > 0, 0), 0x1f9378 the command, the thread's status refreshed
    /// (0x1d20e0); an N command still running (0x1d9818): the semaphore signalled back, 0; else the RPC initialised
    /// (0x1d43f0) and the client 0x216ac0 bound to 0x80000595 once (0x1f939c, `files_bind`): 1 (the semaphore kept
    /// for the command).
    pub(crate) fn f_1d8a80(&mut self, a0: u32) -> u32 {
        self.f_1d8420();
        let sem = self.ram.r32(0x001f_9380);
        let r = self.f_1d2230(sem);
        if self.ram.r32(0x001f_9380) != r {
            if self.ram.ri32(0x001f_9370) > 0 {
                self.f_1ebbd8(0x0020_a6a0);
            }
            return 0;
        }
        self.ram.w32(0x001f_9378, a0);
        self.f_1d20e0(self.ram.r32(0x0021_67c0), 0x0021_67c8);
        if self.f_1d9818(1) != 0 {
            self.f_1d2200(self.ram.r32(0x001f_9380));
            return 0;
        }
        self.f_1d43f0();
        if self.ram.ri32(0x001f_939c) >= 0 {
            return 1;
        }
        self.files_bind(0x0021_6ac0, 0x8000_0595, 0x0020_a6c8);
        self.ram.w32(0x001f_939c, 0);
        1
    }

    /// 0x1d8bf0: sceCdGetDiskType: the N command 2 (0x1d8a80; not started: 0), the request 0xe sent (0x1d4c50, the
    /// answer at 0x216840), the semaphore signalled: the IOP's answer (read uncached), 0 when the call fails.
    pub(crate) fn f_1d8bf0(&mut self) -> u32 {
        if self.f_1d8a80(2) == 0 {
            return 0;
        }
        let r = self.f_1d4c50(0x0021_6ac0, 0xe, 0, 0, 0, 0x0021_6840, 4, 0);
        self.f_1d2200(self.ram.r32(0x001f_9380));
        if (r as i32) < 0 {
            return 0;
        }
        self.ram.r32(0x0021_6840 | 0x2000_0000)
    }

    /// 0x1d8fa0: sceCdRead: a1 sectors from the sector a0 into a2 with the read mode a3 (3 bytes: tries, speed,
    /// pattern): 0 when the disc type is 6 (0x1d8bf0) or the N command 4 does not start (0x1d8a80); else the request
    /// at 0x216c00 (sector, count, buffer, the mode, the status buffer 0x216b40, the result word 0x216f80 cleared),
    /// the data cache written back over the buffer (a1 sectors of 0x800, 0x918 for pattern 1, 0x924 for 2) and the
    /// request's records (0x1d4340), the callback's command 0x1f93c0 1 and 0x1f938c (running) 1, the request sent
    /// without waiting (0x1d4c50 function 1, 0x18 bytes, the end function 0x1d8380): 1; when the call fails the two
    /// flags cleared, the semaphore signalled, 0. Debug prints at level > 0.
    pub(crate) fn f_1d8fa0(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) -> u32 {
        if self.f_1d8bf0() == 6 {
            return 0;
        }
        if self.f_1d8a80(4) == 0 {
            return 0;
        }
        let q = 0x0021_6c00u32;
        self.ram.w32(q, a0);
        self.ram.w32(q + 4, a1);
        self.ram.w32(q + 8, a2);
        self.ram.w8(q + 0xc, self.ram.r8(a3));
        self.ram.w8(q + 0xd, self.ram.r8(a3 + 1));
        self.ram.w8(q + 0xe, self.ram.r8(a3 + 2));
        self.ram.w32(q + 0x14, 0x0021_6f80);
        self.ram.w32(q + 0x10, 0x0021_6b40);
        let size = match self.ram.r8(a3 + 2) {
            1 => a1.wrapping_mul(0x918),
            2 => a1.wrapping_mul(0x924),
            _ => a1 << 11,
        };
        self.ram.w32(0x0021_6f80, 0);
        self.f_1d4340(a2, size);
        self.f_1d4340(0x0021_6b40, 0x90);
        self.f_1d4340(q, 0x18);
        self.f_1d4340(0x0021_6f80, 4);
        if self.ram.ri32(0x001f_9370) > 0 {
            self.f_1ebbd8(0x0020_a768);
        }
        self.ram.w32(0x001f_93c0, 1);
        self.ram.w32(0x001f_938c, 1);
        if (self.f_1d4c50(0x0021_6ac0, 1, 1, q, 0x18, 0, 0, 0x001d_8380) as i32) < 0 {
            self.ram.w32(0x001f_93c0, 0);
            self.ram.w32(0x001f_938c, 0);
            self.f_1d2200(self.ram.r32(0x001f_9380));
            return 0;
        }
        if self.ram.ri32(0x001f_9370) > 0 {
            self.f_1ebbd8(0x0020_a758);
        }
        1
    }

    /// 0x1d9608: sceCdStandby: 0 when the disc type is 6 (0x1d8bf0) or the N command 10 does not start (0x1d8a80);
    /// else the callback's command 0x1f93c0 5 and 0x1f938c (running) 1, the request 6 sent without waiting
    /// (0x1d4c50, the end function 0x1d8130): 1; when the call fails the two flags cleared, the semaphore
    /// signalled, 0.
    pub(crate) fn f_1d9608(&mut self) -> u32 {
        if self.f_1d8bf0() == 6 {
            return 0;
        }
        if self.f_1d8a80(10) == 0 {
            return 0;
        }
        self.ram.w32(0x001f_93c0, 5);
        self.ram.w32(0x001f_938c, 1);
        if (self.f_1d4c50(0x0021_6ac0, 6, 1, 0, 0, 0, 0, 0x001d_8130) as i32) >= 0 {
            return 1;
        }
        self.ram.w32(0x001f_93c0, 0);
        self.ram.w32(0x001f_938c, 0);
        self.f_1d2200(self.ram.r32(0x001f_9380));
        0
    }

    /// 0x1d9818: sceCdSync: a0 not 0: 1 while an N command runs (0x1f938c, or the client 0x216ac0's request pending,
    /// 0x1d4e40), else 0; a0 0: "N cmd wait" printed at debug level > 0, a delay (0x1d8088, 0x3c lines) while one
    /// runs, then 0.
    pub(crate) fn f_1d9818(&mut self, a0: u32) -> u32 {
        if a0 != 0 {
            if self.ram.r32(0x001f_938c) != 0 {
                return 1;
            }
            return (self.f_1d4e40(0x0021_6ac0) != 0) as u32;
        }
        if self.ram.ri32(0x001f_9370) > 0 {
            self.f_1ebbd8(0x0020_a780);
        }
        while self.ram.r32(0x001f_938c) != 0 || self.f_1d4e40(0x0021_6ac0) != 0 {
            self.f_1d8088(0x3c);
        }
        0
    }

    /// 0x1d98b8: sceCdSyncS: a0 not 0: whether the S-command client 0x217c20's request is pending (0x1d4e40); a0 0:
    /// "S cmd wait" printed at debug level > 0, a delay (0x1d8088, 0x78 lines) while it is, then 0.
    pub(crate) fn f_1d98b8(&mut self, a0: u32) -> u32 {
        if a0 != 0 {
            return self.f_1d4e40(0x0021_7c20);
        }
        if self.ram.ri32(0x001f_9370) > 0 {
            self.f_1ebbd8(0x0020_a790);
        }
        while self.f_1d4e40(0x0021_7c20) != 0 {
            self.f_1d8088(0x78);
        }
        0
    }

    /// 0x1d9928: the start of an S command a0 of the disc library: the S-command semaphore 0x1f9384 taken (0x1d2230;
    /// not: "Scmd fail sema" printed at debug level > 0, 0), 0x1f9374 the command, the thread's status refreshed
    /// (0x1d20e0); an S command still pending (0x1d98b8): the semaphore signalled back, 0; else the RPC initialised
    /// (0x1d43f0) and the client 0x217c20 bound to 0x80000593 once (0x1f93a4, `files_bind`): 1 (the semaphore kept
    /// for the command).
    pub(crate) fn f_1d9928(&mut self, a0: u32) -> u32 {
        self.f_1d8420();
        let sem = self.ram.r32(0x001f_9384);
        let r = self.f_1d2230(sem);
        if self.ram.r32(0x001f_9384) != r {
            if self.ram.ri32(0x001f_9370) > 0 {
                self.f_1ebbd8(0x0020_a7a0);
            }
            return 0;
        }
        self.ram.w32(0x001f_9374, a0);
        self.f_1d20e0(self.ram.r32(0x0021_67c0), 0x0021_67c8);
        if self.f_1d98b8(1) != 0 {
            self.f_1d2200(self.ram.r32(0x001f_9384));
            return 0;
        }
        self.f_1d43f0();
        if self.ram.ri32(0x001f_93a4) >= 0 {
            return 1;
        }
        self.files_bind(0x0021_7c20, 0x8000_0593, 0x0020_a7c8);
        self.ram.w32(0x001f_93a4, 0);
        1
    }

    /// 0x1d9a98: sceCdInit with the mode a0: 0 while an S command is pending (0x1d98b8); else the RPC initialised
    /// (0x1d43f0), the main thread's id kept (0x2167c0, 0x1d20d0), every client marked unbound (0x1f9394 ..
    /// 0x1f93b0 -1), the init count 0x1f93b4 counted, 0x1f9390 (initialising) 1, the client 0x217c48 bound to
    /// 0x80000592 (`files_bind`; 0x1f93b0 0), the mode sent (0x217d10, 0x1d4c50 function 0, the answer of 0x10 bytes
    /// at 0x217800; the call failing: 0x1f9390 0, 0); from the answer (read uncached): +0xc 0xfe sets the debug
    /// level 0x1f9370 1, +0xc neither 0xff nor 0xfe with the versions +4 or +8 below 2 (in 1/256) gives 2, else 1.
    /// 0x1f9390 0; mode 5 (exit): "Libcdvd Exit" at debug level > 0, the semaphores deleted (0x1d84b8) and marked
    /// missing (-1); else the semaphores made (0x1d8420) and the power-off callback registered (0x1d8648).
    pub(crate) fn f_1d9a98(&mut self, a0: u32) -> u32 {
        if self.f_1d98b8(1) != 0 {
            return 0;
        }
        self.f_1d43f0();
        let id = self.f_1d20d0();
        let n = self.ram.r32(0x001f_93b4);
        self.ram.w32(0x001f_9394, u32::MAX);
        self.ram.w32(0x0021_67c0, id);
        self.ram.w32(0x001f_9390, 1);
        self.ram.w32(0x001f_9398, u32::MAX);
        self.ram.w32(0x001f_939c, u32::MAX);
        self.ram.w32(0x001f_93a0, u32::MAX);
        self.ram.w32(0x001f_93a4, u32::MAX);
        self.ram.w32(0x001f_93a8, u32::MAX);
        self.ram.w32(0x001f_93ac, u32::MAX);
        self.ram.w32(0x001f_93b4, n.wrapping_add(1));
        self.ram.w32(0x001f_93b0, u32::MAX);
        self.files_bind(0x0021_7c48, 0x8000_0592, 0x0020_a7e0);
        self.ram.w32(0x0021_7d10, a0);
        self.ram.w32(0x001f_93b0, 0);
        self.f_1d4340(0x0021_7d10, 4);
        if (self.f_1d4c50(0x0021_7c48, 0, 0, 0x0021_7d10, 4, 0x0021_7800, 0x10, 0) as i32) < 0 {
            self.ram.w32(0x001f_9390, 0);
            return 0;
        }
        let a2 = self.ram.r32(0x0021_780c | 0x2000_0000);
        let a1 = self.ram.ri32(0x0021_7804 | 0x2000_0000);
        let a0v = self.ram.ri32(0x0021_7808 | 0x2000_0000);
        let mut s0 = 1u32;
        if a2 != 0xff {
            if a2 == 0xfe {
                self.ram.w32(0x001f_9370, 1);
            } else {
                let hi = |x: i32| (if x >= 0 { x } else { x.wrapping_add(0xff) }) >> 8;
                if hi(a1) < 2 || hi(a0v) < 2 {
                    s0 = 2;
                }
            }
        }
        self.ram.w32(0x001f_9390, 0);
        let m = a0 as i32;
        if m >= 0 && m >= 2 && m == 5 {
            if self.ram.ri32(0x001f_9370) > 0 {
                self.f_1ebbd8(0x0020_a800);
            }
            self.f_1d84b8();
            self.ram.w32(0x001f_9380, u32::MAX);
            self.ram.w32(0x001f_9384, u32::MAX);
            self.ram.w32(0x001f_9388, u32::MAX);
            return s0;
        }
        self.f_1d8420();
        self.f_1d8648();
        s0
    }

    /// 0x1d9d80: sceCdDiskReady with the mode a0: "DiskReady 0" printed at debug level > 0; the S-command semaphore
    /// taken (0x1d2230; not: 6); an S command pending (0x1d98b8): signalled back; else the RPC initialised, the
    /// client 0x217c70 bound to 0x8000059a once (0x1f93a8, `files_bind`), the mode sent (0x217d20, 0x1d4c50, the
    /// answer at 0x217800): signalled, the IOP's answer (read uncached; 2 ready, 6 busy). Failures: -1 for the
    /// mode 8, else 6.
    pub(crate) fn f_1d9d80(&mut self, a0: u32) -> u32 {
        if self.ram.ri32(0x001f_9370) > 0 {
            self.f_1ebbd8(0x0020_a810);
        }
        self.f_1d8420();
        let sem = self.ram.r32(0x001f_9384);
        let r = self.f_1d2230(sem);
        if self.ram.r32(0x001f_9384) != r {
            return 6;
        }
        if self.f_1d98b8(1) == 0 {
            self.f_1d43f0();
            if self.ram.ri32(0x001f_93a8) < 0 {
                self.files_bind(0x0021_7c70, 0x8000_059a, 0x0020_a820);
                self.ram.w32(0x001f_93a8, 0);
            }
            self.ram.w32(0x0021_7d20, a0);
            self.f_1d4340(0x0021_7d20, 4);
            if (self.f_1d4c50(0x0021_7c70, 0, 0, 0x0021_7d20, 4, 0x0021_7800, 4, 0) as i32) >= 0 {
                if self.ram.ri32(0x001f_9370) > 0 {
                    self.f_1ebbd8(0x0020_a840);
                }
                self.f_1d2200(self.ram.r32(0x001f_9384));
                return self.ram.r32(0x0021_7800 | 0x2000_0000);
            }
        }
        self.f_1d2200(self.ram.r32(0x001f_9384));
        if a0 == 8 {
            u32::MAX
        } else {
            6
        }
    }

    /// 0x1da0c8: a CD stream library call (function 0xc of the client 0x217c20, sceCdStStat-like): -1 when the
    /// library's lock (0x1d9928 with 2) is not had; else the call (4 bytes back into 0x217800, read uncached),
    /// the semaphore (*0x1f9384) signalled (0x1d2200), the debug print when the debug level 0x1f9370 is 2 or more,
    /// and the IOP's answer given; -1 (the semaphore signalled) when the call fails.
    pub(crate) fn f_1da0c8(&mut self) -> u32 {
        if self.f_1d9928(2) == 0 {
            return 0xffff_ffff;
        }
        let r = self.f_1d4c50(0x0021_7c20, 0xc, 0, 0, 0, 0x0021_7800, 4, 0);
        if (r as i32) < 0 {
            self.f_1d2200(self.ram.r32(0x001f_9384));
            return 0xffff_ffff;
        }
        // the answer read through the uncached segment (0x20000000 | 0x217800): the same memory here
        let v = self.ram.r32(0x0021_7800);
        self.f_1d2200(self.ram.r32(0x001f_9384));
        if (self.ram.r32(0x001f_9370) as i32) >= 2 {
            self.f_1ebbd8(0x0020_a858);
        }
        v
    }

    /// 0x1da180: sceCdGetError: the S command 3 (0x1d9928; not started: -1), the request 4 sent (0x1d4c50, the
    /// answer at 0x217800), the semaphore signalled: the IOP's answer (the drive's error, read uncached), -1 when the
    /// call fails.
    pub(crate) fn f_1da180(&mut self) -> u32 {
        if self.f_1d9928(3) == 0 {
            return u32::MAX;
        }
        let r = self.f_1d4c50(0x0021_7c20, 4, 0, 0, 0, 0x0021_7800, 4, 0);
        self.f_1d2200(self.ram.r32(0x001f_9384));
        if (r as i32) < 0 {
            return u32::MAX;
        }
        self.ram.r32(0x0021_7800 | 0x2000_0000)
    }

    /// 0x1da3d8: sceCdMmode: the disc's media mode a0 (1 CD, 2 DVD) set: the S command 0x22 (0x1d9928; not started:
    /// 0), the mode sent (0x217d30, 0x1d4c50, the answer at 0x217800), the semaphore signalled: the IOP's answer
    /// (read uncached), 0 when the call fails.
    pub(crate) fn f_1da3d8(&mut self, a0: u32) -> u32 {
        if self.f_1d9928(0x22) == 0 {
            return 0;
        }
        self.ram.w32(0x0021_7d30, a0);
        self.f_1d4340(0x0021_7d30, 4);
        if (self.f_1d4c50(0x0021_7c20, 0x22, 0, 0x0021_7d30, 4, 0x0021_7800, 4, 0) as i32) < 0 {
            self.f_1d2200(self.ram.r32(0x001f_9384));
            return 0;
        }
        let r = self.ram.r32(0x0021_7800 | 0x2000_0000);
        self.f_1d2200(self.ram.r32(0x001f_9384));
        r
    }

    /// 0x1da938: sceCdStInit (buffer count a0, bank count a1, the IOP buffer a2): the streaming flag 0x1f93b8
    /// cleared and the stream call 0x1dac98 (command 5, the position block 0x1f93c8) made; its result.
    pub(crate) fn f_1da938(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        self.ram.w32(0x001f_93b8, 0);
        self.f_1dac98(a0, a1, a2, 5, 0x001f_93c8)
    }

    /// 0x1da968: sceCdStStart (sector a0, the read mode at a1): the streaming flag 0x1f93b8 set (1) and the stream
    /// call 0x1dac98 (command 1, the mode's three bytes at a1) made; its result.
    pub(crate) fn f_1da968(&mut self, a0: u32, a1: u32) -> u32 {
        self.ram.w32(0x001f_93b8, 1);
        self.f_1dac98(a0, 0, 0, 1, a1)
    }

    /// 0x1daa00: sceCdStStop: the streaming flag 0x1f93b8 cleared and the stream call 0x1dac98 (command 3) made;
    /// its result.
    pub(crate) fn f_1daa00(&mut self) -> u32 {
        self.ram.w32(0x001f_93b8, 0);
        self.f_1dac98(0, 0, 0, 3, 0x001f_93c8)
    }

    /// 0x1daa38: sceCdStRead (sectors a0 into the buffer a1, mode a2: 0 no wait, else blocking; the error into
    /// *a3): 0 when not streaming (0x1f93b8 0). The buffer's cache written back (0x1d4340, a0 sectors of 0x800
    /// bytes). Mode 0: one stream call (0x1dac98 command 2): its low half is the sectors read (given), its high
    /// half the error (into *a3). Else the calls are repeated for the sectors still missing (the buffer advanced)
    /// until all are read or an error comes with nothing read; the last error seen goes into *a3 and the sectors
    /// read are given. Debug prints (0x1f9370 positive) along the way.
    pub(crate) fn f_1daa38(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) -> u32 {
        if (self.ram.r32(0x001f_9370) as i32) > 0 {
            self.f_1ebbd8(0x0020_a8f0);
        }
        if self.ram.r32(0x001f_93b8) == 0 {
            return 0;
        }
        self.f_1d4340(a1, a0 << 11);
        if a2 == 0 {
            let r = self.f_1dac98(0, a0, a1, 2, 0x001f_93c8);
            self.ram.w32(a3, r >> 16);
            return r & 0xffff;
        }
        let mut done = 0u32;
        let mut err_seen = 0u32;
        loop {
            let r = self.f_1dac98(0, a0.wrapping_sub(done), a1.wrapping_add(done << 11), 2, 0x001f_93c8);
            let got = r & 0xffff;
            let err = r >> 16;
            done = done.wrapping_add(got);
            if err != 0 {
                err_seen = err;
                if (self.ram.r32(0x001f_9370) as i32) > 0 {
                    self.f_1ebbd8(0x0020_a920);
                }
            }
            if done == a0 || (err != 0 && got == 0) {
                break;
            }
        }
        if (self.ram.r32(0x001f_9370) as i32) > 0 {
            self.f_1ebbd8(0x0020_a968);
        }
        self.ram.w32(a3, err_seen);
        done
    }

    /// 0x1daba8: sceCdStPause: the streaming flag 0x1f93b8 cleared (a debug print when 0x1f9370 is positive) and
    /// the stream call 0x1dac98 (command 7) made; its result.
    pub(crate) fn f_1daba8(&mut self) -> u32 {
        self.ram.w32(0x001f_93b8, 0);
        if (self.ram.r32(0x001f_9370) as i32) > 0 {
            self.f_1ebbd8(0x0020_a988);
        }
        self.f_1dac98(0, 0, 0, 7, 0x001f_93c8)
    }

    /// 0x1dac98: the CD stream library's IOP call (sector a0, count a1, buffer a2, command a3, the mode's three
    /// bytes at a4 when not 0): 0 when the library's lock (0x1d8a80 with 0xf) is not had. The request 0x217df0
    /// (+0 a0, +4 a1, +8 a2, +0xc a3, +0x10..0x12 the mode) written and its cache written back (0x1d4340), the
    /// call made (client 0x216ac0, function 9, 0x14 bytes out, 4 back into 0x216840), the semaphore (*0x1f9380)
    /// signalled (0x1d2200) and the IOP's answer (0x216840, read uncached) given; 0 (the semaphore signalled) when
    /// the call fails. Debug prints when 0x1f9370 is positive.
    pub(crate) fn f_1dac98(&mut self, a0: u32, a1: u32, a2: u32, a3: u32, a4: u32) -> u32 {
        if self.f_1d8a80(0xf) == 0 {
            return 0;
        }
        let mut dbg = self.ram.r32(0x001f_9370) as i32;
        if dbg > 0 {
            self.f_1ebbd8(0x0020_a9d0);
            dbg = self.ram.r32(0x001f_9370) as i32;
        }
        let req = 0x0021_7df0u32;
        self.ram.w32(req, a0);
        self.ram.w32(req + 4, a1);
        self.ram.w32(req + 8, a2);
        self.ram.w32(req + 0xc, a3);
        if a4 != 0 {
            for k in 0..3 {
                let b = self.ram.r8(a4 + k);
                self.ram.w8(req + 0x10 + k, b);
            }
        }
        if dbg > 0 {
            self.f_1ebbd8(0x0020_a9e8);
        }
        self.f_1d4340(req, 0x14);
        let r = self.f_1d4c50(0x0021_6ac0, 9, 0, req, 0x14, 0x0021_6840, 4, 0);
        if (r as i32) < 0 {
            self.f_1d2200(self.ram.r32(0x001f_9384));
            return 0;
        }
        if (self.ram.r32(0x001f_9370) as i32) > 0 {
            self.f_1ebbd8(0x0020_a758);
        }
        // read through the uncached segment (0x20000000 | 0x216840): the same memory here
        let v = self.ram.r32(0x0021_6840);
        self.f_1d2200(self.ram.r32(0x001f_9384));
        v
    }

    /// 0x1dadf8: the pad library's send of port a0 / slot a1's command block to the IOP: nothing while the
    /// previous transfer (the slot's id, +0xc) is still going (sceSifDmaStat 0x1d2580 not negative; a debug print
    /// when 0x1f93e4 is set). Else the block's counter (*(+4)) counted up, the block's cache dropped (0x1f16b8 on
    /// its 0x20 bytes), and a 0x20-byte SIF DMA (0x1d25a0) set up from it to the IOP's buffer (+8, the half chosen
    /// by the counter's parity, 0x20 apart); the transfer's id into +0xc (a debug print when it is 0).
    pub(crate) fn f_1dadf8(&mut self, a0: u32, a1: u32) {
        let e = Self::sndb_pad(a0, a1);
        let blk = self.ram.r32(e + 4);
        let busy = self.f_1d2580(self.ram.r32(e + 0xc));
        if (busy as i32) >= 0 {
            if self.ram.r32(0x001f_93e4) != 0 {
                self.f_1ebbd8(0x0020_aa00);
            }
            return;
        }
        let n = self.ram.r32(blk).wrapping_add(1);
        let dst = self.ram.r32(e + 8).wrapping_add((n & 1) << 5);
        self.ram.w32(blk, n);
        self.f_1f16b8(blk, blk + 0x20);
        // the transfer descriptor on the stack: source, destination, size, attributes
        let sp = self.sndb_frame_enter(0x170);
        self.ram.w32(sp + 4, dst);
        self.ram.w32(sp, blk);
        self.ram.w32(sp + 8, 0x20);
        self.ram.w32(sp + 0xc, 0);
        let id = self.f_1d25a0(sp, 1);
        self.sndb_frame_leave(sp, 0x170);
        if id == 0 && self.ram.r32(0x001f_93e4) != 0 {
            self.f_1ebbd8(0x0020_aa00);
        }
        self.ram.w32(Self::sndb_pad(a0, a1) + 0xc, id);
    }

    /// 0x1db428: the pad's latest data of port a0 / slot a1: the slot's IOP data buffer (two 0x80-byte frames;
    /// its cache dropped, 0x1f16b8 over 0x100 bytes), the frame whose count (+0x58) is the larger (the second
    /// when the first's is less).
    pub(crate) fn f_1db428(&mut self, a0: u32, a1: u32) -> u32 {
        let s0 = self.ram.r32(Self::sndb_pad(a0, a1));
        self.f_1f16b8(s0, s0 + 0x100);
        let second = (self.ram.ri32(s0 + 0x58) < self.ram.ri32(s0 + 0xd8)) as u32;
        s0.wrapping_add(second << 7)
    }

    /// 0x1db4d8: scePadRead (port a0, slot a1, into a2): 0 when the slot is not open; else the latest frame's data
    /// (0x1db428) copied (memcpy 0x1eb914, its size +0x60 bytes) and its size given.
    pub(crate) fn f_1db4d8(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        if self.ram.r32(Self::sndb_pad(a0, a1) + 0x10) == 0 {
            return 0;
        }
        let p = self.f_1db428(a0, a1);
        let n = self.ram.r32(p + 0x60);
        self.f_1eb914(a2, p, n);
        self.ram.r32(p + 0x60)
    }

    /// 0x1db558: scePadGetState (port a0, slot a1): 0x63 when the slot is not open; else the latest frame's state
    /// (+0x70), 5 (finished) when it is 6 (stable) while the request state (+0x71) is 2 (busy).
    pub(crate) fn f_1db558(&mut self, a0: u32, a1: u32) -> u32 {
        if self.ram.r32(Self::sndb_pad(a0, a1) + 0x10) == 0 {
            return 0x63;
        }
        let p = self.f_1db428(a0, a1);
        let st = self.ram.r8(p + 0x70) as u32;
        if st != 6 {
            return st;
        }
        if self.ram.r8(p + 0x71) != 2 {
            return self.ram.r8(p + 0x70) as u32;
        }
        5
    }

    /// 0x1db608: scePadSetReqState (port a0, slot a1, state a2): 0 when the slot is not open; else the latest
    /// frame's request state (+0x71) set and 1.
    pub(crate) fn f_1db608(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        if self.ram.r32(Self::sndb_pad(a0, a1) + 0x10) == 0 {
            return 0;
        }
        let p = self.f_1db428(a0, a1);
        self.ram.w8(p + 0x71, a2 as u8);
        1
    }

    /// 0x1db670: scePadGetReqState (port a0, slot a1): 0 when the slot is not open; else the latest frame's
    /// request state (+0x71).
    pub(crate) fn f_1db670(&mut self, a0: u32, a1: u32) -> u32 {
        if self.ram.r32(Self::sndb_pad(a0, a1) + 0x10) == 0 {
            return 0;
        }
        let p = self.f_1db428(a0, a1);
        self.ram.r8(p + 0x71) as u32
    }

    /// 0x1db6f8: scePadInfoAct (port a0, slot a1, actuator a2, term a3): 0 when the slot is not open, the frame's
    /// info not ready (+0x72 not 1) or the mode count (+0x64) under 2, or a2 not under the actuator count
    /// (+0x6a); the count when a2 is -1; else byte a3 - 1 (terms 1..4) of the actuator's four-byte entry (+0x30 +
    /// 4 a2), 0 for other terms.
    pub(crate) fn f_1db6f8(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) -> u32 {
        if self.ram.r32(Self::sndb_pad(a0, a1) + 0x10) == 0 {
            return 0;
        }
        let p = self.f_1db428(a0, a1);
        if self.ram.r8(p + 0x72) != 1 {
            return 0;
        }
        if self.ram.r8(p + 0x64) < 2 {
            return 0;
        }
        let n = self.ram.r8(p + 0x6a) as i32;
        if (a2 as i32) >= n {
            return 0;
        }
        if a2 as i32 == -1 {
            return n as u32;
        }
        let e = p.wrapping_add(a2 << 2);
        match a3 as i32 {
            1 => self.ram.r8(e + 0x30) as u32,
            2 => self.ram.r8(e + 0x31) as u32,
            3 => self.ram.r8(e + 0x32) as u32,
            4 => self.ram.r8(e + 0x33) as u32,
            _ => 0,
        }
    }

    /// 0x1db938: scePadInfoMode (port a0, slot a1, term a2, offset a3): 0 when the slot is not open, the frame's
    /// info not ready (+0x72 not 1) or a request busy (+0x71 2). Term 1: the current id (+0x65's high nibble, 0
    /// when +0x65 is 0xf3); 2: the current extended id (the mode table's entry +0x69, halfwords at +0x50); 3: the
    /// current offset (+0x69); 4: the mode count (+0x68) when a3 is -1, else entry a3 of the mode table (0 past
    /// the count). Terms 2..4 give 0 when the mode count (+0x64) is 1; other terms 0.
    pub(crate) fn f_1db938(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) -> u32 {
        if self.ram.r32(Self::sndb_pad(a0, a1) + 0x10) == 0 {
            return 0;
        }
        let p = self.f_1db428(a0, a1);
        if self.ram.r8(p + 0x72) != 1 {
            return 0;
        }
        if self.ram.r8(p + 0x71) == 2 {
            return 0;
        }
        match a2 as i32 {
            1 => {
                let v = self.ram.r8(p + 0x65) as u32;
                if v == 0xf3 {
                    0
                } else {
                    v >> 4
                }
            }
            2 => {
                if self.ram.r8(p + 0x64) == 1 {
                    return 0;
                }
                let k = (self.ram.r8(p + 0x69) as u32) << 1;
                self.ram.r16(p.wrapping_add(k) + 0x50) as u32
            }
            3 => {
                if self.ram.r8(p + 0x64) == 1 {
                    return 0;
                }
                self.ram.r8(p + 0x69) as u32
            }
            4 => {
                if self.ram.r8(p + 0x64) == 1 {
                    return 0;
                }
                let n = self.ram.r8(p + 0x68) as i32;
                if a3 as i32 == -1 {
                    return n as u32;
                }
                if (a3 as i32) >= n {
                    return 0;
                }
                self.ram.r16(p.wrapping_add(a3 << 1) + 0x50) as u32
            }
            _ => 0,
        }
    }

    /// 0x1dbb28: scePadSetActDirect (port a0, slot a1, the six motor bytes at a2): 0 when the latest frame's info
    /// is not ready (+0x72 not 1); else the six bytes into the slot's command block (+0xc), the block's command 1
    /// (+4) and size 6 (+8), the block sent (0x1dadf8) and 1.
    pub(crate) fn f_1dbb28(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        let p = self.f_1db428(a0, a1);
        if self.ram.r8(p + 0x72) != 1 {
            return 0;
        }
        let blk = self.ram.r32(Self::sndb_pad(a0, a1) + 4);
        for k in 0..6 {
            let b = self.ram.r8(a2 + k);
            self.ram.w8(blk + 0xc + k, b);
        }
        self.ram.w32(blk + 4, 1);
        self.ram.w32(blk + 8, 6);
        self.f_1dadf8(a0, a1);
        1
    }

    /// 0x1dbbe0: scePadSetActAlign (port a0, slot a1, the six alignment bytes at a2): the pad request 0x218180
    /// (+0 command 8, +4 port, +8 slot, +0xc the bytes) sent to the IOP (client 0x217e40, function 1, 0x80 bytes
    /// each way): 0 when the call fails; the answer (+0x14), the request state set busy (0x1db608 with 2) first
    /// when it is 1.
    pub(crate) fn f_1dbbe0(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        let req = 0x0021_8180u32;
        self.ram.w32(req, 8);
        self.ram.w32(req + 4, a0);
        self.ram.w32(req + 8, a1);
        for k in 0..6 {
            let b = self.ram.r8(a2 + k);
            self.ram.w8(req + 0xc + k, b);
        }
        let r = self.f_1d4c50(0x0021_7e40, 1, 0, req, 0x80, req, 0x80, 0);
        if (r as i32) < 0 {
            return 0;
        }
        let v = self.ram.r32(req + 0x14);
        if v != 1 {
            return v;
        }
        self.f_1db608(a0, a1, 2);
        self.ram.r32(req + 0x14)
    }

    /// 0x1dbcb8: scePadInfoPressMode-like (port a0, slot a1): 0 when the slot is not open, the frame's info not
    /// ready (+0x72 not 1), the mode count (+0x64) or the frame's +0x66 under 2; else the four bytes +0x79..+0x7c
    /// as a little-endian word.
    pub(crate) fn f_1dbcb8(&mut self, a0: u32, a1: u32) -> u32 {
        if self.ram.r32(Self::sndb_pad(a0, a1) + 0x10) == 0 {
            return 0;
        }
        let p = self.f_1db428(a0, a1);
        if self.ram.r8(p + 0x72) != 1 {
            return 0;
        }
        if self.ram.r8(p + 0x64) < 2 {
            return 0;
        }
        if self.ram.r8(p + 0x66) < 2 {
            return 0;
        }
        let b = |k: u32| self.ram.r8(p + k) as u32;
        b(0x79).wrapping_add(b(0x7c) << 24).wrapping_add((b(0x7b) << 16).wrapping_add(b(0x7a) << 8))
    }

    /// 0x1dbd70: the pad's mode request (port a0, slot a1, mode a2; scePadEnterPressMode / ExitPressMode's call):
    /// the pad request 0x218180 (+0 command 0xa, +4 port, +8 slot, +0xc a2) sent to the IOP (client 0x217e40,
    /// function 1, 0x80 bytes each way): 0 when the call fails; the answer (+0x10), the request state set busy
    /// (0x1db608 with 2) first when it is 1.
    pub(crate) fn f_1dbd70(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        let req = 0x0021_8180u32;
        self.ram.w32(req + 0xc, a2);
        self.ram.w32(req, 0xa);
        self.ram.w32(req + 4, a0);
        self.ram.w32(req + 8, a1);
        let r = self.f_1d4c50(0x0021_7e40, 1, 0, req, 0x80, req, 0x80, 0);
        if (r as i32) < 0 {
            return 0;
        }
        let v = self.ram.r32(req + 0x10);
        if v != 1 {
            return v;
        }
        self.f_1db608(a0, a1, 2);
        self.ram.r32(req + 0x10)
    }

    /// 0x1dbe80: scePadEnterPressMode (port a0, slot a1): 0 when the slot is not open; else the mode request
    /// 0x1dbd70 with 0xfff; its result.
    pub(crate) fn f_1dbe80(&mut self, a0: u32, a1: u32) -> u32 {
        if self.ram.r32(Self::sndb_pad(a0, a1) + 0x10) == 0 {
            return 0;
        }
        self.f_1dbd70(a0, a1, 0xfff)
    }

    /// 0x1dc1a0: the MPEG library's stream code of kind a0 with the number a1 (64-bit): 0 for a kind past 9; else
    /// the kind's code (the table 0x1f9418, 16 bytes per kind: +0 the code, +8 its mask) with a1 shifted into the
    /// bits the mask leaves free (by 24 when the mask is 0xffff000000, by 32 when it is 0xff00000000, else not).
    pub(crate) fn f_1dc1a0(&mut self, a0: u32, a1: u64) -> u64 {
        if a0 >= 0xa {
            return 0;
        }
        let e = 0x001f_9418u32 + (a0 << 4);
        let mask = self.ram.r64(e + 8);
        let sh = if mask == 0xff_ff00_0000 {
            0x18
        } else if mask > 0xff_ff00_0000 {
            0
        } else if mask == 0xff_0000_0000 {
            0x20
        } else {
            0
        };
        self.ram.r64(e) | (a1 << sh)
    }

    /// 0x1dc428: the MPEG library's program stream demultiplexer (decoder a0; the data a1, a2 bytes, in the ring
    /// a3 of a4 bytes): the bit reader set up on the stack (0x1e3958), the default handler found (the callback
    /// table *(a0+0x40)+0x44, 0x18 per entry, *(+0x48) of them: the first whose code is 0xbdff000000 gives the
    /// default function / data). Then packs are parsed: a pack header (start code 0x1ba) read (0x1dc830); each
    /// packet (prefix 1) other than a pack or system header start (0x1ba / 0x1b9) is parsed (0x1dc9f0) while it
    /// lies within the data and the last handler accepted, and handed to the first callback whose code matches
    /// its stream code under the entry's mask (else to the default one): the callback gets the decoder, the packet
    /// record on the stack (6, its header and data byte positions in the ring 0x1e3b38, its data size, its PTS and
    /// DTS) and its data word; when it gives non-zero, the byte position reached is the result. Parsing ends past
    /// the data's end or when no pack header follows.
    pub(crate) fn f_1dc428(&mut self, a0: u32, a1: u32, a2: u32, a3: u32, a4: u32) -> u32 {
        let sp = self.sndb_frame_enter(0x150);
        let bs = sp;
        let s2 = sp + 0x30;
        let s6 = self.ram.r32(a0 + 0x40);
        self.ram.w32(sp + 0xa0, 0);
        self.ram.w32(sp + 0xa8, self.ram.r32(s6 + 0x44));
        self.f_1e3958(bs, a1, a3, a4);
        self.ram.w32(sp + 0xa4, 0);
        self.ram.w32(sp + 0xac, 0);
        let n = self.ram.ri32(s6 + 0x48);
        if n > 0 {
            let mut s3 = 0i32;
            loop {
                let e = self.ram.r32(sp + 0xa8).wrapping_add((s3 as u32).wrapping_mul(0x18));
                if self.ram.r64(e) == 0xbd_ff00_0000 {
                    self.ram.w32(sp + 0xa4, self.ram.r32(e + 0x14));
                    self.ram.w32(sp + 0xa0, self.ram.r32(e + 0x10));
                }
                s3 += 1;
                if self.ram.r32(sp + 0xa0) != 0 || s3 >= n {
                    break;
                }
            }
        }
        // the data's end in bits (a 32-bit register compared as 64 bits)
        let end = (a2 << 3) as i32 as i64 as u64;
        let mut s4 = 1u32;
        // 0: a pack header expected (0x1dc504), 1: the next packet (0x1dc664), 2: a packet parsed (0x1dc588)
        let mut at = 0;
        loop {
            match at {
                0 => {
                    if self.f_1e3990(bs, 0x20) == 0x1ba {
                        self.f_1dc830(bs, s2);
                    }
                    at = 1;
                }
                1 => {
                    let mut past = None;
                    if self.f_1e3990(bs, 0x18) == 1 && self.f_1e3990(bs, 0x20) != 0x1ba && self.f_1e3990(bs, 0x20) != 0x1b9 {
                        let pos = self.ram.r64(bs + 0x18);
                        if pos < end && s4 != 0 {
                            at = 2;
                            continue;
                        }
                        past = Some(end < pos);
                    }
                    let past = past.unwrap_or_else(|| end < self.ram.r64(bs + 0x18));
                    if past || self.f_1e3990(bs, 0x20) != 0x1ba {
                        break;
                    }
                    at = 0;
                }
                _ => {
                    self.f_1dc9f0(bs, s2 + 0x18);
                    at = 1;
                    if end < self.ram.r64(bs + 0x18) {
                        continue;
                    }
                    let mut cnt = self.ram.ri32(s6 + 0x48);
                    let mut s3 = 0i32;
                    if cnt > 0 {
                        let code = self.ram.r64(s2 + 0x18);
                        loop {
                            let e = self.ram.r32(sp + 0xa8).wrapping_add((s3 as u32).wrapping_mul(0x18));
                            if self.ram.r64(e) == code & self.ram.r64(e + 8) {
                                let (f, d) = (self.ram.r32(e + 0x10), self.ram.r32(e + 0x14));
                                s4 = self.sndb_packet(a0, bs, sp, f, d);
                                cnt = self.ram.ri32(s6 + 0x48);
                                break;
                            }
                            s3 += 1;
                            if s3 >= cnt {
                                break;
                            }
                        }
                    }
                    if s3 == cnt && self.ram.r32(sp + 0xa0) != 0 {
                        let (f, d) = (self.ram.r32(sp + 0xa0), self.ram.r32(sp + 0xa4));
                        s4 = self.sndb_packet(a0, bs, sp, f, d);
                    }
                    if s4 != 0 {
                        let pos = self.ram.r64(bs + 0x18);
                        self.ram.w32(sp + 0xac, (pos >> 3) as u32);
                    }
                }
            }
        }
        let r = self.ram.r32(sp + 0xac);
        self.sndb_frame_leave(sp, 0x150);
        r
    }

    /// 0x1dc738: sceMpegAddCallback-like (decoder a0, the stream kind a1 with the number a2, function a3, data
    /// a4): the stream code (0x1dc1a0); the callback table (*(a0+0x40)+0x44, 0x18 per entry) searched for an entry
    /// with that code (its old function is the result, else 0); when the entry found (or the next free one) is
    /// within the 0x40 entries, the count (+0x48) is counted up and the entry set: +0 the code, +8 the kind's mask
    /// (0x1f9418 + 16 a1 + 8), +0x10 the function, +0x14 the data.
    pub(crate) fn f_1dc738(&mut self, a0: u32, a1: u32, a2: u32, a3: u32, a4: u32) -> u32 {
        let s2 = self.ram.r32(a0 + 0x40);
        let tab = self.ram.r32(s2 + 0x44);
        let code = self.f_1dc1a0(a1, a2 as i32 as i64 as u64);
        let n = self.ram.ri32(s2 + 0x48);
        let mut old = 0u32;
        let mut i = 0i32;
        while i < n {
            let e = tab.wrapping_add((i as u32).wrapping_mul(0x18));
            if self.ram.r64(e) == code {
                old = self.ram.r32(e + 0x10);
                break;
            }
            i += 1;
        }
        if i < 0x40 {
            let e = tab.wrapping_add((i as u32).wrapping_mul(0x18));
            self.ram.w32(s2 + 0x48, n.wrapping_add(1) as u32);
            self.ram.w64(e, code);
            self.ram.w32(e + 0x14, a4);
            let mask = self.ram.r64(0x001f_9418u32.wrapping_add(a1 << 4) + 8);
            self.ram.w32(e + 0x10, a3);
            self.ram.w64(e + 8, mask);
        }
        old
    }

    /// 0x1dc830: an MPEG-2 pack header read from the bit reader a0 into a1: the start code and marker (34 bits),
    /// the SCR (3 + 15 + 15 bits with marker bits: +4 its low 32 bits, +8 its top bit), +0 the 9-bit extension,
    /// the mux rate and markers (30 bits), the stuffing bytes skipped; when a system header follows (0x1bb) +0xc 1
    /// and it is read (0x1dc980), else +0xc 0. Gives 1.
    pub(crate) fn f_1dc830(&mut self, a0: u32, a1: u32) -> u32 {
        self.f_1e3a48(a0, 0x22);
        let s0 = self.f_1e3a48(a0, 3);
        self.f_1e3a98(a0);
        let s1 = self.f_1e3a48(a0, 0xf);
        self.f_1e3a98(a0);
        let s2 = self.f_1e3a48(a0, 0xf);
        self.f_1e3a98(a0);
        let ext = self.f_1e3a48(a0, 9);
        self.ram.w32(a1, ext);
        self.f_1e3a48(a0, 0x1e);
        let s4 = self.f_1e3a48(a0, 3);
        let lo = (s0 << 30) | (s1 << 15) | s2;
        self.ram.w32(a1 + 8, (s0 >> 2) & 1);
        self.ram.w32(a1 + 4, lo);
        let mut k = 0u32;
        while k < s4 {
            self.f_1e3a48(a0, 8);
            k += 1;
        }
        if self.f_1e3990(a0, 0x20) == 0x1bb {
            self.ram.w32(a1 + 0xc, 1);
            self.f_1dc980(a0);
        } else {
            self.ram.w32(a1 + 0xc, 0);
        }
        1
    }

    /// 0x1dc980: an MPEG-2 system header skipped on the bit reader a0: its start code, length and fixed fields
    /// (56 + 40 bits), then 24 bits per stream entry while the next bit is 1. Gives 1.
    pub(crate) fn f_1dc980(&mut self, a0: u32) -> u32 {
        self.f_1e3a48(a0, 0x38);
        self.f_1e3a48(a0, 0x28);
        while self.f_1e3990(a0, 1) == 1 {
            self.f_1e3a48(a0, 0x18);
        }
        1
    }

    /// 0x1dc9f0: an MPEG-2 PES packet's header read from the bit reader a0 into the record a1: +0x28 the bit
    /// position at its start, +0 the stream id << 32, +8 the packet length, +0x10 / +0x18 the PTS / DTS (-1 when
    /// absent). Streams 0xbc, 0xbf (its 32-bit sub id into +0's low word), 0xf0, 0xf1, 0xff, 0xf2, 0xf8 and 0xbe
    /// (padding) have no header: their bytes are skipped (0x1e3ae0), 1. Else the header's flags (+0xc the
    /// scrambling bits), PTS / DTS, ESCR, the rate / trick / copy / CRC fields (bit counts at 0x1f94b8) and the
    /// extension read; a pack header field in the extension is an error (0x1ddd30 with 0x20ab58, 0). The
    /// stuffing skipped; +0x20 the bit position of the data, +0x24 its size (private stream 0xbd: its 32-bit
    /// sub id into +0's low word, 4 bytes less); the data skipped, 1.
    pub(crate) fn f_1dc9f0(&mut self, a0: u32, a1: u32) -> u32 {
        let (bs, out) = (a0, a1);
        self.ram.w32(out + 0x28, self.ram.r32(bs + 0x18));
        self.f_1e3a48(bs, 0x18);
        let sid = self.f_1e3a48(bs, 8);
        self.ram.w64(out, (sid as u64) << 32);
        let len = self.f_1e3a48(bs, 0x10);
        self.ram.w32(out + 8, len);
        self.ram.w64(out + 0x10, u64::MAX);
        self.ram.w64(out + 0x18, u64::MAX);
        if matches!(sid, 0xbc | 0xbf | 0xf0 | 0xf1 | 0xff | 0xf2 | 0xf8) {
            let mut n = self.ram.r32(out + 8);
            if sid == 0xbf {
                let v = self.f_1e3a48(bs, 0x20);
                n = n.wrapping_sub(4);
                let id = self.ram.r64(out);
                self.ram.w64(out, id | v as u64);
            }
            if n != 0 {
                self.f_1e3ae0(bs, n);
            }
            return 1;
        }
        if sid == 0xbe {
            let n = self.ram.r32(out + 8);
            if n != 0 {
                self.f_1e3ae0(bs, n);
            }
            return 1;
        }
        self.f_1e3a48(bs, 2);
        let scr = self.f_1e3a48(bs, 2);
        self.ram.w32(out + 0xc, scr);
        self.f_1e3a48(bs, 4);
        let pts_dts = self.f_1e3a48(bs, 2);
        let escr = self.f_1e3a48(bs, 1);
        let fields = self.f_1e3a48(bs, 4);
        let ext = self.f_1e3a48(bs, 1);
        let hlen = self.f_1e3a48(bs, 8);
        let start = self.ram.r32(bs + 0x18) as i32 as i64 as u64;
        if pts_dts & 2 != 0 {
            let ts = self.sndb_ts(bs);
            self.ram.w64(out + 0x10, ts);
        }
        if pts_dts == 3 {
            let ts = self.sndb_ts(bs);
            self.ram.w64(out + 0x18, ts);
        }
        if escr == 1 {
            self.f_1e3a48(bs, 0x30);
        }
        if fields != 0 {
            let n = self.ram.r8(0x001f_94b8u32.wrapping_add(fields)) as u32;
            self.f_1e3a48(bs, n);
        }
        if ext == 1 {
            let private = self.f_1e3a48(bs, 1);
            let pack = self.f_1e3a48(bs, 1);
            let seq = self.f_1e3a48(bs, 1);
            let pstd = self.f_1e3a48(bs, 1);
            self.f_1e3a48(bs, 3);
            let ext2 = self.f_1e3a48(bs, 1);
            if private == 1 {
                self.f_1e3a48(bs, 0x30);
                self.f_1e3a48(bs, 0x30);
                self.f_1e3a48(bs, 0x20);
            }
            if pack == 1 {
                self.f_1ddd30(0x0020_ab58);
                return 0;
            }
            if seq == 1 {
                self.f_1e3a48(bs, 0x10);
            }
            if pstd == 1 {
                self.f_1e3a48(bs, 0x10);
            }
            if ext2 == 1 {
                self.f_1e3a98(bs);
                let k = self.f_1e3a48(bs, 7);
                let mut i = 0u32;
                while i < k {
                    self.f_1e3a48(bs, 8);
                    i += 1;
                }
            }
        }
        let used = (self.ram.r64(bs + 0x18).wrapping_sub(start) >> 3) as u32;
        let stuffing = hlen.wrapping_sub(used);
        if stuffing != 0 {
            self.f_1e3ae0(bs, stuffing);
        }
        let s0 = self.ram.r32(out + 8).wrapping_sub(hlen);
        let id = self.ram.r64(out);
        let mut n = s0.wrapping_sub(3);
        self.ram.w32(out + 0x24, n);
        self.ram.w32(out + 0x20, self.ram.r32(bs + 0x18));
        if id == 0xbd_0000_0000 {
            let v = self.f_1e3a48(bs, 0x20);
            n = s0.wrapping_sub(7);
            let id = self.ram.r64(out);
            self.ram.w64(out, id | v as u64);
        }
        if n != 0 {
            self.f_1e3ae0(bs, n);
        }
        1
    }

    /// 0x1dcf78: the IPU's DMA stopped: with the interrupts off and the DMA controller held (D_ENABLER /
    /// D_ENABLEW), the start bits of the IPU_FROM / IPU_TO channels (D3 / D4 CHCR) cleared and their counts (QWC)
    /// zeroed, then the IPU reset (0x1e3f20). Hardware only (no IPU or DMA controller in the engine): only the
    /// call remains.
    pub(crate) fn f_1dcf78(&mut self) {
        self.f_1e3f20();
    }

    /// 0x1dd020: sceMpegCreate (decoder a0, work area a1 of a2 bytes): the area aligned to 4 bytes; under 0x118
    /// bytes an error (0x1ddd30 with 0x20ab90) and 0. Else the decoder's private record at the area (a0+0x40),
    /// its arena at +0x108 managing the rest (0x1dd5c8); the decoder's fields cleared (+0..+8 0, +0x10 / +0x18 /
    /// +0x28 / +0x30 -1, +0x20 / +0x38 0), the record's fields cleared (+0xb4..+0xe8, +0xf8, +0xc, +0x14, +0x2c,
    /// +0x34, +0x3c 0, +0xf0 -1, the default callbacks +0x1c 0x1de710 / +0x24 0x1de720), the callback table
    /// (0x40 entries of 0x18, 0x1dd600 with 8-byte alignment) into +0x44 (+0x48 0 entries), further fields set
    /// (+0x9c / +0x80 / +0x94 / +0x98 -1, +0xb0 1, others 0) and the decoder made current (0x1f94e4). The decoder
    /// library's state reset (0x1ddbd0), the decoder reset (0x1dd3d8, 0x1dd418), the library's nine stream
    /// records' pointers set (0x1f9500..0x1f9520), and the arena's mark taken (0x1dd5e0): its result.
    pub(crate) fn f_1dd020(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        let s0 = (a1.wrapping_add(3) >> 2) << 2;
        let a2 = a2.wrapping_sub(s0.wrapping_sub(a1));
        if a2 < 0x118 {
            self.f_1ddd30(0x0020_ab90);
            return 0;
        }
        let arena = s0 + 0x108;
        self.ram.w32(a0 + 0x40, s0);
        self.f_1dd5c8(arena, s0 + 0x118, a2 - 0x118);
        self.ram.w32(a0, 0);
        self.ram.w32(a0 + 4, 0);
        self.ram.w32(a0 + 8, 0);
        self.ram.w64(a0 + 0x10, u64::MAX);
        self.ram.w64(a0 + 0x18, u64::MAX);
        self.ram.w64(a0 + 0x20, 0);
        self.ram.w64(a0 + 0x28, u64::MAX);
        self.ram.w64(a0 + 0x30, u64::MAX);
        self.ram.w64(a0 + 0x38, 0);
        let mut k = 0xb4;
        while k <= 0xe8 {
            self.ram.w32(s0 + k, 0);
            k += 4;
        }
        for k in [0xf8, 0xc, 0x14, 0x2c, 0x34, 0x3c] {
            self.ram.w32(s0 + k, 0);
        }
        self.ram.w64(s0 + 0xf0, u64::MAX);
        self.ram.w32(s0 + 0x1c, 0x001d_e710);
        self.ram.w32(s0 + 0x24, 0x001d_e720);
        let tab = self.f_1dd600(arena, 0x600, 8);
        for k in [0x48, 0xfc, 0x100, 0x104, 0x70] {
            self.ram.w32(s0 + k, 0);
        }
        self.ram.w64(s0 + 0x78, 0);
        self.ram.w64(s0 + 0x88, 0);
        self.ram.w32(s0 + 0x90, 0);
        self.ram.w32(s0 + 0xac, 0);
        self.ram.w32(s0 + 0x9c, 0xffff_ffff);
        self.ram.w32(s0 + 0x44, tab);
        self.ram.w32(s0 + 0xb0, 1);
        self.ram.w32(0x001f_94e4, a0);
        self.ram.w32(s0 + 0x80, 0xffff_ffff);
        self.ram.w32(s0 + 0x94, 0xffff_ffff);
        self.ram.w32(s0 + 0x98, 0xffff_ffff);
        self.f_1ddbd0();
        self.f_1dd3d8(a0);
        self.f_1dd418(a0, 0, 0, 0);
        // the stream records (0x68 bytes apart from 0x1f9750)
        self.ram.w32(0x001f_9500, 0x001f_9750);
        self.ram.w32(0x001f_9514, 0x001f_9958);
        self.ram.w32(0x001f_9518, 0x001f_99c0);
        self.ram.w32(0x001f_951c, 0x001f_9a28);
        self.ram.w32(0x001f_9520, 0x001f_9a90);
        self.ram.w32(0x001f_9504, 0x001f_97b8);
        self.ram.w32(0x001f_9508, 0x001f_9820);
        self.ram.w32(0x001f_950c, 0x001f_9888);
        self.ram.w32(0x001f_9510, 0x001f_98f0);
        self.f_1dd5e0(arena)
    }

    /// 0x1dd260: 1 (a decoder call with nothing to do).
    pub(crate) fn f_1dd260(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        let _ = (a0, a1, a2);
        1
    }

    /// 0x1dd380: the decoder a0's three output settings (its record's +0x94 a1, +0x98 a2, +0x9c a3).
    pub(crate) fn f_1dd380(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) {
        let v = self.ram.r32(a0 + 0x40);
        self.ram.w32(v + 0x9c, a3);
        self.ram.w32(v + 0x94, a1);
        self.ram.w32(v + 0x98, a2);
    }

    /// 0x1dd3c8: 1 when the decoder a0's record +4 is 0 (sceMpegIsEnd-like), else 0.
    pub(crate) fn f_1dd3c8(&mut self, a0: u32) -> u32 {
        let v = self.ram.r32(a0 + 0x40);
        (self.ram.r32(v + 4) == 0) as u32
    }

    /// 0x1dd3d8: sceMpegReset (decoder a0): the record's +0, +4, +8 and the decoder's +8 cleared, the record's
    /// +0x80 -1 and +0xac 0, the decoder hardware reset (0x1ddc20), 0x1f9604 cleared and the IPU's MPEG-1 mode
    /// state reset (0x1ddb38).
    pub(crate) fn f_1dd3d8(&mut self, a0: u32) {
        let v = self.ram.r32(a0 + 0x40);
        self.ram.w32(v, 0);
        self.ram.w32(v + 4, 0);
        self.ram.w32(v + 8, 0);
        self.ram.w32(a0 + 8, 0);
        self.ram.w32(v + 0x80, 0xffff_ffff);
        self.ram.w32(v + 0xac, 0);
        self.f_1ddc20();
        self.ram.w32(0x001f_9604, 0);
        self.f_1ddb38();
    }

    /// 0x1dd418: the decoder library's six stream records (*0x1f9500, *0x1f950c, *0x1f9518, *0x1f9504, *0x1f9510,
    /// *0x1f951c, those set) get +0x28 cleared; 1.
    pub(crate) fn f_1dd418(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) -> u32 {
        let _ = (a0, a1, a2, a3);
        for g in [0x001f_9500u32, 0x001f_950c, 0x001f_9518, 0x001f_9504, 0x001f_9510, 0x001f_951c] {
            let p = self.ram.r32(g);
            if p != 0 {
                self.ram.w32(p + 0x28, 0);
            }
        }
        1
    }

    /// 0x1dd480: sceMpegSetCallback-like (decoder a0, event a1, function a2, data a3): the record's event entry
    /// (+0xc + 8 a1: the function, +4 the data) set; the old function given.
    pub(crate) fn f_1dd480(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) -> u32 {
        let v = self.ram.r32(a0 + 0x40).wrapping_add(a1 << 3);
        self.ram.w32(v + 0x10, a3);
        let old = self.ram.r32(v + 0xc);
        self.ram.w32(v + 0xc, a2);
        old
    }

    /// 0x1dd4a8: the decoder a0's event callback for the event record a1 (its +0 the event): 0 when there is no
    /// decoder, record or function; else the function (record +0xc + 8 event) called with the decoder, a1 and its
    /// data (+0x10 + 8 event), and its result.
    pub(crate) fn f_1dd4a8(&mut self, a0: u32, a1: u32) -> u32 {
        if a0 == 0 {
            return 0;
        }
        let v = self.ram.r32(a0 + 0x40);
        if v == 0 {
            return 0;
        }
        let e = v.wrapping_add(self.ram.r32(a1) << 3);
        let f = self.ram.r32(e + 0xc);
        if f == 0 {
            return 0;
        }
        let d = self.ram.r32(e + 0x10);
        self.sndb_call(f, a0, a1, d)
    }

    /// 0x1dd5c8: an arena a0 set up over a2 bytes at a1 (+0 the start, +4 the size, +8 the position, +0xc the mark).
    pub(crate) fn f_1dd5c8(&mut self, a0: u32, a1: u32, a2: u32) {
        self.ram.w32(a0 + 0xc, a1);
        self.ram.w32(a0 + 4, a2);
        self.ram.w32(a0, a1);
        self.ram.w32(a0 + 8, a1);
    }

    /// 0x1dd600: a1 bytes taken from the arena a0 at its position rounded up to a multiple of a2: their address,
    /// the position moved past them; 0 and an error (0x1ddd30 with 0x20abb8) when they do not fit (start + size).
    /// (A zero a2 gives a zero quotient; the program traps.)
    pub(crate) fn f_1dd600(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        let pos = self.ram.r32(a0 + 8).wrapping_add(a2).wrapping_sub(1);
        let q = pos.checked_div(a2).unwrap_or(0);
        let at = q.wrapping_mul(a2);
        let end = self.ram.r32(a0).wrapping_add(self.ram.r32(a0 + 4));
        let next = at.wrapping_add(a1);
        if end < next {
            self.f_1ddd30(0x0020_abb8);
            return 0;
        }
        self.ram.w32(a0 + 8, next);
        at
    }

    /// 0x1ddbd0: the decoder library's work buffers set up: the IPU's MPEG-1 bit set (0x1e0498 with 1); the
    /// buffer base *0x1f94d8 into the record 0x1f9af8 (+0 the base, +4 base + 0x1800, +0x140 base + 0x1b00, +0x144
    /// base + 0x3300, +0x280 0).
    pub(crate) fn f_1ddbd0(&mut self) {
        self.f_1e0498(1);
        let b = self.ram.r32(0x001f_94d8);
        let r = 0x001f_9af8u32;
        self.ram.w32(r, b);
        self.ram.w32(r + 0x280, 0);
        self.ram.w32(r + 4, b.wrapping_add(0x1800));
        self.ram.w32(r + 0x140, b.wrapping_add(0x1b00));
        self.ram.w32(r + 0x144, b.wrapping_add(0x3300));
    }

    /// 0x1ddc20: the decoder hardware reset: 0x1f973c cleared, 0x1f9524 set (1); then (hardware: no IPU or DMA
    /// controller in the engine, so dropped) the IPU_FROM / IPU_TO / SPR channels' CHCR and QWC cleared with the
    /// DMA controller held, and the IPU reset (IPU_CTRL 0x40000000); the IPU's wait (0x1e3eb8 with 0).
    pub(crate) fn f_1ddc20(&mut self) {
        self.ram.w32(0x001f_973c, 0);
        self.ram.w32(0x001f_9524, 1);
        self.f_1e3eb8(0);
    }

    /// 0x1ddcf0: the decoder library's error message a0 printed (printf 0x1ebbd8 with the format 0x20ac58).
    pub(crate) fn f_1ddcf0(&mut self, a0: u32) {
        let _ = a0;
        self.f_1ebbd8(0x0020_ac58);
    }

    /// 0x1ddd30: the decoder library's error a0 (a message): given to the current decoder's (*0x1f94e4) error
    /// callback (event 0, 0x1dd4a8 with the event record {0, a0} on the stack) when it has one, else printed
    /// (0x1ddcf0).
    pub(crate) fn f_1ddd30(&mut self, a0: u32) {
        let mp = self.ram.r32(0x001f_94e4);
        if mp != 0 {
            let v = self.ram.r32(mp + 0x40);
            if v != 0 && self.ram.r32(v + 0xc) != 0 {
                let sp = self.sndb_frame_enter(0x20);
                self.ram.w32(sp + 4, a0);
                self.ram.w32(sp, 0);
                self.f_1dd4a8(mp, sp);
                self.sndb_frame_leave(sp, 0x20);
                return;
            }
        }
        self.f_1ddcf0(a0);
    }

    /// 0x1e0498: the IPU's MPEG-1 mode bit (IPU_CTRL 0x10002010 bit 23) set to a0. Hardware only: no IPU in the
    /// engine, so it does nothing.
    pub(crate) fn f_1e0498(&mut self, a0: u32) {
        let _ = a0;
    }

    /// 0x1e3958: a bit reader a0 set up on the data a1 in the ring a2 of a3 bytes: +8 / +0xc the start and the read
    /// pointer a1, +0x20 / +0x24 / +0x28 the ring's start, end and size, the bit buffer (+0), its count (+0x10) and
    /// the bit position (+0x18) zero; the buffer filled (0x1e39b0 with 0).
    pub(crate) fn f_1e3958(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) {
        self.ram.w32(a0 + 0xc, a1);
        self.ram.w32(a0 + 0x24, a2.wrapping_add(a3));
        self.ram.w32(a0 + 0x28, a3);
        self.ram.w32(a0 + 8, a1);
        self.ram.w64(a0, 0);
        self.ram.w32(a0 + 0x10, 0);
        self.ram.w64(a0 + 0x18, 0);
        self.ram.w32(a0 + 0x20, a2);
        self.f_1e39b0(a0, 0);
    }

    /// 0x1e3990: the next a1 bits of the bit reader a0 (its 64-bit buffer's top bits, the low 32 bits of the value
    /// sign-extended; a1 0 gives the buffer's low word), not consumed.
    pub(crate) fn f_1e3990(&mut self, a0: u32, a1: u64) -> u32 {
        let sh = 0x40u32.wrapping_sub(a1 as u32) & 63;
        (self.ram.r64(a0) >> sh) as u32
    }

    /// 0x1e39b0: a1 bits consumed from the bit reader a0: the buffer shifted up and its count (+0x10) lowered;
    /// while the count is at most 56 a byte is taken from the read pointer (+0xc, wrapping from the ring's end
    /// +0x24 to its start +0x20) into the buffer under the bits held; the bit position (+0x18) advanced by a1.
    pub(crate) fn f_1e39b0(&mut self, a0: u32, a1: u64) {
        let n = a1 as u32;
        let buf = self.ram.r64(a0) << (n & 63);
        let cnt = self.ram.r32(a0 + 0x10).wrapping_sub(n);
        self.ram.w64(a0, buf);
        self.ram.w32(a0 + 0x10, cnt);
        let pos = self.ram.r64(a0 + 0x18);
        if cnt < 0x39 {
            let end = self.ram.r32(a0 + 0x24);
            loop {
                let p = self.ram.r32(a0 + 0xc);
                let held = self.ram.r32(a0 + 0x10);
                let b = self.ram.r8(p) as u64;
                let buf = self.ram.r64(a0) | (b << (0x38u32.wrapping_sub(held) & 63));
                let p = p.wrapping_add(1);
                self.ram.w64(a0, buf);
                self.ram.w32(a0 + 0xc, p);
                if p >= end {
                    self.ram.w32(a0 + 0xc, self.ram.r32(a0 + 0x20));
                }
                let held = held.wrapping_add(8);
                self.ram.w32(a0 + 0x10, held);
                if held >= 0x39 {
                    break;
                }
            }
        }
        self.ram.w64(a0 + 0x18, pos.wrapping_add(a1));
    }

    /// 0x1e3a48: the next a1 bits of the bit reader a0 read (0x1e3990) and consumed (0x1e39b0).
    pub(crate) fn f_1e3a48(&mut self, a0: u32, a1: u32) -> u32 {
        let v = self.f_1e3990(a0, a1 as i32 as i64 as u64);
        self.f_1e39b0(a0, a1 as i32 as i64 as u64);
        v
    }

    /// 0x1e3a98: one bit of the bit reader a0 read (0x1e3990) and consumed (0x1e39b0).
    pub(crate) fn f_1e3a98(&mut self, a0: u32) -> u32 {
        let v = self.f_1e3990(a0, 1);
        self.f_1e39b0(a0, 1);
        v
    }

    /// 0x1e3ae0: a1 bytes skipped on the bit reader a0: the bit position (+0x18) advanced by 8 a1, the read pointer
    /// set to the start (+8) plus the position's byte (wrapping by the ring's size +0x28 past its end +0x24), the
    /// buffer and its count emptied and refilled (0x1e39b0 with 0).
    pub(crate) fn f_1e3ae0(&mut self, a0: u32, a1: u32) {
        let pos = ((a1 << 3) as i32 as i64 as u64).wrapping_add(self.ram.r64(a0 + 0x18));
        let p = self.ram.r32(a0 + 8).wrapping_add((pos >> 3) as u32);
        let end = self.ram.r32(a0 + 0x24);
        self.ram.w64(a0, 0);
        self.ram.w32(a0 + 0x10, 0);
        self.ram.w64(a0 + 0x18, pos);
        self.ram.w32(a0 + 0xc, p);
        if p >= end {
            let size = self.ram.r32(a0 + 0x28);
            self.ram.w32(a0 + 0xc, p.wrapping_sub(size));
        }
        self.f_1e39b0(a0, 0);
    }

    /// 0x1e3b38: the address in the bit reader a0's ring of the bit position a1: the start (+8) plus a1's byte,
    /// less the ring's size (+0x28) when that is past its end (+0x24).
    pub(crate) fn f_1e3b38(&mut self, a0: u32, a1: u32) -> u32 {
        let p = self.ram.r32(a0 + 8).wrapping_add(((a1 as i32) >> 3) as u32);
        if p < self.ram.r32(a0 + 0x24) {
            return p;
        }
        p.wrapping_sub(self.ram.r32(a0 + 0x28))
    }

    /// 0x1e3eb8: sceIpuSync: mode a0 0 waits for the IPU (hardware register 0x10002010's busy bit), 1 gives the busy
    /// bit, else 0. The port has no IPU: it is never busy, 0.
    pub(crate) fn f_1e3eb8(&mut self, a0: u32) -> u32 {
        let _ = a0;
        0
    }

    /// 0x1e5428: atanf (newlib's single precision fdlibm, computed in f32 as the program's code; the tables atanhi
    /// 0x20b098, atanlo 0x20b0a8, aT 0x20b0b8 read from the program's data).
    pub(crate) fn f_1e5428(&mut self, f12: f32) -> f32 {
        let hx = f12.to_bits() as i32;
        let ix = hx & 0x7fff_ffff;
        if ix > 0x507f_ffff {
            if ix > 0x7f80_0000 {
                return f12 + f12;
            }
            let (hi, lo) = (self.ram.rf32(0x0020_b0a4), self.ram.rf32(0x0020_b0b4));
            return if hx > 0 { hi + lo } else { -hi - lo };
        }
        let mut x = f12;
        let id: i32;
        if ix < 0x3ee0_0000 {
            if ix < 0x3100_0000 && 1.0f32 < x + f32::from_bits(0x7149_f2ca) {
                return x;
            }
            id = -1;
        } else {
            x = self.f_1e57b8(x);
            if ix < 0x3f98_0000 {
                if ix < 0x3f30_0000 {
                    id = 0;
                    x = ((x + x) - 1.0) / (x + 2.0);
                } else {
                    id = 1;
                    x = (x - 1.0) / (x + 1.0);
                }
            } else if ix < 0x401c_0000 {
                id = 2;
                x = (x - 1.5) / (x * 1.5 + 1.0);
            } else {
                id = 3;
                x = -super::ps2_div(1.0, x);
            }
        }
        let at: [f32; 11] = std::array::from_fn(|k| self.ram.rf32(0x0020_b0b8 + 4 * k as u32));
        let z = x * x;
        let w = z * z;
        let s1 = z * (at[0] + w * (at[2] + w * (at[4] + w * (at[6] + w * (at[8] + w * at[10])))));
        let s2 = w * (at[1] + w * (at[3] + w * (at[5] + w * (at[7] + w * at[9]))));
        if id < 0 {
            return x - x * (s1 + s2);
        }
        let hi = self.ram.rf32(0x0020_b098 + 4 * id as u32);
        let lo = self.ram.rf32(0x0020_b0a8 + 4 * id as u32);
        let z = hi - ((x * (s1 + s2) - lo) - x);
        if hx < 0 {
            -z
        } else {
            z
        }
    }

    /// 0x1e57b8: fabsf (the sign bit cleared).
    pub(crate) fn f_1e57b8(&mut self, f12: f32) -> f32 {
        f32::from_bits(f12.to_bits() & 0x7fff_ffff)
    }

    /// 0x1e57d8: sinf (newlib): |x| <= pi / 4 by the kernel (0x1e6ed0), inf / NaN x - x, else reduced by pi / 2
    /// (0x1e5f10, its two-float remainder on the stack) and the kernel sin / cos (0x1e6ed0 / 0x1e6428) by the
    /// quadrant.
    pub(crate) fn f_1e57d8(&mut self, f12: f32) -> f32 {
        let ix = f12.to_bits() & 0x7fff_ffff;
        if ix <= 0x3f49_0fd8 {
            return self.f_1e6ed0(0, f12, 0.0);
        }
        if ix > 0x7f7f_ffff {
            return f12 - f12;
        }
        let sp = self.motion_frame_enter(0x10);
        let n = self.f_1e5f10(sp, f12);
        let (y0, y1) = (self.ram.rf32(sp), self.ram.rf32(sp + 4));
        self.motion_frame_leave(sp, 0x10);
        match n & 3 {
            0 => self.f_1e6ed0(1, y0, y1),
            1 => self.f_1e6428(0, 0, 0, y0, y1),
            2 => -self.f_1e6ed0(1, y0, y1),
            _ => -self.f_1e6428(0, 0, 0, y0, y1),
        }
    }

    /// 0x1e58c8: acosf, the wrapper (newlib w_acos): __ieee754_acosf (0x1e5ae0); unless _LIB_VERSION (0x20b590) is
    /// _IEEE_ (-1) or x is NaN, |x| > 1 fills the exception record on the stack (DOMAIN, "acosf" at 0x20b0f0, x as
    /// double twice, 0.0) and sets errno (0x1ea958) to EDOM (33) under _POSIX_ (2) or when matherr (0x1e6fd8) says
    /// 0, then to the record's error when set: the record's value as float.
    pub(crate) fn f_1e58c8(&mut self, f12: f32) -> f32 {
        let z = self.f_1e5ae0(f12);
        let ver = self.ram.ri32(0x0020_b590);
        if ver == -1 || self.f_1e70e8(f12) != 0 || !(1.0f32 < self.f_1e57b8(f12)) {
            return z;
        }
        let sp = self.motion_frame_enter(0x30);
        self.ram.w32(sp, 1);
        self.ram.w32(sp + 4, 0x0020_b0f0);
        self.ram.w32(sp + 0x20, 0);
        let d = self.f_1ea918(f12);
        self.ram.w64(sp + 8, d);
        self.ram.w64(sp + 0x18, 0);
        self.ram.w64(sp + 0x10, d);
        if ver == 2 || self.f_1e6fd8(sp) == 0 {
            let e = self.f_1ea958(0, 0, 0, 0);
            self.ram.w32(e, 0x21);
        }
        let err = self.ram.r32(sp + 0x20);
        if err != 0 {
            let e = self.f_1ea958(0, 0, 0, 0);
            self.ram.w32(e, err);
        }
        let r = self.f_1e9d20(self.ram.r64(sp + 0x18));
        self.motion_frame_leave(sp, 0x30);
        r
    }

    /// 0x1e5ae0: __ieee754_acosf (newlib's fdlibm, in f32 as the program's code).
    pub(crate) fn f_1e5ae0(&mut self, f12: f32) -> f32 {
        let x = f12;
        let hx = x.to_bits() as i32;
        let ix = hx & 0x7fff_ffff;
        let one = 1.0f32;
        let pio2_hi = f32::from_bits(0x3fc9_0fda);
        let pio2_lo = f32::from_bits(0x33a2_2168);
        let ps = |z: f32| {
            z * (f32::from_bits(0x3e2a_aaab)
                + z * (f32::from_bits(0xbea6_b090) + z * (f32::from_bits(0x3e4e_0aa8) + z * (f32::from_bits(0xbd24_1146) + z * (f32::from_bits(0x3a4f_7f04) + z * f32::from_bits(0x3811_ef08))))))
        };
        let qs = |z: f32| one + z * (f32::from_bits(0xc019_d139) + z * (f32::from_bits(0x4001_572d) + z * (f32::from_bits(0xbf30_3361) + z * f32::from_bits(0x3d9d_c62e))));
        if ix == 0x3f80_0000 {
            return if hx > 0 { 0.0 } else { f32::from_bits(0x4049_0fdb) };
        }
        if ix > 0x3f80_0000 {
            return (x - x) / (x - x);
        }
        if ix < 0x3f00_0000 {
            if ix <= 0x2300_0000 {
                return f32::from_bits(0x3fc9_0fdb);
            }
            let z = x * x;
            let r = ps(z) / qs(z);
            return pio2_hi - (x - (pio2_lo - x * r));
        }
        if hx < 0 {
            let z = (one + x) * 0.5;
            let p = ps(z);
            let q = qs(z);
            let s = self.f_1e62f0(z, 0.0);
            let r = p / q;
            let w = r * s - pio2_lo;
            let t = s + w;
            return f32::from_bits(0x4049_0fda) - (t + t);
        }
        let z = (one - x) * 0.5;
        let s = self.f_1e62f0(z, 0.0);
        let df = f32::from_bits(s.to_bits() & 0xffff_f000);
        let c = (z - df * df) / (s + df);
        let r = ps(z) / qs(z);
        let w = r * s + c;
        let t = df + w;
        t + t
    }

    /// 0x1e5f10: __ieee754_rem_pio2f (newlib): x f12 reduced by pi / 2 into the two floats at a0 (head, tail): the
    /// quadrant number n (as i32). Medium arguments by the three-part pi / 2 (with the table npio2_hw at
    /// 0x20b458), large ones by 0x1e6580 (their three 8-bit-scaled pieces on the stack, two_over_pi at 0x20b140).
    pub(crate) fn f_1e5f10(&mut self, a0: u32, f12: f32) -> u32 {
        let x = f12;
        let y = a0;
        let hx = x.to_bits() as i32;
        let ix = hx & 0x7fff_ffff;
        let invpio2 = f32::from_bits(0x3f22_f984);
        let pio2_1 = f32::from_bits(0x3fc9_0f80);
        let pio2_1t = f32::from_bits(0x3735_4443);
        let pio2_2 = f32::from_bits(0x3735_4400);
        let pio2_2t = f32::from_bits(0x2e85_a308);
        let pio2_3 = f32::from_bits(0x2e85_a300);
        let pio2_3t = f32::from_bits(0x248d_3132);
        if ix <= 0x3f49_0fd8 {
            self.ram.wf32(y, x);
            self.ram.wf32(y + 4, 0.0);
            return 0;
        }
        if ix < 0x4016_cbe4 {
            if hx > 0 {
                let mut z = x - pio2_1;
                let (y0, y1) = if (ix as u32 & 0xffff_fff0) != 0x3fc9_0fd0 {
                    let y0 = z - pio2_1t;
                    (y0, (z - y0) - pio2_1t)
                } else {
                    z -= pio2_2;
                    let y0 = z - pio2_2t;
                    (y0, (z - y0) - pio2_2t)
                };
                self.ram.wf32(y, y0);
                self.ram.wf32(y + 4, y1);
                return 1;
            }
            let mut z = x + pio2_1;
            let (y0, y1) = if (ix as u32 & 0xffff_fff0) != 0x3fc9_0fd0 {
                let y0 = z + pio2_1t;
                (y0, (z - y0) + pio2_1t)
            } else {
                z += pio2_2;
                let y0 = z + pio2_2t;
                (y0, (z - y0) + pio2_2t)
            };
            self.ram.wf32(y, y0);
            self.ram.wf32(y + 4, y1);
            return -1i32 as u32;
        }
        let n: i32;
        if ix <= 0x4349_0f80 {
            let t = self.f_1e57b8(x);
            n = (t * invpio2 + 0.5) as i32;
            let fn_ = n as f32;
            let mut r = t - fn_ * pio2_1;
            let mut w = fn_ * pio2_1t;
            let y0;
            if n < 32 && (ix as u32 & 0xffff_ff00) != self.ram.r32(0x0020_b458u32.wrapping_add(((n - 1) as u32) << 2)) {
                y0 = r - w;
            } else {
                let j = ix >> 23;
                let mut v = r - w;
                let i = j - ((v.to_bits() >> 23) & 0xff) as i32;
                if i > 8 {
                    let t = r;
                    w = fn_ * pio2_2;
                    r = t - w;
                    w = fn_ * pio2_2t - ((t - r) - w);
                    v = r - w;
                    let i = j - ((v.to_bits() >> 23) & 0xff) as i32;
                    if i > 25 {
                        let t = r;
                        w = fn_ * pio2_3;
                        r = t - w;
                        w = fn_ * pio2_3t - ((t - r) - w);
                        v = r - w;
                    }
                }
                y0 = v;
            }
            let y1 = (r - y0) - w;
            if hx < 0 {
                self.ram.wf32(y, -y0);
                self.ram.wf32(y + 4, -y1);
                return n.wrapping_neg() as u32;
            }
            self.ram.wf32(y, y0);
            self.ram.wf32(y + 4, y1);
            return n as u32;
        }
        if ix >= 0x7f80_0000 {
            self.ram.wf32(y, x - x);
            self.ram.wf32(y + 4, x - x);
            return 0;
        }
        let e0 = (ix >> 23) - 134;
        let mut z = f32::from_bits((ix - (e0 << 23)) as u32);
        let tx = self.motion_frame_enter(0x10);
        for i in 0..2u32 {
            let v = (z as i32) as f32;
            self.ram.wf32(tx + 4 * i, v);
            z = (z - v) * 256.0;
        }
        self.ram.wf32(tx + 8, z);
        let mut nx = 3u32;
        while self.ram.rf32(tx + 4 * (nx - 1)) == 0.0 {
            nx -= 1;
        }
        let n = self.f_1e6580(tx, y, e0 as u32, nx, 2, 0x0020_b140) as i32;
        self.motion_frame_leave(tx, 0x10);
        if hx < 0 {
            let (y0, y1) = (self.ram.rf32(y), self.ram.rf32(y + 4));
            self.ram.wf32(y, -y0);
            self.ram.wf32(y + 4, -y1);
            return n.wrapping_neg() as u32;
        }
        n as u32
    }

    /// 0x1e62f0: __ieee754_sqrtf (newlib's bit by bit square root, rounded to nearest). The signature's f13 is not
    /// the program's.
    pub(crate) fn f_1e62f0(&mut self, f12: f32, f13: f32) -> f32 {
        let _ = f13;
        let x = f12;
        let mut ix = x.to_bits() as i32;
        let hx = ix as u32 & 0x7fff_ffff;
        if hx >= 0x7f80_0000 {
            return x * x + x;
        }
        if hx == 0 {
            return x;
        }
        if ix < 0 {
            return (x - x) / (x - x);
        }
        let mut m = ix >> 23;
        if m == 0 {
            let mut i = 0;
            while ix & 0x0080_0000 == 0 {
                ix <<= 1;
                i += 1;
            }
            m -= i - 1;
        }
        m -= 127;
        ix = (ix & 0x007f_ffff) | 0x0080_0000;
        if m & 1 != 0 {
            ix += ix;
        }
        m >>= 1;
        ix += ix;
        let (mut q, mut s) = (0i32, 0i32);
        let mut r = 0x0100_0000i32;
        while r != 0 {
            let t = s + r;
            if t <= ix {
                s = t + r;
                ix -= t;
                q += r;
            }
            ix += ix;
            r >>= 1;
        }
        if ix != 0 {
            q += q & 1;
        }
        let ix = (q >> 1) + 0x3f00_0000 + (m << 23);
        f32::from_bits(ix as u32)
    }

    /// 0x1e6428: __kernel_cosf(x f12, y f13) (newlib). The signature's a0..a2 are not the program's.
    pub(crate) fn f_1e6428(&mut self, a0: u32, a1: u32, a2: u32, f12: f32, f13: f32) -> f32 {
        let _ = (a0, a1, a2);
        let (x, y) = (f12, f13);
        let one = 1.0f32;
        let ix = x.to_bits() & 0x7fff_ffff;
        if ix < 0x3200_0000 && x as i32 == 0 {
            return one;
        }
        let z = x * x;
        let r = z
            * (f32::from_bits(0x3d2a_aaab)
                + z * (f32::from_bits(0xbab6_0b61) + z * (f32::from_bits(0x37d0_0d01) + z * (f32::from_bits(0xb493_f27c) + z * (f32::from_bits(0x310f_74f6) + z * f32::from_bits(0xad47_d74e))))));
        if ix < 0x3e99_999a {
            return one - (0.5 * z - (z * r - x * y));
        }
        let qx = if ix > 0x3f48_0000 { 0.28125f32 } else { f32::from_bits(ix - 0x0100_0000) };
        let hz = 0.5 * z - qx;
        let a = one - qx;
        a - (hz - (z * r - x * y))
    }

    /// 0x1e6580: __kernel_rem_pio2f(x a0, y a1, e0 a2, nx a3, prec a4, ipio2 a5) (newlib): the nx floats at a0
    /// (8-bit pieces of the argument scaled by 2^-e0) reduced by pi / 2 with the bits of 2 / pi at a5 (ints),
    /// init_jk at 0x20b528 and PIo2 at 0x20b538; the remainder into a1 (1, 2 or 3 floats by prec): n & 7.
    pub(crate) fn f_1e6580(&mut self, a0: u32, a1: u32, a2: u32, a3: u32, a4: u32, a5: u32) -> u32 {
        let (e0, nx, prec) = (a2 as i32, a3 as i32, a4 as i32);
        let xv = |m: &Self, j: i32| m.ram.rf32(a0.wrapping_add((j as u32) << 2));
        let ipio2 = |m: &Self, j: i32| m.ram.ri32(a5.wrapping_add((j as u32) << 2));
        let pio2 = |m: &Self, k: i32| m.ram.rf32(0x0020_b538 + ((k as u32) << 2));
        let two8 = 256.0f32;
        let twon8 = 0.00390625f32;
        let mut iq = [0i32; 20];
        let mut f = [0f32; 20];
        let mut fq = [0f32; 20];
        let mut q = [0f32; 20];
        let jk = self.ram.ri32(0x0020_b528u32.wrapping_add((prec as u32) << 2));
        let jp = jk;
        let jx = nx - 1;
        let mut jv = (e0 - 3) / 8;
        if jv < 0 {
            jv = 0;
        }
        let mut q0 = e0 - 8 * (jv + 1);
        let mut j = jv - jx;
        let m = jx + jk;
        for i in 0..=m {
            f[i as usize] = if j < 0 { 0.0 } else { ipio2(self, j) as f32 };
            j += 1;
        }
        for i in 0..=jk {
            let mut fw = 0.0f32;
            for j in 0..=jx {
                fw += xv(self, j) * f[(jx + i - j) as usize];
            }
            q[i as usize] = fw;
        }
        let mut jz = jk;
        let mut n: i32;
        let mut ih: i32;
        let mut z: f32;
        loop {
            // distill q[] into iq[] reversingly
            let mut i = 0usize;
            let mut jj = jz;
            z = q[jz as usize];
            while jj > 0 {
                let fw = ((twon8 * z) as i32) as f32;
                iq[i] = (z - two8 * fw) as i32;
                z = q[(jj - 1) as usize] + fw;
                i += 1;
                jj -= 1;
            }
            // compute n
            z = self.f_1e7110(q0 as u32, z);
            z -= 8.0 * self.f_1e7000(z * 0.125);
            n = z as i32;
            z -= n as f32;
            ih = 0;
            if q0 > 0 {
                let i = iq[(jz - 1) as usize] >> (8 - q0);
                n += i;
                iq[(jz - 1) as usize] -= i << (8 - q0);
                ih = iq[(jz - 1) as usize] >> (7 - q0);
            } else if q0 == 0 {
                ih = iq[(jz - 1) as usize] >> 8;
            } else if z >= 0.5 {
                ih = 2;
            }
            if ih > 0 {
                n += 1;
                let mut carry = 0;
                for v in iq.iter_mut().take(jz as usize) {
                    let jv = *v;
                    if carry == 0 {
                        if jv != 0 {
                            carry = 1;
                            *v = 0x100 - jv;
                        }
                    } else {
                        *v = 0xff - jv;
                    }
                }
                if q0 > 0 {
                    match q0 {
                        1 => iq[(jz - 1) as usize] &= 0x7f,
                        2 => iq[(jz - 1) as usize] &= 0x3f,
                        _ => {}
                    }
                }
                if ih == 2 {
                    z = 1.0 - z;
                    if carry != 0 {
                        z -= self.f_1e7110(q0 as u32, 1.0);
                    }
                }
            }
            // check if recomputation is needed
            if z == 0.0 {
                let mut jj = 0;
                let mut i = jz - 1;
                while i >= jk {
                    jj |= iq[i as usize];
                    i -= 1;
                }
                if jj == 0 {
                    let mut k = 1;
                    while iq[(jk - k) as usize] == 0 {
                        k += 1;
                    }
                    for i in (jz + 1)..=(jz + k) {
                        f[(jx + i) as usize] = ipio2(self, jv + i) as f32;
                        let mut fw = 0.0f32;
                        for j in 0..=jx {
                            fw += xv(self, j) * f[(jx + i - j) as usize];
                        }
                        q[i as usize] = fw;
                    }
                    jz += k;
                    continue;
                }
            }
            break;
        }
        // chop off zero terms
        if z == 0.0 {
            jz -= 1;
            q0 -= 8;
            while iq[jz as usize] == 0 {
                jz -= 1;
                q0 -= 8;
            }
        } else {
            z = self.f_1e7110(q0.wrapping_neg() as u32, z);
            if z >= two8 {
                let fw = ((twon8 * z) as i32) as f32;
                iq[jz as usize] = (z - two8 * fw) as i32;
                jz += 1;
                q0 += 8;
                iq[jz as usize] = fw as i32;
            } else {
                iq[jz as usize] = z as i32;
            }
        }
        // convert integer "bit" chunk to floating-point value
        let mut fw = self.f_1e7110(q0 as u32, 1.0);
        let mut i = jz;
        while i >= 0 {
            q[i as usize] = fw * iq[i as usize] as f32;
            fw *= twon8;
            i -= 1;
        }
        // compute PIo2[0,...,jp]*q[jz,...,0]
        let mut i = jz;
        while i >= 0 {
            let mut fw = 0.0f32;
            let mut k = 0;
            while k <= jp && k <= jz - i {
                fw += pio2(self, k) * q[(i + k) as usize];
                k += 1;
            }
            fq[(jz - i) as usize] = fw;
            i -= 1;
        }
        // compress fq[] into y[]
        let y = |k: u32| a1 + 4 * k;
        match prec {
            0 => {
                let mut fw = 0.0f32;
                let mut i = jz;
                while i >= 0 {
                    fw += fq[i as usize];
                    i -= 1;
                }
                self.ram.wf32(y(0), if ih == 0 { fw } else { -fw });
            }
            1 | 2 => {
                let mut fw = 0.0f32;
                let mut i = jz;
                while i >= 0 {
                    fw += fq[i as usize];
                    i -= 1;
                }
                self.ram.wf32(y(0), if ih == 0 { fw } else { -fw });
                let mut fw = fq[0] - fw;
                for v in fq.iter().take(jz as usize + 1).skip(1) {
                    fw += *v;
                }
                self.ram.wf32(y(1), if ih == 0 { fw } else { -fw });
            }
            3 => {
                let mut i = jz;
                while i > 0 {
                    let fw = fq[(i - 1) as usize] + fq[i as usize];
                    fq[i as usize] += fq[(i - 1) as usize] - fw;
                    fq[(i - 1) as usize] = fw;
                    i -= 1;
                }
                let mut i = jz;
                while i > 1 {
                    let fw = fq[(i - 1) as usize] + fq[i as usize];
                    fq[i as usize] += fq[(i - 1) as usize] - fw;
                    fq[(i - 1) as usize] = fw;
                    i -= 1;
                }
                let mut fw = 0.0f32;
                let mut i = jz;
                while i >= 2 {
                    fw += fq[i as usize];
                    i -= 1;
                }
                if ih == 0 {
                    self.ram.wf32(y(0), fq[0]);
                    self.ram.wf32(y(1), fq[1]);
                    self.ram.wf32(y(2), fw);
                } else {
                    self.ram.wf32(y(0), -fq[0]);
                    self.ram.wf32(y(1), -fq[1]);
                    self.ram.wf32(y(2), -fw);
                }
            }
            _ => {}
        }
        (n & 7) as u32
    }

    /// 0x1e6ed0: __kernel_sinf(x f12, y f13, iy a0) (newlib).
    pub(crate) fn f_1e6ed0(&mut self, a0: u32, f12: f32, f13: f32) -> f32 {
        let (x, y) = (f12, f13);
        let ix = x.to_bits() & 0x7fff_ffff;
        if ix < 0x3200_0000 && x as i32 == 0 {
            return x;
        }
        let s1 = f32::from_bits(0xbe2a_aaab);
        let z = x * x;
        let v = z * x;
        let r = f32::from_bits(0x3c08_8889) + z * (f32::from_bits(0xb950_0d01) + z * (f32::from_bits(0x3638_ef1b) + z * (f32::from_bits(0xb2d7_2f34) + z * f32::from_bits(0x2f2e_c9d3))));
        if a0 == 0 {
            x + v * (s1 + z * r)
        } else {
            x - ((z * (0.5 * y - v * r) - y) - v * s1)
        }
    }

    /// 0x1e6fd8: matherr: 0 (it compares the record's argument (+8) with itself, without effect).
    pub(crate) fn f_1e6fd8(&mut self, a0: u32) -> u32 {
        let a = self.ram.r64(a0 + 8);
        self.f_1e9a78(a, a);
        0
    }

    /// 0x1e7000: floorf (newlib).
    pub(crate) fn f_1e7000(&mut self, f12: f32) -> f32 {
        let x = f12;
        let mut i0 = x.to_bits() as i32;
        let j0 = ((i0 >> 23) & 0xff) - 0x7f;
        let huge = f32::from_bits(0x7149_f2ca);
        if j0 < 23 {
            if j0 < 0 {
                if huge + x > 0.0 {
                    if i0 >= 0 {
                        i0 = 0;
                    } else if i0 & 0x7fff_ffff != 0 {
                        i0 = 0xbf80_0000u32 as i32;
                    }
                }
            } else {
                let i = 0x007f_ffff >> j0;
                if i0 & i == 0 {
                    return x;
                }
                if huge + x > 0.0 {
                    if i0 < 0 {
                        i0 += 0x0080_0000 >> j0;
                    }
                    i0 &= !i;
                }
            }
            return f32::from_bits(i0 as u32);
        }
        if j0 == 0x80 {
            return x + x;
        }
        x
    }

    /// 0x1e70e8: isnanf: 1 when x is a NaN.
    pub(crate) fn f_1e70e8(&mut self, f12: f32) -> u32 {
        0x7f80_0000u32.wrapping_sub(f12.to_bits() & 0x7fff_ffff) >> 31
    }

    /// 0x1e7110: scalbnf(x f12, n a0) (fdlibm): x x 2^n by its exponent field (subnormals scaled by 2^25 first;
    /// overflow / underflow to +-1e30 x 1e30 / 1e-30 x 1e-30 by copysignf, 0x1e7270).
    pub(crate) fn f_1e7110(&mut self, a0: u32, f12: f32) -> f32 {
        let n = a0 as i32;
        let mut x = f12;
        let mut k = ((x.to_bits() & 0x7f80_0000) >> 23) as i32;
        let tiny = f32::from_bits(0x0da2_4260);
        let huge = f32::from_bits(0x7149_f2ca);
        if k == 0 {
            if x.to_bits() & 0x7fff_ffff == 0 {
                return x;
            }
            x *= f32::from_bits(0x4c00_0000);
            k = ((x.to_bits() & 0x7f80_0000) >> 23) as i32 - 25;
            if n < -50000 {
                return x * tiny;
            }
        }
        if k == 0xff {
            return x + x;
        }
        let k = k.wrapping_add(n);
        let big = if k < 0xff {
            if k > 0 {
                return f32::from_bits((x.to_bits() & 0x807f_ffff) | ((k as u32) << 23));
            }
            if k >= -24 {
                return f32::from_bits((x.to_bits() & 0x807f_ffff) | (((k + 25) as u32) << 23)) * f32::from_bits(0x3300_0000);
            }
            n > 50000
        } else {
            true
        };
        let c = if big { huge } else { tiny };
        self.f_1e7270(c, x) * c
    }

    /// 0x1e7270: copysignf: x f12 with the sign of f13.
    pub(crate) fn f_1e7270(&mut self, f12: f32, f13: f32) -> f32 {
        f32::from_bits((f12.to_bits() & 0x7fff_ffff) | (f13.to_bits() & 0x8000_0000))
    }

    /// 0x1e7c38: __fixunssfdi: the float f12 as an unsigned 64-bit integer, by the soft doubles as libgcc does it
    /// (0 when negative): its high word (x 2^-32, 0x1e9c18), then the low word from what remains.
    pub(crate) fn f_1e7c38(&mut self, f12: f32) -> u64 {
        let a = self.f_1ea918(f12);
        if (self.f_1e9a78(a, 0) as i32) < 0 {
            return 0;
        }
        let v = self.f_1e9550(a, 0x3df0_0000_0000_0000);
        let mut s0 = (self.f_1e9c18(v) as u64) << 32;
        let hi = if (s0 as i64) < 0 {
            let h = self.f_1e7d30(s0 >> 1);
            self.f_1e9490(h, h)
        } else {
            self.f_1e7d30(s0)
        };
        let rest = self.f_1e94e8(a, hi);
        if (self.f_1e9a78(rest, 0) as i32) < 0 {
            let r = self.f_1e94e8(0, rest);
            s0 = s0.wrapping_sub(self.f_1e9c18(r) as u64);
        } else {
            s0 = s0.wrapping_add(self.f_1e9c18(rest) as u64);
        }
        s0
    }

    /// 0x1e7d30: __floatdidf: the signed 64-bit integer a0 as a double (its high word x 65536 x 65536 plus its
    /// low word, 2^32 added when that is negative as an int).
    pub(crate) fn f_1e7d30(&mut self, a0: u64) -> u64 {
        let h = self.f_1e9ac8((a0 >> 32) as u32);
        let h = self.f_1e9550(h, 0x40f0_0000_0000_0000);
        let h = self.f_1e9550(h, 0x40f0_0000_0000_0000);
        let lo = a0 as u32;
        let mut l = self.f_1e9ac8(lo);
        if (lo as i32) < 0 {
            l = self.f_1e9490(l, 0x41f0_0000_0000_0000);
        }
        self.f_1e9490(h, l)
    }

    /// 0x1e9080: __pack_d (libgcc's fp-bit): the fp_number at a0 (+0 class: 0 / 1 NaN, 2 zero, 3 number, 4
    /// infinity; +4 sign, +8 exponent, +0x10 the 64-bit fraction) as a double's bits: NaNs quiet, numbers rounded
    /// to nearest even at bit 8 (exponent over 0x3ff: infinity; under -0x3fe: shifted down unrounded).
    pub(crate) fn f_1e9080(&mut self, a0: u32) -> u64 {
        let class = self.ram.r32(a0);
        let sign = self.ram.r32(a0 + 4) as u64;
        let mut frac = self.ram.r64(a0 + 0x10);
        let mut exp: u64 = 0;
        if class < 2 {
            exp = 0x7ff;
            frac |= 0x0008_0000_0000_0000;
        } else if class == 4 {
            exp = 0x7ff;
            frac = 0;
        } else if class == 2 {
            frac = 0;
        } else if frac != 0 {
            let e = self.ram.ri32(a0 + 8);
            if e < -0x3fe {
                let sh = -0x3fe - e;
                frac = if sh < 0x39 { frac >> (sh as u32 & 63) } else { 0 };
                frac >>= 8;
            } else if e >= 0x400 {
                exp = 0x7ff;
                frac = 0;
            } else {
                exp = e.wrapping_add(0x3ff) as u32 as u64;
                if frac & 0xff != 0x80 {
                    frac = frac.wrapping_add(0x7f);
                } else if frac & 0x100 != 0 {
                    frac = frac.wrapping_add(0x80);
                }
                if frac > u64::MAX >> 3 {
                    frac >>= 1;
                    exp = exp.wrapping_add(1);
                }
                frac >>= 8;
            }
        }
        (frac & 0x000f_ffff_ffff_ffff) | (exp & 0x7ff) << 52 | sign << 63
    }

    /// 0x1e91b0: __unpack_d (libgcc's fp-bit): the double at a0 into the fp_number at a1 (exponent 0: zero, no
    /// denormals; 0x7ff: infinity or NaN, quiet by bit 51; else the number, its fraction << 8 with the hidden bit
    /// at 60). The signature's a2 is not the program's.
    pub(crate) fn f_1e91b0(&mut self, a0: u32, a1: u32, a2: u32) {
        let _ = a2;
        let v = self.ram.r64(a0);
        let frac = v & 0x000f_ffff_ffff_ffff;
        self.ram.w32(a1 + 4, (v >> 63) as u32);
        let exp = ((v >> 52) & 0x7ff) as u32;
        if exp == 0 {
            self.ram.w32(a1, 2);
        } else if exp != 0x7ff {
            self.ram.w64(a1 + 0x10, frac << 8 | 0x1000_0000_0000_0000);
            self.ram.w32(a1 + 8, exp.wrapping_sub(0x3ff));
            self.ram.w32(a1, 3);
        } else if frac == 0 {
            self.ram.w32(a1, 4);
        } else {
            self.ram.w32(a1, if v & 0x0008_0000_0000_0000 != 0 { 1 } else { 0 });
            self.ram.w64(a1 + 0x10, frac);
        }
    }

    /// 0x1e9c18: __fixunsdfsi (libgcc's fp-bit): the double a0 as an unsigned int (by __unpack_d on the stack):
    /// 0 for zero, NaN, negative or under 1, 0xffffffff for infinity or 2^32 and over, else its integer part.
    pub(crate) fn f_1e9c18(&mut self, a0: u64) -> u32 {
        let sp = self.motion_frame_enter(0x30);
        self.ram.w64(sp + 0x20, a0);
        self.f_1e91b0(sp + 0x20, sp, 0);
        let class = self.ram.r32(sp);
        let r = if class == 2 || class < 2 || self.ram.r32(sp + 4) != 0 {
            0
        } else if class == 4 {
            0xffff_ffff
        } else {
            let e = self.ram.ri32(sp + 8);
            let frac = self.ram.r64(sp + 0x10);
            if e < 0 {
                0
            } else if e < 0x20 {
                (if e < 0x3d { frac >> ((0x3c - e) as u32 & 63) } else { frac << ((e - 0x3c) as u32 & 63) }) as u32
            } else {
                0xffff_ffff
            }
        };
        self.motion_frame_leave(sp, 0x30);
        r
    }

    /// 0x1e9d78: the soft-float library's pack: the unpacked number at a0 (+0 class: 0 / 1 NaN, 2 zero, 3 normal, 4
    /// infinity; +4 sign, +8 exponent, +0xc fraction with its point at bit 30) as a float (rounded to nearest even,
    /// denormals by a plain shift).
    pub(crate) fn f_1e9d78(&mut self, a0: u32) -> f32 {
        let class = self.ram.r32(a0);
        let sign = self.ram.r32(a0 + 4);
        let mut frac = self.ram.r32(a0 + 0xc);
        let mut exp: u32 = 0;
        if class < 2 {
            exp = 0xff;
            frac |= 0x10_0000;
        } else if class == 4 {
            exp = 0xff;
            frac = 0;
        } else if class == 2 {
            frac = 0;
        } else if frac != 0 {
            let e = self.ram.ri32(a0 + 8);
            if e < -0x7e {
                let shift = (-0x7e - e) as u32;
                frac = if shift < 0x1a { frac >> (shift & 0x1f) } else { 0 };
                frac >>= 7;
            } else if e >= 0x80 {
                exp = 0xff;
                frac = 0;
            } else {
                exp = (e + 0x7f) as u32;
                if frac & 0x7f != 0x40 {
                    frac = frac.wrapping_add(0x3f);
                } else if frac & 0x80 != 0 {
                    frac = frac.wrapping_add(0x40);
                }
                if (frac as i32) < 0 {
                    frac >>= 1;
                    exp += 1;
                }
                frac >>= 7;
            }
        }
        f32::from_bits((frac & 0x7f_ffff) | (exp & 0xff) << 23 | sign << 31)
    }

    /// 0x1ea958: __errno: the address of errno (the reentrancy pointer at 0x1fa264). The signature's arguments are
    /// not the program's.
    pub(crate) fn f_1ea958(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) -> u32 {
        let _ = (a0, a1, a2, a3);
        self.ram.r32(0x001f_a264)
    }

    /// 0x1eac58: index (the C library): strchr (0x1ec0f0) of a0 and the character a1.
    pub(crate) fn f_1eac58(&mut self, a0: u32, a1: u32) -> u32 {
        self.f_1ec0f0(a0, a1)
    }

    /// 0x1eb880: memcmp (the C library, 16 bytes at a time when aligned, then bytewise): the difference of the
    /// first differing bytes (unsigned) of a0 and a1 within a2 bytes, 0 when equal.
    pub(crate) fn f_1eb880(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        for k in 0..a2 {
            let (x, y) = (self.ram.r8(a0.wrapping_add(k)), self.ram.r8(a1.wrapping_add(k)));
            if x != y {
                return (x as u32).wrapping_sub(y as u32);
            }
        }
        0
    }

    /// 0x1eb9c4: memmove (a2 bytes from a1 to a0, overlapping copies as the C library does them): a0.
    pub(crate) fn f_1eb9c4(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        let bytes: Vec<u8> = (0..a2).map(|k| self.ram.r8(a1.wrapping_add(k))).collect();
        for (k, b) in bytes.iter().enumerate() {
            self.ram.w8(a0.wrapping_add(k as u32), *b);
        }
        a0
    }

    /// 0x1ebf10: the C library's strcasecmp: the strings a0 and a1 compared with upper case letters made lower case
    /// by the ctype table (0x20b9a9 + c, bit 1 upper case; the loop indexes it by the signed character, the result
    /// by the unsigned one): the difference of the first differing characters.
    pub(crate) fn f_1ebf10(&mut self, a0: u32, a1: u32) -> u32 {
        let lower = |m: &Self, c: i32| {
            if m.ram.r8(0x0020_b9a9u32.wrapping_add(c as u32)) & 1 != 0 {
                c + 0x20
            } else {
                c
            }
        };
        let mut p = a0;
        let mut q = a1;
        while self.ram.ri8(p) != 0 {
            let a = lower(self, self.ram.ri8(p) as i32);
            let b = lower(self, self.ram.ri8(q) as i32);
            if a != b {
                break;
            }
            p += 1;
            q += 1;
        }
        let a = lower(self, self.ram.r8(p) as i32);
        let b = lower(self, self.ram.r8(q) as i32);
        a.wrapping_sub(b) as u32
    }

    /// 0x1ec0f0: strchr (the C library, a doubleword / quadword at a time when aligned): the address of the first
    /// byte a1 (its low byte) in the string a0, the terminator's when a1 is 0; 0 when absent.
    pub(crate) fn f_1ec0f0(&mut self, a0: u32, a1: u32) -> u32 {
        let c = a1 as u8;
        let mut p = a0;
        loop {
            let b = self.ram.r8(p);
            if b == c {
                return p;
            }
            if b == 0 {
                return 0;
            }
            p = p.wrapping_add(1);
        }
    }

    /// 0x1ec280: strcmp (the C library, a doubleword / quadword at a time when aligned): the difference of the
    /// first differing bytes (unsigned) of the strings a0 and a1, 0 when equal.
    pub(crate) fn f_1ec280(&mut self, a0: u64, a1: u32) -> u32 {
        let (mut p, mut q) = (a0 as u32, a1);
        loop {
            let (x, y) = (self.ram.r8(p), self.ram.r8(q));
            if x == 0 || x != y {
                return (x as u32).wrapping_sub(y as u32);
            }
            p = p.wrapping_add(1);
            q = q.wrapping_add(1);
        }
    }

    /// 0x1ec610: strncpy (the C library, a doubleword / quadword at a time while no NUL is in it): at most a2 bytes
    /// of the string a1 into a0, the rest of the a2 bytes filled with NULs; a0 given.
    pub(crate) fn f_1ec610(&mut self, a0: u64, a1: u32, a2: u32) -> u32 {
        let dst = a0 as u32;
        let (mut d, mut s, mut n) = (dst, a1, a2);
        while n != 0 {
            let b = self.ram.r8(s);
            self.ram.w8(d, b);
            n -= 1;
            s = s.wrapping_add(1);
            d = d.wrapping_add(1);
            if b == 0 {
                break;
            }
        }
        while n != 0 {
            self.ram.w8(d, 0);
            d = d.wrapping_add(1);
            n -= 1;
        }
        dst
    }

    /// 0x1ec7d0: the C library's toupper: a0 - 0x20 when the ctype table (0x20b9a9 + a0) marks it lower case (bit
    /// 2), else a0.
    pub(crate) fn f_1ec7d0(&mut self, a0: u32) -> u32 {
        if self.ram.r8(a0.wrapping_add(0x0020_b9a9)) & 2 != 0 {
            a0.wrapping_sub(0x20)
        } else {
            a0
        }
    }

    /// 0x1f16b8: the data cache lines over a0..a1 (64-byte aligned) invalidated (with the interrupts off; the
    /// cache walk 0x1f1610). The engine's memory has no cache: nothing to do.
    pub(crate) fn f_1f16b8(&mut self, a0: u32, a1: u32) {
        let _ = (a0, a1);
    }

    /// 0x12bd3c: 1 when the flow's word 0x1f5292 is set and either the mode 0x1f5294 is 5 with the count 0x1f52ba
    /// above 999, or the record *0x1f52d0 has flag 4; else 0.
    pub(crate) fn f_12bd3c(&mut self) -> u32 {
        if self.ram.r16(0x001f_5292) == 0 {
            return 0;
        }
        if self.ram.ri16(0x001f_5294) == 5 && self.ram.ri16(0x001f_52ba) > 999 {
            return 1;
        }
        (self.ram.r32(self.ram.r32(0x001f_52d0)) & 4 != 0) as u32
    }

    /// 0x1a97a0: the total play time's task (op 20.13; task data +0 the state): message bit 0 ends it (0xf0, 1);
    /// state 0 becomes 1; state 1 splits the time 0x1f5c24 (frames) into hours, minutes, seconds and hundredths
    /// (the last through doubles, x 0x2063b0) unless it is 21599999, but formats none of them (the program has no
    /// sprintf there): the string left in its stack buffer is drawn at (0x162, 0x1ae) in black and at (0x160,
    /// 0x1ac) in grey, scale 0.5, the 24-pixel font; 0xf0 becomes 0xf1, 0xf1 removes the task.
    pub(crate) fn f_1a97a0(&mut self, a0: u32, a1: u32) -> u32 {
        if a1 != 0 {
            if a1 & 1 == 0 {
                return 0;
            }
            self.ram.w32(a0, 0xf0);
            return 1;
        }
        match self.ram.ri32(a0) {
            0 => self.ram.w32(a0, 1),
            1 => {
                let sp = self.libc_frame_enter(0x60);
                let t = self.ram.ri32(0x001f_5c24);
                if t != 21_599_999 {
                    // (the quotients are computed and dropped: the hours t / 216000, the minutes, the seconds)
                    let d = self.f_1ea918((t % 60) as f32);
                    let d = self.f_1e9550(d, self.ram.r64(0x0020_63b0));
                    let _ = self.f_1e9b80(d);
                }
                self.f_1aea04(sp, 0x162, 0x1ae, 0x00ff_fffe, 0x8000_0000, 1, 0.5, 0.5);
                self.f_1aea04(sp, 0x160, 0x1ac, 0x00ff_ffff, 0x8080_8080, 1, 0.5, 0.5);
                self.libc_frame_leave(sp, 0x60);
            }
            0xf0 => self.ram.w32(a0, 0xf1),
            0xf1 => self.f_1254ac(a0),
            _ => {}
        }
        0
    }

    /// 0x1ae69c: a front-end sprite task (update 0x1ac640, 0x120 bytes) at priority a3 + 0x19 (0x124830 at its
    /// bucket's front when a6, the program's t2, else 0x1248ac) from the record a0 (+0 flags, +4 image, +8 / +0xc,
    /// +0x10 / +0x14, +0x18): texture set a1 (its image a0[1] unless flags 0xc0), a2 into +8, the position vector a4
    /// (t0: x, y, z into +0x50..) and the scale a5 (t1: x into +0x60, y into +0x68); the rest cleared. The task,
    /// 0 when none was made.
    pub(crate) fn f_1ae69c(&mut self, a0: u32, a1: u32, a2: u32, a3: u32, a4: u32, a5: u32, a6: u32) -> u32 {
        let t = if a6 == 0 { self.f_1248ac(a3.wrapping_add(0x19), 0x001a_c640, 0x120) } else { self.f_124830(a3.wrapping_add(0x19), 0x001a_c640, 0x120) };
        if t == 0 {
            return 0;
        }
        self.ram.w32(t, 0);
        let flags = self.ram.r32(a0);
        self.ram.w32(t + 4, flags);
        self.ram.w32(t + 8, a2);
        if flags & 0xc0 == 0 {
            self.ram.w32(t + 0xc, a1);
            let img = self.ram.r32(a0 + 4);
            self.ram.w32(t + 0x10, img.wrapping_mul(0x24).wrapping_add(self.ram.r32(a1 + 0x2c)));
            self.ram.w32(t + 0x14, self.ram.r32(a0 + 4));
            self.ram.w32(t + 0x38, self.ram.r32(a0 + 8));
            self.ram.w32(t + 0x3c, self.ram.r32(a0 + 0xc));
        }
        self.ram.w32(t + 0x34, 0);
        self.ram.w32(t + 0x1c, 0);
        self.ram.w32(t + 0x40, self.ram.r32(a0 + 0x10));
        self.ram.w32(t + 0x44, self.ram.r32(a0 + 0x14));
        for k in 0..3 {
            self.ram.w32(t + 0x50 + 4 * k, self.ram.r32(a4 + 4 * k));
        }
        self.ram.w32(t + 0x60, self.ram.r32(a5));
        self.ram.w32(t + 0x68, self.ram.r32(a5 + 4));
        self.ram.w32(t + 0x70, 0);
        self.ram.w32(t + 0x78, self.ram.r32(a0 + 0x18));
        for o in [0x20u32, 0x90, 0x98, 0x94, 0x24, 0x28, 0x2c, 0x30, 0x88] {
            self.ram.w32(t + o, 0);
        }
        t
    }

    /// 0x1ae8e0: the string a0 in a front-end font at (a1, a2) (ints made floats, z the text depth 0x20c2c8), scale
    /// (f12, f13), colour a3, by a4's font flag (1 / 2 / 4 / 8: the records 0x210700 / 0x210724 / 0x210748 /
    /// 0x21076c, cells 0x18 or 0x20; 0x10000: draw flag 0x400 besides 0x800000) through 0x1aebfc; none: -1.
    pub(crate) fn f_1ae8e0(&mut self, a0: u32, a1: u32, a2: u32, a3: u32, a4: u32, f12: f32, f13: f32) {
        let sp = self.libc_frame_enter(0x30);
        self.ram.wf32(sp + 0x10, a1 as i32 as f32);
        self.ram.wf32(sp + 0x14, a2 as i32 as f32);
        self.ram.wf32(sp + 0x18, self.ram.rf32(0x0020_c2c8));
        self.ram.wf32(sp + 0x20, f12);
        self.ram.wf32(sp + 0x24, f13);
        let df = if a4 & 0x1_0000 != 0 { 0x0080_0400 } else { 0x0080_0000 };
        let (font, cell) = if a4 & 1 != 0 {
            (0x0021_0700, 0x18)
        } else if a4 & 2 != 0 {
            (0x0021_0724, 0x20)
        } else if a4 & 4 != 0 {
            (0x0021_0748, 0x20)
        } else if a4 & 8 != 0 {
            (0x0021_076c, 0x20)
        } else {
            self.libc_frame_leave(sp, 0x30);
            return;
        };
        self.f_1aebfc(0, 0, font, a0, sp + 0x10, sp + 0x20, cell, cell, [a3, df]);
        self.libc_frame_leave(sp, 0x30);
    }

    /// 0x1af68c: the versus screen (task data a0: +0 state, +8 the set isshiki/versus, +0xc.. 15 sprite tasks;
    /// message a1, bit 1: state 0xf0, 1). State 0: the sounds 0x103 / 0x100 (bank 0x13), the camera fade
    /// (0x11e4c4), the GS task 0x1af570 (*0x20dfcc), the set loaded and the screen's pieces made: the stage
    /// caption (0x1afd44 by the stage count 0x1f52b8), the bars, the corner marks, the two fighters' portraits and
    /// names (0x1afe78 / 0x1aff88 by their characters +0xe), the centre mark and the VS emblem; state 1 the emblem
    /// slid in (+0x50 up to 960 by 60) and the caption texts (0x1b0098); 2 and 0xf0 the pieces ended (0xf0), the GS
    /// task too, the task removed (0xf1: removed).
    pub(crate) fn f_1af68c(&mut self, a0: u32, a1: u32) -> u32 {
        if a1 != 0 {
            if a1 & 1 == 0 {
                return 0;
            }
            self.ram.w32(a0, 0xf0);
            return 1;
        }
        let state = self.ram.ri32(a0);
        match state {
            0 => {
                self.f_1c5128(0x103, 0x13);
                self.f_1c5128(0x100, 0x13);
                self.f_11e4c4(0, 0, 0, u32::MAX, -1.0);
                let c1 = self.ram.r16(self.ram.r32(0x001f_54f8) + 0xe) as i16 as i32 as u32;
                let c2 = self.ram.r16(self.ram.r32(0x001f_54fc) + 0xe) as i16 as i32 as u32;
                let n = (self.ram.r16(0x001f_52b8) as i16 as i32).wrapping_sub(1) as u32;
                let g = self.f_1248ac(0x18, 0x001a_f570, 4);
                self.ram.w32(0x0020_dfcc, g);
                self.ram.w32(g, 0);
                for k in 0..0xf {
                    self.ram.w32(a0 + 0xc + 4 * k, 0);
                }
                let set = self.f_17298c(0x0020_6598, 0x10);
                self.ram.w32(a0 + 8, set);
                let (pos, scale) = (0x001f_4070, 0x001f_4080);
                let z = |m: &Self, a: u32| m.ram.rf32(a);
                self.menu2_block(320.0, 224.0, z(self, 0x0020_c2cc), 2.0, 2.0);
                let r = self.f_1afd44(a0, 0, n);
                self.ram.w32(a0 + 0xc, r);
                let set = |m: &Self| m.ram.r32(a0 + 8);
                // the bars and corner marks
                for (y, rec, slot, or) in [(104.0, 0x001f_7bd0u32, 0x18u32, 0u32), (344.0, 0x001f_7bd0, 0x1c, 0x60), (32.0, 0x001f_7bf0, 0x20, 0), (416.0, 0x001f_7bf0, 0x24, 0)] {
                    self.menu2_block(320.0, y, z(self, 0x0020_c2d0), 1.0, 1.0);
                    let s = set(self);
                    let t = self.f_1ae69c(rec, s, 0, 1, pos, scale, 0);
                    self.ram.w32(a0 + slot, t);
                    if or != 0 {
                        self.ram.w32(t + 0x34, self.ram.r32(t + 0x34) | or);
                    }
                }
                for (x, slot, or) in [(120.0, 0x10u32, 0u32), (520.0, 0x14, 0x20)] {
                    self.menu2_block(x, 78.0, z(self, 0x0020_c2d4), 0.75, 0.125);
                    let s = set(self);
                    let t = self.f_1ae69c(0x001f_7c10, s, 0, 2, pos, scale, 0);
                    self.ram.w32(a0 + slot, t);
                    if or != 0 {
                        self.ram.w32(t + 0x34, self.ram.r32(t + 0x34) | or);
                    }
                }
                // (engine: a 4-fighter fight's four portraits and names, `vs_portraits_multi`)
                if self.multi.is_some() {
                    self.vs_portraits_multi(a0);
                } else {
                    // the fighters' portraits (0x1afe78) and names (0x1aff88)
                    self.menu2_block(128.0, 208.0, z(self, 0x0020_c2d8), 1.0, 1.0);
                    let t = self.f_1afe78(a0, 3, c1);
                    self.ram.w32(a0 + 0x38, t);
                    self.menu2_block(128.0, 344.0, z(self, 0x0020_c2dc), 1.0, 1.0);
                    let t = self.f_1aff88(a0, 3, c1);
                    self.ram.w32(a0 + 0x40, t);
                    self.menu2_block(512.0, 208.0, z(self, 0x0020_c2d8), 1.0, 1.0);
                    let t = self.f_1afe78(a0, 3, c2);
                    self.ram.w32(a0 + 0x3c, t);
                    self.ram.w32(t + 0x34, self.ram.r32(t + 0x34) | 0x20);
                    self.menu2_block(512.0, 344.0, z(self, 0x0020_c2dc), 1.0, 1.0);
                    let t = self.f_1aff88(a0, 3, c2);
                    self.ram.w32(a0 + 0x44, t);
                }
                self.menu2_block(320.0, 344.0, z(self, 0x0020_c2e0), 1.0, 1.0);
                let s = set(self);
                let t = self.f_1ae69c(0x001f_7bb0, s, 0, 3, pos, scale, 0);
                self.ram.w32(a0 + 0x28, t);
                self.menu2_block(320.0, 224.0, z(self, 0x0020_c2e4), 2.5, 1.75);
                let s = set(self);
                let t = self.f_1ae69c(0x001f_7c30, s, 0, 4, pos, scale, 0);
                self.ram.w32(a0 + 0x34, t);
                self.ram.w32(t + 0x34, self.ram.r32(t + 0x34) | 0x20);
                self.ram.w32(a0, self.ram.r32(a0).wrapping_add(1));
                0
            }
            1 => {
                let e = self.ram.r32(a0 + 0x34);
                let x = self.ram.rf32(e + 0x50);
                if x < 960.0 {
                    self.ram.wf32(e + 0x50, x + 60.0);
                }
                self.f_1b0098();
                // (engine: the picture kept for the loading that follows, `title::versus_hold`)
                self.versus_shown = true;
                0
            }
            2 | 0xf0 | 0xf1 => {
                if state != 0xf1 {
                    if state == 2 {
                        self.ram.w32(a0, 0xf0);
                        // (engine: the PS2 loads the fight now, its display held on the VS screen's last picture)
                        self.versus_loading();
                    }
                    for k in 0..0xf {
                        let t = self.ram.r32(a0 + 0xc + 4 * k);
                        if t != 0 {
                            self.ram.w32(t, 0xf0);
                        }
                    }
                    self.ram.w32(a0, 0xf1);
                    let g = self.ram.r32(0x0020_dfcc);
                    self.ram.w32(g, 0xf0);
                    for t in std::mem::take(&mut self.vs_extra_sprites) {
                        if t != 0 {
                            self.ram.w32(t, 0xf0);
                        }
                    }
                }
                self.f_1254ac(a0);
                0
            }
            _ => 0,
        }
    }

    /// 0x1afd44: the versus screen's stage caption: the record 0x1f7b90's image / u / v (+4 / +8 / +0xc) by a2 (0..8:
    /// images 2 / 3 / 4 in two columns 0 / 0x140, rows 0 / 0x80) and a 0x1ae69c sprite of it from a0's set (+8) at
    /// priority a1 with the block 0x1f4070: the task.
    pub(crate) fn f_1afd44(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        let r = 0x001f_7b90;
        let v: Option<(u32, u32, u32)> = match a2 {
            0 => Some((2, 0, 0x80)),
            1 => Some((3, 0, 0)),
            2 => Some((3, 0, 0x80)),
            3 => Some((4, 0, 0)),
            4 => Some((2, 0x140, 0)),
            5 => Some((2, 0x140, 0x80)),
            6 => Some((3, 0x140, 0)),
            7 => Some((3, 0x140, 0x80)),
            8 => Some((4, 0x140, 0)),
            _ => None,
        };
        if let Some((img, u, w)) = v {
            self.ram.w32(r + 4, img);
            self.ram.w32(r + 8, u);
            self.ram.w32(r + 0xc, w);
        }
        let set = self.ram.r32(a0 + 8);
        self.f_1ae69c(r, set, 0, a1, 0x001f_4070, 0x001f_4080, 0)
    }

    /// 0x1afe78: a fighter's portrait on the versus screen: character a2 (1..14) picks its record (0x1f7c50..), a
    /// 0x1ae69c sprite from a0's set at priority a1 with the block 0x1f4070: the task, 0 for another character.
    pub(crate) fn f_1afe78(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        const RECS: [u32; 14] = [0x7c70, 0x7d30, 0x7cb0, 0x7d70, 0x7cd0, 0x7c90, 0x7d50, 0x7d90, 0x7db0, 0x7cf0, 0x7d10, 0x7c50, 0x7dd0, 0x7df0];
        let i = a2.wrapping_sub(1);
        if i >= 14 {
            return 0;
        }
        let set = self.ram.r32(a0 + 8);
        self.f_1ae69c(0x001f_0000 + RECS[i as usize], set, 0, a1, 0x001f_4070, 0x001f_4080, 0)
    }

    /// 0x1aff88: a fighter's name on the versus screen, as 0x1afe78 from the records 0x1f7e10...
    pub(crate) fn f_1aff88(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        const RECS: [u32; 14] = [0x7e30, 0x7ef0, 0x7e70, 0x7f50, 0x7e90, 0x7e50, 0x7f30, 0x7f70, 0x7f90, 0x7eb0, 0x7ed0, 0x7e10, 0x7fb0, 0x7fd0];
        let i = a2.wrapping_sub(1);
        if i >= 14 {
            return 0;
        }
        let set = self.ram.r32(a0 + 8);
        self.f_1ae69c(0x001f_0000 + RECS[i as usize], set, 0, a1, 0x001f_4070, 0x001f_4080, 0)
    }

    /// 0x1b0098: the versus screen's texts: by the mode 0x1f5294 the caption (0 / 3 "FIGHT %d", 2 / 5 "FIGHTING",
    /// "SPECIAL STAGE", "FINAL STAGE" or "STAGE %d" by the flow, 4 "PRACTICE", 6 "CPU BATTLE", 1 "DEMONSTRATION"
    /// smaller and lower; 7.. none) centred at y 0x4e, and "NOW LOADING..." at the bottom right (0x1ae8e0, font 1,
    /// colour 0x80808080), their widths by 0x1aeb30.
    pub(crate) fn f_1b0098(&mut self) {
        let buf = self.libc_frame_enter(0x40);
        let (mut f20, f21, mut f22) = (0.75f32, 0.75f32, 0.0f32);
        let colour = 0x8080_8080;
        let mode = self.ram.r16(0x001f_5294) as u32;
        let mut draw = true;
        match mode {
            0 | 3 => {
                let n = self.ram.r16(0x001f_52ba) as i16 as i32 + 1;
                self.f_1ebd30(buf, 0x0020_65e8, [n as u32, 0, 0, 0, 0, 0]);
            }
            2 | 5 => {
                if self.f_12be24(0) == 2 {
                    self.f_1ebd30(buf, 0x0020_65a8, [0; 6]);
                } else if self.f_12bd8c(0) != 0 {
                    self.f_1ebd30(buf, 0x0020_65b8, [0; 6]);
                } else if self.f_12bd3c() != 0 {
                    self.f_1ebd30(buf, 0x0020_65c8, [0; 6]);
                } else {
                    let n = self.ram.r16(0x001f_52ba) as i16 as i32 + 1;
                    self.f_1ebd30(buf, 0x0020_65d8, [n as u32, 0, 0, 0, 0, 0]);
                }
            }
            4 => {
                self.f_1ebd30(buf, 0x0020_65f8, [0; 6]);
            }
            6 => {
                for k in 0..11 {
                    self.ram.w8(buf + k, self.ram.r8(0x0020_6608 + k));
                }
            }
            1 => {
                for k in 0..14 {
                    self.ram.w8(buf + k, self.ram.r8(0x0020_6618 + k));
                }
                f20 = 0.5;
                f22 = 6.0;
            }
            7..=9 => draw = false,
            // the table's other entries: the buffer as it is
            _ => {}
        }
        if draw {
            let w = self.f_1aeb30(buf, 0);
            let half = (w * f20) * 0.5;
            let x = 320.0f64 - half as f64 + 12.0 - f22 as f64;
            self.f_1ae8e0(buf, x as f32 as i32 as u32, 0x4e, colour, 1, f20, f21);
            let f20 = 0.75f32;
            let w = self.f_1aeb30(0x0020_6628, 0);
            let x = 640.0f64 - (w * f20) as f64 - 32.0;
            self.f_1ae8e0(0x0020_6628, x as f32 as i32 as u32, 0x198, colour, 1, f20, f21);
        }
        self.libc_frame_leave(buf, 0x40);
    }

    /// A stack frame of `n` bytes (16-byte aligned) for the program's stack locals and alloca buffers, on the
    /// stack the ports share (its pointer at 0x01fffff0, 0: not used yet, the stack then starts at 0x01fff000).
    fn files_frame_enter(&mut self, n: u32) -> u32 {
        let mut sp = self.ram.r32(0x01ff_fff0);
        if sp == 0 {
            sp = 0x01ff_f000;
        }
        sp = (sp - n) & !0xf;
        self.ram.w32(0x01ff_fff0, sp);
        sp
    }

    /// The stack frame at `sp` of `n` bytes given back.
    fn files_frame_leave(&mut self, sp: u32, n: u32) {
        self.ram.w32(0x01ff_fff0, sp + n);
    }

    /// The disc layer's recovery after a failed command: the drive's standby (0x1d9608) issued until it is taken,
    /// a frame waited (0x11b5d4) between tries, then the command waited for (0x1d9818 non-blocking, a frame
    /// between polls).
    fn files_standby(&mut self) {
        while self.f_1d9608() == 0 {
            self.f_11b5d4(1);
        }
        while self.f_1d9818(1) != 0 {
            self.f_11b5d4(1);
        }
    }

    /// 0x11ba7c / 0x11bb90's loop: the disc name `name` searched into the record `rec` until the drive reports no
    /// error: the size in whole sectors (bytes), 0 when the search command fails.
    fn files_search_size(&mut self, rec: u32, name: u32) -> u32 {
        loop {
            if self.f_1d8790(rec, name) == 0 {
                self.f_1ebbd8(0x001f_c760);
                self.f_11b5d4(1);
                return 0;
            }
            let s0 = self.f_11b5c0(self.ram.r32(rec + 4));
            let e = self.f_1da180();
            if e == 0 {
                return s0 << 11;
            }
            self.f_1ebbd8(0x001f_c740);
            self.files_standby();
            self.f_1d9d80(0);
        }
    }

    /// The disc library's binds of its RPC clients (the loops at each bind): sceSifBindRpc (0x1d4a80) of the client
    /// `client` to the server `num` until it succeeds (a failure prints "Libcdvd bind err" `msg` when the debug
    /// level 0x1f9370 > 0, then a delay of 0x100000 turns), then until the IOP has answered (the client's server
    /// +0x24 not 0; a delay between tries). There is no IOP: one bind, and the waits for what only the IOP's replies
    /// bring (the server, a packet given back) are dropped, as the port's file system bind (0x1d53d8) does: the
    /// library goes on as bound. The delays are nothing for the engine.
    fn files_bind(&mut self, client: u32, num: u32, msg: u32) {
        if (self.f_1d4a80(client, num, 0) as i32) < 0 && self.ram.ri32(0x001f_9370) > 0 {
            self.f_1ebbd8(msg);
        }
    }

    /// 0x1d2120: the kernel call iWakeupThread (-0x34, from an interrupt handler): the thread a0 woken. No kernel
    /// and one thread: nothing, its id a0.
    pub(crate) fn f_1d2120(&mut self, a0: u32) -> u32 {
        a0
    }

    /// 0x1d3c90: the SIF command 1 handler (set a software register): the register +0x10 of the packet a0 set to
    /// its +0x14 in the table at the data a1's +0x1c.
    pub(crate) fn f_1d3c90(&mut self, a0: u32, a1: u32) {
        let t = self.ram.r32(a1 + 0x1c);
        let v = self.ram.r32(a0 + 0x14);
        self.ram.w32((self.ram.r32(a0 + 0x10) << 2).wrapping_add(t), v);
    }

    /// 0x1d3cb0: the SIF command 0 handler (change address): the IOP's buffer address (the packet a0's +0x10) kept
    /// at the data a1's +8.
    pub(crate) fn f_1d3cb0(&mut self, a0: u32, a1: u32) {
        self.ram.w32(a1 + 8, self.ram.r32(a0 + 0x10));
    }

    /// 0x1d41e0: isceSifSendCmd: as 0x1d41a0 from an interrupt handler (0x1d4068 mode 1): the DMA id, 0 when not
    /// queued.
    pub(crate) fn f_1d41e0(&mut self, a0: u32, a1: u32, a2: u32, a3: u32, a4: u32, a5: u32) -> u32 {
        self.f_1d4068(a0, 1, a1, a2, a3, a4, a5)
    }

    /// 0x1d4220: the SIF's DMA channel 5 interrupt handler (the IOP sent a command): the packet in the receive
    /// buffer (*0x213258; its first byte the size, 0: nothing, 0) cleared (size byte 0) and copied to the stack in
    /// quadwords, the receive chain restarted (0x1d25d0), the handler of its command (+8: with the top bit the
    /// system table *0x213264 of *0x213268 entries, else the user table *0x21326c of *0x213270) called with the
    /// packet and the handler's data (a call by address; counted as not ported when none is there); 0. (The DI /
    /// EI are dropped.)
    pub(crate) fn f_1d4220(&mut self) -> u32 {
        let s0 = 0x0021_3258u32;
        let a3 = self.ram.r32(s0);
        let size = self.ram.r8(a3) as u32;
        if size == 0 {
            return 0;
        }
        let n = (size + 0xf) >> 4;
        self.ram.w8(a3, 0);
        let sp = self.files_frame_enter(0x100);
        self.ram.copy(sp, a3, n * 16);
        self.f_1d25d0();
        let cmd = self.ram.r32(sp + 8);
        let e = if (cmd as i32) < 0 {
            let i = cmd & 0x7fff_ffff;
            if (i as i32) < self.ram.ri32(s0 + 0x10) {
                Some((i << 3).wrapping_add(self.ram.r32(s0 + 0xc)))
            } else {
                None
            }
        } else if (cmd as i32) < self.ram.ri32(s0 + 0x18) {
            Some((cmd << 3).wrapping_add(self.ram.r32(s0 + 0x14)))
        } else {
            None
        };
        if let Some(e) = e {
            let h = self.ram.r32(e);
            if h != 0 {
                let d = self.ram.r32(e + 4);
                if self.prog_call(h, [sp, d, 0, 0, 0, 0, 0, 0], [0.0; 8]).is_none() {
                    self.not_ported(h);
                }
            }
        }
        self.files_frame_leave(sp, 0x100);
        0
    }

    /// 0x1d46a0: the next receive buffer of the RPC data a0 (+0x14 the buffers of 0x40 bytes, +0x18 their count,
    /// +0x24 the turn, counted on): the buffer.
    pub(crate) fn f_1d46a0(&mut self, a0: u32) -> u32 {
        let n = self.ram.ri32(a0 + 0x18);
        let v = if n == 0 { 0 } else { self.ram.ri32(a0 + 0x24).wrapping_rem(n) };
        let b = self.ram.r32(a0 + 0x14);
        self.ram.wi32(a0 + 0x24, v.wrapping_add(1));
        b.wrapping_add((v as u32) << 6)
    }

    /// 0x1d4710: the RPC end command's handler (the IOP finished the request of the packet a0): for a call
    /// (0x8000000a) the client's end function (+0x1c, a call by address with its +0x20) called; for a bind
    /// (0x80000009) the client's server (+0x24) and buffers (+0x14 / +0x18) from the packet; then the client's
    /// semaphore (+8, when not negative) signalled (0x1d2210), its packet given back (0x1d4680) and cleared.
    pub(crate) fn f_1d4710(&mut self, a0: u32) {
        let v1 = self.ram.r32(a0 + 0x20);
        let mut s0 = self.ram.r32(a0 + 0x1c);
        if v1 == 0x8000_000a {
            let f = self.ram.r32(s0 + 0x1c);
            if f != 0 {
                let arg = self.ram.r32(s0 + 0x20);
                if self.prog_call(f, [arg, 0, 0, 0, 0, 0, 0, 0], [0.0; 8]).is_none() {
                    self.not_ported(f);
                }
                s0 = self.ram.r32(a0 + 0x1c);
            }
        } else if v1 == 0x8000_0009 {
            self.ram.w32(s0 + 0x24, self.ram.r32(a0 + 0x24));
            self.ram.w32(s0 + 0x14, self.ram.r32(a0 + 0x28));
            self.ram.w32(s0 + 0x18, self.ram.r32(a0 + 0x2c));
        }
        let sem = self.ram.r32(s0 + 8);
        if (sem as i32) >= 0 {
            self.f_1d2210(sem);
        }
        self.f_1d4680(self.ram.r32(s0));
        self.ram.w32(s0, 0);
    }

    /// 0x1d47c8: the RPC "get other data" command's handler: a receive buffer of the data a1 (0x1d46a0) answered
    /// with the packet a0's +0x14 / +0x1c and the command 0x8000000c, sent back as the end command 0x80000008 with
    /// the packet's transfer (+0x20 from, +0x24 to, +0x28 bytes) (0x1d41e0).
    pub(crate) fn f_1d47c8(&mut self, a0: u32, a1: u32) -> u32 {
        let v0 = self.f_1d46a0(a1);
        self.ram.w32(v0 + 0x14, self.ram.r32(a0 + 0x14));
        self.ram.w32(v0 + 0x1c, self.ram.r32(a0 + 0x1c));
        self.ram.w32(v0 + 0x20, 0x8000_000c);
        let (a3, t0, t1) = (self.ram.r32(a0 + 0x20), self.ram.r32(a0 + 0x24), self.ram.r32(a0 + 0x28));
        self.f_1d41e0(0x8000_0008, v0, 0x40, a3, t0, t1)
    }

    /// 0x1d4980: the RPC server a0 searched in the server queues of the data a1 (+0x28 the queues, linked by +0x14;
    /// each one's servers +8, linked by +0x38, the number at +0): the server, 0 when none.
    pub(crate) fn f_1d4980(&mut self, a0: u32, a1: u32) -> u32 {
        let mut q = self.ram.r32(a1 + 0x28);
        while q != 0 {
            let mut s = self.ram.r32(q + 8);
            while s != 0 {
                if self.ram.r32(s) == a0 {
                    return s;
                }
                s = self.ram.r32(s + 0x38);
            }
            q = self.ram.r32(q + 0x14);
        }
        0
    }

    /// 0x1d49d0: the RPC bind command's handler (the packet a0, the data a1): a receive buffer (0x1d46a0) answered
    /// with the client (+0x1c), the packet (+0x14), the command 0x80000009 and the server a0+0x20 asks for (0x1d4980:
    /// it, its +8 and +0x14 at +0x24 / +0x28 / +0x2c, all 0 when none), sent back as the end command 0x80000008
    /// (0x1d41e0).
    pub(crate) fn f_1d49d0(&mut self, a0: u32, a1: u32) -> u32 {
        let s2 = self.f_1d46a0(a1);
        self.ram.w32(s2 + 0x1c, self.ram.r32(a0 + 0x1c));
        self.ram.w32(s2 + 0x14, self.ram.r32(a0 + 0x14));
        self.ram.w32(s2 + 0x20, 0x8000_0009);
        let v = self.f_1d4980(self.ram.r32(a0 + 0x20), a1);
        if v != 0 {
            self.ram.w32(s2 + 0x24, v);
            self.ram.w32(s2 + 0x28, self.ram.r32(v + 8));
            self.ram.w32(s2 + 0x2c, self.ram.r32(v + 0x14));
        } else {
            self.ram.w32(s2 + 0x24, 0);
            self.ram.w32(s2 + 0x28, 0);
            self.ram.w32(s2 + 0x2c, 0);
        }
        self.f_1d41e0(0x8000_0008, s2, 0x40, 0, 0, 0)
    }

    /// 0x1d4bc0: the RPC call command's handler (the packet a0): its server (+0x34) queued at its queue's end
    /// (+0x40: +0xc first, +0x10 last, linked by +0x3c), the request copied into the server (+0x20 the packet,
    /// +0x1c the client, +0x24 the function, +0xc the size, +0x28 / +0x2c / +0x30 the receive buffer, size and
    /// mode, +0x34 the reply address); the queue's thread (+0, when not negative and not busy +4) woken (0x1d6fb0).
    pub(crate) fn f_1d4bc0(&mut self, a0: u32) {
        let a1 = self.ram.r32(a0 + 0x34);
        let a2 = self.ram.r32(a1 + 0x40);
        if self.ram.r32(a2 + 0xc) != 0 {
            let last = self.ram.r32(a2 + 0x10);
            self.ram.w32(last + 0x3c, a1);
        } else {
            self.ram.w32(a2 + 0xc, a1);
        }
        self.ram.w32(a2 + 0x10, a1);
        self.ram.w32(a1 + 0x20, self.ram.r32(a0 + 0x14));
        self.ram.w32(a1 + 0x1c, self.ram.r32(a0 + 0x1c));
        self.ram.w32(a1 + 0x24, self.ram.r32(a0 + 0x20));
        self.ram.w32(a1 + 0xc, self.ram.r32(a0 + 0x24));
        self.ram.w32(a1 + 0x28, self.ram.r32(a0 + 0x28));
        self.ram.w32(a1 + 0x2c, self.ram.r32(a0 + 0x2c));
        self.ram.w32(a1 + 0x30, self.ram.r32(a0 + 0x30));
        self.ram.w32(a1 + 0x34, self.ram.r32(a0 + 0x10));
        let t = self.ram.r32(a2);
        if (t as i32) >= 0 && self.ram.r32(a2 + 4) == 0 {
            self.f_1d6fb0(t);
        }
    }

    /// 0x1d53d0: the file system's end function for requests not waited for: nothing.
    pub(crate) fn f_1d53d0(&mut self, a0: u32) {
        let _ = a0;
    }

    /// 0x1d59c8: the file system's read end function: the unaligned head and tail of the read (the record *a0,
    /// read uncached: +0 / +4 their lengths, +8 / +0xc where they go, +0x10 / +0x50 the bytes) copied into the
    /// caller's buffer.
    pub(crate) fn f_1d59c8(&mut self, a0: u32) {
        let r = self.ram.r32(a0) | 0x2000_0000;
        self.files_copy_ends(r);
    }

    /// The read end functions' copy (0x1d59c8, 0x1d8380): the head (+0 bytes from +0x10 to *+8) and the tail (+4
    /// bytes from +0x50 to *+0xc) of the alignment record `r`, the counts reread each byte.
    fn files_copy_ends(&mut self, r: u32) {
        if self.ram.ri32(r) > 0 {
            let d = self.ram.r32(r + 8);
            let mut i = 0i32;
            while i < self.ram.ri32(r) {
                let b = self.ram.r8(r + 0x10 + i as u32);
                self.ram.w8(d.wrapping_add(i as u32), b);
                i += 1;
            }
        }
        if self.ram.ri32(r + 4) > 0 {
            let d = self.ram.r32(r + 0xc);
            let mut i = 0i32;
            while i < self.ram.ri32(r + 4) {
                let b = self.ram.r8(r + 0x50 + i as u32);
                self.ram.w8(d.wrapping_add(i as u32), b);
                i += 1;
            }
        }
    }

    /// 0x1d6fb0: a thread woken from an interrupt handler: another thread than the current one (iGetThreadId, the
    /// kernel call -0x2f: the main thread 1, no kernel) by iWakeupThread (0x1d2120); the current one (an id below
    /// 0x100, with the wake-up queue on, 0x1f932c) queued in the ring 0x216378 (+4 the counter, 0x200 entries of 2
    /// bytes at +8: 0, the id) and its semaphore *0x216370 signalled (0x1d2210): the id; else -1.
    pub(crate) fn f_1d6fb0(&mut self, a0: u32) -> u32 {
        let s0 = 1u32;
        if s0 != a0 {
            return self.f_1d2120(a0);
        }
        if self.ram.r32(0x001f_932c) == 0 {
            return u32::MAX;
        }
        let v1 = 0x0021_6378u32;
        let sem = self.ram.r32(0x0021_6370);
        let i = self.ram.r32(v1 + 4) & 0x1ff;
        self.ram.w32(v1 + 4, i + 1);
        let e = v1 + i * 2;
        self.ram.w8(e + 8, 0);
        self.ram.w8(e + 9, s0 as u8);
        self.f_1d2210(sem);
        s0
    }

    /// 0x1d8080: the disc library's delay alarm's handler: the semaphore a2 signalled (0x1d2210).
    pub(crate) fn f_1d8080(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        let _ = (a0, a1);
        self.f_1d2210(a2)
    }

    /// 0x1d8130: the end function of the disc's N commands (the IOP finished; a0 the result word): the result kept
    /// (0x1f93c0, copied to 0x1f93c4); while initialising (0x1f9390) the power-off answer (0xb) only clears the
    /// flags; else the N-command semaphore signalled (0x1d2210), the callback's semaphore signalled when a callback
    /// thread and function exist (0x1f937c, 0x1f93bc), otherwise 0x1f938c (running) cleared; 0x1f93c0 0.
    pub(crate) fn f_1d8130(&mut self, a0: u32) {
        self.ram.w32(0x001f_93c0, self.ram.r32(a0));
        self.ram.w32(0x001f_93c4, self.ram.r32(0x001f_93c0));
        if self.ram.r32(0x001f_9390) != 0 && self.ram.r32(0x001f_93c0) == 0xb {
            self.ram.w32(0x001f_93c0, 0);
            self.ram.w32(0x001f_938c, 0);
            return;
        }
        self.f_1d2210(self.ram.r32(0x001f_9380));
        if self.ram.r32(0x001f_937c) != 0 && self.ram.r32(0x001f_93bc) != 0 {
            self.f_1d2210(self.ram.r32(0x001f_9388));
        } else {
            self.ram.w32(0x001f_938c, 0);
        }
        self.ram.w32(0x001f_93c0, 0);
    }

    /// 0x1d8380: the end function of the disc's read: the alignment record a0 (read uncached) copied into the
    /// buffer as 0x1d59c8 does, then 0x1d8130 with the result word 0x1f93c0.
    pub(crate) fn f_1d8380(&mut self, a0: u32) {
        self.files_copy_ends(a0 | 0x2000_0000);
        self.f_1d8130(0x001f_93c0);
    }

    /// 0x11eb58's end (0x11efd0): the pad record's actuators, timers, buttons, sticks and pressures cleared.
    fn snd_pad_clear(&mut self, s0: u32) {
        self.ram.w8(s0 + 0x1c, 0);
        self.ram.w16(s0 + 0x34, 0);
        self.ram.w8(s0 + 0x1d, 0);
        self.ram.w16(s0 + 0x36, 0);
        for o in [0xa, 0x1a, 0x18, 0x16, 0x14] {
            self.ram.w16(s0 + o, 0);
        }
        for k in 0..0xcu32 {
            self.ram.w8(s0 + 0x28 + k, 0);
        }
    }

    /// A stack frame of `n` bytes (a multiple of 16) on the stack buffers `b13b` keeps (the word at 0x1fffff0, the
    /// top 0x1fff000), zeroed: its address.
    fn snd_frame_enter(&mut self, n: u32) -> u32 {
        let mut sp = self.ram.r32(0x01ff_fff0);
        if sp == 0 {
            sp = 0x01ff_f000;
        }
        sp = (sp - n) & !0xf;
        self.ram.w32(0x01ff_fff0, sp);
        self.ram.fill(sp, 0, n as usize);
        sp
    }

    /// The stack frame at `sp` of `n` bytes given back.
    fn snd_frame_leave(&mut self, sp: u32, n: u32) {
        self.ram.w32(0x01ff_fff0, sp + n);
    }

    /// The `k`th stack argument of a call (the caller's frame on top of the stack buffers, as the program's 9th
    /// and later arguments at the caller's sp).
    fn snd_stack_arg(&self, k: u32) -> u32 {
        let sp = self.ram.r32(0x01ff_fff0);
        self.ram.r32(sp + 4 * k)
    }

    /// 0x1c9ecc's end (0x1ca2e0): the decoder a0 flushed (0x1cc51c) and waited for (0x1cc5f4 or its state 3),
    /// turning the thread queue (0x1ca370) meanwhile; the picture stopped (0x1cde9c) and the sound (0x1caba0 when
    /// the movie has it): 1.
    fn snd_movie_finish(&mut self, s1: u32) -> u32 {
        while self.f_1cc51c(s1) == 0 {
            self.f_1ca370();
        }
        while self.f_1cc5f4(s1) == 0 && self.f_1cc47c(s1) != 3 {
            self.f_1ca370();
        }
        self.f_1cde9c();
        if self.ram.r32(0x0020_de08) != 0 {
            self.f_1caba0(0x001f_9188);
        }
        1
    }

    /// The pad library's slot record of port `port`, slot `slot` (0x217e90, 0x70 per port, 0x1c per slot: +0 the
    /// IOP's data buffer, +4 the command block, +8 the IOP's command buffer, +0xc the transfer id, +0x10 open).
    fn sndb_pad(port: u32, slot: u32) -> u32 {
        0x0021_7e90u32.wrapping_add(slot.wrapping_mul(0x1c)).wrapping_add(port.wrapping_mul(0x70))
    }

    /// A stack frame of `n` bytes (16-byte aligned) on the stack buffers (the shared stack word 0x01fffff0, the
    /// stack from 0x01fff000 down, as `b13b` does): its address.
    fn sndb_frame_enter(&mut self, n: u32) -> u32 {
        let mut sp = self.ram.r32(0x01ff_fff0);
        if sp == 0 {
            sp = 0x01ff_f000;
        }
        sp = (sp - n) & !0xf;
        self.ram.w32(0x01ff_fff0, sp);
        sp
    }

    /// The stack frame at `sp` of `n` bytes given back.
    fn sndb_frame_leave(&mut self, sp: u32, n: u32) {
        self.ram.w32(0x01ff_fff0, sp + n);
    }

    /// 0x1dc428's call of a packet's callback `f` (decoder `mp`, the reader at `bs`, the frame at `sp`, the
    /// callback's data `d`): the packet record at sp + 0x80 (+0 6, +4 / +8 the ring addresses of the packet's
    /// header and data (0x1e3b38), +0xc the data size, +0x10 the PTS, +0x18 the DTS) and the call; its result.
    fn sndb_packet(&mut self, mp: u32, bs: u32, sp: u32, f: u32, d: u32) -> u32 {
        let s2 = sp + 0x30;
        self.ram.w32(sp + 0x80, 6);
        let h = self.f_1e3b38(bs, self.ram.r32(s2 + 0x40));
        self.ram.w32(sp + 0x84, h);
        let p = self.f_1e3b38(bs, self.ram.r32(s2 + 0x38));
        self.ram.w64(sp + 0x90, self.ram.r64(s2 + 0x28));
        self.ram.w32(sp + 0x88, p);
        self.ram.w32(sp + 0x8c, self.ram.r32(s2 + 0x3c));
        self.ram.w64(sp + 0x98, self.ram.r64(s2 + 0x30));
        self.sndb_call(f, mp, sp + 0x80, d)
    }

    /// A call through the function pointer `f` with a0..a2 (the program's `jalr`): its result, 0 (counted as not
    /// ported) when `f` is no ported function.
    fn sndb_call(&mut self, f: u32, a0: u32, a1: u32, a2: u32) -> u32 {
        match self.prog_call(f, [a0, a1, a2, 0, 0, 0, 0, 0], [0.0; 8]) {
            Some(v) => v,
            None => {
                self.not_ported(f);
                0
            }
        }
    }

    /// A PES time stamp read from the bit reader `bs` (0x1dc9f0's PTS / DTS): 4 bits, then 3 + 15 + 15 bits each
    /// followed by a marker bit; the 33-bit value (the top bit as bit 32).
    fn sndb_ts(&mut self, bs: u32) -> u64 {
        self.f_1e3a48(bs, 4);
        let s0 = self.f_1e3a48(bs, 3);
        self.f_1e3a98(bs);
        let s1 = self.f_1e3a48(bs, 0xf);
        self.f_1e3a98(bs);
        let s2 = self.f_1e3a48(bs, 0xf);
        self.f_1e3a98(bs);
        let lo = (s0 << 30) | (s1 << 15) | s2;
        (((s0 >> 2) & 1) as u64) << 32 | lo as u64
    }

    /// 0x1e3f20: the IPU reset and its tables loaded: the IPU_TO DMA stopped, the IPU reset (IPU_CTRL 0x40000000),
    /// then the IPU commands SETIQ / SETVQ / SETTH and the quantiser and VLC tables (0x1f9ee0, 0x1f9f30) written
    /// into the IPU's input FIFO, each command waited for. Hardware only: no IPU in the engine, nothing in RAM
    /// changes, so it does nothing.
    pub(crate) fn f_1e3f20(&mut self) {}

    /// 0x1dd5e0: an arena's mark (+0xc) set to its current position (+8); that position.
    pub(crate) fn f_1dd5e0(&mut self, a0: u32) -> u32 {
        let v = self.ram.r32(a0 + 8);
        self.ram.w32(a0 + 0xc, v);
        v
    }

    /// 0x1de710: the decoder's default "save the IPU state" callback (sceMpegCreate's +0x1c): the IPU's DMA and
    /// register state saved into the decoder a0's record +0x4c (0x1e3b68).
    pub(crate) fn f_1de710(&mut self, a0: u32) {
        let r = self.ram.r32(a0 + 0x40);
        self.f_1e3b68(r + 0x4c);
    }

    /// 0x1e3b68: the IPU's state saved into a0: the IPU_TO channel stopped (with the DMA controller held) and its
    /// MADR / TADR / QWC / CHCR into +0 / +4 / +8 / +0xc, the IPU waited for, the IPU_FROM channel stopped and its
    /// MADR / QWC / CHCR into +0x10 / +0x14 / +0x18, IPU_BP into +0x1c and IPU_CTRL into +0x20. Hardware: there is
    /// no IPU or DMA controller in the engine, so the registers read as idle (all zero) and those zeros are saved.
    pub(crate) fn f_1e3b68(&mut self, a0: u32) {
        for k in 0..9 {
            self.ram.w32(a0 + 4 * k, 0);
        }
    }

    /// 0x1de720: the decoder's default "restore the IPU state" callback (sceMpegCreate's +0x24): the IPU's state
    /// restored from the decoder a0's record +0x4c (0x1e3ce8).
    pub(crate) fn f_1de720(&mut self, a0: u32) {
        let r = self.ram.r32(a0 + 0x40);
        self.f_1e3ce8(r + 0x4c);
    }

    /// 0x1e3ce8: the IPU's state saved at a0 (0x1e3b68's record) written back: the IPU_FROM / IPU_TO channels'
    /// MADR / QWC / CHCR restarted, the IPU reset and its bit pointer restored (IPU_CMD BCLR with +0x1c's low 7
    /// bits), each waited for. Hardware only (nothing in RAM changes): no IPU or DMA controller in the engine.
    pub(crate) fn f_1e3ce8(&mut self, a0: u32) {
        let _ = a0;
    }

    /// 0x1ddb38: 0x1f9db0 cleared and the IPU's MPEG-1 bit set (0x1e0498 with 1).
    pub(crate) fn f_1ddb38(&mut self) {
        self.ram.w32(0x001f_9db0, 0);
        self.f_1e0498(1);
    }

    /// The VU0 blend the motion code inlines: a0 = the vector at a1 x t + the one at a2 x (1 - t) (VMULAx,
    /// VMADDx), both read before a0 is written.
    fn motion_lerp(&mut self, a0: u32, a1: u32, a2: u32, t: f32) {
        let (a, b) = (self.ram.rv4(a1), self.ram.rv4(a2));
        let u = 1.0 - t;
        self.ram.wv4(a0, std::array::from_fn(|k| a[k] * t + b[k] * u));
    }

    /// The motion code's stack buffers (the program keeps them on its stack and passes their addresses): `n` bytes
    /// (a multiple of 16) on the port's stack of buffers (pointer at 0x01ff_fff0, top 0x01ff_f000), as `b13b`.
    fn motion_frame_enter(&mut self, n: u32) -> u32 {
        let mut sp = self.ram.r32(0x01ff_fff0);
        if sp == 0 {
            sp = 0x01ff_f000;
        }
        let a = sp.wrapping_sub(n) & !0xf;
        self.ram.w32(0x01ff_fff0, a);
        a
    }

    /// The buffer of `n` bytes at `a` given back.
    fn motion_frame_leave(&mut self, a: u32, n: u32) {
        self.ram.w32(0x01ff_fff0, a + n);
    }

    /// The DMA / GIF tag head of 0x17b808 and 0x17b8c0's packets (the GIF tag copied from `tag`).
    fn motion_alpha_packet(&mut self, a0: u32, tag: u32) {
        self.ram.w32(a0, 0x1000_0002);
        self.ram.w32(a0 + 4, 0);
        self.ram.w32(a0 + 8, 0x1100_0000);
        self.ram.w32(a0 + 0xc, 0x5000_0002);
        self.ram.copy(a0 + 0x10, tag, 0x10);
        self.ram.w64(a0 + 0x28, 0x42);
    }

    /// 0x179298: the linear interpolator a channel's +0x20 names (0x177d3c binds it; the sampler 0x179400 calls it):
    /// a0 = the track a1's value at the time f12 between its keys a2 and a2 + 1 (times at +0x10, 16-byte values at
    /// +0x14): the next key's value when the keys are no more than 0x20c1c4 apart, else the blend of the two.
    pub(crate) fn f_179298(&mut self, a0: u32, a1: u32, a2: u32, f12: f32) {
        let key = self.ram.r32(a1 + 0x14).wrapping_add(a2 << 4);
        let tk = self.ram.r32(a1 + 0x10).wrapping_add(a2 << 2);
        let dt = self.ram.rf32(tk + 4) - self.ram.rf32(tk);
        if dt <= self.ram.rf32(0x0020_c1c4) {
            self.ram.copy(a0, key + 0x10, 0x10);
            return;
        }
        let t = (f12 - self.ram.rf32(tk)) / dt;
        self.motion_lerp(a0, key + 0x10, key, t);
    }

    /// 0x179320: the cubic interpolator a channel's +0x20 names: a0 = the track a1's value at the time f12 in key
    /// a2 (0x50-byte keys at +0x14: +0x10.. +0x40 the coefficients, +0x50 the next key's value, taken when the keys
    /// are no more than 0x20c1c8 apart): ((c0 t + c1) t + c2) t + c3, t the fraction of the key's time.
    pub(crate) fn f_179320(&mut self, a0: u32, a1: u32, a2: u32, f12: f32) {
        let key = self.ram.r32(a1 + 0x14).wrapping_add(a2.wrapping_mul(0x50));
        let tk = self.ram.r32(a1 + 0x10).wrapping_add(a2 << 2);
        let dt = self.ram.rf32(tk + 4) - self.ram.rf32(tk);
        if dt <= self.ram.rf32(0x0020_c1c8) {
            self.ram.copy(a0, key + 0x50, 0x10);
            return;
        }
        let t = (f12 - self.ram.rf32(tk)) / dt;
        let v = self.ram.rv4(key + 0x10).map(|c| c * t);
        self.ram.wv4(a0, v);
        for o in [0x20u32, 0x30] {
            let (a, b) = (self.ram.rv4(a0), self.ram.rv4(key + o));
            self.ram.wv4(a0, std::array::from_fn(|k| a[k] + b[k]));
            let v = self.ram.rv4(a0).map(|c| c * t);
            self.ram.wv4(a0, v);
        }
        let (a, b) = (self.ram.rv4(a0), self.ram.rv4(key + 0x40));
        self.ram.wv4(a0, std::array::from_fn(|k| a[k] + b[k]));
    }

    /// The relocation loop of 0x100900 / 0x1083f0: the primitives at `prims` (count at `part` + 2), each kind's
    /// element stride and offset words from `layout`, the delta read from `delta`; an unknown kind prints `err`.
    fn tex_prims_relocate(&mut self, prims: u32, part: u32, delta: u32, layout: impl Fn(u8) -> Option<(u32, &'static [u32])>, err: u32) {
        if self.ram.r16(part + 2) == 0 {
            return;
        }
        let mut p = prims;
        let mut i = 0i32;
        loop {
            let kind = self.ram.r8(p);
            let n = self.ram.r8(p + 1) as i32;
            p = p.wrapping_add(0x10);
            match layout(kind) {
                Some((stride, words)) => {
                    let d = self.ram.r32(delta);
                    for _ in 0..n {
                        for &o in words {
                            self.ram.w32(p + o, self.ram.r32(p + o).wrapping_add(d));
                        }
                        p = p.wrapping_add(stride);
                    }
                }
                None => self.f_1ebbd8(err),
            }
            i += 1;
            if i >= self.ram.r16(part + 2) as i32 {
                break;
            }
        }
    }

    /// A TTM model's offsets (words 2, 4, 6, 8, 10) made addresses, the vertex block (word 4) kept at `keep`: the
    /// parts' address.
    fn tex_model_offsets(&mut self, m: u32, keep: u32) -> u32 {
        let mut parts = 0;
        for w in [8, 0x10, 0x18, 0x20, 0x28] {
            let v = m.wrapping_add(self.ram.r32(m + w));
            self.ram.w32(m + w, v);
            match w {
                8 => parts = v,
                0x10 => self.ram.w32(keep, v),
                _ => {}
            }
        }
        parts
    }

    /// The parts' packets of 0x103bc4 / 0x103ccc: the header at `buf`, the parts from `at`.
    fn tex_model_packet(&mut self, m: u32, buf: u32, at: u32) -> u32 {
        self.ram.w32(buf, 0x1000_000f);
        self.ram.w32(buf + 4, 0);
        self.ram.w32(buf + 8, 0x1100_0000);
        self.ram.w32(buf + 0xc, 0x6c0d_0000);
        let mut p = at;
        let alt = self.ram.r32(m + 0x1c) != 0;
        let mut i = 0u32;
        while i < self.ram.r32(m + 0xc) {
            let part = (i << 7).wrapping_add(self.ram.r32(m + 8));
            self.ram.w32(part + 0xc, p);
            p = if alt { self.f_10a9bc(p, part, part) } else { self.f_103978(p, part) };
            self.ram.w32(part + 8, p.wrapping_sub(self.ram.r32(part + 0xc)) >> 4);
            i += 1;
        }
        p
    }

    /// The packet cursor `p` padded with zero words to a quadword.
    fn tex_pkt_pad(&mut self, mut p: u32) -> u32 {
        while p & 0xc != 0 {
            self.ram.w32(p, 0);
            p += 4;
        }
        p
    }

    /// The packet state `s`'s cursor padded and its open DMA tag closed (its QWC counted, a VIF DIRECT of that
    /// count in its upper word when that is empty).
    fn tex_pkt_close(&mut self, s: u32) {
        let p = self.tex_pkt_pad(self.ram.r32(s));
        let t = self.ram.r32(s + 8);
        if t != 0 {
            let n = ((p.wrapping_sub(t) as i32 >> 4) - 1) as u32;
            self.ram.w32(t, self.ram.r32(t).wrapping_add(n));
            if self.ram.r32(t + 0xc) == 0 {
                self.ram.w32(t + 0xc, n | 0x5000_0000);
            }
        }
        self.ram.w32(s, p);
    }

    /// A DMA tag `tag` (its second doubleword `vif`) opened at the packet state `s`'s cursor.
    fn tex_pkt_tag(&mut self, s: u32, tag: u64, vif: u64) {
        let p = self.ram.r32(s);
        self.ram.w32(s + 8, p);
        self.ram.w64(p, tag);
        self.ram.w64(p + 8, vif);
        self.ram.w32(s, p + 0x10);
    }

    /// The .ti `ti`'s image entry `i` and its CLUT entry (0 when its CLUT index is out of range).
    fn tex_ti_image(&self, ti: u32, i: i32) -> (u32, u32) {
        let cluts = self.ram.ri16(ti + 4) as i32;
        let e = ti.wrapping_add((cluts << 4) as u32).wrapping_add((i << 4) as u32).wrapping_add(0x10);
        let c = self.ram.ri16(e + 0xc) as i32;
        let clut = if c >= 0 && c < cluts { ti.wrapping_add((c << 4) as u32).wrapping_add(0x10) } else { 0 };
        (e, clut)
    }

    /// 0x1112f0's glyph drawn: the texture rectangle (0, 0, `s5` x `s4`), the glyph texture entry at 0x1f4e24 (the
    /// slot's GS place, 4-bit, its CLUT entry 0x1f4e48 at the font's place), the colour, then 0x1156c0 at the text
    /// cursor, `s3` x `s7` in size.
    fn tex_glyph_draw(&mut self, s3: i32, s4: i32, s5: i32, s7: i32) {
        self.ram.w32(0x001f_4df8, 0);
        self.ram.w32(0x001f_4dfc, 0);
        self.ram.w32(0x001f_4e00, s5 as u32);
        self.ram.w32(0x001f_4e04, s4 as u32);
        self.ram.w32(0x001f_4e1c, 0x001f_4e24);
        self.ram.w16(0x001f_4e40, self.ram.r16(0x001f_3f4c).wrapping_add(4));
        let bw = self.f_10eb50(0, s5 as u32);
        self.ram.w16(0x001f_4e44, bw as u16);
        let lw = self.f_10e840(s5 as u32);
        self.ram.w8(0x001f_4e46, lw as u8);
        let lh = self.f_10e840(s4 as u32);
        self.ram.w8(0x001f_4e47, lh as u8);
        self.ram.w16(0x001f_4e42, 0x14);
        self.ram.w32(0x001f_4e24, 0x001f_4e48);
        self.ram.w16(0x001f_4e4e, self.ram.r16(0x001f_3f4c));
        self.ram.w16(0x001f_4e50, 0);
        let colour = self.ram.r32(0x001f_3f38);
        if colour < 0x10 {
            let v = match colour {
                1 => 0x8000_0080,
                2 => 0x8000_8000,
                3 => 0x8000_8080,
                4 => 0x8080_0000,
                5 => 0x8080_0080,
                _ => 0x8080_8080,
            };
            self.ram.w32(0x001f_3f54, v);
        }
        let z = (self.ram.r32(0x001f_3f50) as u64) << 32;
        let x = (self.ram.ri16(0x001f_4c0c) as i32).wrapping_add(self.ram.ri16(0x001f_4c14) as i32);
        let y = (self.ram.ri16(0x001f_4c0e) as i32).wrapping_add(self.ram.ri16(0x001f_4c16) as i32);
        let pos = ((y as i64) << 32) as u64 | x as u32 as u64;
        let size = ((s7 as i64) << 32) as u64 | s3 as u32 as u64;
        let n = self.draws.len();
        self.f_1156c0(z, pos, size, self.ram.r32(0x001f_3f54));
        // the engine has no GS memory: the glyph's texture is the slot 0x111134 just filled (the one before the
        // current, 32 x 32 4-bit) with the font's CLUT the entry picks (16 colours of 0x40 bytes in *0x20c424, by
        // the entry's CSA 0x1f4e50), kept as a one-image .ti the renderers decode like the others
        if self.draws.len() > n {
            let tex = self.tex_glyph_image();
            if let Some(d) = self.draws.last_mut() {
                d.tex = tex;
            }
        }
    }

    /// The glyph slot last filled and its CLUT as a .ti of one 4-bit 32 x 32 image, kept in `ti_copies` under a
    /// key above the RAM's addresses made from its bytes (the same glyph in the same colours is one texture).
    fn tex_glyph_image(&mut self) -> Option<super::super::draw::TexRef> {
        let count = self.ram.r32(0x001f_3f34).max(1);
        let k = self.ram.r32(0x001f_3f30);
        let slot = if k == 0 { count - 1 } else { k - 1 };
        let pixels = self.ram.slice((slot << 9).wrapping_add(self.ram.r32(0x0020_c430)), 0x200).to_vec();
        let csa = (self.ram.r16(0x001f_4e50) & 0xf) as u32;
        let clut = self.ram.slice(self.ram.r32(0x0020_c424).wrapping_add(csa * 0x40), 0x40).to_vec();
        let mut ti = Vec::with_capacity(0x30 + 0x40 + 0x200);
        for w in [0x10u32, 1 | (1 << 16), 0x30, 0] {
            ti.extend_from_slice(&w.to_le_bytes());
        }
        // the CLUT entry: its data at 0; the image entry: 32 x 32, format 0, its data at 0x40, CLUT 0
        ti.extend_from_slice(&[0; 8]);
        ti.extend_from_slice(&0u32.to_le_bytes());
        ti.extend_from_slice(&[0; 4]);
        for h in [0u16, 32, 32, 0] {
            ti.extend_from_slice(&h.to_le_bytes());
        }
        ti.extend_from_slice(&0x40u32.to_le_bytes());
        ti.extend_from_slice(&[0, 0, 0, 0]);
        ti.extend_from_slice(&clut);
        ti.extend_from_slice(&pixels);
        let mut h: u32 = 0x811c_9dc5;
        for &b in &ti {
            h = (h ^ b as u32).wrapping_mul(0x0100_0193);
        }
        let table = 0x8000_0000 | (h & 0x7fff_fff0);
        self.ti_copies.entry(table).or_insert(ti);
        Some(super::super::draw::TexRef { table, image: 0 })
    }

    /// A GS register written (the machine's mirror, with the engine's ALPHA / TEST state for ALPHA_n / TEST_n).
    fn tex_gs_set(&mut self, reg: usize, v: u64) {
        self.gs_regs[reg] = v;
        match reg {
            0x42 | 0x43 => self.gs_alpha = v,
            0x47 | 0x48 => self.gs_test = v,
            _ => {}
        }
    }

    /// The engine's copy of the .ti file at `ti` (its heap block's bytes) kept by the texture table `table` it
    /// made: what the engine decodes the images from (the program uploads them to the GS's memory instead). A
    /// table address used again for other bytes makes the drawn textures be decoded anew.
    fn tex_keep_ti(&mut self, table: u32, ti: u32) {
        let n = self.f_123d74(0x001f_4e78, ti).min(0x0100_0000) as usize;
        let bytes = self.ram.slice(ti, n).to_vec();
        if self.ti_copies.get(&table).is_some_and(|b| *b != bytes) {
            self.textures_generation = self.textures_generation.wrapping_add(1);
        }
        self.ti_copies.insert(table, bytes);
    }

    /// A stack frame of `n` bytes (16-byte aligned) for locals the program passes by address: its address (the
    /// stack buffers' pointer at 0x1fffff0, from 0x1fff000 down, as `b13b`'s).
    fn tex_frame_enter(&mut self, n: u32) -> u32 {
        let mut sp = self.ram.r32(0x01ff_fff0);
        if sp == 0 {
            sp = 0x01ff_f000;
        }
        sp = (sp - n) & !0xf;
        self.ram.w32(0x01ff_fff0, sp);
        sp
    }

    /// The stack frame at `sp` (`n` bytes) given back.
    fn tex_frame_leave(&mut self, sp: u32, n: u32) {
        self.ram.w32(0x01ff_fff0, sp + n);
    }

    /// A texture set record taken from the record pool (its free list's head at *0x20f27c): the record's address
    /// (after its link word), 0 when none is left.
    fn tex_record_take(&mut self) -> u32 {
        let pool = self.ram.r32(0x0020_f27c);
        let a = self.ram.r32(pool);
        if a == 0 {
            0
        } else {
            self.ram.w32(pool, self.ram.r32(a));
            a + 4
        }
    }

    /// The part header the generated models (0x173270, 0x1738d0, 0x174030) write for their one part at `part`:
    /// [u16 0, u16 `prims` count, primitives' offset (0x80 past the header's parts offset), 0, 0] then the identity
    /// matrix (VU0's rows from vf0).
    fn tex_part_header(&mut self, m: u32, part: u32, prims: u32) {
        self.ram.w32(part + 4, (1u32 << 7).wrapping_add(self.ram.r32(m + 8)));
        self.ram.w16(part + 2, prims as u16);
        self.ram.w32(part + 8, 0);
        self.ram.w32(part + 0xc, 0);
        self.ram.w16(part, 0);
        self.ram.wv4(part + 0x40, [0.0, 0.0, 0.0, 1.0]);
        self.ram.wv4(part + 0x30, [0.0, 0.0, 1.0, 0.0]);
        self.ram.wv4(part + 0x20, [0.0, 1.0, 0.0, 0.0]);
        self.ram.wv4(part + 0x10, [1.0, 0.0, 0.0, 0.0]);
    }

    /// 0x1745f4: a sphere's vertex (0x17446c's vertex function): longitude a0 / a2 x 180 degrees, latitude a1 / a2
    /// x 90 degrees (the degrees' factor at 0x20c168 to the game's angle), the sizes a3: (x cos lat cos lon, -y sin
    /// lat, -z cos lat sin lon, 1) into a4.
    pub(crate) fn f_1745f4(&mut self, a0: u32, a1: u32, a2: u32, a3: u32, a4: u32) {
        let d = a2 as i32 as f32;
        let (u, v) = (a0 as i32 as f32 / d, a1 as i32 as f32 / d);
        let k = self.ram.rf32(0x0020_c168);
        let lon = ((u * 180.0 * k) as i32).wrapping_add(2) >> 2;
        let lat = ((v * 90.0 * k) as i32).wrapping_add(2) >> 2;
        let cos_lat = self.tex_sine(lat.wrapping_add(0x1000));
        let x = self.ram.rf32(a3) * cos_lat * self.tex_sine(lon.wrapping_add(0x1000));
        self.ram.wf32(a4, x);
        let y = -self.ram.rf32(a3 + 4) * self.tex_sine(lat);
        self.ram.wf32(a4 + 4, y);
        let z = -self.ram.rf32(a3 + 8) * cos_lat * self.tex_sine(lon);
        self.ram.wf32(a4 + 8, z);
        self.ram.wf32(a4 + 0xc, 1.0);
    }

    /// The sine table's (pointer at 0x20c4d4, 0x4000 entries a turn) entry `i` (wrapped).
    fn tex_sine(&self, i: i32) -> f32 {
        let t = self.ram.r32(0x0020_c4d4);
        self.ram.rf32(t.wrapping_add(((i as u32) & 0x3fff) << 2))
    }

    /// 0x17470c: a cylinder's vertex (0x17446c's vertex function): angle a0 / a2 x 180 degrees (factor at
    /// 0x20c16c), height a1 / a2, the sizes a3: (x cos, -y h, -z sin, 1) into a4.
    pub(crate) fn f_17470c(&mut self, a0: u32, a1: u32, a2: u32, a3: u32, a4: u32) {
        let d = a2 as i32 as f32;
        let (u, h) = (a0 as i32 as f32 / d, a1 as i32 as f32 / d);
        let k = self.ram.rf32(0x0020_c16c);
        let a = ((u * 180.0 * k) as i32).wrapping_add(2) >> 2;
        let x = self.ram.rf32(a3) * self.tex_sine(a.wrapping_add(0x1000));
        self.ram.wf32(a4, x);
        let y = -self.ram.rf32(a3 + 4) * h;
        self.ram.wf32(a4 + 4, y);
        let z = -self.ram.rf32(a3 + 8) * self.tex_sine(a);
        self.ram.wf32(a4 + 8, z);
        self.ram.wf32(a4 + 0xc, 1.0);
    }

    /// 0x1747c8: a cone's vertex (0x17446c's vertex function): angle a0 / a2 x 180 degrees (factor at 0x20c170),
    /// height h = a1 / a2, the radius r = (1 - h) / 2 (in doubles), the sizes a3: (r x cos, -y h, -z r sin, 1) into
    /// a4.
    pub(crate) fn f_1747c8(&mut self, a0: u32, a1: u32, a2: u32, a3: u32, a4: u32) {
        let d = a2 as i32 as f32;
        let (u, h) = (a0 as i32 as f32 / d, a1 as i32 as f32 / d);
        let r = (((-h) as f64 + 1.0) * 0.5) as f32;
        let k = self.ram.rf32(0x0020_c170);
        let a = ((u * 180.0 * k) as i32).wrapping_add(2) >> 2;
        let x = r * self.ram.rf32(a3) * self.tex_sine(a.wrapping_add(0x1000));
        self.ram.wf32(a4, x);
        let y = -self.ram.rf32(a3 + 4) * h;
        self.ram.wf32(a4 + 4, y);
        let z = -self.ram.rf32(a3 + 8) * r * self.tex_sine(a);
        self.ram.wf32(a4 + 8, z);
        self.ram.wf32(a4 + 0xc, 1.0);
    }

    /// A model record's data end: `data` + the record header `head`'s count (byte +1) * `stride`.
    fn mdl_after(&self, data: u32, head: u32, stride: u32) -> u32 {
        data.wrapping_add((self.ram.r8(head.wrapping_add(1)) as u32).wrapping_mul(stride))
    }

    /// A stack frame of `n` bytes (16-byte aligned) on the stack buffers (the shared stack pointer at 0x01ff_fff0,
    /// as `b13b` keeps it): its address.
    fn mdl_frame_enter(&mut self, n: u32) -> u32 {
        let mut sp = self.ram.r32(0x01ff_fff0);
        if sp == 0 {
            sp = 0x01ff_f000;
        }
        sp = (sp - n) & !0xf;
        self.ram.w32(0x01ff_fff0, sp);
        sp
    }

    /// The stack frame at `sp` of `n` bytes given back.
    fn mdl_frame_leave(&mut self, sp: u32, n: u32) {
        self.ram.w32(0x01ff_fff0, sp + n);
    }

    /// The flow's stack buffers (as `b13b`'s): `n` bytes below the stack pointer word 0x01ff_fff0 (the stack at
    /// 0x01ff_f000 when unused), 16-byte aligned: their address.
    fn flow_frame_enter(&mut self, n: u32) -> u32 {
        let mut sp = self.ram.r32(0x01ff_fff0);
        if sp == 0 {
            sp = 0x01ff_f000;
        }
        sp = (sp - n) & !0xf;
        self.ram.w32(0x01ff_fff0, sp);
        sp
    }

    /// The flow's stack buffer at `sp` (`n` bytes) given back.
    fn flow_frame_leave(&mut self, sp: u32, n: u32) {
        self.ram.w32(0x01ff_fff0, sp + n);
    }

    /// 0x1acc78's random value between `lo` and `hi` (the C library's rand times 2^-31, in the program's order).
    fn flow_fx_rand(&mut self, lo: f32, hi: f32) -> f32 {
        let r = self.f_1ebc38();
        (hi - lo) * r as i32 as f32 * f32::from_bits(0x3000_0000) + lo
    }

    /// 0x1acc78's sine of the int angle `a` (0x10000 a turn) from the table at gp - 0x7a1c (0x4000 entries).
    fn flow_fx_sin(&self, a: f32) -> f32 {
        let t = self.ram.r32(0x20c4d4);
        let i = (a as i32).wrapping_add(2) as u32;
        self.ram.rf32((i & 0xfffc).wrapping_add(t))
    }

    /// 0x1acc78's cosine of the int angle `a` (the sine table a quarter turn on).
    fn flow_fx_cos(&self, a: f32) -> f32 {
        let t = self.ram.r32(0x20c4d4);
        let i = ((((a as i32).wrapping_add(2) >> 2).wrapping_add(0x1000) & 0x3fff) << 2) as u32;
        self.ram.rf32(i.wrapping_add(t))
    }

    /// 0x1acc78's orbit: the element `o`'s position from its centre (+0xc0..), radii (+0xd0..) and angles
    /// (+0xe0..): x = c + sin * r, y = c - cos * r, z = c + cos * r.
    fn flow_fx_orbit(&mut self, o: u32) {
        let (a, b, c) = (self.ram.rf32(o + 0xe0), self.ram.rf32(o + 0xe4), self.ram.rf32(o + 0xe8));
        let x = self.flow_fx_sin(a) * self.ram.rf32(o + 0xd0) + self.ram.rf32(o + 0xc0);
        self.ram.wf32(o + 0x50, x);
        let y = self.ram.rf32(o + 0xc4) - self.flow_fx_cos(b) * self.ram.rf32(o + 0xd4);
        self.ram.wf32(o + 0x54, y);
        let z = self.flow_fx_cos(c) * self.ram.rf32(o + 0xd8) + self.ram.rf32(o + 0xc8);
        self.ram.wf32(o + 0x58, z);
    }

    /// 0x1acc78's move command (0x10) at `cmd` for the element `o`: the kind (+0x90, its lowest known bit
    /// decides) and frames (+0x94) kept, and by the kind: 1 a velocity to the target (frames 0: there at once);
    /// 2 an ease to the target (4 x frames steps); 4 an orbit (centre, radii, angles / frames as the turn speed);
    /// 8 an orbit easing to the angles; 0x10 an ease to a random offset; 0x20 a random velocity; 0x40 a fall
    /// (+0x100.. the speed); 0x80 / 0x100 a random offset turned by a fighter's (`cmd` +0xc) bone (+0x10) matrix,
    /// as a velocity or an ease; 0x200 a velocity by an offset; 0x400 a velocity to a random point near the
    /// centre (+0xc0); 0x800 an ease to it; 0x1000 a random fall speed. The step count goes to +0x98 with flag
    /// 0x100000 (cleared when the move is immediate). False for a kind with no known bit (the program would loop).
    fn flow_fx_move(&mut self, o: u32, cmd: u32) -> bool {
        let kind = self.ram.r32(cmd + 8);
        self.ram.w32(o + 0x90, kind);
        let n = self.ram.r32(cmd + 4);
        self.ram.w32(o + 0x94, n);
        let s4 = cmd.wrapping_add(0xc);
        let f = |m: &Self, a: u32| m.ram.rf32(a);
        let on = |m: &mut Self, steps: u32| {
            m.ram.w32(o + 0x98, steps);
            m.ram.w32(o + 4, m.ram.r32(o + 4) | 0x10_0000);
        };
        let off = |m: &mut Self| {
            m.ram.w32(o + 0x98, 0);
            m.ram.w32(o + 4, m.ram.r32(o + 4) & 0xffef_ffff);
        };
        let adv = |m: &mut Self, len: u32| {
            let c = m.ram.r32(o + 0x1c).wrapping_add(len);
            m.ram.w32(o + 0x1c, c);
        };
        let frames = |m: &Self| m.ram.ri32(o + 0x94) as f32;
        if kind & 1 != 0 {
            if n == 0 {
                for k in 0..3u32 {
                    let v = f(self, s4 + 4 * k);
                    self.ram.wf32(o + 0x50 + 4 * k, v);
                }
                off(self);
            } else {
                for k in 0..3u32 {
                    let v = (f(self, s4 + 4 * k) - f(self, o + 0x50 + 4 * k)) / n as i32 as f32;
                    self.ram.wf32(o + 0xb0 + 4 * k, v);
                }
                self.ram.w32(o + 0x98, n);
                self.ram.w32(o + 4, self.ram.r32(o + 4) | 0x10_0000);
            }
            adv(self, 0x18);
        } else if kind & 2 != 0 {
            if n != 0 {
                for k in 0..3u32 {
                    let v = f(self, s4 + 4 * k);
                    self.ram.wf32(o + 0xa0 + 4 * k, v);
                }
                on(self, n << 2);
            } else {
                for k in 0..3u32 {
                    let v = f(self, s4 + 4 * k);
                    self.ram.wf32(o + 0x50 + 4 * k, v);
                }
                off(self);
            }
            adv(self, 0x18);
        } else if kind & 0xc != 0 {
            for k in 0..3u32 {
                let v = f(self, s4 + 4 * k);
                self.ram.wf32(o + 0xc0 + 4 * k, v);
                let v = f(self, s4 + 0xc + 4 * k);
                self.ram.wf32(o + 0xd0 + 4 * k, v);
            }
            let ang = |m: &Self, k: u32| m.ram.ri32(cmd + 0x24 + 4 * k) as f32;
            if n != 0 {
                if kind & 4 != 0 {
                    for k in 0..3u32 {
                        let v = ang(self, k) / n as i32 as f32;
                        self.ram.wf32(o + 0xf0 + 4 * k, v);
                    }
                    on(self, n);
                } else {
                    for k in 0..3u32 {
                        let v = ang(self, k);
                        self.ram.wf32(o + 0xf0 + 4 * k, v);
                    }
                    on(self, n << 2);
                }
            } else {
                for k in 0..3u32 {
                    let v = ang(self, k);
                    self.ram.wf32(o + 0xe0 + 4 * k, v);
                }
                self.flow_fx_orbit(o);
                off(self);
            }
            adv(self, 0x30);
        } else if kind & 0x10 != 0 {
            for k in 0..3u32 {
                let (lo, hi) = (f(self, s4 + 4 * k), f(self, s4 + 0xc + 4 * k));
                let v = self.flow_fx_rand(lo, hi) + f(self, o + 0x50 + 4 * k);
                self.ram.wf32(o + 0xa0 + 4 * k, v);
            }
            let st = self.ram.r32(o + 0x94) << 2;
            on(self, st);
            adv(self, 0x24);
        } else if kind & 0x20 != 0 {
            for k in 0..3u32 {
                let (lo, hi) = (f(self, s4 + 4 * k), f(self, s4 + 0xc + 4 * k));
                let v = self.flow_fx_rand(lo, hi) / frames(self);
                self.ram.wf32(o + 0xb0 + 4 * k, v);
            }
            let st = self.ram.r32(o + 0x94);
            on(self, st);
            adv(self, 0x24);
        } else if kind & 0x40 != 0 {
            for k in 0..3u32 {
                let v = f(self, s4 + 4 * k);
                self.ram.wf32(o + 0x100 + 4 * k, v);
            }
            self.ram.w32(o + 4, self.ram.r32(o + 4) | 0x20_0000);
            adv(self, 0x18);
        } else if kind & 0x180 != 0 {
            let who = self.ram.r32(cmd + 0xc);
            let fighter = self.ram.r32(0x1f5288u32.wrapping_add(who << 2).wrapping_add(0x270));
            let model = self.ram.r32(fighter + 0x110);
            let bone = self.ram.r32(cmd + 0x10);
            let mi = self.f_16e40c(model, bone);
            let s0 = self.ram.r32(o + 0x1c);
            let s4 = s0.wrapping_add(0x14);
            for k in 0..3u32 {
                let (lo, hi) = (f(self, s4 + 4 * k), f(self, s4 + 0xc + 4 * k));
                let v = self.flow_fx_rand(lo, hi);
                self.ram.wf32(o + 0xa0 + 4 * k, v);
            }
            let m = (mi << 6).wrapping_add(self.ram.r32(model + 0x1c));
            let (r0, r1, r2) = (self.ram.rv4(m), self.ram.rv4(m + 0x10), self.ram.rv4(m + 0x20));
            let v = self.ram.rv4(o + 0xa0);
            let t: [f32; 4] = std::array::from_fn(|c| (r0[c] * v[0] + r1[c] * v[1]) + r2[c] * v[2]);
            self.ram.wv4(o + 0xa0, t);
            if kind & 0x80 != 0 {
                let nf = frames(self);
                for k in 0..3u32 {
                    let v = f(self, o + 0xa0 + 4 * k) / nf;
                    self.ram.wf32(o + 0xb0 + 4 * k, v);
                }
                let st = self.ram.r32(o + 0x94);
                on(self, st);
            } else {
                for k in 0..3u32 {
                    let v = f(self, o + 0xa0 + 4 * k) + f(self, o + 0x50 + 4 * k);
                    self.ram.wf32(o + 0xa0 + 4 * k, v);
                }
                let st = self.ram.r32(o + 0x94) << 2;
                on(self, st);
            }
            adv(self, 0x2c);
        } else if kind & 0x200 != 0 {
            if n != 0 {
                for k in 0..3u32 {
                    let v = f(self, s4 + 4 * k) / n as i32 as f32;
                    self.ram.wf32(o + 0xb0 + 4 * k, v);
                }
                on(self, n);
            } else {
                for k in 0..3u32 {
                    let v = f(self, o + 0x50 + 4 * k) + f(self, s4 + 4 * k);
                    self.ram.wf32(o + 0x50 + 4 * k, v);
                }
                off(self);
            }
            adv(self, 0x18);
        } else if kind & 0xc00 != 0 {
            let to = if n != 0 {
                if kind & 0x400 != 0 {
                    0xb0
                } else {
                    0xa0
                }
            } else {
                0x50
            };
            for k in 0..3u32 {
                let (lo, hi) = (f(self, s4 + 4 * k), f(self, s4 + 0xc + 4 * k));
                let mut v = self.flow_fx_rand(lo, hi) + f(self, o + 0xc0 + 4 * k);
                if n != 0 && kind & 0x400 != 0 {
                    v = (v - f(self, o + 0x50 + 4 * k)) / frames(self);
                }
                self.ram.wf32(o + to + 4 * k, v);
            }
            if n != 0 {
                let st = self.ram.r32(o + 0x94);
                on(self, if kind & 0x400 != 0 { st } else { st << 2 });
            } else {
                off(self);
            }
            adv(self, 0x24);
        } else if kind & 0x1000 != 0 {
            for k in 0..3u32 {
                let (lo, hi) = (f(self, s4 + 4 * k), f(self, s4 + 0xc + 4 * k));
                let v = self.flow_fx_rand(lo, hi);
                self.ram.wf32(o + 0x100 + 4 * k, v);
            }
            self.ram.w32(o + 4, self.ram.r32(o + 4) | 0x20_0000);
            adv(self, 0x24);
        } else {
            return false;
        }
        true
    }

    /// 0x1acc78's animations of the element `o` for one frame (colour fade, scale, sizes, move, fall, spawn).
    fn flow_fx_animate(&mut self, o: u32) {
        if self.ram.r32(o + 4) & 0x2_0000 != 0 {
            let n = self.ram.ri32(o + 0x28);
            if n != 0 {
                for k in 0..4u32 {
                    let n = self.ram.ri32(o + 0x28);
                    let (c, t) = (self.ram.r8(o + 0x78 + k) as i32, self.ram.r8(o + 0x7c + k) as i32);
                    let d = if n == 0 { 0 } else { (t - c).wrapping_div(n) };
                    self.ram.w8(o + 0x78 + k, c.wrapping_add(d) as u8);
                }
                self.ram.w32(o + 0x28, (n as u32).wrapping_sub(1));
            } else {
                self.ram.w32(o + 0x78, self.ram.r32(o + 0x7c));
                self.ram.w32(o + 4, self.ram.r32(o + 4) & 0xfffd_ffff);
            }
        }
        if self.ram.r32(o + 4) & 0x4_0000 != 0 {
            let n = self.ram.r32(o + 0x2c);
            if n != 0 {
                let v = self.ram.rf32(o + 0x70) + self.ram.rf32(o + 0x74);
                self.ram.wf32(o + 0x70, v);
                self.ram.w32(o + 0x2c, n - 1);
            } else {
                self.ram.w32(o + 4, self.ram.r32(o + 4) & 0xfffb_ffff);
            }
        }
        if self.ram.r32(o + 4) & 0x8_0000 != 0 {
            let n = self.ram.r32(o + 0x30);
            if n != 0 {
                let v = self.ram.rf32(o + 0x60) + self.ram.rf32(o + 0x64);
                self.ram.wf32(o + 0x60, v);
                let v = self.ram.rf32(o + 0x68) + self.ram.rf32(o + 0x6c);
                self.ram.wf32(o + 0x68, v);
                self.ram.w32(o + 0x30, n - 1);
            } else {
                self.ram.w32(o + 4, self.ram.r32(o + 4) & 0xfff7_ffff);
            }
        }
        if self.ram.r32(o + 4) & 0x10_0000 != 0 {
            if self.ram.r32(o + 0x98) != 0 {
                let kind = self.ram.r32(o + 0x90);
                let ff = |m: &Self, a: u32| m.ram.rf32(o + a);
                if kind & 0x6a1 != 0 {
                    for k in 0..3u32 {
                        let v = ff(self, 0x50 + 4 * k) + ff(self, 0xb0 + 4 * k);
                        self.ram.wf32(o + 0x50 + 4 * k, v);
                    }
                } else if kind & 0x912 != 0 {
                    let nf = self.ram.ri32(o + 0x94) as f32;
                    for k in 0..3u32 {
                        let p = ff(self, 0x50 + 4 * k);
                        let v = (ff(self, 0xa0 + 4 * k) - p) / nf + p;
                        self.ram.wf32(o + 0x50 + 4 * k, v);
                    }
                } else if kind & 0xc != 0 {
                    self.flow_fx_orbit(o);
                    let nf = self.ram.ri32(o + 0x94) as f32;
                    for k in 0..3u32 {
                        let a = ff(self, 0xe0 + 4 * k);
                        let v = if kind & 4 != 0 { a + ff(self, 0xf0 + 4 * k) } else { (ff(self, 0xf0 + 4 * k) - a) / nf + a };
                        self.ram.wf32(o + 0xe0 + 4 * k, v);
                    }
                }
                self.ram.w32(o + 0x98, self.ram.r32(o + 0x98).wrapping_sub(1));
            } else {
                self.ram.w32(o + 4, self.ram.r32(o + 4) & 0xffef_ffff);
            }
        }
        if self.ram.r32(o + 4) & 0x20_0000 != 0 {
            let s = self.ram.rf32(o + 0x104);
            let v = self.ram.rf32(o + 0x54) + s;
            self.ram.wf32(o + 0x54, v);
            self.ram.wf32(o + 0x104, s + self.ram.rf32(0x20c2c4));
        }
        if self.ram.r32(o + 4) & 0x100_0000 == 0 {
            return;
        }
        let mut short = 0;
        for k in 0..3u32 {
            let lim = self.ram.rf32(o + 0x110 + 4 * k);
            if lim != 0.0 && self.ram.rf32(o + 0x50 + 4 * k) < lim {
                short += 1;
            }
        }
        if short != 0 {
            return;
        }
        let code = self.ram.r32(self.ram.r32(o + 8) + 0x20);
        let entry = self.ram.r32(o + 0x8c);
        let t = self.f_149bd8(code, entry, 0xc, 0);
        for k in 0..3u32 {
            let d = self.ram.r32(t + 0x18);
            let v = self.ram.rf32(o + 0x50 + 4 * k);
            self.ram.wf32(d + 0x68 + 4 * k, v);
        }
        self.f_124cf4(t);
        self.ram.w32(o + 4, self.ram.r32(o + 4) & 0xfeff_ffff);
    }

    /// 0x1b4068's playable characters: 13 ids (h) from 0x1f84f0, 14 from 0x1f8510 with unlock bit 0 of
    /// 0x1f4bd4, one more (from 0x1f8530) with bit 1.
    fn flow_records_chars(&self) -> Vec<u32> {
        let mut list = 0x1f84f0u32;
        let mut n = 0xd;
        if self.ram.r32(0x1f4bd4) & 1 != 0 {
            n = 0xe;
            list = 0x1f8510;
        }
        if self.ram.r32(0x1f4bd4) & 2 != 0 {
            n += 1;
            list = 0x1f8530;
        }
        (0..n).map(|i| self.ram.ri16(list + 2 * i) as i32 as u32).collect()
    }

    /// The front-end position / scale block at 0x1f4070 the versus screen hands 0x1ae69c (as t0 and t1): x, y, z,
    /// 1; scale x, y, 0, 1.
    pub(crate) fn menu2_block(&mut self, x: f32, y: f32, z: f32, sx: f32, sy: f32) {
        let b = 0x001f_4070;
        self.ram.wf32(b, x);
        self.ram.wf32(b + 4, y);
        self.ram.wf32(b + 8, z);
        self.ram.wf32(b + 0xc, 1.0);
        self.ram.wf32(b + 0x10, sx);
        self.ram.wf32(b + 0x14, sy);
        self.ram.w32(b + 0x18, 0);
        self.ram.wf32(b + 0x1c, 1.0);
    }

    /// 0x1af570: the versus screen's GS state task (data a0, message a1): state 0 the PRIM bits, the blend, the
    /// fog (0x1129bc / 0x112c74) and the Z test set and flushed, then state 1 each frame: the blend form 5, the
    /// alpha test (0x11, 7) and the PRIM bits set and flushed; 0xf0 / 0xf1 the task removed. A message with bit 1
    /// ends it (1).
    pub(crate) fn f_1af570(&mut self, a0: u32, a1: u32) -> u32 {
        if a1 != 0 {
            if a1 & 1 == 0 {
                return 0;
            }
            self.ram.w32(a0, 0xf0);
            return 1;
        }
        match self.ram.ri32(a0) {
            0 => {
                self.f_111738(0, 1, 0);
                self.f_11176c(0, 0);
                self.f_1129bc(0);
                self.f_112c74(0x80, 0x80);
                self.f_11320c(0);
                self.f_11c2d8();
                self.ram.w32(a0, self.ram.r32(a0).wrapping_add(1));
            }
            1 => {
                self.f_11176c(0, 5);
                self.f_111e68(0x11, 7, 0, 0);
                self.f_111738(0, 1, 0);
                self.f_11c2d8();
            }
            0xf0 | 0xf1 => {
                self.ram.w32(a0, if self.ram.r32(a0) == 0xf0 { 0xf0 } else { 0xf1 });
                self.f_1254ac(a0);
            }
            _ => {}
        }
        0
    }

    /// 0x1ac640: the front-end sprite task's update (data a0, message a1: bit 1 ends it, 1): state 0 made 1; 1 its
    /// animation stepped (0x1acc78, unless the pause word 0x1f4058) and drawn (0x1ac708); 0xf0 / 0xf1 removed.
    pub(crate) fn f_1ac640(&mut self, a0: u32, a1: u32) -> u32 {
        if a1 != 0 {
            if a1 & 1 != 0 {
                self.ram.w32(a0, 0xf0);
                return 1;
            }
            return 0;
        }
        match self.ram.ri32(a0) {
            1 => {
                if self.ram.r32(0x001f_4058) == 0 {
                    self.f_1acc78(a0, 0);
                }
                self.f_1ac708(a0);
            }
            0 => self.ram.w32(a0, self.ram.r32(a0).wrapping_add(1)),
            0xf0 => {
                self.ram.w32(a0, 0xf1);
                self.f_1254ac(a0);
            }
            0xf1 => self.f_1254ac(a0),
            _ => {}
        }
        0
    }

    /// The front-end sprite's rectangle (0x1ac708's common part): its screen position (+0x50 / +0x54 truncated,
    /// the screen offsets 0x1f41b8 / 0x1f41ba added) into 0x1f4d78 / 0x1f4d7c, its depth (+0x58 + 0xffffff) into
    /// 0x1f4dec, its size (+0x40 x +0x60, +0x44 x +0x68) into 0x1f4df0 / 0x1f4df4: the packed (flags | z << 32,
    /// x | y << 32, w | h << 32) the drawing functions take.
    fn menu2_rect(&mut self, s: u32) -> (u64, u64, u64) {
        let g = 0x001f_4d70;
        let x = (self.ram.rf32(s + 0x50) as i32).wrapping_add(self.ram.r16(0x001f_41b8) as i16 as i32);
        self.ram.wi32(g + 8, x);
        let y = (self.ram.rf32(s + 0x54) as i32).wrapping_add(self.ram.r16(0x001f_41ba) as i16 as i32);
        self.ram.wi32(g + 0xc, y);
        let z = (self.ram.rf32(s + 0x58) as i32).wrapping_add(0xff_ffff);
        self.ram.wi32(g + 0x7c, z);
        let w = (self.ram.ri32(s + 0x40) as f32 * self.ram.rf32(s + 0x60)) as i32;
        self.ram.wi32(g + 0x80, w);
        let h = (self.ram.ri32(s + 0x44) as f32 * self.ram.rf32(s + 0x68)) as i32;
        self.ram.wi32(g + 0x84, h);
        let pack = |m: &Self, lo: u32, hi: u32| (m.ram.r32(g + lo) as u64) | (m.ram.r32(g + hi) as u64) << 32;
        (pack(self, 0x78, 0x7c), pack(self, 8, 0xc), pack(self, 0x80, 0x84))
    }

    /// 0x1ac708: a front-end sprite task a0 drawn (nothing when +4 flag 1, or the pause flag 4 of 0x1f5508 unless
    /// +4 flag 0x800): flag 0x20 with a text (+0x88) the texture font's string (0x1aea04); 0x1000 with a text the
    /// system font's (the font place 0x1f4c14 / 0x1f4c0a, scale 0x1f3f3c, colour 0x1f3f54 from +0x78, 0x1112f0);
    /// else its image (0x10dfbc unless flags 0x8000c0), the Z mask (0x100 on, 0x200 off), the draw globals
    /// 0x1f4d70.. from the record, then by flag 4 a turned billboard (0x118688), 2 a billboard (0x117f38), 0x10 a
    /// turned rectangle (0x11630c), 8 a textured one (0x115ce8), 0x40 a filled one (0x114eb8), colour +0x78; flag
    /// 0x400 the drawing context 1 and PRIM bit 0x200 around it (else the packet flushed after).
    pub(crate) fn f_1ac708(&mut self, a0: u32) {
        let s = a0;
        let fl = |m: &Self| m.ram.r32(s + 4);
        if fl(self) & 1 != 0 {
            return;
        }
        if fl(self) & 0x800 == 0 && self.ram.r32(0x001f_5508) & 4 != 0 {
            return;
        }
        if fl(self) & 0x20 != 0 && self.ram.r32(s + 0x88) != 0 {
            let (x, y, z) = (self.ram.rf32(s + 0x50) as i32, self.ram.rf32(s + 0x54) as i32, self.ram.rf32(s + 0x58) as i32);
            let (sx, sy) = (self.ram.rf32(s + 0x60), self.ram.rf32(s + 0x68));
            let (text, colour, img) = (self.ram.r32(s + 0x88), self.ram.r32(s + 0x78), self.ram.r32(s + 0x14));
            self.f_1aea04(text, x as u32, y as u32, z as u32, colour, img, sx, sy);
            return;
        }
        if fl(self) & 0x1000 != 0 && self.ram.r32(s + 0x88) != 0 {
            self.ram.w32(0x001f_3f38, u32::MAX);
            self.ram.w32(0x001f_3f54, self.ram.r32(s + 0x78));
            let x = (self.ram.rf32(s + 0x50) as i32 as u32).wrapping_add(self.ram.r16(0x001f_41b8) as u32) as u16;
            self.ram.w16(0x001f_4c14, x);
            let y = (self.ram.rf32(s + 0x54) as i32 as u32).wrapping_add(self.ram.r16(0x001f_41ba) as u32) as u16;
            self.ram.w16(0x001f_4c16, y);
            self.ram.w32(0x001f_3f3c, self.ram.r32(s + 0x60));
            self.ram.w32(0x001f_3f40, self.ram.r32(s + 0x68));
            self.ram.w16(0x001f_4c0a, x);
            self.f_1112f0(self.ram.r32(s + 0x88));
            self.f_11c2d8();
            return;
        }
        if fl(self) & 0x400 != 0 {
            self.ram.w32(0x001f_4320, self.ram.r32(0x001f_4320) & 0xffff_fff7);
            self.ram.w32(0x001f_4e10, self.ram.r32(0x001f_4e10) | 0x200);
        }
        if fl(self) & 0x0080_00c0 == 0 {
            let set = self.ram.r32(self.ram.r32(s + 0xc) + 0x24);
            self.f_10dfbc(set, self.ram.r32(s + 0x14));
        }
        if fl(self) & 0x100 != 0 {
            self.f_112f24(1);
        }
        if fl(self) & 0x200 != 0 {
            self.f_112f24(0);
        }
        let g = 0x001f_4d70;
        let df = self.ram.r32(s + 0x34);
        self.ram.w32(g + 0x78, df);
        self.ram.w32(g + 0x18, self.ram.r32(s + 0x60));
        self.ram.w32(g + 0x1c, self.ram.r32(s + 0x68));
        for (k, o) in [(0x88u32, 0x38u32), (0x8c, 0x3c), (0x90, 0x40), (0x94, 0x44), (0xac, 0x10)] {
            self.ram.w32(g + k, self.ram.r32(s + o));
        }
        let colour = self.ram.r32(s + 0x78);
        if fl(self) & 4 != 0 {
            self.ram.w32(g + 0x78, df | 0x80);
            self.ram.w32(g + 0xa8, self.ram.r32(s + 0x70));
            let z = self.f_1e7c38(self.ram.rf32(s + 0x58)) as u32;
            let a = (z as u64) << 32 | self.ram.r32(g + 0x78) as u64;
            self.f_118688(a, s + 0x50, 0, colour);
        } else if fl(self) & 2 != 0 {
            let z = self.f_1e7c38(self.ram.rf32(s + 0x58)) as u32;
            let a = (z as u64) << 32 | self.ram.r32(g + 0x78) as u64;
            self.f_117f38(a, s + 0x50, 0, colour);
        } else if fl(self) & 0x10 != 0 {
            self.ram.w32(g + 0x78, self.ram.r32(g + 0x78) | 0x80);
            let (a, b, c) = self.menu2_rect(s);
            self.ram.w32(g + 0xa8, self.ram.r32(s + 0x70));
            self.f_11630c(a, b, c, colour as u64);
        } else if fl(self) & 8 != 0 {
            let (a, b, c) = self.menu2_rect(s);
            self.f_115ce8(a, b, c, colour);
        } else if fl(self) & 0x40 != 0 {
            let (a, b, c) = self.menu2_rect(s);
            self.f_114eb8(a, b, c, colour);
        }
        if fl(self) & 0x400 != 0 {
            self.ram.w32(0x001f_4320, self.ram.r32(0x001f_4320) | 8);
            self.ram.w32(0x001f_4e10, self.ram.r32(0x001f_4e10) & !0x200);
        } else {
            self.f_11c2d8();
        }
    }
}
