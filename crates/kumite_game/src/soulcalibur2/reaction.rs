//! US hit records name rows in section 3 of the shared motion archive.
//! Rows select defender actions, not attacker clips. The top bit signals a
//! fall. Four consecutive entries describe front, flanks and back.
use super::{Action, Actor, Animation, Pad};
use anyhow::{ensure, Context, Result};
use glam::{Quat, Vec3};

const FALL: u16 = 0x8000;
const MID_STAGGER: usize = 161;
const HIGH_STAGGER: usize = 220;
const STAFF_STAGGER: usize = 350;
const JUGGLE: usize = 856;
const LAND: usize = 870;
const FLOOR_BOUNCE: usize = 879;
const RISE: usize = 969;
pub(super) const ROLL: usize = 981;

#[derive(Clone, Copy, Default)]
struct Force {
    speed: f32,
    angle: f32,
    pitch: f32,
}
impl Force {
    fn read(raw: &[u8]) -> Self {
        let word = |i| f32::from(i16::from_le_bytes([raw[i], raw[i + 1]]));
        Self { speed: word(0).clamp(-350., 350.) * 0.001, angle: word(2).to_radians(), pitch: word(4).to_radians() }
    }
    fn horizontal(self, away: Vec3) -> Vec3 {
        // Positive angles turn toward the attacker's left.
        Quat::from_rotation_y(-self.angle) * away * (self.speed * self.pitch.cos())
    }
}
#[derive(Clone, Copy, Default)]
struct Response {
    index: usize,
    push: Force,
    launch: Force,
}
#[derive(Clone, Copy, Default)]
pub(super) struct Blow {
    hit: [Response; 2],
    air: Force,
    block: Force,
    guard_ticks: usize,
    targets: u16,
    lateral_launch: bool,
}
impl Blow {
    pub fn read(r: &[u8], lateral_launch: bool) -> Self {
        let half = |i: usize| u16::from_le_bytes([r[i], r[i + 1]]);
        let hit = std::array::from_fn(|i| Response { index: usize::from(half(72 + 2 * i)), push: Force::read(&r[8 + 12 * i..]), launch: Force::read(&r[14 + 12 * i..]) });
        Self { hit, lateral_launch, air: Force::read(&r[32..]), block: Force::read(&r[38..]), guard_ticks: usize::from(half(64)).min(60), targets: half(50) }
    }
    pub(super) fn knocks_down(self, counter: bool, actor: &Actor) -> bool {
        actor.style.reactions.select(self.hit[usize::from(counter)].index, 0).is_some_and(|(id, fall)| fall || matches!(id, 269..=284))
    }
    pub fn accepts(self, actor: &Actor) -> bool {
        if actor.downed() {
            // Low attacks and floor-reaching attacks have separate bits.
            // Talim's 3B,6[B] is a mid (0x6f) that hits a prone target.
            self.targets & 0x20 != 0
        } else if actor.airborne() {
            self.targets & 8 != 0
        } else {
            true
        }
    }
}

pub(super) struct Reactions {
    table: Vec<[u16; 24]>,
    action: Vec<Option<usize>>,
    clips: Vec<Animation>,
}
impl Reactions {
    pub fn read(data: &[u8], track: impl Fn(usize) -> Result<usize>, load: impl Fn(usize) -> Result<Animation>) -> Result<Self> {
        let count = u32::from_le_bytes(data.get(..4).context("missing reaction count")?.try_into()?) as usize;
        ensure!(count == 676, "invalid shared reaction count");
        let mut action = vec![None; 1011];
        let mut clips = Vec::new();
        let mut lookup = std::collections::BTreeMap::new();
        let mut register = |id: usize| -> Result<()> {
            if action[id].is_some() {
                return Ok(());
            }
            let key = track(id)?;
            // Two catch-only responses have no track on the bonus styles.
            if key == 0xffff && matches!(id, 558 | 559) {
                return Ok(());
            }
            let index = match lookup.get(&key) {
                Some(&i) => i,
                None => {
                    let index = clips.len();
                    clips.push(load(key)?);
                    lookup.insert(key, index);
                    index
                }
            };
            action[id] = Some(index);
            Ok(())
        };
        let mut table = Vec::with_capacity(count);
        for record in data.get(8..8 + count * 52).context("truncated hit reactions")?.as_chunks::<52>().0 {
            let row = std::array::from_fn(|i| u16::from_le_bytes([record[2 * i], record[2 * i + 1]]));
            for v in row {
                if v == 0 || v == 0xffff {
                    continue;
                }
                let id = usize::from(v & 0xfff);
                ensure!(v & 0x7000 == 0x2000 && id < 1011, "invalid reaction action");
                register(id)?;
            }
            table.push(row);
        }
        for id in [1, 2, 270, 272, 274, 276, JUGGLE, LAND, FLOOR_BOUNCE, RISE, RISE + 1, RISE + 2, RISE + 3, ROLL, ROLL + 1, ROLL + 2, ROLL + 3] {
            register(id)?;
        }
        Ok(Self { table, action, clips })
    }
    fn select(&self, id: usize, column: usize) -> Option<(usize, bool)> {
        let code = *self.table.get(id)?.get(column)?;
        (code != 0 && code != 0xffff).then_some((usize::from(code & 0xfff), code & FALL != 0))
    }
    pub fn clip(&self, id: usize) -> Option<&Animation> {
        self.clips.get(self.action.get(id).copied().flatten()?)
    }
}

pub(super) struct Damage {
    pub applied: i32,
    // Practice shows the individual hit rounded independently of the total.
    pub single: i32,
    pub percent: u8,
    pub remainder: i32,
}

// Count airborne contacts independently of grounded hits in the string.
// A lateral launch uses the existing 5% flank bonus. Keep the fractional
// part through successive hits so rounding does not accumulate per swing.
#[derive(Clone, Copy, Default, Hash)]
struct Juggle {
    contacts: u8,
    lateral: bool,
    remainder: i32,
}
impl Juggle {
    fn rate(self) -> i32 {
        let percent = match self.contacts {
            0 => 70,
            1 => 60,
            2 => 50,
            _ => 45,
        };
        percent * if self.lateral { 105 } else { 100 }
    }
    fn score(self, power: i32) -> Damage {
        let rate = self.rate();
        let points = power * rate;
        let single = (points + 5000) / 10000;
        let with_remainder = points + self.remainder;
        let damage = (with_remainder + 5000) / 10000;
        let carry = if self.lateral { with_remainder - damage * 10000 } else { 0 };
        Damage { applied: damage, single, percent: (rate / 100) as u8, remainder: carry }
    }
}

#[derive(Clone, Copy, Default)]
pub(super) struct ResponseState {
    pub row: Option<usize>,
    pub guard: usize,
    drift: Vec3,
    fall: bool,
    pub height: f32,
    velocity: f32,
    spike: bool,
    floor: bool,
    pub(super) wall: bool,
    pub chain: u8,
    juggle: Juggle,
    // Practice can delay automatic recovery. An explicit input still wins.
    pub(super) wait: u8,
}
impl ResponseState {
    fn rising_arc(&self) -> bool {
        matches!(self.row, Some(269 | 271 | 273 | 275 | JUGGLE)) && !self.spike
    }
    fn step_height(&mut self) {
        // Three frames between hip samples give a second difference
        // of -54 mm. Keep the authored spike and recoil timing separate.
        self.velocity -= if self.rising_arc() { 0.006 } else { 0.0056 };
        self.height += self.velocity;
    }

    pub(super) fn wind(&mut self) {
        if self.height > 0. {
            self.velocity += 0.0018;
        }
    }
    pub(super) fn boost(&mut self) {
        self.drift *= 1.5;
    }
    pub(super) fn lift(&mut self) {
        if self.height > 0. {
            self.velocity = self.velocity.max(0.2);
        }
    }
    pub(super) fn hash_fields(&self) -> impl std::hash::Hash {
        (
            self.row,
            self.guard,
            self.drift.to_array().map(f32::to_bits),
            self.fall,
            self.height.to_bits(),
            self.velocity.to_bits(),
            self.spike,
            self.floor,
            self.wall,
            self.chain,
            self.wait,
            self.juggle,
        )
    }
}
pub(super) fn direction(facing: f32, away: Vec3) -> usize {
    let local = Quat::from_rotation_y(-facing) * -away;
    if local.z.abs() >= local.x.abs() {
        if local.z >= 0. {
            0
        } else {
            3
        }
    } else if local.x > 0. {
        1
    } else {
        2
    }
}
impl Actor {
    pub(super) fn start_prone(&mut self, side: usize) {
        self.set(Action::Down);
        self.response = ResponseState { row: Some(1 + side), floor: true, fall: true, ..Default::default() };
        self.prev = None;
    }
    pub(super) fn rise_after_throw(&mut self) {
        self.set(Action::GetUp);
        self.response.row = Some(RISE);
    }
    pub fn airborne(&self) -> bool {
        self.response.height > 0. || self.bouncing() || matches!(self.action, Action::Jump(_)) && (6..=23).contains(&self.frame)
    }
    fn bouncing(&self) -> bool {
        self.action == Action::Hurt && self.response.row == Some(FLOOR_BOUNCE) && self.pose().pose.root.y > 0.38
    }
    pub(super) fn damage_scale(&self, power: i32, away: Vec3, guarded: bool) -> Damage {
        if !guarded && self.action == Action::Hurt && self.airborne() {
            return self.response.juggle.score(power);
        }
        let percent = if guarded {
            100
        } else if !self.airborne() && !self.downed() && matches!(direction(self.yaw, away), 1 | 2) {
            105
        } else if self.action == Action::Hurt && self.downed() && matches!(self.response.row, Some(270 | 272 | 274 | 276)) {
            70
        } else {
            100
        };
        let damage = (power * percent + 50) / 100;
        Damage { applied: damage, single: damage, percent: percent as u8, remainder: 0 }
    }
    pub(super) fn carry_damage(&mut self, remainder: i32) {
        if self.response.row == Some(JUGGLE) {
            self.response.juggle.remainder = remainder;
        }
    }
    pub fn downed(&self) -> bool {
        self.action == Action::Down || self.response.floor
    }
    pub(super) fn counterable(&self) -> bool {
        match self.action {
            Action::Strike(i) => self.frame <= self.style.strikes[i].end && !self.landed && self.style.strikes[i].damage > 0,
            Action::Reach(i) => self.frame <= *self.style.throws[i].active.end(),
            _ => false,
        }
    }
    pub(super) fn receive(&mut self, blow: Blow, away: Vec3, separation: Vec3, guard: bool, counter: bool) {
        if guard {
            self.response = ResponseState { guard: blow.guard_ticks, drift: blow.block.horizontal(away), ..Default::default() };
            return;
        }
        let force = blow.hit[usize::from(counter)];
        let airborne = self.airborne();
        let relaunched = airborne && matches!(self.response.row, Some(JUGGLE | FLOOR_BOUNCE));
        let previous = self.response.juggle;
        let descent = self.response.velocity.min(0.);
        // The next impulse redirects the defender. Carrying the full
        // drift through every strike pushes them beyond the last swing.
        let extended = relaunched && (previous.lateral || previous.contacts >= 2);
        let momentum = if extended {
            self.response.drift * 0.4
        } else if airborne {
            self.response.drift
        } else {
            Vec3::ZERO
        };
        let floor = self.downed();
        let posture = if floor {
            8
        } else if self.action == Action::Crouch {
            4
        } else {
            0
        };
        // Hit columns name the attacker's flank, opposite the side of
        // the defender used by the throw selector.
        let column = posture
            + match direction(self.yaw, away) {
                1 => 2,
                2 => 1,
                side => side,
            };
        let (mut row, mut fall) = self.style.reactions.select(force.index, column).unwrap_or((117, false));
        if airborne {
            row = JUGGLE;
            fall = true;
        }
        let chain = if self.action == Action::Hurt { self.response.chain.saturating_add(1) } else { 1 };
        let height = self.pose().pose.root.y;
        let interrupted = self.action == Action::Hurt;
        if interrupted {
            self.prev = Some(self.pose());
            self.follow = None;
            self.swing.clear();
        }
        self.set(Action::Hurt);
        self.frame = 0;
        self.queue = None;
        let launch = if airborne { blow.air } else { force.launch };
        let flying = matches!(row, 269..=284 | JUGGLE);
        let mut state = ResponseState { row: Some(row), fall: fall || floor, chain, ..Default::default() };
        if flying {
            // The floating clips contain a local tumble around the hip.
            // Integrate the vertical component separately until touchdown.
            state.juggle = if airborne { Juggle { contacts: previous.contacts.saturating_add(1), ..previous } } else { Juggle { lateral: blow.lateral_launch && row == 269, ..Default::default() } };
            let impulse = -launch.pitch.sin() * launch.speed;
            state.spike = airborne && impulse < 0.;
            if impulse > 0. && state.rising_arc() {
                // US Practice, Taki hit by Mitsurugi 3B, Kilik rising B
                // and Talim 3B. Heights follow the same parabola even
                // though the launch speeds differ. The tumble starts
                // below the previous hip position.
                state.height = (height - 0.056).max(0.22);
                // Repeated upward hits lose lift. US Practice staff
                // strikes impart the same 90 mm/tick impulse, but the
                // later arcs start at roughly 87, 70, 55 and 45 mm/tick.
                let velocity = if extended {
                    let lift = match state.juggle.contacts {
                        0..=2 => 1.05,
                        3 => 0.85,
                        4 => 0.66,
                        _ => 0.54,
                    };
                    impulse * lift
                } else if relaunched {
                    // Preserve the measured second lift in Mitsurugi's 3B,B,B.
                    0.027 + impulse * 0.776
                } else if airborne {
                    // A descending catch retains part of the downward
                    // velocity. This fit is measured for the lateral launch.
                    // The staff catches below the standing hip. Earlier kicks
                    // that hit above the hip still use the full upward lift.
                    let fall = if state.juggle.lateral && height < self.style.idle.sample(0).pose.root.y { descent / 6. } else { 0. };
                    (0.027 + impulse * 0.89 + fall).max(0.027)
                } else {
                    0.027 + impulse
                };
                state.velocity = velocity.min(0.25);
            } else {
                state.height = height.max(0.22);
                let lift = if relaunched {
                    0.90
                } else if airborne {
                    1.09
                } else {
                    1.2
                };
                state.velocity = (impulse * lift).clamp(-0.18, 0.25);
            }
            state.drift = (momentum + launch.horizontal(away)).clamp_length_max(0.35);
        } else if row == STAFF_STAGGER {
            // Kilik and Seung Mina's repeating staff hits have zero
            // grounded push. The horizontal launch impulse still applies.
            state.drift = launch.horizontal(away);
        } else {
            // The mid stagger yields along the line between the two
            // fighters, even when the attacker's facing is locked.
            let push = if row == MID_STAGGER { separation } else { away };
            state.drift = force.push.horizontal(push) * 0.86 + launch.horizontal(away) * 0.25;
        }
        self.position += state.drift * 0.2;
        state.drift *= 0.975;
        self.response = state;
    }
    pub(super) fn step_response(&mut self, input: Pad) -> bool {
        if self.response.guard > 0 {
            self.response.guard -= 1;
            self.position += self.response.drift * 0.32;
            self.response.drift *= 0.73;
            self.frame = self.frame.min(self.clip().ticks - 1);
            return self.response.guard != 0;
        }
        let Some(row) = self.response.row else { return false };
        if self.action == Action::Down {
            let roll = input.left != input.right;
            if self.frame >= 18.max(usize::from(self.response.wait)) || roll || input.buttons & 8 != 0 || input.up {
                let back = roll && matches!(self.input.direction, 1 | 4 | 7);
                let side = super::ground::side(row);
                let next = if roll { ROLL + side + usize::from(back) * 2 } else { RISE + side };
                self.set(Action::GetUp);
                self.response = ResponseState { row: Some(next), ..Default::default() };
            }
            return true;
        }
        if self.response.height > 0. {
            self.position += self.response.drift;
            self.response.step_height();
            // A downward air hit (Talim 3B,6B) hands over to a
            // recorded fall and rebound while the hips are still high.
            // Upward juggles continue their trajectory to the floor.
            let threshold = if self.response.spike { 1.0 } else { 0.18 };
            if self.response.height <= threshold || self.frame >= 112 {
                let landing = if self.response.spike {
                    FLOOR_BOUNCE
                } else if matches!(row, 269 | 271 | 273 | 275) {
                    row + 1
                } else {
                    LAND
                };
                self.prev = Some(self.pose());
                // These clips start prone. Without the floor flag the
                // first five frames accepted standing attacks.
                let floor = matches!(landing, 270 | 272 | 274 | 276);
                let juggle = if landing == FLOOR_BOUNCE { self.response.juggle } else { Juggle::default() };
                self.response = ResponseState { row: Some(landing), fall: true, floor, drift: self.response.drift, chain: self.response.chain, juggle, ..Default::default() };
                self.frame = 0;
            }
            return true;
        }
        let clip = self.clip();
        let duration = if matches!(row, 270 | 272 | 274 | 276) { 30 } else { clip.ticks };
        let motion = clip.displacement(self.frame);
        let travel = clip.frames.last().map_or(0., |last| last.pose.root.z.abs().max(last.pose.root.x.abs()));
        if travel > 0.32 || row == STAFF_STAGGER {
            // US Practice, 6A+K against Taki. The stagger's lateral root
            // motion is mirrored in the defender's frame. Applying the raw
            // X builds up sideways travel and the fifth thrust goes past.
            let side = if row == STAFF_STAGGER { -motion.x } else { motion.x };
            self.position += Quat::from_rotation_y(self.yaw) * Vec3::new(side, 0., motion.z).clamp_length_max(0.28);
        }
        self.position += self.response.drift;
        // Keep the impulse through the initial recoil. The US
        // recording shows about 0.28 m of retreat between late thrusts.
        // The longer recoil after Nightmare's stance A must carry
        // the victim out of the return swing. In Practice the gap
        // increases from 0.98 m at contact to 2.53 m by tick 38.
        let sustain = match row {
            HIGH_STAGGER => 20,
            STAFF_STAGGER | MID_STAGGER => 10,
            _ => 0,
        };
        if self.frame >= sustain {
            self.response.drift *= 0.875;
        }
        // Some rows (e.g. 337) settle prone without the high bit.
        if self.action == Action::Hurt && self.frame >= duration && self.pose().pose.root.y < 0.38 {
            self.response.fall = true;
        }
        if self.response.fall && self.frame > 4 {
            // The first floor contact is temporary during a rebound.
            let low = self.pose().pose.root.y < 0.38;
            self.response.floor = low || (row != FLOOR_BOUNCE && self.response.floor);
        }
        if self.frame < duration {
            return true;
        }
        if self.response.fall {
            let state = self.response;
            self.set(Action::Down);
            self.response = state;
            self.frame = 0;
            return true;
        }
        self.set(Action::Idle);
        false
    }
    pub(super) fn foreign_hit(&mut self, down: bool) {
        self.set(Action::Hurt);
        self.frame = 0;
        self.paired = None;
        self.response = ResponseState { row: Some(if down { LAND } else { 117 }), fall: down, ..Default::default() };
    }
    pub(super) fn knockout(&mut self) {
        // Let authored tumbles and airborne motion play first. A light
        // finishing blow may otherwise return the loser to standing idle.
        if self.action == Action::Down || self.airborne() || self.response.floor {
            return;
        }
        if self.action == Action::Hurt && (self.response.fall || self.frame < 7) && self.response.row.is_some() {
            return;
        }
        let prev = self.pose();
        self.set(Action::Hurt);
        self.frame = 0;
        self.prev = Some(prev);
        self.response = ResponseState { row: Some(LAND), fall: true, drift: self.response.drift, ..Default::default() };
    }
    pub(super) fn wall_contact(&mut self, correction: Vec3) {
        if self.action != Action::Hurt || self.response.wall || correction.length_squared() < 0.000001 {
            return;
        }
        self.response.wall = true;
        let normal = correction.normalize();
        let inward = self.response.drift.dot(normal).min(0.);
        self.response.drift -= normal * inward * 1.25;
        if self.airborne() {
            self.response.velocity = self.response.velocity.min(0.);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::soulcalibur2::{Fight, LIFE};

    #[test]
    fn command_table_and_directions_have_bounded_indices() {
        let mut bytes = vec![0; 8 + 676 * 52];
        bytes[..4].copy_from_slice(&676_u32.to_le_bytes());
        for len in [0, 3, 8, bytes.len() - 1] {
            assert!(Reactions::read(&bytes[..len], |_| panic!(), |_| panic!()).is_err());
        }
        bytes[8..10].copy_from_slice(&0x2fff_u16.to_le_bytes());
        assert!(Reactions::read(&bytes, |_| panic!(), |_| panic!()).is_err());
        for (at, dir) in [Vec3::Z, Vec3::X, Vec3::NEG_X, Vec3::NEG_Z].into_iter().enumerate() {
            for yaw in [0., 1.2, -2.5] {
                assert_eq!(direction(yaw, Quat::from_rotation_y(yaw) * -dir), at);
            }
        }
    }

    #[test]
    fn launch_height_matches_us_rising_b_on_the_way_down() {
        let mut flight = ResponseState { row: Some(269), height: 0.950 - 0.056, velocity: 0.027 + 0.1 * 85_f32.to_radians().sin(), ..Default::default() };
        let mut tick = 0;
        for (sample, height) in [(8, 1.69), (20, 2.1654), (32, 1.7768), (41, 0.9184), (44, 0.5243), (46, 0.2325)] {
            while tick < sample {
                flight.step_height();
                tick += 1;
            }
            assert!((flight.height - height).abs() < 0.002, "frame {tick} height {}", flight.height);
        }
        flight.step_height();
        assert!(flight.height < 0.18);
    }

    #[test]
    #[ignore = "requires a US disc export in OK_SC2"]
    fn kilik_phoenix_roar_does_not_extend_rising_b_through_landing() -> Result<()> {
        let root = std::path::PathBuf::from(std::env::var_os("OK_SC2").unwrap());
        for seat in 0..2 {
            let mut fighters = [2; 2];
            fighters[seat] = 7;
            let mut fight = Fight::on_stage(&root, fighters, 20)?;
            fight.training = true;
            fight.practice_distance(1.281)?;
            let mut seen = [false; 3];
            let mut damage = vec![];
            for tick in 1..=105 {
                let mut pads = [Pad::default(); 2];
                pads[seat] = match tick {
                    1 => Pad { buttons: 8, down: true, ..Default::default() },
                    2 => Pad { buttons: 2, ..Default::default() },
                    47 => Pad { buttons: 3, ..Default::default() },
                    _ => Pad::default(),
                };
                fight.step(pads);
                let target = &fight.actors[1 - seat];
                if let Some(hit) = fight.impacts[1 - seat].as_ref().filter(|h| h.age == 0) {
                    damage.push(hit.damage);
                }
                if let Some(row @ 355..=357) = fight.actors[seat].motion_rows()[0] {
                    seen[row - 355] = true;
                }
                if tick == 72 {
                    assert_eq!(target.motion_rows()[1], Some(269));
                    assert!((target.pose().pose.root.y - 0.233).abs() < 0.005);
                }
                if tick == 73 {
                    assert_eq!(target.motion_rows()[1], Some(270));
                    assert!(target.downed() && !target.airborne());
                }
            }
            assert_eq!(seen, [true; 3]);
            assert_eq!(damage, [32]);
        }
        Ok(())
    }

    #[test]
    #[ignore = "requires a US disc export in OK_SC2"]
    fn downward_air_hit_rebounds_before_knockdown() -> Result<()> {
        let root = std::path::PathBuf::from(std::env::var_os("OK_SC2").unwrap());
        let mut f = Fight::on_stage(&root, [14, 2], 20)?;
        f.training = true;
        f.practice_distance(0.9642)?;
        let mut floor = false;
        let mut peak = 0_f32;
        let mut settled = false;
        for tick in 0..155 {
            let attack = tick < 5 || (10..18).contains(&tick);
            let input = Pad { down: tick < 5, right: attack, buttons: if attack { 2 } else { 0 }, ..Default::default() };
            f.step([input, Pad::default()]);
            let target = &f.actors[1];
            if target.response.row == Some(FLOOR_BOUNCE) {
                if target.downed() {
                    floor = true;
                }
                if floor && target.airborne() {
                    assert!(!target.downed());
                    peak = peak.max(target.pose().pose.root.y);
                }
                if peak > 0. && target.downed() {
                    settled = true;
                }
            }
        }
        assert!(floor && settled);
        assert!((0.65..=1.0).contains(&peak), "rebound height {peak}");
        Ok(())
    }
    #[test]
    fn air_damage_counts_only_contacts_after_launch() {
        for (contacts, rate) in [70, 60, 50, 45, 45].into_iter().enumerate() {
            let juggle = Juggle { contacts: contacts as u8, ..Default::default() };
            let hit = juggle.score(20);
            assert_eq!(hit.percent, rate);
            assert_eq!(hit.applied, i32::from(rate) / 5);
        }
        assert_eq!(Juggle::default().rate(), 7000);
    }

    #[test]
    #[ignore = "requires an exported US disc in OK_SC2"]
    fn raven_slaughter_into_phoenix_roar() -> Result<()> {
        let root = std::path::PathBuf::from(std::env::var_os("OK_SC2").unwrap());
        let mut fight = Fight::on_stage(&root, [7, 2], 20)?;
        fight.training = true;
        for reverse in [false, true] {
            fight.reset();
            // Start at the measured Practice spacing. The 26-tick run
            // must reach the recorded launch range before pressing B.
            fight.practice_distance(1.77)?;
            if reverse {
                for a in &mut fight.actors {
                    a.position.x *= -1.;
                    a.yaw += std::f32::consts::PI;
                }
            }
            let mut contacts = vec![];
            let mut snapshot = None;
            // The mirrored route reaches an open edge before the fifth hit.
            // Check HP before Practice automatically heals an idle fighter.
            const END: usize = 220;
            for tick in 0..END {
                if tick == 26 {
                    let [a, b] = &fight.actors;
                    let gap = a.position.distance(b.position);
                    assert!((1.89..=1.97).contains(&gap), "launch gap {gap}");
                }
                let attack = Pad {
                    up: tick <= 26,
                    buttons: match tick {
                        26 => 2,
                        75 => 3,
                        _ => 0,
                    },
                    ..Default::default()
                };
                let guard = Pad { buttons: if contacts.is_empty() { 0 } else { 8 }, ..Default::default() };
                fight.step([attack, guard]);
                if let Some(hit) = &fight.impacts[1]
                    && hit.age == 0
                {
                    assert!(!hit.guarded);
                    contacts.push((fight.actors[0].motion_rows()[0].unwrap(), fight.last_damage, fight.last_percent, fight.combo_damage));
                    if contacts.len() == 4 {
                        snapshot = Some((tick, fight.clone()));
                    }
                }
            }
            // Two US Practice recordings show 79 total. The HUD displays
            // the last hit as 7 at 47%, independently of total rounding.
            assert_eq!(contacts, [(234, 36, 100, 36), (355, 11, 73, 47), (356, 9, 63, 56), (357, 8, 52, 64), (358, 7, 47, 71), (359, 7, 47, 79)]);
            assert_eq!(fight.actors[1].life, LIFE - 79);
            let (at, mut replay) = snapshot.unwrap();
            for _ in at + 1..END {
                replay.step([Pad::default(), Pad { buttons: 8, ..Default::default() }]);
            }
            assert_eq!(replay.combo_damage, fight.combo_damage);
            assert_eq!(replay.actors[1].life, fight.actors[1].life);
        }
        Ok(())
    }

    fn practice() -> Result<Fight> {
        let root = std::path::PathBuf::from(std::env::var_os("OK_SC2").context("set OK_SC2")?);
        let mut f = Fight::on_stage(&root, [0, 2], 20)?;
        f.training = true;
        f.practice_distance(1.77)?;
        Ok(f)
    }

    #[test]
    #[ignore = "uses an exported US disc in OK_SC2"]
    fn staff_turn_is_local_to_the_first_swing() -> Result<()> {
        let root = std::path::PathBuf::from(std::env::var_os("OK_SC2").context("set OK_SC2")?);
        let mut fight = Fight::on_stage(&root, [7, 2], 20)?;
        fight.training = true;
        fight.practice_distance(1.2726)?;
        let mut seen = [false; 2];
        for tick in 0..60 {
            let input = if tick < 6 { Pad { down: true, buttons: 3, ..Default::default() } } else { Pad::default() };
            fight.step([input, Pad::default()]);
            let actor = &fight.actors[0];
            // Left wrist relative to the actor, sampled in US Practice.
            let (sample, expected) = match (actor.motion_rows()[0], actor.frame) {
                (Some(393), 24) => (0, Vec3::new(-0.170, 0.963, 0.674)),
                (Some(394), 33) => (1, Vec3::new(-0.301, 0.951, 0.622)),
                _ => continue,
            };
            let point = actor.world().inverse().transform_point3(actor.joint_position(11)?);
            assert!(point.distance(expected) < 0.025, "{sample} {point:?}");
            seen[sample] = true;
        }
        assert_eq!(seen, [true, true]);
        Ok(())
    }

    #[test]
    #[ignore = "uses an exported US disc in OK_SC2"]
    fn repeating_staff_hits_keep_the_defender_on_line_from_both_sides() -> Result<()> {
        let root = std::path::PathBuf::from(std::env::var_os("OK_SC2").context("set OK_SC2")?);
        for (slot, first, damage) in [(7, 373, 67), (1, 330, 61)] {
            for seat in 0..2 {
                let mut picks = [2; 2];
                picks[seat] = slot;
                let mut fight = Fight::on_stage(&root, picks, 20)?;
                fight.training = true;
                for distance in [1.2687, 1.6, 3.8] {
                    fight.reset();
                    fight.practice_distance(distance)?;
                    let mut contacts = Vec::new();
                    let mut total = 0;
                    for frame in 0..130 {
                        let mut input = [Pad::default(); 2];
                        if frame < 6 {
                            input[seat] = Pad { buttons: 5, right: seat == 0, left: seat == 1, ..Default::default() };
                        }
                        fight.step(input);
                        if let Some(hit) = fight.impacts[1 - seat].as_ref().filter(|h| h.age == 0) {
                            contacts.push([fight.actors[seat].motion_rows()[0], fight.actors[1 - seat].motion_rows()[1]]);
                            total += hit.damage;
                        }
                    }
                    if distance > 3. {
                        assert!(contacts.is_empty(), "distant strike connected {slot} {seat} {contacts:?}");
                    } else {
                        let expected = (first..first + 6).map(|i| [Some(i), Some(STAFF_STAGGER)]).collect::<Vec<_>>();
                        assert_eq!(contacts, expected, "{slot} {seat} {distance}");
                        assert_eq!(total, damage);
                    }
                }
            }
        }
        Ok(())
    }

    #[test]
    #[ignore = "uses an exported US disc in OK_SC2"]
    fn shrine_practice_reactions_and_juggle() {
        let mut f = practice().unwrap();
        // US Practice, Mitsurugi against Taki. Each pair is the attacking
        // action and the low 12 bits of the defender's reaction number.
        for (buttons, dir, row, expected, damage) in [
            (1, 5, 191, 117, 13),
            (2, 5, 192, 141, 17),
            (4, 5, 193, 31, 14),
            (2, 6, 195, 161, 24),
            (4, 6, 196, 35, 23),
            (2, 4, 198, 213, 42),
            (4, 4, 199, 294, 24),
            (1, 2, 243, 133, 12),
            (2, 2, 244, 141, 17),
            (4, 2, 245, 286, 23),
            (1, 3, 246, 213, 21),
            (2, 3, 247, 269, 33),
            (3, 5, 307, 269, 52),
            (1, 1, 330, 286, 42),
        ] {
            f.reset();
            f.practice_distance(1.77).unwrap();
            let mut events = vec![];
            let mut peak = 0_f32;
            let mut downed = false;
            let mut touchdown = None;
            let start = f.actors[1].position;
            for tick in 0..210 {
                let first = Pad { buttons, down: dir <= 3, right: matches!(dir, 3 | 6), left: matches!(dir, 1 | 4), ..Default::default() };
                f.step([if tick < 5 { first } else { Pad::default() }, Pad::default()]);
                let p = &f.actors[1];
                if f.impacts[1].as_ref().is_some_and(|hit| hit.age == 0) {
                    let Action::Strike(i) = f.actors[0].action else { panic!("impact without strike") };
                    events.push((f.actors[0].style.strikes[i].row, p.response.row.unwrap()));
                }
                peak = peak.max(p.pose().pose.root.y);
                if !downed && matches!(p.response.row, Some(270 | LAND)) {
                    touchdown.get_or_insert(start.distance(p.position));
                }
                downed |= p.action == Action::Down;
            }
            assert_eq!(events.first(), Some(&(row, expected)), "{row}");
            assert_eq!(f.combo_damage, damage, "{row}");
            assert_eq!(f.actors[1].action, Action::Idle);
            assert_eq!(downed, matches!(row, 199 | 245 | 247 | 307 | 330), "{row}");
            match row {
                245 => assert!((1.30..1.45).contains(&peak)),
                247 => {
                    assert!((peak - 2.170).abs() < 0.04);
                    assert!((touchdown.unwrap() - 0.42).abs() < 0.06);
                }
                307 => {
                    assert_eq!(events, [(307, 269), (308, JUGGLE)]);
                    assert_eq!((f.last_damage, f.last_percent), (29, 70));
                    assert!((peak - 3.145).abs() < 0.05);
                    assert!((touchdown.unwrap() - 1.043).abs() < 0.06);
                }
                _ => {}
            }
        }
        f.reset();
        f.practice_distance(2.03).unwrap();
        for tick in 0..30 {
            f.step([Pad { buttons: u8::from(tick == 0), down: tick == 0, ..Default::default() }, Pad::default()]);
        }
        assert_eq!(f.actors[1].life, LIFE);
        assert_eq!(f.last_damage, 0);
    }

    #[test]
    #[ignore = "uses an exported US disc in OK_SC2"]
    fn counter_guard_roll_and_wall() -> Result<()> {
        let mut f = practice()?;
        let blow = f.actors[0].style.strikes.iter().find(|a| a.row == 196).unwrap().blow;
        for (counter, expected) in [(false, 35), (true, 362)] {
            f.reset();
            let p = &mut f.actors[1];
            if counter {
                p.set(Action::Strike(0));
            }
            p.receive(blow, Vec3::X, Vec3::X, false, p.counterable());
            assert_eq!(p.response.row, Some(expected));
            assert_eq!(p.response.fall, counter);
            let normal = -p.response.drift.normalize_or_zero();
            p.wall_contact(normal * 0.12);
            assert!(p.response.drift.dot(normal) >= 0.);
        }
        f.reset();
        let p = &mut f.actors[1];
        p.set(Action::Guard);
        p.receive(blow, Vec3::X, Vec3::X, true, false);
        assert_eq!(p.response.guard, 15);
        assert!(p.response.row.is_none());
        for t in 1..15 {
            p.step(Default::default(), -Vec3::X, 1500);
            assert_eq!(p.response.guard, 15 - t);
            assert_eq!(p.action, Action::Guard);
        }
        for (right, expected) in [(true, 983), (false, 981)] {
            f.reset();
            f.practice_distance(1.5)?;
            let p = &mut f.actors[1];
            p.set(Action::Down);
            p.response.row = Some(286);
            let start = p.position;
            p.step(Pad { right, left: !right, ..Default::default() }, -Vec3::X, 1500);
            assert_eq!(p.response.row, Some(expected));
            for _ in 0..48 {
                p.step(Default::default(), -Vec3::X, 1500);
            }
            assert_eq!(p.action, Action::Idle);
            assert_eq!(p.position.x > start.x, right);
        }
        Ok(())
    }

    #[test]
    #[ignore = "uses an exported US disc in OK_SC2"]
    fn delayed_jump_and_rear_interrupt_preserve_heading() -> Result<()> {
        let mut f = practice()?;
        for (delay, base) in [(3, 272), (10, 281)] {
            for i in 0..3 {
                f.reset();
                for t in 0..=delay {
                    f.step([Pad { buttons: 8 | if t == delay { 1 << i } else { 0 }, up: true, ..Default::default() }, Pad::default()]);
                }
                let actor = &f.actors[0];
                let Action::Strike(id) = actor.action else { panic!("missing jump attack") };
                assert_eq!((actor.style.strikes[id].row, actor.frame), (base + i, delay));
            }
        }
        f.reset();
        f.actors[0].yaw = -std::f32::consts::FRAC_PI_2;
        f.step([Pad { buttons: 1, ..Default::default() }, Pad::default()]);
        let Action::Strike(id) = f.actors[0].action else { panic!("no rear attack") };
        assert!(matches!(f.actors[0].style.strikes[id].row, 257 | 260));
        assert!(f.actors[0].yaw < 0.);
        Ok(())
    }
}
