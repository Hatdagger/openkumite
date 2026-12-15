//! The CPU players' unpredictability (engine addition): the PS2 game's computer opponents choose by weighted random
//! numbers from per-player seeds (the AI block's +0x10, which the program never sets: whatever the pool held) and
//! the C library's `rand`. On a PS2 the players' timing at the menus makes those differ from fight to fight; in the
//! port, the same inputs give the same numbers, so every fight with the same fighters plays the same. With
//! `Machine::cpu_entropy` set (the app: the clock's), each AI block's seed and, at each fight's start, the C
//! library's are drawn from it. `Machine::cpu_variety` (1..4) evens out the AI scripts' weighted choices by that many
//! quarters towards their mean, so a CPU does not keep picking its favourite moves; 0 keeps the game's.
//!
//! State: logic (`Machine::cpu_entropy`, `Machine::cpu_variety`; the seeds go into the game's RAM)

use super::Machine;

/// SplitMix64's step: the next state and its output.
fn splitmix(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

impl Machine {
    /// The CPU skill of the fighter whose AI is deciding (`cpu_fighter`): its slot's own (`cpu_skill`), else the
    /// fight's `skill`.
    pub(crate) fn cpu_skill_of(&self, skill: i32) -> i32 {
        let f = self.cpu_fighter;
        (0..4u32).find(|k| f != 0 && self.ram.r32(0x001f_54f8 + 4 * k) == f).and_then(|k| self.cpu_skill[k as usize]).unwrap_or(skill)
    }

    /// A random word from the entropy (None: the game's own randomness kept).
    fn cpu_draw(&mut self) -> Option<u32> {
        if self.cpu_entropy == 0 {
            return None;
        }
        let mut s = self.cpu_entropy;
        let v = splitmix(&mut s) as u32;
        self.cpu_entropy = s.max(1);
        Some(v)
    }

    /// A CPU player's AI block `ai` set up (0x161df4): its random seed (+0x10) drawn.
    pub(crate) fn cpu_seed_block(&mut self, ai: u32) {
        if let Some(v) = self.cpu_draw() {
            self.ram.w32(ai + 0x10, v);
        }
    }

    /// A fight's start: the C library's seed drawn.
    pub(crate) fn cpu_seed_fight(&mut self) {
        if let Some(v) = self.cpu_draw() {
            let st = self.ram.r32(super::ram_map::LIBC_STATE_PTR) + 0x58;
            self.ram.w32(st, v);
        }
    }

    /// The weights of an AI choice table evened out by the variety: each nonzero weight moved `variety` quarters
    /// of the way to the nonzero weights' mean (4: all equal).
    pub(crate) fn cpu_even_out(&self, w: &mut [i32]) {
        let v = self.cpu_variety.min(4) as i64;
        if v == 0 {
            return;
        }
        let live: Vec<i64> = w.iter().filter(|x| **x > 0).map(|x| *x as i64).collect();
        if live.len() < 2 {
            return;
        }
        let mean = live.iter().sum::<i64>() / live.len() as i64;
        for x in w.iter_mut().filter(|x| **x > 0) {
            let y = *x as i64 + (mean - *x as i64) * v / 4;
            *x = y.max(1) as i32;
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn even_out_keeps_zero_weights_and_flattens() {
        let mut m = crate::bloody_roar::fight::br3::Machine::with_ram(Default::default(), Box::new(NoFiles));
        m.cpu_variety = 4;
        let mut w = [100, 0, 20, 60];
        m.cpu_even_out(&mut w);
        assert_eq!(w, [60, 0, 60, 60]);
        m.cpu_variety = 2;
        let mut w = [100, 0, 20, 60];
        m.cpu_even_out(&mut w);
        assert_eq!(w, [80, 0, 40, 60]);
        m.cpu_variety = 0;
        let mut w = [100, 0, 20, 60];
        m.cpu_even_out(&mut w);
        assert_eq!(w, [100, 0, 20, 60]);
    }

    struct NoFiles;
    impl crate::bloody_roar::fight::br3::GameFiles for NoFiles {
        fn read(&self, _: &str) -> Option<Vec<u8>> {
            None
        }
    }
}
