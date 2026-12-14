//! The PS2 game's memory pool (engine addition): one first-fit ring of blocks over the heap, as the game allocates
//! (the addresses it hands out are the game's own).
//!
//! State: in the RAM (the pool header at `POOL`, the block headers in the heap)
//!
//! A block is a 16-byte header [next, prev, size (header included), in use] then its data; the pool header is
//! [cursor, sentinel block (next, prev, size 0, in use 1), the pool's size]. `alloc` rounds the request up to 16, walks
//! the ring from the cursor to the first free block whose data holds it and splits off the rest unless it is under
//! 0x50 bytes; the cursor moves to the block after the one handed out. `free` merges the block with free neighbours
//! and moves the cursor to the merged block.

use super::ram::Ram;
use super::ram_map::{HEAP_BASE, HEAP_SIZE, POOL};

/// The pool over `[base, base + size)`: one free block.
pub fn init(ram: &mut Ram, base: u32, size: u32) {
    ram.fill(base, 0, size as usize);
    let sentinel = POOL + 4;
    ram.w32(POOL + 0x10, 1);
    ram.w32(POOL + 8, base);
    ram.w32(POOL + 4, base);
    ram.w32(POOL + 0xc, 0);
    ram.w32(base + 0xc, 0);
    ram.w32(base + 4, sentinel);
    ram.w32(base, sentinel);
    ram.w32(base + 8, size);
    ram.w32(POOL + 0x14, size);
    ram.w32(POOL, base);
}

/// The game's pool at its start.
pub fn init_game(ram: &mut Ram) {
    init(ram, HEAP_BASE, HEAP_SIZE);
}

/// `n` bytes from the pool: the block's data address, 0 when nothing is free that big.
pub fn alloc(ram: &mut Ram, n: u32) -> u32 {
    let need = n.wrapping_add(0xf) & !0xf;
    let start = ram.r32(POOL);
    let mut b = start;
    loop {
        if ram.r32(b + 0xc) == 0 {
            let size = ram.r32(b + 8).wrapping_sub(0x10);
            if need <= size {
                let rest = size - need;
                if rest < 0x50 {
                    ram.w32(b + 0xc, 1);
                } else {
                    let nb = b + need + 0x10;
                    ram.w32(nb + 0xc, 0);
                    ram.w32(nb + 4, b);
                    ram.w32(nb, ram.r32(b));
                    ram.w32(nb + 8, rest);
                    let next = ram.r32(b);
                    ram.w32(next + 4, nb);
                    ram.w32(b + 8, need + 0x10);
                    ram.w32(b, nb);
                    ram.w32(b + 0xc, 1);
                }
                ram.w32(POOL, ram.r32(b));
                return b + 0x10;
            }
        }
        b = ram.r32(b);
        if b == start {
            log::warn!("br3 heap: no block of {n:#x} bytes");
            return 0;
        }
    }
}

/// Gives the block whose data is at `p` back (`p` = 0 or a block not in use: logged, nothing done).
pub fn free(ram: &mut Ram, p: u32) {
    let p = p & 0x0fff_ffff;
    if p == 0 {
        log::warn!("br3 heap: free of a null pointer");
        return;
    }
    let b = p - 0x10;
    let prev = ram.r32(p - 0xc);
    let next = ram.r32(p - 0x10);
    let after = ram.r32(next);
    if ram.r32(p - 4) == 0 {
        log::warn!("br3 heap: free of {p:#x}, not in use");
        return;
    }
    ram.w32(p - 4, 0);
    ram.w32(POOL, b);
    let merged = if ram.r32(prev + 0xc) == 0 {
        ram.w32(POOL, prev);
        ram.w32(prev, ram.r32(b));
        ram.w32(prev + 8, ram.r32(prev + 8).wrapping_add(ram.r32(p - 8)));
        ram.w32(next + 4, prev);
        prev
    } else {
        b
    };
    if ram.r32(next + 0xc) == 0 {
        ram.w32(merged, ram.r32(next));
        ram.w32(merged + 8, ram.r32(merged + 8).wrapping_add(ram.r32(next + 8)));
        ram.w32(after + 4, merged);
    }
}

/// The largest block's data size less 0x10 (what one more allocation could get), scanning the whole ring.
pub fn largest_free(ram: &Ram) -> u32 {
    let sentinel = POOL + 4;
    let mut b = ram.r32(sentinel);
    let mut best = 0u32;
    while b != sentinel {
        if ram.r32(b + 0xc) == 0 {
            best = best.max(ram.r32(b + 8).wrapping_sub(0x20));
        }
        b = ram.r32(b);
    }
    best
}

/// `n` bytes taken from the top of the largest free block (texture tables and other long-lived data: they stay out
/// of the way of the blocks `alloc` hands out from the bottom).
pub fn alloc_top(ram: &mut Ram, n: u32) -> u32 {
    let need = n.wrapping_add(0xf) & !0xf;
    let sentinel = POOL + 4;
    let (mut best, mut best_size) = (0u32, 0u32);
    let mut b = ram.r32(sentinel);
    while b != sentinel {
        if ram.r32(b + 0xc) == 0 && ram.r32(b + 8) > best_size {
            best = b;
            best_size = ram.r32(b + 8);
        }
        b = ram.r32(b);
    }
    if best == 0 || best_size < need + 0x20 {
        log::warn!("br3 heap: no block of {n:#x} bytes at the top");
        return 0;
    }
    let data = best + (best_size - need);
    let nb = data - 0x10;
    ram.w32(data - 4, 1);
    ram.w32(data - 0xc, best);
    ram.w32(nb, ram.r32(best));
    ram.w32(data - 8, need + 0x10);
    let next = ram.r32(best);
    ram.w32(next + 4, nb);
    ram.w32(best + 8, best_size - need - 0x10);
    ram.w32(best, nb);
    data
}

/// The block at `p` given back and `n` bytes taken again (its data moved when the new block is elsewhere).
pub fn realloc(ram: &mut Ram, p: u32, n: u32) -> u32 {
    let p = p & 0x0fff_ffff;
    let need = n.wrapping_add(0xf) & !0xf;
    if p == 0 {
        return alloc(ram, need);
    }
    free(ram, p);
    let q = alloc(ram, need);
    if q != p && q != 0 {
        let data = ram.slice(p, need as usize).to_vec();
        ram.write(q, &data);
    }
    q
}

/// `n` bytes on a 64-byte boundary (texture data: the GS's transfers start on one).
pub fn alloc64(ram: &mut Ram, n: u32) -> u32 {
    let need = n.wrapping_add(0xf) & !0xf;
    let p = alloc(ram, need);
    if p & 0x3f == 0 {
        return p;
    }
    let prev = ram.r32(p - 0xc);
    free(ram, p);
    let grow = ram.r32(prev + 8).wrapping_sub((p & 0x3f).wrapping_sub(0x30));
    realloc(ram, prev + 0x10, grow);
    alloc(ram, need)
}

/// A pool of `count` records of `size` bytes (rounded to 16, each behind a link word) in one block: [first free,
/// the block's start, count, size, records…]; its address.
pub fn records(ram: &mut Ram, count: u32, size: u32) -> u32 {
    let rs = size.wrapping_add(0xf) & !0xf;
    let p = alloc(ram, (rs + 4) * count + 0x10);
    ram.w32(p + 0xc, rs);
    ram.w32(p + 8, count);
    let first = p + 0x10;
    ram.w32(p + 4, first);
    ram.w32(p, first);
    let mut r = first;
    for _ in 1..count.max(1) {
        let next = r + rs + 4;
        ram.w32(r, next);
        r = next;
    }
    ram.w32(r, 0);
    p
}

/// A record from a `records` pool: the record's data (after its link word), 0 when none is free.
pub fn take_record(ram: &mut Ram, pool: u32) -> u32 {
    let r = ram.r32(pool);
    if r == 0 {
        return 0;
    }
    ram.w32(pool, ram.r32(r));
    r + 4
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alloc_split_free_merge() {
        let mut ram = Ram::default();
        init(&mut ram, 0x10_0000, 0x1000);
        let a = alloc(&mut ram, 0x20);
        let b = alloc(&mut ram, 0x30);
        assert_eq!((a, b), (0x10_0010, 0x10_0040));
        free(&mut ram, a);
        // the freed block is found again first (the cursor is on it)
        assert_eq!(alloc(&mut ram, 0x10), 0x10_0010);
        free(&mut ram, b);
        assert_eq!(alloc(&mut ram, 0x2000), 0, "bigger than the pool");
    }
}
