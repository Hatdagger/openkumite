//! Players own their controllers. Slot numbers are never game identifiers.
//! Only this adapter translates the common input and contact contract to native
//! calls. All controllers read the same completed frame, including on trades.
use super::*;
use kumite_sim::crossover::Sweep;

pub struct Virtua {
    pub fight: Fight,
    pub setup: Setup,
    pub enclosed: bool,
}

impl Virtua {
    pub fn load(root: &Path, fighter: &str, arena: Option<&str>) -> Result<Self> {
        Self::load_costume(root, fighter, arena, 0)
    }
    pub fn load_costume(root: &Path, fighter: &str, arena: Option<&str>, costume: usize) -> Result<Self> {
        let stage = arena.unwrap_or("ARE");
        let mut setup = vf4::setup_costumes(root, [fighter, fighter], stage, [costume, usize::from(costume == 0)])?;
        let enclosed = if arena.is_some() {
            let table: serde_json::Value = serde_json::from_slice(&kumite_fs::read(&root.join("gameplay/stages.json"))?)?;
            table["stages"].as_array().into_iter().flatten().any(|s| s["code"] == stage && s["ring"]["kind"] == "wall")
        } else {
            setup.stage.crossover_external_arena();
            false
        };
        Ok(Self { fight: Fight::new(&setup), setup, enclosed })
    }
}

/// The native engine can keep a second, private actor for authored throws.
/// This partner is local to the adapter and never takes a match slot.
pub enum Fighter {
    Tekken(Title, Box<Game>),
    Tekken4(Box<tekken::t4::T4Fight>),
    Virtua(Box<Virtua>),
    Doa(Box<doa2::action::crossover::Cross>, Arc<kumite_assets::Character>),
    BloodyRoar(Box<br3::Fighter>),
    Soul(Box<crate::soulcalibur2::guest::Guest>),
    Tobal(Box<crate::tobal2::fight::guest::Guest>),
    Soul1(Box<crate::soulcalibur1::guest::Guest>),
    Psx(Box<psx::Guest>),
}

/// Four independent attack bits survive on either seat. Three-button games
/// use guard, punch and kick in the first three bits.
pub fn action_pad(b: Buttons) -> Pad {
    Pad { left: b.left, right: b.right, up: b.up, down: b.down, buttons: u8::from(b.g) | (u8::from(b.p) << 1) | (u8::from(b.k) << 2), ..Default::default() }
}
pub fn actions(p: Pad) -> Buttons {
    Buttons { left: p.left, right: p.right, up: p.up, down: p.down, g: p.buttons & 1 != 0, p: p.buttons & 2 != 0, k: p.buttons & 4 != 0 }
}
impl Fighter {
    pub fn tekken(title: Title, assets: &Assets, model: usize) -> Result<Self> {
        anyhow::ensure!(matches!(title, Title::T3 | Title::Ttt), "invalid Tekken pack");
        let mut g = Game::load(assets, [model, model])?;
        g.bodies[1] = g.bodies[0].clone();
        Ok(Self::Tekken(title, Box::new(g)))
    }
    /// True if this adapter needs the shared sparring driver.
    pub fn set_cpu(&mut self, enabled: bool, fighting: bool) -> bool {
        match self {
            Self::Tekken4(t) => t.fight.cpu_control = enabled && fighting,
            Self::Doa(d, _) => d.f.sides[0].b0 = u8::from(!enabled || !fighting),
            Self::BloodyRoar(b) => b.set_cpu(enabled),
            Self::Psx(b) => b.set_cpu(enabled),
            _ => return enabled,
        }
        false
    }
    pub(super) fn form_index(&self) -> usize {
        match self {
            Self::BloodyRoar(b) => usize::from(b.shown_beast()),
            Self::Psx(b) => b.form(),
            _ => 0,
        }
    }
    pub fn title(&self) -> Title {
        match self {
            Self::Tekken(id, _) => *id,
            Self::Tekken4(_) => Title::T4,
            Self::Virtua(_) => Title::Vf4,
            Self::Doa(..) => Title::Doa2,
            Self::Soul(_) => Title::Sc2,
            Self::Tobal(_) => Title::Tobal2,
            Self::Soul1(_) => Title::Tobal2,
            Self::Psx(b) => b.title,
            Self::BloodyRoar(_) => Title::Br3,
        }
    }
    pub fn tekken_buttons(&self) -> bool {
        matches!(self, Self::Tekken(..) | Self::Tekken4(_))
    }
    pub(super) fn reset(&mut self, spawn: Vec3, other: Vec3, first: bool) {
        let dir = other - spawn;
        let yaw = dir.x.atan2(dir.z);
        match self {
            Self::Tekken(_, g) => {
                g.display = None;
                g.reset_round();
                let f = &mut g.fight.fighters[0];
                f.position = spawn.with_y(0.) * tekken::UNITS;
                f.yaw = yaw;
                f.root_yaw = yaw;
                f.floor = spawn.y * tekken::UNITS;
                // The round-start alias aims at the opponent before the
                // first controller step, including at off-centre spawns.
                f.opponent.root = other * tekken::UNITS;
                f.opponent.position = f.opponent.root;
                f.opponent.yaw = (-dir.x).atan2(-dir.z);
            }
            Self::Tekken4(t) => t.crossover_reset(spawn, (yaw * 65536. / std::f32::consts::TAU) as i32 as u16),
            Self::Virtua(v) => {
                v.setup.stage.floor_y = spawn.y;
                v.fight = Fight::new(&v.setup);
                v.fight.crossover_place(&v.setup, spawn, other);
            }
            Self::Doa(d, _) if first => d.reset(spawn, other),
            Self::Doa(d, _) => d.next_round(spawn, other),
            Self::Soul(b) => b.reset(spawn, other),
            Self::Tobal(b) => b.reset(spawn, other),
            Self::Soul1(b) => b.reset(spawn, other),
            Self::Psx(b) => b.reset(spawn, other),
            Self::BloodyRoar(b) => {
                if first {
                    b.reset(spawn, other)
                } else {
                    b.next_round(spawn, other)
                }
            }
        }
    }
    pub(super) fn advance(&mut self, pad: Pad, other: &View, axis: Vec3, phase: Phase) {
        let b = actions(pad);
        match self {
            Self::Tekken(_, g) => {
                g.fight.screen_right = axis;
                g.crossover_step(pad, other);
            }
            Self::Tekken4(g) => g.crossover_step(pad, other, axis),
            Self::Virtua(v) => v.fight.crossover_step(&v.setup, b, other, axis),
            Self::Doa(g, _) => g.step([b.g, b.p, b.k], [b.left, b.right, b.up, b.down], other, axis),
            Self::Soul(g) => g.step(pad, other, axis, phase),
            Self::Tobal(g) => g.step(pad, other, axis, phase),
            Self::Soul1(g) => g.step(pad, other, axis, phase),
            Self::Psx(g) => g.step(pad, other, axis, phase),
            Self::BloodyRoar(g) => g.step(b, other, axis, phase),
        }
    }
    pub(super) fn view(&self) -> View {
        match self {
            Self::Tekken(_, g) => g.fight.crossover_view(&g.spheres()[0]),
            Self::Tekken4(g) => g.crossover_view(0),
            Self::Virtua(v) => v.fight.crossover_view(&v.setup),
            Self::Doa(g, _) => g.view(),
            Self::Soul(g) => g.view(),
            Self::Tobal(g) => g.view(),
            Self::Soul1(g) => g.view(),
            Self::Psx(g) => g.view(),
            Self::BloodyRoar(g) => g.view(),
        }
    }
    pub(super) fn body(&self) -> Vec<Sweep> {
        match self {
            Self::Tekken(_, g) => g.spheres()[0].push.iter().map(|s| Sweep { from: s.centre / tekken::UNITS, to: s.centre / tekken::UNITS, radius: s.radius / tekken::UNITS }).collect(),
            Self::Tekken4(g) => g.crossover_body(),
            Self::Virtua(v) => v.fight.crossover_body(),
            Self::Doa(g, _) => g.body(),
            Self::Soul(g) => g.body(),
            Self::Tobal(g) => g.body(),
            Self::Soul1(g) => g.body(),
            Self::Psx(g) => g.body(),
            Self::BloodyRoar(g) => g.body(),
        }
    }
    pub(super) fn position(&self) -> Vec3 {
        match self {
            Self::Tekken(_, g) => g.fight.fighters[0].root() / tekken::UNITS,
            Self::Tekken4(g) => g.crossover_position(),
            Self::Virtua(v) => v.fight.f[0].pos,
            Self::Doa(g, _) => g.position(),
            Self::Soul(g) => g.position(),
            Self::Tobal(g) => g.position(),
            Self::Soul1(g) => g.position(),
            Self::Psx(g) => g.place.position,
            Self::BloodyRoar(g) => g.state.position,
        }
    }
    pub(super) fn shift(&mut self, delta: Vec3) {
        match self {
            Self::Tekken(_, g) => g.fight.fighters[0].position += delta * tekken::UNITS,
            Self::Tekken4(g) => g.crossover_shift(0, delta),
            Self::Virtua(v) => v.fight.crossover_shift(delta),
            Self::Doa(g, _) => g.shift(delta),
            Self::Soul(g) => g.shift(delta),
            Self::Tobal(g) => g.shift(delta),
            Self::Soul1(g) => g.shift(delta),
            Self::Psx(g) => g.place.position += delta,
            Self::BloodyRoar(g) => g.state.position += delta,
        }
    }
    pub(super) fn floor(&mut self, height: f32, terrain: bool) {
        match self {
            Self::Tekken(_, g) => g.fight.fighters[0].floor = height * tekken::UNITS,
            Self::Tekken4(g) => {
                if terrain {
                    g.crossover_set_floor(height)
                }
            }
            Self::Virtua(v) => {
                v.setup.stage.floor_y = height;
                if !v.fight.f[0].air {
                    v.fight.crossover_shift(Vec3::Y * (height - v.fight.f[0].pos.y));
                }
            }
            Self::Doa(g, _) => g.set_floor(height),
            Self::Soul(g) => g.actor.elevation = height,
            Self::Tobal(g) => g.y = height,
            Self::Soul1(g) => g.y = height,
            Self::Psx(g) => g.place.position.y = height,
            Self::BloodyRoar(g) => g.state.position.y = height,
        }
    }
    pub(super) fn confirm(&mut self, h: &mut Contact) {
        match self {
            Self::Tekken(_, g) => g.fight.crossover_connected(h.blocked, h.counter),
            Self::Tekken4(g) => g.fight.p[0].crossover_connected(h.blocked, h.counter),
            Self::Virtua(v) => v.fight.crossover_connected(&v.setup, h.blocked, h.counter),
            Self::Doa(g, _) => g.connected(),
            Self::Soul(g) => g.connected(h),
            Self::Tobal(g) => g.connected(h),
            Self::Soul1(g) => g.connected(h),
            Self::Psx(g) => g.connected(h),
            Self::BloodyRoar(g) => g.connected(h),
        }
    }
    pub(super) fn receive(&mut self, h: &Contact, source: &View) {
        match self {
            Self::Tekken(_, g) => g.fight.crossover_hit(h, source.position),
            Self::Tekken4(g) => g.crossover_hit(0, h),
            Self::Virtua(v) => v.fight.crossover_hit(&v.setup, h, source.position),
            Self::Doa(g, _) => g.hit(h, source),
            Self::Soul(g) => g.hit(h, source),
            Self::Tobal(g) => g.hit(h, source),
            Self::Soul1(g) => g.hit(h, source),
            Self::Psx(g) => g.hit(h),
            Self::BloodyRoar(g) => g.hit(h, source),
        }
    }
    /// Set the remaining health in basis points of full health (10000), in the fighter's own units. A tag or team
    /// battle carries a member's health past the round reset that brings it in.
    pub(super) fn set_health(&mut self, health: i32) {
        let health = health.clamp(0, 10000);
        match self {
            Self::Tekken(_, g) => {
                let f = &mut g.fight.fighters[0];
                f.health = ((i64::from(health) * i64::from(f.max_health) + 9999) / 10000) as i32;
            }
            Self::Tekken4(t) => t.fight.p[0].health = (health * kumite_sim::t4::HEALTH + 9999) / 10000,
            Self::Virtua(v) => v.fight.f[0].hp = (health * vf4::fight::MAX_HP + 9999) / 10000,
            Self::Doa(d, _) => d.health = health,
            Self::Soul(b) => b.set_health(health),
            Self::Soul1(b) => b.health = health * crate::soulcalibur1::guest::HEALTH / 10000,
            Self::Tobal(b) => b.set_health(health),
            Self::Psx(b) => b.set_health(health),
            Self::BloodyRoar(b) => b.set_health(health),
        }
    }
    pub fn motion(&self) -> String {
        match self {
            Self::Tekken(_, g) => g.fight.fighters[0].animation(&g.fight.data).0.to_string(),
            Self::Tekken4(t) => format!("t4_{:04x}", t.lists[0].motion_of(t.fight.p[0].mv)),
            Self::Virtua(v) => v.fight.f[0].mot.name.clone(),
            Self::Doa(d, _) => format!("doa2_{:03x}", d.f.sides[0].action),
            Self::Soul(b) => b.motion(),
            Self::Tobal(b) => b.motion(),
            Self::Soul1(b) => b.motion(),
            Self::Psx(b) => b.motion(),
            Self::BloodyRoar(b) => format!("br3_{}{:03}", if b.beast() { "beast_" } else { "" }, b.motion()),
        }
    }
}

impl Match {
    /// Replacing a fighter must keep an independently selected VF4 arena alive.
    /// Signatures for paired actions and the previous replay expire at a round reset.
    pub fn replace(&mut self, seat: usize, fighter: Fighter) {
        self.state.presentation_slots[seat] = Default::default();
        if let Fighter::Virtua(v) = std::mem::replace(&mut self.fighters[seat], fighter)
            && self.state.vf4_walls
        {
            self.arena_vf = Some(v);
        }
        if matches!(self.fighters[seat], Fighter::Virtua(_)) {
            self.arena_vf = None;
        }
        self.reset_round();
    }
    /// Put `incoming` in `seat` in place of its fighter, standing where that fighter stood with `health` left, and
    /// hand the outgoing fighter back (a tag battle's tag). The arena's VF4 state stays where it is: a squad match
    /// loads its own. The replay restarts, because its frames hold the outgoing fighter's poses.
    pub fn tag_in(&mut self, seat: usize, mut incoming: Fighter, health: i32) -> Fighter {
        let at = self.fighters[seat].position();
        let other = self.fighters[1 - seat].position();
        incoming.reset(at, other, false);
        incoming.set_health(health);
        self.state.presentation_slots[seat] = Default::default();
        self.state.pose_override[seat] = None;
        self.state.replay.clear();
        let out = std::mem::replace(&mut self.fighters[seat], incoming);
        self.refresh();
        out
    }
    /// Put `incoming` in `seat` between rounds and hand the outgoing fighter back. Unlike [`Self::replace`] the
    /// arena's VF4 state is left alone; the caller resets the round.
    pub fn exchange(&mut self, seat: usize, incoming: Fighter) -> Fighter {
        self.state.presentation_slots[seat] = Default::default();
        std::mem::replace(&mut self.fighters[seat], incoming)
    }
    /// Set a seat's remaining health (basis points) and publish it in its view.
    pub fn set_health(&mut self, seat: usize, health: i32) {
        self.fighters[seat].set_health(health);
        self.refresh();
    }
    pub fn seat(&self, title: Title) -> Option<usize> {
        self.fighters.iter().position(|f| f.title() == title)
    }
    pub fn beast(&self) -> Option<(usize, &br3::Fighter)> {
        self.fighters.iter().enumerate().find_map(|(i, f)| if let Fighter::BloodyRoar(b) = f { Some((i, &**b)) } else { None })
    }
    pub fn doa2_seat(&self) -> Option<usize> {
        self.seat(Title::Doa2)
    }
    pub fn vf(&self) -> Option<&Virtua> {
        self.arena_vf.as_deref().or_else(|| self.fighters.iter().find_map(|f| if let Fighter::Virtua(v) = f { Some(&**v) } else { None }))
    }
    pub fn vf_mut(&mut self) -> Option<&mut Virtua> {
        self.arena_vf.as_deref_mut().or_else(|| self.fighters.iter_mut().find_map(|f| if let Fighter::Virtua(v) = f { Some(&mut **v) } else { None }))
    }
    pub(super) fn shift(&mut self, seat: usize, delta: Vec3) {
        self.fighters[seat].shift(delta);
    }
    pub(super) fn refresh(&mut self) {
        self.state.views = self.fighters.each_ref().map(Fighter::view);
        self.pair_view();
    }
    pub(super) fn resolve(&mut self) {
        for h in &mut self.state.hits {
            self.fighters[h.attacker].confirm(h);
        }
        for h in &self.state.hits {
            if let Fighter::Tekken4(g) = &mut self.fighters[h.attacker] {
                g.crossover_hit(1, h);
            }
            self.fighters[1 - h.attacker].receive(h, &self.state.views[h.attacker]);
        }
    }
}
