//! The PS2 game's models (`.TTM`, engine addition): a model as the game keeps it in memory once its set is loaded
//! (0x172b44): its offsets made addresses, its primitives' vertex references made addresses, its texture registers
//! moved to where the set's textures are placed. The game's code reads the models in that form (parts, bones, skin);
//! the engine draws them from it (no GS packets are built).
//!
//! State: in the RAM (the model is the set's file, changed in place)
//!
//! A model's header: +4 made (1 once relocated), +8 its parts (0x80 bytes each, count +0xc), +0x10 its vertices,
//! +0x18 its bones (count +0x1c; with bones the primitives carry bone fields), +0x20 the skin, +0x28 the slot map. A
//! part: +2 its command count, +4 its display list. A command: [type, count, ...] then `count` records.

use super::Machine;

/// The vertex table's address the relocation uses (the program's small data, gp − 0x5fec / 0x20df08).
const VERTICES_PLAIN: u32 = 0x0020_df04;
const VERTICES_BONED: u32 = 0x0020_df08;

/// A primitive command's record size and the record words that are vertex offsets (made addresses), by its type:
/// for models without bones (0x100900) and with bones (0x1083f0). None: an unknown type (the game stops).
fn record_layout(kind: u8, boned: bool) -> Option<(u32, &'static [u32])> {
    const THREE_HI: &[u32] = &[0xc, 0x10, 0x14];
    const THREE_LO: &[u32] = &[4, 8, 0xc];
    const ONE: &[u32] = &[4];
    const NONE: &[u32] = &[];
    Some(if !boned {
        match kind {
            4 | 6 => (0x18, THREE_HI),
            7 | 0x1b => (8, ONE),
            8 | 0xb | 0xe | 0x11 => (0x30, THREE_HI),
            0xc | 0x12 | 0x20 | 0x26 => (0x10, ONE),
            0x18 | 0x1a => (0x10, THREE_LO),
            0x1c | 0x1f | 0x22 | 0x25 => (0x28, THREE_LO),
            0x28 => (0x10, NONE),
            _ => return None,
        }
    } else {
        match kind {
            6 => (0x20, THREE_HI),
            7 | 0x1b => (0x10, ONE),
            0xb | 0x11 => (0x38, THREE_HI),
            0xc | 0x12 | 0x20 | 0x26 => (0x18, ONE),
            0x18 | 0x1a => (0x18, THREE_LO),
            0x1c | 0x1f | 0x25 => (0x30, THREE_LO),
            0x28 => (0x10, NONE),
            _ => return None,
        }
    })
}

impl Machine {
    /// The model at `m` made usable (0x172b44 without the packets): relocated, its parts marked (flag 8), its
    /// textures moved by `cursor` (the set's place in the texture memory, added to the texture base).
    pub fn model_setup(&mut self, rec: u32, m: u32, cursor: u32) {
        self.ram.w32(rec + super::texsets::R_MODEL, m);
        if m == 0 {
            return;
        }
        self.model_relocate(m);
        let parts = self.ram.r32(m + 8);
        for i in 0..self.ram.r32(m + 0xc) {
            let p = parts + 0x80 * i;
            self.ram.w16(p, self.ram.r16(p) | 8);
        }
        let base = self.ram.r32(super::texsets::TEXTURE_BASE).wrapping_add(cursor);
        self.model_textures(m, base);
        // flag 1: the game builds the model's GS packets here; the engine draws from the model itself
        self.ram.w32(rec + 8 * 4, 0);
    }

    /// The model's offsets made addresses (0x100ba4 / 0x108694), once.
    fn model_relocate(&mut self, m: u32) {
        if self.ram.r32(m + 4) != 0 {
            return;
        }
        let boned = self.ram.r32(m + 0x1c) != 0;
        for o in [8u32, 0x10, 0x18, 0x20, 0x28] {
            self.ram.w32(m + o, m.wrapping_add(self.ram.r32(m + o)));
        }
        let verts = self.ram.r32(m + 0x10);
        self.ram.w32(if boned { VERTICES_BONED } else { VERTICES_PLAIN }, verts);
        let parts = self.ram.r32(m + 8);
        for i in 0..self.ram.r32(m + 0xc) {
            let p = parts + 0x80 * i;
            let list = m.wrapping_add(self.ram.r32(p + 4));
            self.ram.w32(p + 4, list);
            self.walk_list(p, boned, |mm, kind, rec| {
                if let Some((_, fields)) = record_layout(kind, boned) {
                    for f in fields {
                        mm.ram.w32(rec + f, mm.ram.r32(rec + f).wrapping_add(verts));
                    }
                }
            });
        }
        self.ram.w32(m + 4, 1);
    }

    /// The model's TEX0 register writes (A+D records of commands 0x28, register 6) moved to `base`: the texture's and
    /// the palette's block addresses (0x107c78).
    fn model_textures(&mut self, m: u32, base: u32) {
        let boned = self.ram.r32(m + 0x1c) != 0;
        let parts = self.ram.r32(m + 8);
        for i in 0..self.ram.r32(m + 0xc) {
            self.walk_list(parts + 0x80 * i, boned, |mm, kind, rec| {
                if kind != 0x28 || mm.ram.r32(rec + 8) != 6 {
                    return;
                }
                let v = mm.ram.r32(rec) as u64 | (mm.ram.r32(rec + 4) as u64) << 32;
                let tbp = ((v & 0x3fff) as u32).wrapping_add(base) as u64 & 0x3fff;
                let cbp = (((v >> 37) & 0x3fff) as u32).wrapping_add(base) as u64 & 0x3fff;
                let v = (v & !0x3fff & !(0x3fff << 37)) | tbp | cbp << 37;
                mm.ram.w32(rec, v as u32);
                mm.ram.w32(rec + 4, (v >> 32) as u32);
            });
        }
    }

    /// Every record of a part's display list: `f(machine, command type, record address)`. An unknown type is the
    /// game's default case (0x100900 / 0x1083f0 print "TTM primitive error" and break, 0x107c78 says nothing):
    /// its 16-byte header passed over, none of its records, and the walk goes on with the next command.
    fn walk_list(&mut self, part: u32, boned: bool, mut f: impl FnMut(&mut Self, u8, u32)) {
        let mut p = self.ram.r32(part + 4);
        for _ in 0..self.ram.r16(part + 2) {
            let (kind, n) = (self.ram.r8(p), self.ram.r8(p + 1) as u32);
            let Some((size, _)) = record_layout(kind, boned) else {
                log::warn!("br3: TTM primitive error {kind:x} (at {p:#x})");
                p += 0x10;
                continue;
            };
            p += 0x10;
            for _ in 0..n {
                f(self, kind, p);
                p += size;
            }
        }
    }
}

/// A triangle of a model as the engine draws it: its corners' positions in their matrix's frame, the matrix each
/// uses (a part's, or a bone's / skin entry's for a boned model), their texture coordinates (0..1) and colours
/// (0x80 = 1.0), the texture (the GS block address of TEX0, and whether its alpha counts), the part it is in.
#[derive(Clone, Copy, Debug)]
pub struct Tri3 {
    pub pos: [[f32; 3]; 3],
    pub mat: [u16; 3],
    pub uv: [[f32; 2]; 3],
    pub rgba: [[u8; 4]; 3],
    pub tex: Option<(u16, bool)>,
    /// the TEX0 the triangle is drawn with (its CLUT's place and section: CBP bits 37.., CSA bits 56..)
    pub tex0: u64,
    pub part: u32,
    /// the vertices' normals (the vertex entry +0) for the lit primitive types (`lit_kind`), which the game's VU1
    /// code lights; zero for the others, whose packets carry no normal (their colours are the light)
    pub nrm: [[f32; 3]; 3],
}

/// Whether the primitives of a type are lit: their packets carry the vertices' normals (vertex entry +0) and the
/// VU1 code lights them (0x10136c, 0x101d20, 0x1089a8, ...: the types 0x10 above the unlit ones, 4 / 6 / 7 / 8 /
/// 0xb / 0xc / 0xe / 0x11 / 0x12, whose packets carry positions only).
fn lit_kind(kind: u8) -> bool {
    matches!(kind, 0x18 | 0x1a | 0x1b | 0x1c | 0x1f | 0x20 | 0x22 | 0x25 | 0x26)
}

/// A record's shape by its type: (strip, colours, textured).
fn shape(kind: u8) -> Option<(bool, usize, bool)> {
    Some(match kind {
        0x25 | 0x1c | 0x1f | 0x22 => (false, 1, true),
        0x11 | 8 | 0xb | 0xe => (false, 3, true),
        0x26 | 0x12 | 0x20 | 0xc => (true, 1, true),
        0x18 | 0x1a => (false, 1, false),
        6 | 4 => (false, 3, false),
        7 | 0x1b => (true, 1, false),
        _ => return None,
    })
}

impl Machine {
    /// A made model's triangles (its display lists read from the RAM, `model_setup`'s form).
    pub fn model_triangles(&self, m: u32) -> Vec<Tri3> {
        let mut out = Vec::new();
        let boned = self.ram.r32(m + 0x1c) != 0;
        let parts = self.ram.r32(m + 8);
        let mut tex: Option<(u16, bool)> = None;
        let mut tex0 = 0u64;
        let rgba = |a: u32| self.ram.r32(a).to_le_bytes();
        let pos = |a: u32| {
            let v = self.ram.r32(a) + 0x10;
            [self.ram.rf32(v), self.ram.rf32(v + 4), self.ram.rf32(v + 8)]
        };
        let nrm = |a: u32, lit: bool| {
            if !lit {
                return [0.0; 3];
            }
            let v = self.ram.r32(a);
            [self.ram.rf32(v), self.ram.rf32(v + 4), self.ram.rf32(v + 8)]
        };
        for pi in 0..self.ram.r32(m + 0xc) {
            let part = parts + 0x80 * pi;
            let mut p = self.ram.r32(part + 4);
            for _ in 0..self.ram.r16(part + 2) {
                let (kind, n) = (self.ram.r8(p), self.ram.r8(p + 1) as u32);
                p += 0x10;
                // an unknown type: its header passed over as the game's walks do (`walk_list`)
                let Some((size, _)) = record_layout(kind, boned) else { continue };
                if kind == 0x28 {
                    for k in 0..n {
                        let r = p + size * k;
                        if self.ram.r32(r + 8) == 6 {
                            let v = self.ram.r32(r) as u64 | (self.ram.r32(r + 4) as u64) << 32;
                            tex = Some(((v & 0x3fff) as u16, (v >> 34) & 1 == 1));
                            tex0 = v;
                        }
                    }
                    p += size * n;
                    continue;
                }
                let Some((strip, colours, textured)) = shape(kind) else {
                    p += size * n;
                    continue;
                };
                let t = if textured { tex } else { None };
                let lit = lit_kind(kind);
                if strip {
                    // one corner a record: (colour, position, [bone], [uv])
                    let mut corners: Vec<([f32; 3], u16, [f32; 2], [u8; 4], [f32; 3])> = Vec::new();
                    for k in 0..n {
                        let r = p + size * k;
                        let b = if boned { self.ram.r16(r + 8) } else { pi as u16 };
                        let uvat = r + if boned { 0x10 } else { 8 };
                        let uv = if textured { [self.ram.rf32(uvat), self.ram.rf32(uvat + 4)] } else { [0.0; 2] };
                        corners.push((pos(r + 4), b, uv, rgba(r), nrm(r + 4, lit)));
                    }
                    for k in 2..corners.len() {
                        // a strip's every other triangle turned back so that all keep one winding (the culling's)
                        let (a, b, c) = if k % 2 == 0 { (corners[k - 2], corners[k - 1], corners[k]) } else { (corners[k - 1], corners[k - 2], corners[k]) };
                        out.push(Tri3 {
                            pos: [a.0, b.0, c.0],
                            mat: [a.1, b.1, c.1],
                            uv: [a.2, b.2, c.2],
                            rgba: [a.3, b.3, c.3],
                            tex: t,
                            tex0,
                            part: pi,
                            nrm: [a.4, b.4, c.4],
                        });
                    }
                } else {
                    for k in 0..n {
                        let r = p + size * k;
                        let pa = r + 4 * colours as u32;
                        let cols: [[u8; 4]; 3] = std::array::from_fn(|c| rgba(r + 4 * (if colours == 3 { c } else { 0 }) as u32));
                        let ps: [[f32; 3]; 3] = std::array::from_fn(|c| pos(pa + 4 * c as u32));
                        let ns: [[f32; 3]; 3] = std::array::from_fn(|c| nrm(pa + 4 * c as u32, lit));
                        let after = pa + 0xc;
                        let mat: [u16; 3] = if boned { std::array::from_fn(|c| self.ram.r16(after + 2 * c as u32)) } else { [pi as u16; 3] };
                        let uvat = after + if boned { 8 } else { 0 };
                        let uv: [[f32; 2]; 3] = if textured {
                            std::array::from_fn(|c| [self.ram.rf32(uvat + 8 * c as u32), self.ram.rf32(uvat + 8 * c as u32 + 4)])
                        } else {
                            [[0.0; 2]; 3]
                        };
                        out.push(Tri3 { pos: ps, mat, uv, rgba: cols, tex: t, tex0, part: pi, nrm: ns });
                    }
                }
                p += size * n;
            }
        }
        out
    }

    /// The set's image whose texture starts at GS block `tbp` (its index in the set's table).
    pub fn set_image_at(&self, set: u32, tbp: u16) -> Option<u32> {
        let table = self.ram.r32(set + super::texsets::R_TABLE);
        let n = self.ram.ri32(set + super::texsets::R_IMAGES).max(0) as u32;
        (0..n).find(|&i| self.ram.r16(table + 0x24 * i + 0x1c) == tbp)
    }
}
