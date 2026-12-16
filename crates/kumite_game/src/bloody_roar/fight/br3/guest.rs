//! Run a single fighter under an external referee. The regular two-player scripts
//! still own input buffering, motion, change, AI, cancels and hit reactions.
//! The second object supplies a target. It must never score a second collision.
use super::{title::FightChoice, Machine};

const SLOTS: u32 = 0x001f_54f8;

impl Machine {
    pub(crate) fn guest_start(&mut self, code: &str, costume: u8) -> Option<[u32; 2]> {
        let id = (1..=14).find(|i| self.ram.cstr(self.ram.r32(0x001f_8de0 + i * 4)) == code)?;
        // Keep BR3's script branches and hit confirms. Use its highest skill
        // and the same half-strength weight adjustment as standalone BR3.
        self.cpu_skill[0] = Some(255);
        self.cpu_variety = 2;
        self.fight_start(FightChoice { fighters: [(id, costume), (if id == 1 { 2 } else { 1 }, 0)], stage: 1 });
        let [me, target] = [SLOTS, SLOTS + 4].map(|at| self.ram.r32(at));
        if me == 0 || target == 0 {
            return None;
        }
        // The entrance length varies by character. Wait for both input locks to
        // clear after the opening, rather than starting at a fixed video frame.
        for _ in 0..1500 {
            // Allocate the decision task during round setup. The pad can be
            // handed to a human without recreating the script after the intro.
            self.ram.w16(me + 0xa, 0x10);
            self.ram.w16(target + 0xa, 0);
            self.pads_update([Some(0), Some(0), None, None]);
            self.front_frame();
            self.sound_cmds.clear();
            if self.ram.ri32(me + 0x264) > 0x1e01 && [me, target].iter().all(|f| self.ram.r32(f + 0x110) != 0 && self.ram.r32(f + 0x130) & 0x8003_0005 == 0 && self.ram.r32(f + 0x220) == 1) {
                self.external_match = true;
                self.ram.w32(me + 0x264, 0x1e00);
                return Some([me, target]);
            }
        }
        None
    }

    /// Op 26.05 in a guest fight. Do the per-fighter work from 0x137020 once
    /// each, omitting pair damage, body separation and the hidden stage's walls.
    pub(super) fn guest_contact(&mut self, f: u32) {
        if self.ram.r32(f) & 0x400 == 0 {
            self.ram.w32(f, self.ram.r32(f) | 0x400);
            self.f_1380fc(f);
            self.f_1384e0(f);
            self.begin_contact(f);
            self.f_13a5f4(f);
            self.finish_contact(f, self.ram.r32(f + 0x24));
        }
        self.f_1376f8(f);
    }

    /// The two flags tested together by BR3's hold and escape logic (0x139438).
    pub(crate) fn guest_holds(&self, [attacker, partner]: [u32; 2]) -> bool {
        self.ram.r32(attacker + 0x128) & 0x4000_0000 != 0 && self.ram.r32(partner + 0x128) & 0x0010_0000 != 0
    }

    /// TTM bone table and count for the current role, as in the pose stage.
    pub(crate) fn guest_skeleton(&self, fighter: u32) -> (u32, u32) {
        let model = self.ram.r32(fighter + 0x110);
        let set = self.ram.r32(model + 0x10);
        let table = self.ram.r32(set + super::texsets::R_MODEL);
        (self.ram.r32(table + 0x18), self.ram.r32(table + 0x1c))
    }

    pub(crate) fn guest_position(&mut self, f: u32, x: f32, z: f32) {
        let model = self.ram.r32(f + 0x110);
        let p = f + 0x180;
        self.ram.wf32(p, x);
        self.ram.wf32(p + 8, z);
        self.f_170454(model, p);
    }

    // Keep the regular impact path, including hit confirmation on the attacker,
    // command cancels, gauge awards and the defender's reaction scripts.
    pub(crate) fn guest_impact(&mut self, source: u32, victim: u32, counter: bool, blocked: bool, low: bool) {
        let flags = self.ram.r32(victim + 0x12c);
        let stance = self.ram.r32(victim + 0x128);
        let side = self.f_139fc0(source, victim);
        self.ram.w32(victim + 0x138, side | if counter { 0x0800_0000 } else { 0 });
        self.ram.w32(victim + 0x12c, (flags & !0x83) | if blocked { 1 } else { 0 });
        if blocked {
            self.ram.w32(victim + 0x128, if low { 0x10 } else { 1 });
        }
        let point = self.ram.r32(victim + 0x110) + 0xa0;
        self.f_13aab4(source, victim, if counter { 0x99 } else { 0x80 }, 1, point);
        if blocked {
            self.ram.w32(victim + 0x128, stance);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contact_flags_expire_only_when_the_reaction_ends() {
        let mut vm = Machine::with_ram(Default::default(), Box::new(super::super::GameImage(Default::default())));
        let (fighter, other) = (0x400000, 0x402000);
        vm.ram.w32(fighter + 0x128, 0x1080_8000);
        vm.ram.w32(fighter + 0x12c, 0x3001_4000);
        vm.ram.w32(other + 0x14c, 0x1234_5678);
        vm.begin_contact(fighter);
        vm.finish_contact(fighter, other);
        assert_eq!(vm.ram.r32(fighter + 0x12c), 0x7001_6000);
        assert_eq!(vm.ram.r32(other + 0x14c), 0x1234_5678);

        vm.ram.w32(fighter + 0x128, 1);
        vm.begin_contact(fighter);
        vm.finish_contact(fighter, other);
        assert_eq!(vm.ram.r32(fighter + 0x12c), 0x1001_4000);
        assert_eq!(vm.ram.r32(other + 0x14c), 0);
    }
}
