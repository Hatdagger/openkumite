//! Adapter to crossover-v1. The external match owns contacts, walls and rounds.
use super::*;
use kumite_sim::crossover::{Attack, Contact, Level, Sweep, View};

impl Stage {
    pub fn crossover_external_arena(&mut self) {
        self.walls.clear();
        self.ring = None;
        self.walled = false;
        self.breakable = false;
    }

    /// Existing closed-arena sweep; full-height walls never permit ring-out.
    pub fn crossover_wall_position(&self, from: Vec3, to: Vec3, radius: f32) -> Vec3 {
        let steps = (from.with_y(0.0).distance(to.with_y(0.0)) / 0.05).ceil().clamp(1.0, 512.0) as u32;
        let delta = (to - from) / steps as f32;
        let mut at = from.with_y(self.floor_y + 0.9);
        for _ in 0..steps {
            let prev = at;
            at += delta.with_y(0.0);
            for wall in &self.walls {
                at += wall.push(at, prev, radius);
            }
        }
        at.with_y(to.y)
    }

    /// Native low-body floor test, shared with a foreign fighter's hurt spheres.
    pub fn crossover_ringout(&self, body: &[Sweep]) -> bool {
        let Some([x0, x1, z0, z1]) = self.ring else { return false };
        body.iter().any(|b| b.radius > 0.0 && (b.to.x < x0 || b.to.x > x1 || b.to.z < z0 || b.to.z > z1) && b.to.y <= self.floor_y + b.radius + 0.01)
    }
}

impl Fight {
    pub fn crossover_grab(&self, s: &Setup) -> Option<kumite_sim::crossover::Grab> {
        let f = &self.f[0];
        let m = s.info(0, &f.mot.name)?;
        let a = m.attack?;
        if f.hit_done
            || !(8..=10).contains(&a.hit_level)
            || !matches!(f.state, State::Attack | State::Throw)
            || (f.mot.f as i32) < m.hit_start.unwrap_or(1)
            || (f.mot.f as i32) >= m.hit_end.unwrap_or(0)
        {
            return None;
        }
        Some(kumite_sim::crossover::Grab {
            low: false,
            name: f.mot.name.clone(),
            volumes: (0..26).filter(|i| f.atk & (1 << i) != 0).map(|i| Sweep { from: f.cur[i], to: f.acur[i], radius: f.r[i] }).collect(),
        })
    }

    /// Slot one is the authored partner of the throw, not a separately running
    /// opponent. Its pose is retargeted onto the foreign fighter's own model.
    pub fn crossover_begin_throw(&mut self, s: &Setup, other: &View) -> bool {
        self.stance(s, 1);
        self.f[1].pos = other.position;
        self.f[1].yaw = atan2f(-other.forward.x, -other.forward.z);
        self.f[1].hp = (other.health * MAX_HP + 9999) / 10000;
        self.f[1].fresh = true;
        self.build(s, 1);
        self.f[0].throw_hit = true;
        self.throw_connect(s, 0, 0);
        self.f[1].state == State::Thrown
    }

    pub fn crossover_pair_step(&mut self, s: &Setup, pads: [Buttons; 2]) {
        self.phase = Phase::Fight;
        self.step(s, pads);
    }

    pub fn crossover_pair_recovered(&self) -> bool {
        self.f[0].state.free() && (self.f[1].state.free() || self.f[1].state == State::Down) && !self.f[1].air
    }

    pub fn crossover_release(&mut self, s: &Setup, position: Vec3, facing: Vec3, health: i32, down: bool) {
        self.stance(s, 0);
        self.f[0].pos = position;
        self.f[0].yaw = atan2f(-facing.x, -facing.z);
        self.f[0].hp = (health.max(0) * MAX_HP + 9999) / 10000;
        if down {
            self.down(s, 0, "VFX_TD_NORMAL");
        }
        self.f[0].fresh = true;
        self.build(s, 0);
    }

    pub fn crossover_fences(&self) -> [bool; 24] {
        self.broken
    }
    pub fn crossover_restore_fences(&mut self, broken: [bool; 24]) {
        self.broken = broken;
    }

    /// Resolve a foreign body against the original finite-height polygons. The
    /// same broken-panel state is used by VF4's driver and by stage rendering.
    pub fn crossover_external_walls(&mut self, s: &Setup, body: &[Sweep], breaks: bool) -> (Vec3, bool) {
        let mut push = Vec3::ZERO;
        let mut broken = false;
        for wall in &s.stage.walls {
            if self.broken[wall.segment] {
                continue;
            }
            let mut touched = false;
            for b in body {
                let p = wall.push(b.to, b.from, b.radius);
                touched |= p.length_squared() > 1e-8;
                if p.x.abs() > push.x.abs() {
                    push.x = p.x;
                }
                if p.z.abs() > push.z.abs() {
                    push.z = p.z;
                }
            }
            if touched && wall.breakable && breaks {
                self.broken[wall.segment] = true;
                broken = true;
            }
        }
        (push, broken)
    }

    pub fn crossover_stage(&mut self, s: &Setup, judge: bool) -> bool {
        self.walls(s, 0);
        judge && self.ringout(s, 0)
    }

    pub fn crossover_intro(&mut self, s: &Setup, position: Vec3, pick: usize) -> u32 {
        let poses = s.cameras.intros.get(s.fighters[0].char_id);
        let name = poses
            .and_then(|p| p.get(pick % p.len().max(1)))
            .and_then(|p| s.name_of(0, p.motion))
            .map(str::to_string)
            .or_else(|| s.fighters[0].bank.motions.iter().find(|m| m.name.ends_with("_TOJYO_A")).map(|m| m.name.clone()));
        self.f[0].pos = position;
        self.f[0].vel = Vec3::ZERO;
        self.f[0].air = false;
        self.f[0].launch = None;
        if let Some(name) = name {
            self.play(s, 0, &name, false, End::None, Some(State::Win));
            self.build(s, 0);
            self.f[0].mot.len.max(1) as u32
        } else {
            0
        }
    }

    pub fn crossover_defeat(&mut self, s: &Setup) -> u32 {
        let name = s.fighters[0].bank.motions.iter().find(|m| m.name.ends_with("_MAKE")).map(|m| m.name.clone());
        self.f[0].vel = Vec3::ZERO;
        self.f[0].launch = None;
        self.f[0].air = false;
        self.f[0].pos.y = s.stage.floor_y;
        if let Some(name) = name {
            self.play(s, 0, &name, false, End::None, Some(State::Win));
        } else {
            self.stance(s, 0);
        }
        self.f[0].mot.len.max(1) as u32
    }

    pub fn crossover_victory(&mut self, s: &Setup, pick: usize) -> u32 {
        let list: Vec<String> = s.cameras.winners.get(s.fighters[0].char_id).into_iter().flatten().take(3).filter_map(|p| s.name_of(0, p.motion).map(str::to_string)).collect();
        if let Some(name) = list.get(pick % list.len().max(1)) {
            self.play(s, 0, name, false, End::None, Some(State::Win));
            self.winner = Some(0);
            self.f[0].vel = Vec3::ZERO;
            self.f[0].launch = None;
            self.f[0].air = false;
            self.f[0].pos.y = s.stage.floor_y;
            self.f[0].mot.len.max(1) as u32
        } else {
            180
        }
    }

    pub fn crossover_pose_step(&mut self, s: &Setup) {
        self.frame += 1;
        self.tick(s, 0, None);
        self.build(s, 0);
    }

    pub fn crossover_step(&mut self, s: &Setup, pad: Buttons, other: &View, screen_right: Vec3) {
        self.f[1].pos = other.position;
        self.f[1].yaw = atan2f(-other.forward.x, -other.forward.z);
        self.f[1].crouch = other.crouch;
        self.f[1].air = other.air;
        self.f[1].state = if other.down {
            State::Down
        } else if other.attacking {
            State::Attack
        } else if other.crouch {
            State::Crouch
        } else {
            State::Stand
        };
        self.dist = self.f[0].pos.distance(other.position);
        self.dir = screen_right;
        self.phase = Phase::Fight;
        self.step_driver(s, [pad, Buttons::default()], true);
    }

    /// Move the root and its current collision sample together after world constraints.
    pub fn crossover_pair_shift(&mut self, delta: Vec3) {
        for f in &mut self.f {
            f.pos += delta;
            for p in f.cur.iter_mut().chain(f.acur.iter_mut()) {
                *p += delta;
            }
        }
    }

    pub fn crossover_shift(&mut self, delta: Vec3) {
        let f = &mut self.f[0];
        f.pos += delta;
        for p in &mut f.cur {
            *p += delta;
        }
        for p in &mut f.acur {
            *p += delta;
        }
    }

    pub fn crossover_place(&mut self, s: &Setup, position: Vec3, opponent: Vec3) {
        self.f[0].pos = position;
        self.f[0].yaw = self.f[0].facing_to(opponent);
        self.f[0].fresh = true;
        self.build(s, 0);
    }

    pub fn crossover_body(&self) -> Vec<Sweep> {
        let f = &self.f[0];
        // As in VF4's own body resolver, attacking spheres strike but never push.
        (0..26).filter(|&i| f.r[i] > 0.0 && f.atk & (1 << i) == 0).map(|i| Sweep { from: f.cur[i], to: f.cur[i], radius: f.r[i] }).collect()
    }

    pub fn crossover_view(&self, s: &Setup) -> View {
        self.crossover_view_at(s, 0)
    }

    pub fn crossover_view_at(&self, s: &Setup, i: usize) -> View {
        let f = &self.f[i];
        let info = s.info(i, &f.mot.name);
        let active = !f.hit_done && matches!(f.state, State::Attack | State::Throw) && info.is_some_and(|m| f.mot.f as i32 >= m.hit_start.unwrap_or(1) && (f.mot.f as i32) < m.hit_end.unwrap_or(0));
        // Match Fight::resolve. Only the first grounded frame uses
        // the counter pose. Later frames and airborne hits use the two
        // displayed samples, including movement resolved by the arena.
        let first = !f.air && info.and_then(|m| m.hit_start).is_some_and(|start| f.mot.f as i32 == start);
        let attack = info.and_then(|m| m.attack.map(|a| (m, a))).filter(|(_, a)| active && a.attr & 4 == 0 && !(8..=10).contains(&a.hit_level)).map(|(m, a)| Attack {
            name: f.mot.name.clone(),
            level: match a.hit_level {
                0 | 1 => Level::High,
                3 | 5 | 12 => Level::Low,
                6 => Level::SpecialLow,
                11 | 13 => Level::Ground,
                _ => Level::Mid,
            },
            damage: f.damage.unwrap_or(a.damage).max(0) * 10000 / MAX_HP,
            native_damage: f.damage.unwrap_or(a.damage).max(0),
            impulses: Some(crossover_impulses(s, a)),
            turn: None,
            limb: 0,
            stun: m.windows.map_or(0, |w| w.hit).max(0) as u32,
            counter_stun: m.windows.map_or(0, |w| w.counter).max(0) as u32,
            guard_stun: self.guard_lock(i, m, a.hit_level, a.damage).max(0) as u32,
            kick: None,
            counter_damage: f.damage.unwrap_or(a.damage).max(0) * 10000 / MAX_HP * 150 / 100,
            counter_knockdown: a.flags & 0x4000_0000 == 0 && (a.flags & (0x400 | 0x800 | 0x1000) != 0 || (a.damage * 3 / 2 >= 30 && a.flags & 0x8000 == 0)),
            rise: None,
            knockdown: a.flags & (0x400 | 0x800) != 0 || (a.damage >= 30 && a.flags & 0x8000 == 0),
            unblockable: a.flags & 0x10000 != 0,
            volumes: (0..26)
                .filter(|i| f.atk & (1 << i) != 0)
                .map(|i| {
                    let (from, to) = if first { (f.cur[i], f.acur[i]) } else { (f.prev[i], f.cur[i]) };
                    Sweep { from, to, radius: f.r[i] }
                })
                .collect(),
        });
        View {
            position: f.pos,
            forward: forward(f.yaw),
            health: f.hp.max(0) * 10000 / MAX_HP,
            crouch: f.crouch,
            guard: !f.back_turned && (matches!(f.state, State::Guard | State::Blockstun) || (f.state.free() && f.guarding)),
            down: matches!(f.state, State::Down | State::Landed),
            air: f.air,
            attacking: matches!(f.state, State::Attack | State::Throw),
            invulnerable: matches!(f.state, State::Thrown | State::Escape | State::Ko),
            hurt: (0..26).filter(|&i| f.r[i] > 0.0).map(|i| Sweep { from: f.prev[i], to: f.cur[i], radius: f.r[i] }).collect(),
            attack,
            head: None,
            windup: None,
        }
    }

    pub fn crossover_connected(&mut self, s: &Setup, blocked: bool, counter: bool) {
        self.f[0].hit_done = true;
        self.f[0].struck = 2;
        if let Some(info) = s.info(0, &self.f[0].mot.name).cloned() {
            self.result_recovery(0, &info, if counter { 2 } else { usize::from(!blocked) });
        }
    }

    pub fn crossover_hit(&mut self, s: &Setup, hit: &Contact, attacker: Vec3) {
        let damage = (hit.attack.damage * MAX_HP / 10000).max(1);
        let crouch = self.f[0].crouch;
        if !hit.blocked {
            self.f[0].hp = (self.f[0].hp - damage).max(0);
        }
        let airborne = self.f[0].air || self.f[0].state == State::Falling;
        let down = !hit.blocked && (hit.attack.knockdown || airborne || self.f[0].hp == 0);
        let group = if hit.blocked {
            GUARD + usize::from(crouch)
        } else if self.f[0].hp == 0 {
            KO
        } else if airborne {
            AIR
        } else if down {
            (if hit.counter { DOWN_CH } else { DOWN }) + usize::from(crouch)
        } else {
            NORMAL + usize::from(crouch)
        };
        let fallback = if hit.blocked {
            "GU_TA_00"
        } else if down {
            TD_SET[0]
        } else {
            "K_UFYARA1"
        };
        let (name, reaction_flags) = self.reaction(s, 0, 0, group, crouch, self.f[0].air).filter(|(n, _)| s.motion(0, n).is_some()).unwrap_or_else(|| (fallback.into(), 0));
        self.play(
            s,
            0,
            &name,
            false,
            if down { End::Fall } else { End::Stance },
            Some(if hit.blocked {
                State::Blockstun
            } else if down {
                State::Falling
            } else {
                State::Hitstun
            }),
        );
        let f = &mut self.f[0];
        let lock = if hit.blocked { hit.attack.guard_stun } else { hit.attack.stun };
        f.stun = if lock == 0 { damage * 4 / 5 + 8 } else { lock as i32 };
        // Keep the same rear-hit and airborne orientation as native VF4.
        // Turning a back reaction toward the attacker reverses its root motion.
        if !airborne {
            f.yaw = f.facing_to(attacker) + if f.back_turned { PI } else { 0.0 };
        }
        let away = (f.pos - attacker).with_y(0.0).normalize_or_zero();
        // Native VF4 energy/weight scaling and the chosen reaction's launch
        // overrides; the normal tick owns takeoff, gravity, landing and rise.
        let weight = s.common.weights.get(s.fighters[0].char_id).copied().unwrap_or((70.0, 1.0));
        let class = s.common.knock.first().copied().unwrap_or_default();
        let energy = sqrtf(damage.max(0) as f32 / 30.0) * 0.075 * class.energy_mult;
        let speed = sqrtf(energy / (weight.0 * 0.17 + 20.0));
        f.vel = away * speed;
        f.ex = if hit.blocked { 0.0 } else { 2.0 * f.vel.x };
        if down && reaction_flags & 0x3_0000 != 0 {
            f.air = false;
            f.launch = None;
            f.vel = Vec3::ZERO;
            f.ex = 0.0;
            f.pos.y = s.stage.floor_y;
        } else if down {
            let (angle, energy) = s.common.launch.get(&name).copied().unwrap_or((class.angle_normal, energy * class.launch_normal));
            let angle = angle.min(0x3e00) as f32 / 65536.0 * TAU;
            let speed = sqrtf(energy / (weight.0 * 0.17 + 20.0));
            let mut velocity = away * (speed * cosf(angle)) + Vec3::Y * (speed * sinf(angle));
            if let Some(mul) = s.info(0, &name).and_then(|m| m.air).map(|a| a.vmul).filter(|m| *m != 0.0) {
                velocity.y *= mul;
            }
            if airborne {
                f.vel = velocity;
                f.launch = None;
            } else {
                f.launch = Some(velocity);
                f.vel = Vec3::ZERO;
            }
            f.launch_min = weight.1;
            f.juggle += 1;
        }
        f.knock = 20;
        f.flash = 10;
        f.last_dmg = damage;
        f.wall_hit = false;
        // A foreign knockdown is the shared fence-breaking category.
        f.breaks = down;
    }
}

/// Crossover force policy: VF4's class energy at a shared 70 kg reference mass.
/// Standing slides use its 0.4 friction (including the extra X slide); launches
/// retain the native Tekken vertical reaction, with horizontal travel bounded
/// by the source class's ballistic distance. These are ceilings, never boosts.
fn crossover_impulses(s: &Setup, attack: crate::virtua_fighter::vf4::data::Attack) -> [kumite_sim::crossover::Impulse; 3] {
    let class = s.common.knock.get(if attack.class == 1 { 0 } else { attack.class }).or(s.common.knock.first()).copied().unwrap_or_default();
    let energy = sqrtf(attack.damage.max(0) as f32 / 30.0) * 30.0 * 0.0025 * class.energy_mult;
    let speed = |factor: f32| sqrtf((energy * factor).max(0.0) / (70.0 * 0.17 + 20.0));
    [0, 1, 2].map(|result| {
        let counter = result == 1;
        let down = result != 2
            && if counter {
                attack.flags & 0x4000_0000 == 0 && (attack.flags & (0x400 | 0x800 | 0x1000) != 0 || (attack.damage * 3 / 2 >= 30 && attack.flags & 0x8000 == 0))
            } else {
                attack.flags & (0x400 | 0x800) != 0 || (attack.damage >= 30 && attack.flags & 0x8000 == 0)
            };
        if down {
            let elevation = (if counter { class.angle_counter } else { class.angle_normal }).clamp(-0x3e00, 0x3e00) as f32 / 65536.0 * TAU;
            let velocity = speed(if counter { class.launch_counter } else { class.launch_normal });
            let horizontal = (velocity * cosf(elevation)).abs();
            let frames = (2.0 * (velocity * sinf(elevation)).max(0.0) / s.common.gravity.max(0.0001) + 12.0).clamp(12.0, 90.0);
            kumite_sim::crossover::Impulse { speed: horizontal, travel: (horizontal * frames).clamp(0.15, 1.2) }
        } else {
            let velocity = speed(if result == 2 && attack.flags & 0x2_0000 != 0 { 0.5 } else { 1.0 });
            kumite_sim::crossover::Impulse { speed: 3.0 * velocity, travel: (5.0 * velocity).min(0.45) }
        }
    })
}
