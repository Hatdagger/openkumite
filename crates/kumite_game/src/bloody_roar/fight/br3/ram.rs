//! The PS2 game's main memory as the port keeps it (engine addition): 32 MiB, little endian, the executable's data
//! sections loaded at their addresses, addressed as the game addresses it (the top bits of an address are dropped as
//! the console's segments mirror the same memory).
//!
//! State: the whole of it (a snapshot of the RAM is the game's state)

use super::ram_map::{DATA_SECTIONS, LIT4, PAL_CRC32, PAL_DATA_POINTERS, PAL_DELTA, PAL_FLOAT_TAIL, PAL_STRING_BLOCK, RAM_SIZE};

pub struct Ram {
    pub bytes: Vec<u8>,
    pub(super) europe: bool,
}

impl Default for Ram {
    fn default() -> Self {
        Ram { bytes: vec![0; RAM_SIZE], europe: false }
    }
}

#[inline]
fn at(a: u32) -> usize {
    (a & (RAM_SIZE as u32 - 1)) as usize
}

/// A debug watch: writes of a word at this address logged with their backtrace (0: none; `br3vm`'s OKB_BR3WATCH).
/// A debug watch: NaNs written in [lo, hi) logged with their backtrace (the first three; `br3vm`'s OKB_BR3NANWATCH).
pub static NAN_WATCH_LO: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
pub static NAN_WATCH_HI: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
pub static NAN_WATCH_N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
pub static WATCH: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// `WATCH`'s check: a write of `v` at `a` (any width) in the watched word logged with its backtrace.
#[inline]
fn watch(a: u32, v: u32) {
    let w = WATCH.load(std::sync::atomic::Ordering::Relaxed);
    if w != 0 && (a & !3) == (w & !3) {
        log::info!("br3 watch: {a:#x} = {v:#x}\n{}", std::backtrace::Backtrace::force_capture());
    }
}

impl Ram {
    /// The executable's data sections loaded at their addresses from the ELF file `elf` (sections are found by
    /// address in its section headers; Err when one is missing or the file is not an ELF).
    pub fn load_program(&mut self, elf: &[u8]) -> Result<(), String> {
        let u16_at = |o: usize| elf.get(o..o + 2).map(|b| u16::from_le_bytes([b[0], b[1]]));
        let u32_at = |o: usize| elf.get(o..o + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
        if !elf.starts_with(b"\x7fELF") {
            return Err("the program is not an ELF file".into());
        }
        let shoff = u32_at(0x20).ok_or("short ELF")? as usize;
        let shnum = u16_at(0x30).ok_or("short ELF")? as usize;
        // Only apply the regional fixups to the verified European revision.
        self.europe = crate::bloody_roar::base::hash::crc32(elf) == PAL_CRC32;
        for &(addr, size) in &DATA_SECTIONS {
            let source = if self.europe { addr - PAL_DELTA } else { addr };
            let size = if self.europe && addr == LIT4 { size - 4 } else { size };
            let mut found = false;
            for i in 0..shnum {
                let h = shoff + 40 * i;
                let (sa, so, ss) = (u32_at(h + 12).ok_or("short ELF")?, u32_at(h + 16).ok_or("short ELF")? as usize, u32_at(h + 20).ok_or("short ELF")?);
                if sa == source && ss == size {
                    let src = elf.get(so..so + ss as usize).ok_or("a section past the file")?;
                    self.bytes[at(addr)..at(addr) + src.len()].copy_from_slice(src);
                    found = true;
                }
            }
            if !found {
                return Err(format!("the program has no section of {size:#x} bytes at {addr:#x}"));
            }
        }
        if self.europe {
            self.relocate_europe();
        }
        Ok(())
    }

    /// Translate only the in-memory data used by the port. The original file and pack CRC stay intact.
    fn relocate_europe(&mut self) {
        for &(first, count, stride) in PAL_DATA_POINTERS {
            for i in 0..count {
                let slot = first + i * stride;
                let mut target = self.r32(slot) + PAL_DELTA;
                if PAL_STRING_BLOCK.contains(&(target as usize)) {
                    target -= 8;
                }
                self.w32(slot, target);
            }
        }
        // The script and effect handlers in these two tables are 64 bytes earlier on PAL.
        for (first, count) in [(0x1f64a0, 45), (0x1f7510, 16)] {
            for i in 0..count {
                let slot = first + i * 4;
                self.w32(slot, self.r32(slot) + 0x40);
            }
        }
        // The small data has an additional PAL TV label before the script name suffixes.
        // Shift its pointers along with the rest of the block after relocating their targets.
        self.bytes.copy_within(PAL_STRING_BLOCK, PAL_STRING_BLOCK.start - 8);
        self.bytes.copy_within(PAL_FLOAT_TAIL, PAL_FLOAT_TAIL.start + 4);
    }

    #[inline]
    pub fn r8(&self, a: u32) -> u8 {
        self.bytes[at(a)]
    }
    #[inline]
    pub fn r16(&self, a: u32) -> u16 {
        let i = at(a);
        u16::from_le_bytes([self.bytes[i], self.bytes[i + 1]])
    }
    #[inline]
    pub fn r32(&self, a: u32) -> u32 {
        let i = at(a);
        u32::from_le_bytes([self.bytes[i], self.bytes[i + 1], self.bytes[i + 2], self.bytes[i + 3]])
    }
    #[inline]
    pub fn ri32(&self, a: u32) -> i32 {
        self.r32(a) as i32
    }
    #[inline]
    pub fn rf32(&self, a: u32) -> f32 {
        f32::from_bits(self.r32(a))
    }
    #[inline]
    pub fn w8(&mut self, a: u32, v: u8) {
        watch(a, v as u32);
        self.bytes[at(a)] = v;
    }
    #[inline]
    pub fn w16(&mut self, a: u32, v: u16) {
        watch(a, v as u32);
        let i = at(a);
        self.bytes[i..i + 2].copy_from_slice(&v.to_le_bytes());
    }
    #[inline]
    pub fn w32(&mut self, a: u32, v: u32) {
        let i = at(a);
        watch(a, v);
        self.bytes[i..i + 4].copy_from_slice(&v.to_le_bytes());
    }
    #[inline]
    pub fn wi32(&mut self, a: u32, v: i32) {
        self.w32(a, v as u32);
    }
    #[inline]
    pub fn wf32(&mut self, a: u32, v: f32) {
        let lo = NAN_WATCH_LO.load(std::sync::atomic::Ordering::Relaxed);
        if lo != 0 && a >= lo && a < NAN_WATCH_HI.load(std::sync::atomic::Ordering::Relaxed) && !v.is_finite() {
            let n = NAN_WATCH_N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            if n < 3 {
                log::info!("br3 NaN watch: {a:#x} = {v}\n{}", std::backtrace::Backtrace::force_capture());
            }
        }
        self.w32(a, v.to_bits());
    }
    #[inline]
    pub fn r64(&self, a: u32) -> u64 {
        self.r32(a) as u64 | (self.r32(a + 4) as u64) << 32
    }
    #[inline]
    pub fn w64(&mut self, a: u32, v: u64) {
        self.w32(a, v as u32);
        self.w32(a + 4, (v >> 32) as u32);
    }
    #[inline]
    pub fn ri16(&self, a: u32) -> i16 {
        self.r16(a) as i16
    }
    #[inline]
    pub fn ri8(&self, a: u32) -> i8 {
        self.r8(a) as i8
    }
    /// Four floats from `a` (a VU0 vector, as `lqc2` loads it).
    #[inline]
    pub fn rv4(&self, a: u32) -> [f32; 4] {
        [self.rf32(a), self.rf32(a + 4), self.rf32(a + 8), self.rf32(a + 12)]
    }
    #[inline]
    pub fn wv4(&mut self, a: u32, v: [f32; 4]) {
        // (through wf32: the NaN watch sees vectors too)
        for (k, x) in v.iter().enumerate() {
            self.wf32(a + 4 * k as u32, *x);
        }
    }
    /// `n` bytes copied from `src` to `dst` (as the program's word, doubleword and quadword copies do).
    pub fn copy(&mut self, dst: u32, src: u32, n: u32) {
        let v = self.slice(src, n as usize).to_vec();
        self.write(dst, &v);
    }
    /// `n` bytes from `a`.
    pub fn slice(&self, a: u32, n: usize) -> &[u8] {
        let i = at(a);
        &self.bytes[i..(i + n).min(RAM_SIZE)]
    }
    pub fn write(&mut self, a: u32, data: &[u8]) {
        let w = WATCH.load(std::sync::atomic::Ordering::Relaxed);
        if w != 0 && w >= a && w < a.wrapping_add(data.len() as u32) {
            log::info!("br3 watch: {w:#x} written by a block at {a:#x} ({} bytes)\n{}", data.len(), std::backtrace::Backtrace::force_capture());
        }
        let i = at(a);
        let n = data.len().min(RAM_SIZE - i);
        self.bytes[i..i + n].copy_from_slice(&data[..n]);
    }
    pub fn fill(&mut self, a: u32, v: u8, n: usize) {
        let i = at(a);
        let n = n.min(RAM_SIZE - i);
        self.bytes[i..i + n].fill(v);
    }
    /// The NUL-terminated string at `a` (at most 255 bytes).
    pub fn cstr(&self, a: u32) -> String {
        let s = self.slice(a, 256);
        let n = s.iter().position(|&b| b == 0).unwrap_or(s.len());
        String::from_utf8_lossy(&s[..n]).to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pal_fixups_only_touch_the_mapped_tables_and_blocks() {
        let mut ram = Ram::default();
        ram.w32(0x1f8de0, 0x20da10);
        ram.w32(0x1f5520, 0x20c540);
        ram.w32(0x1f65d8, 0x200020); // two halfwords, not a pointer
        ram.w32(0x1f64a0, 0x14a654);
        ram.w32(0x20cc18, 123);
        ram.w32(0x20cc20, 0); // the empty suffix of a fighter script
        ram.w32(0x20c368, 456);
        ram.relocate_europe();
        assert_eq!(ram.r32(0x1f8de0), 0x20da90);
        assert_eq!(ram.r32(0x1f5520), 0x20c5b8);
        assert_eq!(ram.r32(0x1f65d8), 0x200020);
        assert_eq!(ram.r32(0x1f64a0), 0x14a694);
        assert_eq!(ram.r32(0x20cc18), 0);
        assert_eq!(ram.r32(0x20c36c), 456);
    }

    #[test]
    fn us_section_layout_loads_without_relocation() {
        let mut elf = vec![0; 0x40 + DATA_SECTIONS.len() * 40];
        elf[..4].copy_from_slice(b"\x7fELF");
        elf[0x20..0x24].copy_from_slice(&0x40u32.to_le_bytes());
        elf[0x30..0x32].copy_from_slice(&(DATA_SECTIONS.len() as u16).to_le_bytes());
        for (i, (addr, size)) in DATA_SECTIONS.into_iter().enumerate() {
            let h = 0x40 + i * 40;
            let start = elf.len();
            elf[h + 12..h + 16].copy_from_slice(&addr.to_le_bytes());
            elf[h + 16..h + 20].copy_from_slice(&(start as u32).to_le_bytes());
            elf[h + 20..h + 24].copy_from_slice(&size.to_le_bytes());
            elf.resize(start + size as usize, 0);
        }
        let mut ram = Ram::default();
        ram.load_program(&elf).unwrap();
        assert!(!ram.europe);
        assert_eq!(ram.r32(0x1f8de0), 0);
        elf.pop();
        assert!(ram.load_program(&elf).is_err());
    }
}
