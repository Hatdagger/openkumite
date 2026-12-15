//! Drive the guest with the converted fighter's own CHR/<code>/0010.SEQ.
//! Only the decision VM runs. The crossover owns both bodies and the clock.
use anyhow::{ensure, Context, Result};
use glam::Vec3;
use kumite_game::bloody_roar::{
    assets::br3::{read_program, safe_path},
    fight::br3::{vm::THREAD, GameFiles, Machine},
};
use kumite_game::crossover::{br3::Fighter, sparring::Decisions, Match, Phase};
use kumite_game::virtua_fighter::vf4::fight::Buttons;
use kumite_sim::crossover::{Level, View};
use std::path::{Path, PathBuf};

struct Disc(PathBuf);
impl GameFiles for Disc {
    fn read(&self, name: &str) -> Option<Vec<u8>> {
        if !safe_path(name) {
            return None;
        }
        std::fs::read(self.0.join(name.to_ascii_uppercase())).ok()
    }
}

pub struct Cpu {
    vm: Box<Machine>,
    fighters: [u32; 2],
    task: u32,
    ai: u32,
    active: bool,
    attack_age: [u32; 2],
    previous: Buttons,
    pub decisions: Decisions,
}

impl Cpu {
    pub fn load(root: &Path, code: &str) -> Result<Self> {
        let program = read_program(root).map_err(anyhow::Error::msg)?;
        let mut vm = Box::new(Machine::new(&program, Box::new(Disc(root.join("game/image00")))).map_err(anyhow::Error::msg)?);
        let id = (1..=14).find(|i| vm.ram.cstr(vm.ram.r32(0x001f_8de0 + i * 4)) == code).context("unknown BR3 CPU character")?;
        // Use properly initialized fighter work areas. The first is a proxy
        // for the opponent. Neither character's motion script is scheduled.
        let mut fighters = [0; 2];
        for (i, f) in fighters.iter_mut().enumerate() {
            vm.battle_add_fighter(i as u32, id, 0);
            *f = vm.ram.r32(0x001f_54f8 + 4 * i as u32);
            ensure!(*f != 0, "missing BR3 {code} fighter script");
            vm.ram.w32(*f, 0x607);
            vm.ram.w32(*f + 0x254, 200);
        }
        let [opponent, me] = fighters;
        vm.ram.w32(me + 0x24, opponent);
        vm.ram.w32(opponent + 0x24, me);
        vm.cpu_skill[1] = Some(200);
        let task = vm.run_script(&format!("CHR/{code}/0010"), 1, 0);
        ensure!(task != 0, "missing BR3 {code} CPU script");
        let ai = vm.ram.r32(task + 0x1c);
        vm.ram.w32(me + 0x28, ai);
        // The parent script passes the fighter in thread 1's r2. The
        // first dispatch installs its event hook and the decision tables.
        let registers = vm.ram.r32(task + 0x18) + THREAD;
        vm.ram.w32(registers + 8, me);
        vm.update_script_task(task, 0);
        ensure!(vm.ram.r32(ai + 0xc) == me, "BR3 {code} CPU initialization failed");
        Ok(Self { vm, fighters, task, ai, active: false, attack_age: [0; 2], previous: Buttons::default(), decisions: Decisions::default() })
    }

    pub fn step(&mut self, game: &Match, fighter: &Fighter, scripted: bool) -> Buttons {
        if game.phase != Phase::Fight || scripted {
            self.active = false;
            self.attack_age = [0; 2];
            self.previous = Buttons::default();
            return Buttons::default();
        }
        if game.changing_form() {
            return Buttons::default();
        }
        let [other, me] = &game.views;
        let delta = other.position - me.position;
        let distance = delta.with_y(0.).length() * 100.;
        let paired = game.grappling().is_some();
        for (i, v) in game.views.iter().enumerate() {
            let f = self.fighters[i];
            let r = &mut self.vm.ram;
            let hit = v.attack.as_ref().or_else(|| v.windup.as_ref().map(|w| &w.0));
            let busy = v.attacking || hit.is_some();
            let stunned = paired || v.down || (i == 1 && fighter.stunned() && !fighter.free());
            // Native watch/guard checks use the action flags, the blow's
            // height and its remaining startup, in addition to range.
            let mut flags = if v.air {
                0x200
            } else if v.crouch {
                0x10
            } else {
                1
            };
            if busy {
                flags |= 0x8000_0000;
            }
            if stunned {
                flags |= 0x8000;
            }
            let height = match hit.map(|a| a.level) {
                Some(Level::Low | Level::SpecialLow | Level::Ground) => 0x450,
                Some(Level::Mid) => 0xc90,
                Some(Level::High) => 0x308,
                None => 0,
            };
            r.w32(f + 0x128, flags);
            r.w32(
                f + 0x12c,
                if busy {
                    0x2_0000
                } else if v.guard {
                    0x1001_4400
                } else {
                    0x1001_4000
                },
            );
            r.w32(
                f + 0x130,
                if stunned {
                    0x8000
                } else if busy {
                    0x0200_0000
                } else {
                    0
                },
            );
            r.w32(f + 0x134, height);
            r.wf32(f + 0x1a8, distance);
            r.wf32(f + 0x1ac, 100. * (v.position.y - game.views[1 - i].position.y));
            r.w32(f + 0x220, if i == 1 { u32::from(fighter.motion()).max(1) } else { 1 });
            r.wi32(f + 0x244, (10000 - v.health) / 50);
            // BR3's comparison windows are 8.8 fixed-point ticks.
            let startup = v.windup.as_ref().map_or(0, |w| w.1);
            self.attack_age[i] = if busy { self.attack_age[i] + 1 } else { 0 };
            r.w32(f + 0x21c, 0x100);
            r.w32(f + 0x26c, self.attack_age[i] << 8);
            r.w32(f + 0x270, if hit.is_some() { (startup + 2) << 8 } else { 0 });
            r.w32(f + 0x274, startup << 8);
            r.w32(f + 0x278, if busy && hit.is_none() { 0x100 } else { 0 });
            r.wi32(f + 0x280, hit.map_or(0, |a| a.damage / 50));
        }
        // Op 2c.c5 compares head and torso positions, in centimetres.
        self.vm.cpu_nodes = Some(game.views.each_ref().map(nodes));
        let f = self.fighters[1];
        self.vm.ram.w16(
            f + 0x12,
            if fighter.hyper() {
                0x31
            } else if fighter.beast() {
                0x21
            } else {
                0
            },
        );
        self.vm.ram.wi32(f + 0x264, fighter.energy());
        if !self.active {
            self.vm.update_script_task(self.task, 0x200);
            self.active = true;
        }
        self.vm.update_script_task(self.task, 0);
        if paired || !fighter.free() {
            self.previous = Buttons::default();
            return Buttons::default();
        }
        let bits = self.vm.ram.r16(self.ai + 0x14);
        let facing_right = delta.dot(game.screen_right) > 0.;
        let pad = translate(bits, facing_right, fighter.can_transform(), distance);
        let back = |p: Buttons| if facing_right { p.left } else { p.right };
        self.decisions.guards += u32::from(pad.g && !self.previous.g);
        self.decisions.retreats += u32::from(back(pad) && !back(self.previous));
        if pad.p != pad.k && !pad.g {
            self.decisions.attacks += 1;
            self.decisions.lows += u32::from(pad.down && pad.k);
        }
        self.previous = pad;
        pad
    }
}

fn nodes(v: &View) -> [[f32; 4]; 2] {
    let head = v.head.unwrap_or(v.position + Vec3::Y * if v.crouch { 1. } else { 1.6 });
    [v.position.lerp(head, 0.65), head].map(|p| (p * 100.).extend(1.).to_array())
}

fn translate(bits: u16, facing_right: bool, ready: bool, distance: f32) -> Buttons {
    let beast = bits & 0x20 != 0;
    if ready && beast {
        return Buttons { p: true, k: true, g: bits & 8 != 0 && bits & 0xc0 != 0, ..Default::default() };
    }
    let mut forward = bits & 0x2000 != 0;
    let mut back = bits & 0x8000 != 0;
    let mut down = bits & 0x4000 != 0;
    let guard = bits & 0x10 != 0;
    let mut kick = bits & 0x40 != 0;
    let mut punch = !kick && (bits & 0x80 != 0 || beast);
    // Native lunges, Beast attacks and strings can cover much more ground
    // than a guest normal. Close the gap instead of swinging at empty air.
    if !guard && (punch || kick) && distance > 155. {
        forward = true;
        back = false;
        down = false;
        punch = false;
        kick = false;
    }
    let (right, left) = if facing_right { (forward, back) } else { (back, forward) };
    Buttons { left, right, down, g: guard && !(punch || kick), p: punch, k: kick, ..Default::default() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_directions_are_relative_and_long_range_strikes_close_in() {
        for right in [true, false] {
            let forward = translate(0x2400, right, true, 110.);
            assert_eq!((forward.right, forward.left), (right, !right));
            let guard = translate(0xc410, right, true, 100.);
            assert!(guard.g && guard.down);
            assert_eq!((guard.right, guard.left), (!right, right));
            let attack = translate(0x4440, right, true, 80.);
            assert!(attack.down && attack.k && !attack.p);
            let close = translate(0x4440, right, true, 310.);
            assert_eq!((close.right, close.left), (right, !right));
            assert!(!close.k && !close.p && !close.down);
        }
    }

    #[test]
    fn only_native_beast_requests_can_trigger_a_change() {
        let change = translate(0x420, false, true, 150.);
        assert!(change.p && change.k && !change.g);
        let hyper = translate(0x4e8, false, true, 150.);
        assert!(hyper.p && hyper.k && hyper.g);
        for (mask, ready) in [(0x420, false), (0x4c0, true)] {
            let normal = translate(mask, false, ready, 100.);
            assert_ne!(normal.p, normal.k);
        }
    }
}
