//! The PS2 game's tasks (engine addition): every running thing (a script VM, a sprite, a screen) is a task in one ring
//! the frame walks in order, each with an update function called once a frame.
//!
//! State: in the RAM (the ring's 32 bucket sentinels at `TASK_HEAD`, the tasks in the heap)
//!
//! A task is [next, prev, update, owner] then its data (`create` hands out the data's address). The ring holds 32
//! sentinels 16 bytes apart (update 0), one per priority: a task of priority p goes in before sentinel p + 1, at the
//! end of bucket p, so the frame runs the buckets in order and each bucket in creation order. `remove` unlinks it and
//! gives it back to its owner's free list, or to the pool when it has none.

use super::heap;
use super::ram::Ram;
use super::ram_map::{TASK_BUCKETS, TASK_HEAD};

/// The ring of the 32 bucket sentinels (the game's start).
pub fn init(ram: &mut Ram) {
    for k in 0..32u32 {
        let node = TASK_HEAD + 16 * k;
        ram.w32(node, TASK_HEAD + 16 * ((k + 1) % 32));
        ram.w32(node + 4, TASK_HEAD + 16 * ((k + 31) % 32));
        ram.w32(node + 8, 0);
        ram.w32(node + 12, 0);
    }
}

/// A task of priority `prio` (its bucket: prio + 1 mod 32 is the sentinel it goes before) running `update`, with
/// `size` bytes of data: the data's address, 0 when the pool is full.
pub fn create(ram: &mut Ram, prio: i32, update: u32, size: u32) -> u32 {
    let node = heap::alloc(ram, size + 0x10);
    if node == 0 {
        return 0;
    }
    let k = (prio + 1).rem_euclid(32) as u32;
    let at = ram.r32(TASK_BUCKETS + 16 * k);
    let next = ram.r32(at);
    ram.w32(node, next);
    ram.w32(node + 4, at);
    ram.w32(next + 4, node);
    ram.w32(at, node);
    ram.w32(node + 8, update);
    ram.w32(node + 12, 0);
    node + 0x10
}

/// `create` at the front of bucket `prio` (right after its sentinel): it runs before the bucket's other tasks.
pub fn create_front(ram: &mut Ram, prio: i32, update: u32, size: u32) -> u32 {
    let node = heap::alloc(ram, size + 0x10);
    if node == 0 {
        return 0;
    }
    let at = TASK_HEAD + 16 * prio as u32;
    let next = ram.r32(at);
    ram.w32(node, next);
    ram.w32(node + 4, at);
    ram.w32(next + 4, node);
    ram.w32(at, node);
    ram.w32(node + 8, update);
    ram.w32(node + 12, 0);
    node + 0x10
}

/// A task running `update` with `size` bytes of data put in right after the task whose data is at `after` (it runs
/// next, in that task's bucket): the data's address, 0 when the pool is full.
pub fn create_after(ram: &mut Ram, after: u32, update: u32, size: u32) -> u32 {
    let node = heap::alloc(ram, size + 0x10);
    if node == 0 {
        return 0;
    }
    let at = after - 0x10;
    let next = ram.r32(at);
    ram.w32(node, next);
    ram.w32(node + 4, at);
    ram.w32(next + 4, node);
    ram.w32(at, node);
    ram.w32(node + 8, update);
    ram.w32(node + 12, 0);
    node + 0x10
}

/// Unlinks the task whose data is at `data` and gives its memory back (module header).
pub fn remove(ram: &mut Ram, data: u32) {
    let next = ram.r32(data - 0x10);
    let prev = ram.r32(data - 0xc);
    ram.w32(prev, next);
    ram.w32(next + 4, prev);
    let owner = ram.r32(data - 4);
    if owner == 0 {
        heap::free(ram, data - 0x10);
    } else {
        ram.w32(data - 0x14, ram.r32(owner));
        ram.w32(owner, data - 0x14);
    }
}

/// The tasks in ring order as (data address, update), sentinels left out: what the frame runs (`run` in the
/// caller: an update may add or remove tasks, so the walk follows the links as they are when it gets there).
pub fn next_task(ram: &Ram, node: u32) -> u32 {
    ram.r32(node)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn buckets_keep_priority_then_creation_order() {
        let mut ram = Ram::default();
        heap::init(&mut ram, 0x30_0000, 0x10000);
        init(&mut ram);
        let a = create(&mut ram, 5, 0xA, 0x10);
        let b = create(&mut ram, 1, 0xB, 0x10);
        let c = create(&mut ram, 5, 0xC, 0x10);
        let mut order = Vec::new();
        let mut n = ram.r32(TASK_HEAD);
        while n != TASK_HEAD {
            if ram.r32(n + 8) != 0 {
                order.push(ram.r32(n + 8));
            }
            n = ram.r32(n);
        }
        assert_eq!(order, [0xB, 0xA, 0xC]);
        remove(&mut ram, a);
        let _ = (b, c);
        let mut n = ram.r32(TASK_HEAD);
        let mut left = Vec::new();
        while n != TASK_HEAD {
            if ram.r32(n + 8) != 0 {
                left.push(ram.r32(n + 8));
            }
            n = ram.r32(n);
        }
        assert_eq!(left, [0xB, 0xC]);
    }
}
