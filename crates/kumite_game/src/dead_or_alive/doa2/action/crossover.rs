//! Experimental crossover-v1 adapter (OpenKumite's own, not the game's): one DOA2 fighter (side 0) runs the game's
//! frame against a stand-in (side 1, the same fighter's tables) put where the foreign fighter stands. The external
//! match owns health, contacts, walls and rounds; this side's native hits are off ([64FBBA] 2) but for the frames a
//! foreign blow or this side's throw is resolved by the game's own hit code (0x2CAEC0) against the stand-in.
use super::Ac;
use crate::dead_or_alive::doa2;
use crate::dead_or_alive::doa2::chooser::{Common, Fighter};
use crate::dead_or_alive::doa2::commands::{Fight, Side};
use crate::dead_or_alive::doa2::ground::Ground;
use crate::dead_or_alive::doa2::input::Pad;
use crate::dead_or_alive::doa2::vmath::atan2;
use anyhow::{Context, Result};
use glam::Vec3;
use kumite_sim::crossover::{Attack, Contact, Grab, Level, Sweep, View};
use std::{path::Path, sync::Arc};

/// Full health in the game's units (0x274D20's 240).
pub const HEALTH: i32 = 240;
/// A stage number none of the stage-specific code reads (its rows default as stage 6's).
const STAGE: u8 = 6;

#[derive(Clone)]
pub struct Cross {
    pub f: Fight,
    pub d: Arc<[Fighter; 2]>,
    pub c: Arc<Common>,
    /// The fight at its first fighting frame, both standing: a round's start.
    start: Fight,
    br3_cpu: bool,
    tiers: Arc<Vec<Ground>>,
    floor: f32,
    /// Health in basis points of the full health (the external match's).
    pub health: i32,
    before: u16,
    previous: Option<[doa2::vmath::Mat; 16]>,
    /// Per level (b4e: 0/1 high, 2 mid, 3 low) and knockdown: an action of this fighter's own attacks, its damage,
    /// its frames to its first active frame (+0x39 1) and its hold kind (the attack record's +0x18: 0..5 a hold of its
    /// height catches it, even a punch, odd a kick; 0xFFEB.. a miss, 0x2C1A68) and its reaction's rise (Attack::rise).
    proxies: Vec<(u16, bool, u16, u8, u32, i16, f32)>,
    /// Frames until control returns after a clean hit and after a guard, by action.
    recovery: Vec<[u32; 2]>,
    down: u16,
    /// A hold or throw this side started against the stand-in: the stand-in is the partner until both recover.
    pub paired: bool,
    /// The partner's health (basis points) while paired.
    pub partner_health: i32,
    /// A hold took the foreign blow of the last frame: the stand-in is the held partner.
    pub held: bool,
    /// The foreign blow to resolve in the next frame: the stand-in's action, lethal, blocked, the damage.
    blow: Option<(u16, bool, bool, i32)>,
    throw: bool,
    /// This side's hold (state 5, +0x39 1) touched the foreign body: in the next frame the game's hold test (0x2C1A68)
    /// takes the stand-in's blow.
    touched: bool,
    /// This side's blow connected on the foreign fighter: in the next frame the stand-in takes it by the game's hit code.
    struck: bool,
    /// The stand-in strikes the foreign blow begun or live (its proxy, Self::stand_in): its name, and whether it was
    /// live since.
    live: Option<(String, bool)>,
    /// The stand-in's pad bits of the last frame.
    before_in: u16,
}

fn json(root: &Path, name: &str) -> Result<serde_json::Value> {
    serde_json::from_slice(&kumite_fs::read(&root.join(name))?).with_context(|| format!("{name}: not JSON"))
}

impl Cross {
    /// Fighter `name` (the pack's gameplay name: `kasumi`), character id `chr` (5 Kasumi), costume `costume`, from the
    /// pack's game root, standing on a flat floor at `floor` metres; `cpu`: the game's own CPU plays it (crate::dead_or_alive::doa2::cpu).
    pub fn load(root: &Path, name: &str, chr: u8, costume: u8, floor: f32, cpu: bool) -> Result<Self> {
        Self::load_inner(root, name, chr, costume, floor, cpu, false)
    }

    /// BR3 plays its own poses but needs DOA2's hit and guard durations. Tekken
    /// chooses its own reaction records and needs only the original move proxies.
    pub fn load_for_br3(root: &Path, name: &str, chr: u8, costume: u8, floor: f32, cpu: bool) -> Result<Self> {
        Self::load_inner(root, name, chr, costume, floor, cpu, true)
    }

    fn load_inner(root: &Path, name: &str, chr: u8, costume: u8, floor: f32, cpu: bool, versus_br3: bool) -> Result<Self> {
        let index = json(root, "motion/index.json")?;
        let mot = |n: &str| -> Result<doa2::mot::Mot> {
            let file = index[n].as_str().with_context(|| format!("motion/index.json: no {n}"))?;
            Ok(doa2::mot::Mot(kumite_fs::read(&root.join("motion").join(file))?))
        };
        let fighter = || -> Result<Fighter> {
            let mut d = Fighter::from_json(&json(root, &format!("gameplay/{name}.json"))?).with_context(|| format!("gameplay/{name}.json: not a fighter's"))?;
            d.mot = mot(name)?;
            Ok(d)
        };
        let d = [fighter()?, fighter()?];
        let mut c = Common::from_json(&json(root, "gameplay/common.json")?).context("gameplay/common.json: not the common tables")?;
        c.mot = mot("common")?;
        c.camera.bytes = kumite_fs::read(&root.join("gameplay/camera.bin"))?;
        let tiers = vec![flat(floor)?];
        let m = doa2::round::Match { chr: [chr; 2], costume: [costume; 2], stage: STAGE, seed: 0xE3FB_C9E7, blink: [54, 120], cpu: [cpu, false] };
        let mut f = doa2::round::start(&m, &c, &tiers[0]);
        let br3_cpu = cpu && versus_br3;
        if br3_cpu {
            // Use the native input task's higher difficulty and its VS progression
            // (SLUS-20071 0x4F05D8: difficulty 2, stage index 2 gives level 6).
            (f.e520, f.e4cc, f.e4d5) = (2, 2, 6);
        }
        // the intro and GET READY, both sides idle, until the fight's first frame with both standing
        for _ in 0..3000 {
            doa2::frame(&mut f, [&d[0], &d[1]], &c, &tiers, [Pad::default(); 2], None);
            if f.e4e1 == 1 && f.x2eb3 == 2 && f.sides.iter().all(|s| s.state == 0) {
                break;
            }
        }
        anyhow::ensure!(f.e4e1 == 1, "the Dead or Alive 2 fight did not start");
        let measure_stun = versus_br3;
        let mut proxies = Vec::new();
        let mut recovery = vec![[0; 2]; d[0].actions.len()];
        let down = (0..d[0].actions.len() as u16).find(|&a| d[0].actions[usize::from(a)][2] == 0xC).unwrap_or(0);
        for (k, r) in d[0].actions.iter().enumerate() {
            let Some(at) = d[0].attacks.get(usize::from(r[3])) else { continue };
            if !(2..=3).contains(&r[2]) || at.damage == 0 {
                continue;
            }
            // State 0xC before standing means a knockdown. The rise is the peak
            // height of the hips (bone 2) relative to their initial height.
            let probes = if measure_stun { 2 } else { 1 };
            for (blocked, duration) in recovery[k].iter_mut().take(probes).enumerate() {
                let mut g = f.clone();
                if measure_stun {
                    // Don't let a CPU move, evade or guard during a clean-hit probe.
                    g.sides[0].b0 = 1;
                }
                // Settle into standing or low FREE before contact, then release the pad.
                let free = if at.level & 3 == 3 { 0x4080 } else { 0x80 };
                if blocked == 1 {
                    for _ in 0..6 {
                        (g.fdab, g.e5a6, g.fbba) = (1, 5, 2);
                        doa2::frame(&mut g, [&d[0], &d[1]], &c, &tiers, [Pad::from_pad(free, free), Pad::default()], None);
                    }
                }
                land(&mut Ac { f: &mut g, d: [&d[0], &d[1]], c: &c }, k as u16, false);
                let ground = g.sides[0].pos[1];
                let hips = |g: &doa2::commands::Fight| g.sides[0].sk.bones[2].0[3][1] - ground;
                let (first, mut top, mut struck) = (hips(&g), hips(&g), false);
                for n in 0..240 {
                    (g.fdab, g.e5a6, g.fbba) = (1, 5, if n == 0 { 0 } else { 2 });
                    let pad = if n == 0 && blocked == 1 { Pad::from_pad(free, free) } else { Pad::default() };
                    doa2::frame(&mut g, [&d[0], &d[1]], &c, &tiers, [pad, Pad::default()], None);
                    top = top.max(hips(&g));
                    struck |= g.sides[0].state != 0;
                    if struck && matches!(g.sides[0].state, 0 | 0xC) {
                        if measure_stun {
                            *duration = n;
                        }
                        break;
                    }
                }
                if blocked == 0 {
                    proxies.push((u16::from(at.level & 3), g.sides[0].state == 0xC, k as u16, at.damage, 0, at.hold, top / first - 1.0));
                }
            }
        }
        for p in &mut proxies {
            let mut g = f.clone();
            Ac { f: &mut g, d: [&d[0], &d[1]], c: &c }.set_action(p.2, 1, 0);
            super::move_start(&mut g, [&d[0], &d[1]], &c);
            while p.4 < 60 && g.sides[1].b39 == 0 && g.sides[1].action == p.2 {
                (g.fdab, g.e5a6, g.fbba) = (1, 5, 2);
                doa2::frame(&mut g, [&d[0], &d[1]], &c, &tiers, [Pad::default(); 2], None);
                p.4 += 1;
            }
        }
        let mut x = Self {
            start: f.clone(),
            br3_cpu,
            f,
            d: Arc::new(d),
            c: Arc::new(c),
            tiers: Arc::new(tiers),
            floor,
            health: 10000,
            before: 0,
            previous: None,
            proxies,
            recovery,
            down,
            paired: false,
            partner_health: 10000,
            held: false,
            blow: None,
            throw: false,
            touched: false,
            struck: false,
            live: None,
            before_in: 0,
        };
        x.reset(Vec3::new(0.8, floor, 0.0), Vec3::new(-0.8, floor, 0.0));
        Ok(x)
    }

    /// The CPU at the game's hardest: the options' VERY HARD ([64E520] 3) at the top level ([64E4D5] 7, the
    /// level tables' last: 0x80 >> level, 7 - level), for a match of CPUs alone. Kept by every round's restart.
    pub fn hardest_cpu(&mut self) {
        for f in [&mut self.start, &mut self.f] {
            (f.e520, f.e4d5) = (doa2::cpu::HARDEST_DIFFICULTY, doa2::cpu::HARDEST_LEVEL);
        }
    }

    fn a(&mut self) -> Ac<'_> {
        Ac { f: &mut self.f, d: [&self.d[0], &self.d[1]], c: &self.c }
    }

    /// A round's start at `at` facing `opponent`.
    pub fn reset(&mut self, at: Vec3, opponent: Vec3) {
        self.f = self.start.clone();
        self.health = 10000;
        (self.paired, self.blow, self.throw, self.held, self.struck, self.live, self.before_in, self.touched) = (false, None, false, false, false, None, 0, false);
        self.set_floor(at.y);
        self.place(at, opponent);
    }

    /// Reset the fighters and keep the CPU's decision stream across rounds.
    pub(crate) fn next_round(&mut self, at: Vec3, opponent: Vec3) {
        let rng = self.f.rng;
        self.reset(at, opponent);
        if self.br3_cpu {
            self.f.rng = rng;
        }
    }

    pub fn set_floor(&mut self, floor: f32) {
        if floor != self.floor
            && let Ok(g) = flat(floor)
        {
            self.floor = floor;
            self.tiers = Arc::new(vec![g]);
        }
    }

    pub fn place(&mut self, at: Vec3, opponent: Vec3) {
        self.previous = None;
        let way = u32::from(way(opponent - at));
        let s = &mut self.f.sides[0];
        s.pos = at.to_array();
        (s.b14, s.b18, s.b1c) = (way, way, way);
        self.stand_in(&View { position: opponent, forward: at - opponent, ..Default::default() });
    }

    pub fn position(&self) -> Vec3 {
        Vec3::from(self.f.sides[0].pos)
    }

    /// The stand-in at `other`'s place and facing, with its health, playing what the foreign fighter does as this
    /// fighter's own actions (crossover decision, docs/crossover.md "DOA2's own CPU"): down when it is down, standing as
    /// the round started when it stands again, the proxy of a foreign blow (Self::proxy) from its first active frame
    /// when one goes live; the reactions to this side's blows are the game's (Self::connected).
    fn stand_in(&mut self, other: &View) {
        let me = self.view_of(1);
        // the foreign blow coming (the frames to its first live frame) or live (0)
        let blow = other.windup.as_ref().map(|(a, n)| (a, *n)).or(other.attack.as_ref().map(|a| (a, 0)));
        // the next foreign blow: another move, or a windup after the live frames (a string's next blow)
        if blow.is_none_or(|(a, left)| self.live.as_ref().is_some_and(|(name, was)| *name != a.name || left > 0 && *was)) {
            self.live = None;
        }
        if let Some((_, was)) = &mut self.live {
            *was |= other.attack.is_some();
        }
        if other.down && !me.down && !me.air {
            let down = self.down;
            self.a().set_action(down, 1, 0);
            super::move_start(&mut self.f, [&self.d[0], &self.d[1]], &self.c);
        } else if !other.down && !other.air && (me.down || me.air) {
            self.f.sides[1] = self.start.sides[1];
        } else if let Some((a, left)) = blow.filter(|_| self.live.is_none() && !me.down && !me.air) {
            // its first active frame with the foreign blow's: begun as many frames before it, else run ahead
            if let Some((action, startup)) = self.proxy(a).filter(|p| left <= p.1) {
                self.strike(action, startup - left);
                self.live = Some((a.name.clone(), false));
            }
        }
        let way = u32::from(way(other.forward));
        let health = (other.health * HEALTH / 10000).clamp(0, HEALTH) as u16;
        let s = &mut self.f.sides[1];
        s.pos = [other.position.x, s.pos[1].max(self.floor), other.position.z];
        (s.b14, s.b18, s.b1c, s.health) = (way, way, way, health);
        s.place = [[s.pos[0], s.pos[1] + 1.0, s.pos[2]]; 2];
        // 0x295BB8 reads the foe's head bone before this frame poses it: the foreign head, not the round start's
        if let Some(h) = other.head {
            s.sk.bones[1] = doa2::vmath::Mat::IDENTITY;
            s.sk.bones[1].translate(h.to_array());
        }
    }

    /// This fighter's attack of `attack`'s level (a knockdown one for a knockdown, its reaction's rise nearest the foreign
    /// one's), a strike its holds catch (hold kind
    /// 0..5), of the same limb (a T4 blow's volume ends at a hand, bones 5..12, or a foot: its word 11 byte 0) and
    /// nearest damage; its startup.
    fn proxy(&self, attack: &Attack) -> Option<(u16, u32)> {
        let level = match attack.level {
            Level::High => 0,
            Level::Mid | Level::Ground => 2,
            Level::Low | Level::SpecialLow => 3,
        };
        let kick = attack.kick;
        let best = |knock: Option<bool>| {
            self.proxies
                .iter()
                .filter(|x| (x.0 == level || (level == 0 && x.0 == 1)) && knock.is_none_or(|k| x.1 == k))
                .min_by_key(|x| {
                    let holdable = (0..6).contains(&x.5);
                    // a knockdown's reaction as its own game's: the nearest rise (a launch for a launch, never for a blow down)
                    let rise = attack.rise.filter(|_| x.1).map_or(0, |r| ((x.6 - r).abs() * 1000.0) as i32);
                    (rise, !holdable, holdable && kick.is_some_and(|k| (x.5 & 1 == 1) != k), (i32::from(x.3) * 10000 / HEALTH - attack.damage).abs())
                })
                .map(|x| (x.2, x.4))
        };
        best(Some(attack.knockdown)).or(best(None))
    }

    /// The stand-in strikes with `action`, `skip` frames into it (run on a copy of the fight).
    fn strike(&mut self, action: u16, skip: u32) {
        self.a().set_action(action, 1, 0);
        super::move_start(&mut self.f, [&self.d[0], &self.d[1]], &self.c);
        if skip == 0 {
            return;
        }
        let mut f = self.f.clone();
        for _ in 0..skip {
            (f.fdab, f.e5a6, f.fbba) = (1, 5, 2);
            doa2::frame(&mut f, [&self.d[0], &self.d[1]], &self.c, &self.tiers, [Pad::default(); 2], None);
        }
        if f.sides[1].action == action {
            self.f.sides[1] = f.sides[1];
        }
    }

    /// One fight frame: `pad` this side's and the stand-in's PS2 pad bits; `hits` the game's hit code on; `foreign` the
    /// foreign fighter's body.
    fn frame(&mut self, pad: [u16; 2], hits: bool, foreign: &[Sweep]) {
        let pads = [Pad::from_pad(pad[0], self.before), Pad::from_pad(pad[1], self.before_in)];
        (self.before, self.before_in) = (pad[0], pad[1]);
        // no damage taken off ([64FDAB] 1), the round clock held ([64E5A6] 5), no hits unless asked ([64FBBA] 2)
        (self.f.fdab, self.f.e5a6, self.f.fbba) = (1, 5, if hits { 0 } else { 2 });
        let sk = &self.f.sides[0].sk;
        self.previous = Some(std::array::from_fn(|i| if i == 15 { sk.root } else { sk.bones[i] }));
        let taken = |s: &Side| s.fd78.wrapping_add(s.fd80);
        let was = taken(&self.f.sides[1]);
        doa2::frame(&mut self.f, [&self.d[0], &self.d[1]], &self.c, &self.tiers, pads, None);
        // the counters rise by the damage and drain back afterwards: only a rise is damage
        let dealt = (taken(&self.f.sides[1]).wrapping_sub(was) as i32).max(0);
        self.partner_health = (self.partner_health - dealt * 10000 / HEALTH).max(0);
        // the stand-in's body is not the foreign one: a touch on it is not a hit, either side's; a hold's spheres (state
        // 5, +0x39 1) are tested on the foreign body as the hit task (0x278790) tests them on the foe's shapes
        if !self.paired && self.f.sides[1].b32 == 0 {
            let s = &mut self.f.sides[0];
            let holding = s.state == 5 && s.b39 == 1;
            let touch = holding
                && (0..15).any(|i| {
                    let slot = if s.sc.e440 == -1 { usize::from(doa2::skeleton::PAIRS[i]) } else { i };
                    s.sc.hp19[slot][0] == 1
                        && s.sk.hit_radius[i] >= 0.0
                        && foreign.iter().any(|b| doa2::skeleton::touch_sphere(s.sk.hits[i], [b.to.x, b.to.y, b.to.z, 0.0], s.sk.hit_radius[i] + b.radius))
                });
            if s.b3e == 1 || touch {
                (s.b3e, s.sc.e438) = (u8::from(touch), 0);
            }
            self.touched = touch;
            self.f.sides[1].b3e = 0;
        }
        self.f.sides[1].health = self.f.sides[1].e4e8;
    }

    /// A frame against `other`: `buttons` FREE / P / K and the directions on the screen (`right` toward `screen_right`).
    /// A foreign blow taken (Self::hit) or a throw begun (Self::begin_throw) is resolved in it by the game's hit code.
    pub fn step(&mut self, buttons: [bool; 3], dirs: [bool; 4], other: &View, screen_right: Vec3) {
        if !self.paired {
            self.stand_in(other);
        }
        let toward_right = (other.position - self.position()).dot(screen_right) > 0.0;
        let [left, right, up, down] = dirs;
        let (forward, back) = if toward_right { (right, left) } else { (left, right) };
        // the game's forward is left when [64DCA8] is 1
        let (l, r) = if self.f.sides[0].facing == 1 { (forward, back) } else { (back, forward) };
        let bit = |on: bool, b: u16| if on { b } else { 0 };
        // (the CPU's side takes no pad: it picks its actions itself, 0x2040C8)
        let cpu = self.f.sides[0].b0 == 0;
        let pad = if cpu { 0 } else { bit(l, 0x8000) | bit(down, 0x4000) | bit(r, 0x2000) | bit(up, 0x1000) | bit(buttons[0], 0x80) | bit(buttons[1], 0x10) | bit(buttons[2], 0x20) };
        // the stand-in guards (FREE) while the foreign fighter guards, crouches (down) while it crouches
        let stand_in = bit(other.guard && !self.paired, 0x80) | bit(other.crouch && !self.paired, 0x4000);
        self.held = false;
        let blow = self.blow.take();
        if let Some((action, lethal, _, _)) = blow {
            land(&mut self.a(), action, lethal);
        }
        let throw = std::mem::take(&mut self.throw);
        // a paired action runs the game's hits phase as the original does: its throws advance and deal damage there
        let paired = self.paired;
        let struck = std::mem::take(&mut self.struck);
        let touched = std::mem::take(&mut self.touched);
        if touched {
            self.partner_health = other.health;
        }
        self.frame([pad, stand_in], blow.is_some() || throw || paired || struck || touched, &other.hurt);
        let thrown = self.f.sides[1].b32 == 1 && self.f.sides[0].b32 == 0;
        if touched && thrown && !self.paired {
            (self.held, self.paired) = (true, true);
        }
        if let Some((_, _, blocked, damage)) = blow {
            self.held = thrown;
            if thrown {
                self.paired = true;
            } else if !blocked {
                self.health = (self.health - damage).max(0);
            }
        }
        if throw && thrown {
            self.paired = true;
        }
        // her health is the match's: at 0 the game's own K.O. runs (0x2D51E0, then scene 2's 0x2C7A8C: the loser goes
        // down, only the winner acts) and her reaction ends in the K.O. fall (0x1A6 / 0x1A7)
        self.f.sides[0].health = ((self.health * HEALTH + 9999) / 10000).clamp(0, HEALTH) as u16;
        // the match owns the K.O.'s length, its replay and the win: the game's K.O. scene (0x267E88) never ends here
        if self.f.ed14 == 2 {
            self.f.ed78 = self.f.ed78.max(2);
        }
    }

    /// A frame with the pad idle (entrances, results): the CPU (+0 0) takes no turn either.
    pub fn pose_step(&mut self, other: &View) {
        let cpu = std::mem::replace(&mut self.f.sides[0].b0, 1);
        self.step([false; 3], [false; 4], other, Vec3::X);
        self.f.sides[0].b0 = cpu;
    }

    /// This side's throw reaching (state 0x10, +0x39 1: 0x2CF490).
    fn throwing(&self) -> bool {
        let s = self.f.sides[0];
        s.state == 0x10 && s.b39 == 1
    }

    /// The throw this side would land now on the stand-in: the game's reach test (0x2CF490) on a copy of the fight.
    pub fn grab(&self, other: &View) -> Option<Grab> {
        if self.paired || !self.throwing() {
            return None;
        }
        let mut f = self.f.clone();
        let mut a = Ac { f: &mut f, d: [&self.d[0], &self.d[1]], c: &self.c };
        let g = &self.tiers[0];
        a.hits(g);
        (a.f.sides[1].b32 == 1).then(|| Grab {
            low: false,
            name: format!("doa2_{:03x}", self.f.sides[0].action),
            volumes: other.hurt.iter().map(|h| Sweep { radius: h.radius + 0.01, ..*h }).collect(),
        })
    }

    /// The throw lands in the next frame, on the stand-in at the partner's place with its health.
    pub fn begin_throw(&mut self, other: &View) {
        self.stand_in(other);
        (self.throw, self.paired, self.partner_health) = (true, true, other.health);
    }

    pub fn pair_recovered(&self) -> bool {
        let [a, b] = self.f.sides;
        let ground = |s: &Side| s.pos[1] <= self.floor + 0.03;
        a.state == 0 && (b.state == 0 || b.state == 0xC || b.b32 == 0) && ground(&b)
    }

    pub fn release(&mut self, position: Vec3, facing: Vec3, health: i32, down: bool) {
        self.previous = None;
        self.paired = false;
        self.health = health.max(0);
        let s = &mut self.f.sides[0];
        s.pos = position.with_y(self.floor).to_array();
        let way = u32::from(way(facing));
        (s.b14, s.b18, s.b1c) = (way, way, way);
        let a = if down { self.down } else { 0 };
        self.a().set_action(a, 0, 0);
        super::move_start(&mut self.f, [&self.d[0], &self.d[1]], &self.c);
    }

    pub fn shift(&mut self, d: Vec3) {
        let s = &mut self.f.sides[0];
        for (p, d) in s.pos.iter_mut().zip(d.to_array()) {
            *p += d;
        }
        // Boundary and push corrections happen after the native pose
        // was sampled. Translate that pose and its shapes together, never
        // the preceding frame's start of sweep.
        let sk = &mut s.sk;
        let matrices = sk.bones.iter_mut().chain([&mut sk.root]).map(|bone| &mut bone.0[3]);
        for h in matrices.chain(&mut sk.hits).chain(&mut sk.spheres).chain(sk.capsules.iter_mut().flatten()).chain(&mut sk.joints) {
            for (p, d) in h.iter_mut().zip(d.to_array()) {
                *p += d;
            }
        }
    }

    /// Both sides moved (a paired action against a wall).
    pub fn pair_shift(&mut self, d: Vec3) {
        for s in &mut self.f.sides {
            for (p, d) in s.pos.iter_mut().zip(d.to_array()) {
                *p += d;
            }
        }
    }

    /// The flat ground this side stands on.
    pub fn ground(&self) -> &Ground {
        &self.tiers[0]
    }

    pub fn grounded(&self) -> bool {
        self.f.sides[0].pos[1] <= self.floor + 0.03
    }

    pub fn body(&self) -> Vec<Sweep> {
        self.hurt(0)
    }

    // Native hit slots are written only while live. Their stored positions
    // can be from another attack or even the world origin. Evaluate this
    // frame's offset on the last bone, also when a hit slot first turns on.
    fn sweep(&self, p: usize, slot: usize, to: Vec3, radius: f32) -> Sweep {
        let sk = &self.f.sides[p].sk;
        let mut from = to;
        if let Some(old) = self.previous.as_ref().filter(|_| p == 0) {
            let m = if slot == 15 { sk.root } else { sk.bones[slot] };
            let local = m.rigid_inverse().apply(to.to_array(), 1.);
            from = Vec3::from_slice(&old[slot].apply([local[0], local[1], local[2]], 1.)[..3]);
        }
        Sweep { from, to, radius }
    }

    fn hurt(&self, p: usize) -> Vec<Sweep> {
        let s = &self.f.sides[p];
        let mut v = Vec::new();
        for j in 0..16 {
            let centre = |point| Vec3::from_slice(&doa2::skeleton::body_point(s, j, point)[..3]);
            let pair = if s.sc.e440 == -1 { usize::from(*doa2::skeleton::PAIRS.get(j).unwrap_or(&(j as u8))) } else { j };
            match s.sc.hp20.get(pair).map(|k| k[0]) {
                Some(1) if s.sk.radius[j] >= 0.0 => {
                    let c = centre(s.sk.spheres[j]);
                    v.push(self.sweep(p, j, c, s.sk.radius[j]));
                }
                Some(3) if s.sk.cap_radius[j] >= 0.0 => {
                    let [a, b] = s.sk.capsules[j].map(|pos| self.sweep(p, j, centre(pos), s.sk.cap_radius[j]));
                    v.extend(a.along(b));
                }
                _ => {}
            }
        }
        v
    }

    pub fn view(&self) -> View {
        self.view_of(0)
    }

    /// Side `p`'s view: 1 the stand-in (the partner of this side's throw or hold).
    pub fn view_of(&self, p: usize) -> View {
        let s = self.f.sides[p];
        let striking = p == 0 && !self.paired && (2..=3).contains(&s.state) && s.sc.e438 == 0;
        let active = striking && s.b39 == 1;
        // DOA2's input task decrements 0x64DD18 during startup. The
        // first sample of a new action can still contain the old timer.
        let starting = striking && s.b39 == 0 && s.action == s.gd40 && (1..=s.gd00).contains(&s.gd18);
        let attack = self.d[0].attacks.get(usize::from(self.d[0].actions.get(usize::from(s.action)).map_or(0xFF, |r| r[3]))).filter(|_| (active || starting) && s.b32 == 0).map(|at| {
            let pair = |i: usize| if s.sc.e440 == -1 { usize::from(*doa2::skeleton::PAIRS.get(i).unwrap_or(&(i as u8))) } else { i };
            let damage = i32::from(at.damage) * 10000 / HEALTH;
            let [stun, guard_stun] = self.recovery.get(usize::from(s.action)).copied().unwrap_or_default();
            let limbs = (0..15).filter(|&i| active && s.sc.hp19[pair(i)][0] == 1 && s.sk.hit_radius[i] >= 0.0);
            let knocks = self.proxies.iter().any(|x| x.2 == s.action && x.1);
            Attack {
                name: format!("doa2_{:03x}", s.action),
                level: match at.level & 3 {
                    0 | 1 => Level::High,
                    2 => Level::Mid,
                    _ => Level::Low,
                },
                damage,
                native_damage: i32::from(at.damage),
                impulses: None,
                turn: None,
                limb: limbs.clone().next().unwrap_or_default() as u32,
                stun,
                knockdown: knocks,
                counter_knockdown: knocks,
                rise: None,
                counter_stun: stun,
                guard_stun,
                // the counter blows' 1.25 (0x2CDBD0)
                kick: (0..6).contains(&at.hold).then_some(at.hold & 1 != 0),
                counter_damage: damage * 125 / 100,
                unblockable: false,
                volumes: limbs.map(|i| self.sweep(p, i, Vec3::from_slice(&s.sk.hits[i][..3]), s.sk.hit_radius[i])).collect(),
            }
        });
        let (attack, windup) = if starting { (None, attack.map(|a| (a, u32::from(s.gd18)))) } else { (attack, None) };
        let way = s.b1c as i32;
        let floor = self.floor;
        // a knocked side (state 9) is in the air until its pelvis is low
        let low = s.sk.bones[2].0[3][1] - floor < 0.45;
        View {
            position: Vec3::from(s.pos).with_y(s.pos[1].max(floor)),
            forward: Vec3::new(doa2::vmath::cos16(way), 0.0, -doa2::vmath::sin16(way)),
            health: if p == 0 { self.health } else { self.partner_health },
            crouch: s.b34 != 0,
            guard: s.b41 != 0 || s.state == 7,
            down: s.state == 0xC || (s.state == 9 && low) || (s.state == 0xD && (0x40..0x68).contains(&s.action)),
            air: s.pos[1] > floor + 0.05 || (s.state == 9 && !low),
            attacking: (2..=3).contains(&s.state),
            invulnerable: (0xA..=0xB).contains(&s.state) && s.b4b == 1 || s.state == 0xF || s.b32 == 1,
            hurt: self.hurt(p),
            attack,
            head: Some(Vec3::from_slice(&s.sk.bones[1].0[3][..3])),
            windup,
        }
    }

    /// This side's blow connected on the foreign fighter: the stand-in takes it in the next frame (the game's reaction,
    /// or its guard while the foreign fighter guards), as the game's CPU sees its blows land.
    pub fn connected(&mut self) {
        let s = &mut self.f.sides[0];
        (s.b3e, s.sc.e438) = (1, 1);
        self.struck = true;
    }

    /// A foreign blow: in the next frame the stand-in strikes with this fighter's own attack of its level (a knockdown
    /// one for a knockdown) and the game's hit code picks the reaction, guard or hold. The damage is the match's (none
    /// when a hold takes it).
    pub fn hit(&mut self, hit: &Contact, attacker: &View) {
        // (her hold took this blow in this frame already)
        if self.paired {
            return;
        }
        let Some((action, _)) = self.proxy(&hit.attack) else { return };
        self.stand_in(attacker);
        self.partner_health = attacker.health;
        let lethal = !hit.blocked && self.health - hit.attack.damage <= 0;
        self.blow = Some((action, lethal, hit.blocked, hit.attack.damage));
    }

    /// The fighter's entrance (the 7th of its win list, 0x2C6E10's VERSUS rule) at `at` facing `forward`.
    pub fn intro(&mut self, at: Vec3, forward: Vec3) -> u32 {
        self.place(at, at + forward);
        let a = super::intro_action(&self.f, &self.c, 0);
        self.pose(a)
    }

    /// One of the fighter's win poses (its list's first three, 0x2C6400).
    pub fn victory(&mut self, pick: usize) -> u32 {
        let chr = self.f.sides[0].chr;
        let list = self.c.fight.win_lists.iter().find(|r| r.0 == chr).map_or(self.c.fight.win_none, |r| r.2);
        let a = list[pick % 3];
        // 0x2C7648 without its push off the walls (the match's arena keeps her place): turned to the point her pose's
        // view faces (0x21EBE0, [x2a84] its record), +0x3A 0, [64FB68] 3; then that view (camera mode 11, 0x219E7C)
        if let Some(e) = doa2::camera::win_eye(&mut self.f, &self.c, &self.tiers[0], 0, a) {
            let s = &mut self.f.sides[0];
            let w = u32::from(atan2(-(e[2] - s.pos[2]), e[0] - s.pos[0]));
            (s.b14, s.b1c, s.b3a, s.fb68) = (w, w, 0, 3);
        }
        let frames = self.pose(a);
        if (self.f.cam.x2a84 as i8) >= 0 {
            self.f.cam.request(0xB, Some([1 << 16, 3, 0, u32::from(self.f.cam.x2a84), 0, 0]));
        }
        frames
    }

    /// The game's camera (eye, target, vertical field of view in radians) as its last frame left it.
    pub fn camera(&self) -> (Vec3, Vec3, f32) {
        let k = &self.f.cam;
        (Vec3::from(k.e480), Vec3::from(k.e490), k.e4a0.to_radians())
    }

    fn pose(&mut self, a: u16) -> u32 {
        if a == 0xFFFF || usize::from(a) >= self.d[0].actions.len() {
            return 180;
        }
        self.a().set_action(a, 0, 0);
        super::move_start(&mut self.f, [&self.d[0], &self.d[1]], &self.c);
        // its length: until the action ends, on a copy
        let mut f = self.f.clone();
        let tiers = &self.tiers;
        (1..600)
            .find(|_| {
                (f.fdab, f.e5a6, f.fbba) = (1, 5, 2);
                doa2::frame(&mut f, [&self.d[0], &self.d[1]], &self.c, tiers, [Pad::default(); 2], None);
                f.sides[0].action != a
            })
            .unwrap_or(600)
            .max(60)
    }
}

/// The stand-in's blow `action` lands on this side in the next frame's hits, `lethal` knocking out.
fn land(a: &mut Ac, action: u16, lethal: bool) {
    let state = a.d[1].actions.get(usize::from(action)).map_or(3, |r| r[2] as u8);
    let s = a.me(1);
    (s.action, s.next, s.state, s.b39, s.b3e, s.b49, s.b32, s.b3c) = (action, doa2::commands::NONE, state, 1, 1, 1, 0, 0);
    a.throw_kind(1);
    // the bridge already marked this side's own blow; the stand-in's is the one that lands here
    a.me(0).b3e = 0;
    // a lethal blow knocks out (0x2CB3B8: the health under the damage)
    a.me(0).health = if lethal { 1 } else { a.s(0).e4e8 };
}

/// The way (u16 angle) of direction `d`: 0 along +x, a quarter turn toward -z.
fn way(d: Vec3) -> u16 {
    atan2(-d.z, d.x)
}

fn flat(floor: f32) -> Result<Ground> {
    Ground::plane(floor).context("flat ground")
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn costume_and_fighter_follow_the_same_arena_plane() {
        for floor in [-0.0028, 0.0, 1.0, 4.0] {
            let g = flat(floor).unwrap();
            assert_eq!(g.height(-1.2, 1.5), floor);
            assert_eq!(g.cell_height(-1.2, 1.5), floor);
        }
        assert!(flat(f32::NAN).is_err());
    }

    #[test]
    #[ignore = "requires OK_DOA2_ASSETS from a local game disc"]
    fn only_the_cpu_continues_its_decisions_between_rounds() {
        let root = std::env::var_os("OK_DOA2_ASSETS").unwrap();
        for cpu in [true, false] {
            let mut d = Cross::load_for_br3(Path::new(&root), "ayane", 13, 0, 0., cpu).unwrap();
            if cpu {
                assert_eq!((d.f.e520, d.f.e4cc, d.f.e4d5), (2, 2, 6));
            }
            let initial = d.f.rng;
            d.f.rand();
            let advanced = d.f.rng;
            assert_ne!(initial, advanced);
            d.next_round(Vec3::X, Vec3::NEG_X);
            assert_eq!(d.f.rng, if cpu { advanced } else { initial });
            d.reset(Vec3::X, Vec3::NEG_X);
            assert_eq!(d.f.rng, initial);
        }
    }

    #[test]
    fn ways_turn_as_the_game_places_its_sides() {
        // round::place: side 0 at way 0 faces +x
        assert_eq!(way(Vec3::X), 0);
        assert_eq!(way(Vec3::NEG_Z), 0x4000);
        let w = i32::from(way(Vec3::new(0.6, 0.0, 0.8)));
        assert!((doa2::vmath::cos16(w) - 0.6).abs() < 0.01 && (doa2::vmath::sin16(w) + 0.8).abs() < 0.01);
    }
}
