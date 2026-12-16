//! The PS2 game's texture sets (engine addition): a set is a named pair of files, `<name>.ttm` (a model, optional) and
//! `<name>.ti` (its textures), loaded once and found again by name; each of its textures gets an entry the game's
//! sprites and models draw with.
//!
//! State: in the RAM (the set list, the set records, the texture tables), and `Machine::ti_copies` (see below)
//!
//! `.ti`: [u32 0x10, s16 cluts, s16 images, u32 data start, 0], then cluts × 16 bytes, then images × 16 bytes (s16
//! place in the GS's memory, w, h, format, u32 data offset, s16 CLUT, s16 buffer width). `load` places every image
//! (and its CLUT) in the GS's texture memory as the game does (`place`, from the set's flags: 8 packs them one after
//! another, 0x10 puts each at the start, for a set uploaded image by image), the place offset by the screen's buffers
//! and the set's base (the flags 0x400 / 0x800 / 0x1000 / 0x2000 pick it, else the running cursor); then a table of
//! 0x24-byte texture entries [CLUT entry, …, w, h, …, u16 place, u16 pixel format, u16 width / 64, u8 log2 w, u8
//! log2 h] and 0xc-byte CLUT entries [.., u16 place, u16 format] the draws use.
//!
//! Where the game uploads a set's textures to the GS and frees the file (flag 4), the port keeps a copy of the file's
//! bytes by its texture table (`Machine::ti_copies`): the engine draws from the images, there is no GS memory.

use super::heap;
use super::Machine;

/// The set list: [u16 count, u16 capacity], the record pool, then the ring's head node [1, next, prev].
const COUNT: u32 = 0x0020_f278;
const CAPACITY: u32 = 0x0020_f27a;
const RECORDS: u32 = 0x0020_f27c;
const HEAD: u32 = 0x0020_f280;
const HEAD_NEXT: u32 = 0x0020_f284;
const HEAD_PREV: u32 = 0x0020_f288;
/// The texture-memory cursor the next set is placed at (in 64-word blocks).
const CURSOR: u32 = 0x0020_d2f8;
/// The first texture-memory block past the screen's buffers (`display`).
pub const TEXTURE_BASE: u32 = 0x001f_4264;
/// The GS pixel format of a `.ti` format (& 7) and the CLUTs' format.
const PSM: [u8; 8] = [0x14, 0x13, 0x02, 0x01, 0x00, 0, 0, 0];

/// A set record's fields (words).
const R_FLAGS: u32 = 0;
pub(super) const R_MODEL: u32 = 7 * 4;
const R_TI: u32 = 9 * 4;
const R_UPLOAD: u32 = 10 * 4;
pub const R_TABLE: u32 = 0xb * 4;
const R_SIZE: u32 = 0xc * 4;
pub const R_IMAGES: u32 = 0xd * 4;
const R_CLUTS: u32 = 0xe * 4;
pub(super) const R_NAME: u32 = 0x13 * 4;

/// A power of two at least `n` (the GS's texture sizes), 2..0x400.
fn pow2(n: i32) -> i32 {
    let mut p = 2;
    while p < n && p < 0x400 {
        p *= 2;
    }
    p
}

/// log2 of `pow2(n)` (the GS's TW / TH).
fn log2(n: i32) -> u8 {
    pow2(n).trailing_zeros() as u8
}

/// The 64-word blocks a CLUT of format `f` takes (16 colours: 1, 256: 4).
fn clut_blocks(f: u16) -> i32 {
    match f {
        0 => 1,
        1 => 4,
        _ => 0,
    }
}

/// The 64-word blocks an image of format `f` (& 7), `w` × `h` takes in the GS's memory (its page shape).
fn image_blocks(f: u16, w: i32, h: i32) -> i32 {
    let (w, h) = (pow2(w), pow2(h));
    match f {
        1 => (w.max(0x80) * h.max(0x40)) >> 8,
        0 => (w.max(0x80) * h.max(0x80)) >> 9,
        2 => (w.max(0x40) * h.max(0x40)) >> 7,
        _ => (w.max(0x40) * h.max(0x20)) >> 6,
    }
}

/// The buffer width (in 64 pixels) of an image of format `f`, `w` wide.
fn buffer_width(f: u16, w: i32) -> i16 {
    if f < 2 {
        ((w + 0x7f) & !0x7f) as i16 >> 6
    } else {
        ((w + 0x3f) >> 6) as i16
    }
}

impl Machine {
    /// The set list with room for `capacity` sets.
    pub fn texsets_init(&mut self, capacity: u16) {
        self.ram.w16(COUNT, 0);
        self.ram.w16(CAPACITY, capacity);
        let pool = heap::records(&mut self.ram, capacity as u32, 0x5c);
        self.ram.w32(RECORDS, pool);
        self.ram.w32(HEAD, 1);
        self.ram.w32(HEAD_NEXT, HEAD);
        self.ram.w32(HEAD_PREV, HEAD);
    }

    /// The name a set is kept under (its last 15 characters).
    fn set_name(name: &str) -> &str {
        if name.len() > 15 {
            &name[name.len() - 15..]
        } else {
            name
        }
    }

    /// The loaded set named `name`: its record, 0 when none.
    pub fn texset_find(&self, name: &str) -> u32 {
        let key = Self::set_name(name);
        let mut node = self.ram.r32(HEAD_PREV);
        loop {
            let rec = self.ram.r32(node);
            // 1: the head (0: a list never made)
            if rec <= 1 {
                return 0;
            }
            if self.ram.cstr(rec + R_NAME) == key {
                return rec;
            }
            node = self.ram.r32(node + 8);
        }
    }

    /// Loads the set `name` with `flags` (module header), or finds it loaded: its record, 0 when its textures are
    /// missing.
    pub fn texset_load(&mut self, name: &str, flags: u32) -> u32 {
        let found = self.texset_find(name);
        if found != 0 {
            return found;
        }
        let cursor = match flags {
            f if f & 0x400 != 0 => Some(0),
            f if f & 0x800 != 0 => Some(0x1000),
            f if f & 0x1000 != 0 => Some(0x600),
            f if f & 0x2000 != 0 => Some(0x1d00),
            f if f & 0x4000 != 0 => None,
            _ => Some(0),
        };
        if let Some(c) = cursor {
            self.ram.w32(CURSOR, c);
        }
        let model = self.load_file(&format!("{name}.ttm")).unwrap_or(0);
        let ti_bytes = self.files.read(&format!("{name}.ti"));
        if model == 0 && ti_bytes.is_none() {
            return 0;
        }
        let rec = self.texset_new(model, name, flags);
        let Some(bytes) = ti_bytes else { return rec };
        let ti = heap::alloc64(&mut self.ram, bytes.len() as u32);
        if ti == 0 {
            log::warn!("br3: no memory for {name}.ti");
            return rec;
        }
        self.ram.write(ti, &bytes);
        let flags = self.ram.r32(rec + R_FLAGS);
        let base = self.ram.r32(CURSOR);
        let table = self.ti_entries(ti, base, flags);
        self.ram.w32(rec + R_TABLE, table);
        let size = self.ti_blocks(ti, -1, flags) as u32;
        self.ram.w32(rec + R_SIZE, size);
        self.ram.wi32(rec + R_IMAGES, self.ram.r16(ti + 6) as i16 as i32);
        self.ram.wi32(rec + R_CLUTS, self.ram.r16(ti + 4) as i16 as i32);
        self.ram.w32(CURSOR, base.wrapping_add(size));
        self.ti_copies.insert(table, bytes);
        if flags & 4 == 0 {
            self.ram.w32(rec + R_TI, ti);
            // flag 2: the game builds the set's upload packet here; the engine uploads nothing
            self.ram.w32(rec + R_UPLOAD, 0);
        } else {
            heap::free(&mut self.ram, ti);
            self.ram.w32(rec + R_TI, 0);
        }
        rec
    }

    /// A new set record in the list, its model made usable (`model`).
    fn texset_new(&mut self, model: u32, name: &str, flags: u32) -> u32 {
        self.ram.w16(COUNT, self.ram.r16(COUNT).wrapping_add(1));
        let pool = self.ram.r32(RECORDS);
        let rec = heap::take_record(&mut self.ram, pool);
        if rec == 0 {
            log::warn!("br3: no texture set record left");
            return 0;
        }
        let at = self.ram.r32(HEAD_NEXT);
        let node = rec + 4;
        let prev = self.ram.r32(at + 8);
        self.ram.w32(prev + 4, node);
        self.ram.w32(node, rec);
        self.ram.w32(node + 4, at);
        self.ram.w32(node + 8, prev);
        self.ram.w32(at + 8, node);
        self.ram.w32(rec + 0x10, 1);
        self.ram.w32(rec + 0x14, rec + 0x10);
        self.ram.w32(rec + 0x18, rec + 0x10);
        let key = Self::set_name(name).as_bytes();
        self.ram.fill(rec + R_NAME, 0, 16);
        self.ram.write(rec + R_NAME, key);
        self.ram.w32(rec + R_FLAGS, flags);
        for w in [8u32, 9, 0x10, 0xb, 0xd, 0xc, 0xe] {
            self.ram.w32(rec + 4 * w, 0);
        }
        let cursor = self.ram.r32(CURSOR);
        self.model_setup(rec, model, cursor);
        rec
    }

    /// The image entry `i` of the `.ti` at `ti` and its CLUT entry (when its CLUT index is valid).
    fn ti_image(&self, ti: u32, i: i32) -> (u32, Option<u32>) {
        let cluts = self.ram.r16(ti + 4) as i16 as i32;
        let e = (ti as i32 + cluts * 16 + i * 16 + 0x10) as u32;
        let c = self.ram.r16(e + 0xc) as i16 as i32;
        (e, (c >= 0 && c < cluts).then(|| (ti as i32 + c * 16 + 0x10) as u32))
    }

    /// Places the `.ti`'s images and CLUTs in texture memory from block `base` (module header).
    fn ti_place(&mut self, ti: u32, base: u32, flags: u32) {
        let images = self.ram.r16(ti + 6) as i16 as i32;
        let mut cur: i16 = 0;
        for i in 0..images {
            let (e, clut) = self.ti_image(ti, i);
            let f = self.ram.r16(e + 6) & 7;
            let (w, h) = (self.ram.r16(e + 2) as i16 as i32, self.ram.r16(e + 4) as i16 as i32);
            if flags & 8 != 0 {
                match clut {
                    None => self.ram.w16(e, cur as u16),
                    Some(c) => {
                        self.ram.w16(c, cur as u16);
                        cur = cur.wrapping_add(clut_blocks(f) as i16);
                        self.ram.w16(e, cur as u16);
                    }
                }
                cur = cur.wrapping_add(image_blocks(f, w, h) as i16);
            }
            if flags & 0x10 != 0 {
                cur = 0;
                if let Some(c) = clut {
                    self.ram.w16(c, 0);
                    cur = clut_blocks(f) as i16;
                }
                self.ram.w16(e, cur as u16);
                cur = cur.wrapping_add(image_blocks(f, w, h) as i16);
            }
        }
        let off = (base as i16).wrapping_add(self.ram.r16(TEXTURE_BASE) as i16);
        let cluts = self.ram.r16(ti + 4) as i16 as i32;
        for i in 0..images {
            let (e, _) = self.ti_image(ti, i);
            self.ram.w16(e, (self.ram.r16(e) as i16).wrapping_add(off) as u16);
            let f = self.ram.r16(e + 6) & 7;
            self.ram.w16(e + 0xe, buffer_width(f, self.ram.r16(e + 2) as i16 as i32) as u16);
        }
        for c in 0..cluts {
            let ce = ti + 0x10 + 16 * c as u32;
            self.ram.w16(ce, (self.ram.r16(ce) as i16).wrapping_add(off) as u16);
        }
    }

    /// The texture-memory blocks the `.ti`'s images take (only image `upto` when ≥ 0).
    fn ti_blocks(&self, ti: u32, upto: i32, flags: u32) -> i32 {
        let images = self.ram.r16(ti + 6) as i16 as i32;
        let mut total = 0;
        for i in 0..images {
            let (e, clut) = self.ti_image(ti, i);
            if upto >= 0 {
                total = 0;
            }
            let f = self.ram.r16(e + 6) & 7;
            let (w, h) = (self.ram.r16(e + 2) as i16 as i32, self.ram.r16(e + 4) as i16 as i32);
            if flags & 0x10 == 0 {
                if flags & 0x60 == 0 {
                    if clut.is_some() {
                        total += clut_blocks(f);
                    }
                    total += image_blocks(f, w, h);
                }
            } else {
                total = if clut.is_some() { clut_blocks(f) } else { 0 };
                total += image_blocks(f, w, h);
            }
            if i == upto {
                return total;
            }
        }
        total
    }

    /// The set's texture table (module header): its address.
    fn ti_entries(&mut self, ti: u32, base: u32, flags: u32) -> u32 {
        let images = self.ram.r16(ti + 6) as i16 as i32;
        let cluts = self.ram.r16(ti + 4) as i16 as i32;
        let table = heap::alloc_top(&mut self.ram, (images * 0x24 + cluts * 0xc) as u32);
        self.ti_place(ti, base, flags);
        for i in 0..images {
            let (e, clut) = self.ti_image(ti, i);
            let c = self.ram.r16(e + 0xc) as i16 as i32;
            let ent = table + 0x24 * i as u32;
            let cent = (table as i32 + c * 0xc + images * 0x24) as u32;
            self.ram.w32(ent, 0);
            self.ram.w32(ent + 0xc, 0);
            self.ram.w32(ent + 0x10, 0);
            let (w, h) = (self.ram.r16(e + 2) as i16 as i32, self.ram.r16(e + 4) as i16 as i32);
            self.ram.wi32(ent + 0x14, w);
            self.ram.wi32(ent + 0x18, h);
            self.ram.w16(ent + 0x1c, self.ram.r16(e));
            self.ram.w16(ent + 0x1e, PSM[(self.ram.r16(e + 6) & 7) as usize] as u16);
            self.ram.w16(ent + 0x20, self.ram.r16(e + 0xe));
            self.ram.w8(ent + 0x22, log2(w));
            self.ram.w8(ent + 0x23, log2(h));
            if let Some(cl) = clut {
                self.ram.w32(ent, cent);
                self.ram.w16(cent + 6, self.ram.r16(cl));
                self.ram.w16(cent + 8, 0);
            }
        }
        table
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn block_sizes() {
        // a 640×240 8-bit image: 1024 × 256 pages of 128 × 64 → 1024 blocks; a 256-colour CLUT 4
        assert_eq!(image_blocks(1, 640, 240), 0x400);
        assert_eq!(clut_blocks(1), 4);
        assert_eq!(image_blocks(0, 512, 256), 0x100);
        assert_eq!((log2(640), log2(240), log2(3)), (10, 8, 2));
        assert_eq!(buffer_width(1, 640), 10);
    }
}
