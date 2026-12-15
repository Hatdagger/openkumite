//! TAG BRAWL in Tekken 4 (OpenKumite's own mode, not in the original; Tekken 3's and Tekken Tag's is [`crate::tekken::tag`]):
//! four of Tekken 4's fighters on its arena at once ([`kumite_sim::t4::melee`]), two on two or each for themselves,
//! each a player or Tekken 4's CPU, in Tekken 4's rounds (its banners, announcer and K.O. table).
//!
//! The main [`T4Fight`] shows the first members (actors 0 and 2: each team's first), [`Brawl::mates`] the other two
//! (actors 1 and 3); each keeps its pair's models, attachments, cloth, sounds and effects as a fight of two does.
//!
//! The pairs take turns playing their intro shots. Replays run on both histories together, following the two
//! actors involved in the finishing blow, even across render groups.

use super::*;
use crate::tekken;
use kumite_sim::t4::melee::{eye_fits, Melee};

/// The members of a team stand this far apart beside their spot at a round's start (mm).
const BESIDE: f32 = 1400.0;
/// A body's width, and its height above or below its hips, kept in the picture (mm).
const BODY: f32 = 800.0;
const HEIGHT: f32 = 1000.0;
/// The eye drawn toward the look-at at most this share of the way, or back at most this far (mm).
const MAX_IN: f32 = 0.7;
const MAX_BACK: f32 = 4000.0;
/// The view widened at most this much (tan of its half) where the arena keeps the eye nearer than the four need.
const WIDEST: f32 = 1.6;

#[derive(Clone)]
pub struct Brawl {
    /// Actors 1 and 3 as a fight of their own (its sides 0 and 1).
    pub mates: T4Fight,
    pub melee: Melee,
    /// Each actor's team and CPU (None: a player).
    pub teams: Vec<usize>,
    cpus: [Option<Level>; 4],
    /// Rounds won by team.
    pub wins: Vec<u32>,
    pub(super) intro_mates: bool,
    /// Attacker and victim, in actor order rather than team order.
    pub(super) finisher: Option<[usize; 2]>,
    /// `lent[i][j]`: the list actor `i` plays as actor `j`'s ([`MoveList::lent`]).
    lent: Vec<Vec<Arc<MoveList>>>,
}

/// Actor `a`'s fight (0 the main one, 1 the mates') and side there.
fn half(a: usize) -> (usize, usize) {
    (a % 2, a / 2)
}

/// How far apart the living stand across the melee camera's picture, the nearest two (tan of the angle between them).
fn apart(m: &Melee) -> f32 {
    let (place, at) = m.camera();
    let (e, f) = (Vec3::from(place), (Vec3::from(at) - Vec3::from(place)).normalize_or_zero());
    let r = f.cross(Vec3::Y).normalize_or_zero();
    let x: Vec<f32> = m.actors.iter().filter(|a| a.health > 0).map(|a| Vec3::from(a.hips) - e).map(|v| v.dot(r) / v.dot(f).max(1.0)).collect();
    x.iter().enumerate().flat_map(|(i, a)| x[i + 1..].iter().map(move |b| (a - b).abs())).fold(f32::MAX, f32::min)
}

/// Does the line across the floor from `a` to `b` (x, z, mm) cross one of the arena's walls?
fn crosses_wall(walls: &[kumite_sim::t4::Wall], a: [f32; 2], b: [f32; 2]) -> bool {
    let side = |o: [f32; 2], p: [f32; 2], q: [f32; 2]| (p[0] - o[0]) * (q[1] - o[1]) - (p[1] - o[1]) * (q[0] - o[0]);
    let edges = walls.iter().flat_map(|(q, _)| (0..4).map(move |i| ([q[i][0], q[i][2]], [q[(i + 1) % 4][0], q[(i + 1) % 4][2]])));
    edges.into_iter().any(|(p, q)| side(a, b, p) * side(a, b, q) < 0.0 && side(p, q, a) * side(p, q, b) < 0.0)
}

impl Brawl {
    /// Actor `a`'s own list.
    fn own<'a>(&'a self, main: &'a T4Fight, a: usize) -> &'a Arc<MoveList> {
        let (h, k) = half(a);
        if h == 0 {
            &main.lists[k]
        } else {
            &self.mates.lists[k]
        }
    }

    /// Team `t`'s actors.
    pub fn members(&self, t: usize) -> impl Iterator<Item = usize> + '_ {
        (0..self.teams.len()).filter(move |&a| self.teams[a] == t)
    }
}

impl T4Fight {
    /// TAG BRAWL: this fight's two (the first members: actor 0 its side 0, actor 2 its side 1) and `mates`' (actors 1, 3)
    /// in `teams` (two: 0, 0, 1, 1; each for themselves 0, 1, 2, 3), each actor the CPU at its level or a player; the
    /// arena as this fight's (its walls, breakable objects, stage and area: set before).
    pub fn brawl(&mut self, mut mates: T4Fight, teams: Vec<usize>, cpus: [Option<Level>; 4]) {
        mates.set_walls(self.walls.clone());
        mates.phase = Phase::Fight;
        mates.set_stage(self.stage);
        (mates.centre, mates.facing, mates.spots, mates.area) = (self.centre, self.facing, self.spots, self.area);
        (mates.rounds_to_win, mates.max_health, mates.solo) = (self.rounds_to_win, self.max_health, false);
        let lists: [Arc<MoveList>; 4] = [self.lists[0].clone(), mates.lists[0].clone(), self.lists[1].clone(), mates.lists[1].clone()];
        let lent = (0..4).map(|i| (0..4).map(|j| if lists[i].character == lists[j].character { lists[j].clone() } else { Arc::new(lists[j].lent(lists[i].clone())) }).collect()).collect();
        let wins = vec![0; teams.iter().max().map_or(1, |t| t + 1)];
        self.solo = false;
        self.brawl = Some(Box::new(Brawl { mates, melee: Melee::default(), teams, cpus, wins, lent, intro_mates: false, finisher: None }));
        self.brawl_round();
        self.phase = Phase::Intro(0, 0);
        self.step_brawl([Pad::default(); 4]);
    }

    /// A round's start: each team at its spot (the arena area's), its two side by side, everyone in the stance; the
    /// spots swapped where the fight camera's eye would stand off the arena's camera polygons (the melee would cut it to
    /// the other side, each team on the other's side of the HUD).
    fn brawl_round(&mut self) {
        let Some(mut b) = self.brawl.take() else { return };
        b.finisher = None;
        self.history.clear();
        b.mates.history.clear();
        // (the teams on their spots, else swapped where its camera would be cut; the mates on either side of the first
        // members, the second team aside one way, the other or not, as shows the four furthest apart across the picture)
        let mut best = ((false, false, f32::MIN), false, 1.0, 0.0);
        for flip in [false, true] {
            for (side, aside) in [1.0, -1.0].into_iter().flat_map(|s| [0.0, 0.25, -0.25].map(|a| (s, a))) {
                self.brawl_start(&mut b, flip, side, aside);
                let (place, at) = b.melee.camera();
                let other = [2.0 * at[0] - place[0], place[1], 2.0 * at[2] - place[2]];
                let cut = b.melee.fight.camera_events.floor.as_deref().filter(|fl| !fl.cam.is_empty()).is_some_and(|fl| !eye_fits(fl, place, at) && eye_fits(fl, other, at));
                let apart = apart(&b.melee);
                if (!cut, !flip, apart) > best.0 {
                    best = ((!cut, !flip, apart), flip, side, aside);
                }
            }
        }
        self.brawl_start(&mut b, best.1, best.2, best.3);
        self.show_brawl(&mut b);
        (self.phase, self.clock) = (Phase::Start(0), self.round_frames);
        self.brawl = Some(b);
    }

    /// The melee at a round's start, the two spots swapped (`flip`: P1's facing turned about), the mates on the first
    /// members' right (`side` 1, P1's way; -1 their left), the second team `aside` of [`BESIDE`] to its right (P1's team
    /// as much to its left).
    fn brawl_start(&mut self, b: &mut Brawl, flip: bool, side: f32, aside: f32) {
        let swap = |f: &mut T4Fight| {
            f.facing = f.facing.wrapping_add(0x8000);
            f.spots = f.spots.map(|s| [s[2], s[3], s[0], s[1]]);
        };
        if flip {
            swap(self);
            swap(&mut b.mates);
        }
        let (mut one, mut two) = (self.start_fight(), b.mates.start_fight());
        if flip {
            swap(self);
            swap(&mut b.mates);
        }
        // (the mates also half that further back from the foes: the camera looks across the teams, and a mate right
        // beside its partner stood hidden behind it)
        let u = self.forward();
        let back = if flip { -0.5 * BESIDE } else { 0.5 * BESIDE };
        for (f, s, back) in [(&mut one, -0.5 * side, 0.0), (&mut two, 0.5 * side, back)] {
            for (p, (away, aside)) in f.p.iter_mut().zip([(-back, -aside), (back, aside)]) {
                let s = BESIDE * (s + aside);
                p.shift([u[1] * s + u[0] * away, -u[0] * s + u[1] * away]);
            }
        }
        let [a0, a2] = std::mem::take(&mut one.p);
        let [a1, a3] = std::mem::take(&mut two.p);
        let rand = one.rand.clone();
        b.melee = Melee::new(one, vec![a0, a1, a2, a3], b.teams.clone());
        b.melee.fight.rand = rand;
        // the CPU (0x1C3800 at the round's start) of each one it plays, against its first foe
        for a in 0..4 {
            let Some(level) = b.cpus[a] else { continue };
            let o = b.melee.facing(a);
            let mut cpu = Cpu { data: self.cpu_data.clone(), ..Default::default() };
            let l = [b.own(self, a).clone(), b.own(self, o).clone()];
            let m = &mut b.melee;
            cpu.start(&mut m.fight.rand, [&m.actors[a], &m.actors[o]], [&l[0], &l[1]], level);
            b.melee.cpu[a] = Some(cpu);
            b.melee.cpu_mode = level.mode;
        }
        let (x, y) = b.melee.framed;
        let l = [b.own(self, x).clone(), b.own(self, y).clone()];
        let under = self.brawl_under(&b.melee);
        b.melee.restart_camera([&l[0], &l[1]], under);
    }

    /// The floor's height (mm) under the camera's pair, lowest.
    fn brawl_ground(&self, m: &Melee) -> f32 {
        let (x, y) = m.framed;
        let fl = self.floor.as_deref();
        [x, y].iter().filter_map(|&a| m.actors.get(a)).map(|p| fl.map_or(0.0, |fl| p.floor_at(fl, Vec3::new(p.hips[0], 0.0, p.hips[2])))).fold(f32::INFINITY, f32::min)
    }

    /// The floor under the fight camera's eye over [`Self::brawl_ground`] (as [`eye_floor`]'s).
    fn brawl_under(&self, m: &Melee) -> impl Fn([f32; 3], f32) -> f32 {
        let (fl, g) = (self.floor.clone(), self.brawl_ground(m));
        move |p: [f32; 3], was: f32| fl.as_deref().map_or(was, |fl| fl.under(Vec3::new(p[0], 0.0, p[2]), was + g) - g)
    }

    /// Fit a close shot inside the current walls with half a metre to spare. Try the nearest
    /// bearing on the camera floor before pulling in toward the subject.
    pub(super) fn clear_eye(&self, e: Vec3, t: Vec3) -> Vec3 {
        let fits = |e: Vec3| {
            let (mm, to) = (e * tekken::UNITS, t * tekken::UNITS);
            let past = mm + (mm - to).normalize_or_zero() * 500.0;
            self.floor.as_deref().is_none_or(|fl| eye_fits(fl, mm.to_array(), to.to_array())) && !crosses_wall(self.shown().p[0].active_walls(), [to.x, to.z], [past.x, past.z])
        };
        let turned = |deg: f32| t + Quat::from_rotation_y(deg.to_radians()) * (e - t);
        let pulled = |k: u32| t + (e - t) * (1.0 - k as f32 / 10.0);
        let e = (0..=36).flat_map(|k| [k as f32 * 5.0, k as f32 * -5.0]).map(turned).chain((1..8).map(pulled)).find(|&e| fits(e)).unwrap_or(e);
        Vec3::new(e.x, e.y.max(self.camera_floor(e) + 0.2), e.z)
    }

    fn replay_actor<'a>(&'a self, b: &'a Brawl, a: usize) -> (&'a T4Fight, usize) {
        let (h, k) = half(a);
        (if h == 0 { self } else { &b.mates }, k)
    }

    fn replay_ground(&self, b: &Brawl, pair: [usize; 2]) -> f32 {
        let [a, z] = pair.map(|a| {
            let (f, k) = self.replay_actor(b, a);
            f.floor_y(k)
        });
        a.min(z)
    }

    fn step_brawl_replay(&mut self, b: &Brawl, pair: [usize; 2], first: bool) {
        let mut cam = std::mem::take(&mut self.replay_cam);
        let lists = pair.map(|a| b.own(self, a).as_ref());
        if first {
            let last = pair.map(|a| &b.melee.actors[a]);
            cam = kumite_sim::t4::ReplayCamera::for_pair(last, lists, Some(0), self.stage);
        }
        let shown = pair.map(|a| {
            let (f, k) = self.replay_actor(b, a);
            &f.shown().p[k]
        });
        let g = self.replay_ground(b, pair);
        cam.step_pair(shown, lists, |p| self.camera_floor((Vec3::from(p) + Vec3::Y * g) / tekken::UNITS) * tekken::UNITS - g);
        self.replay_cam = cam;
    }

    /// The melee's group camera's eye and aim (m) on the floor under its pair, in the fight's field of view: the eye drawn
    /// back along its line till the living are in the picture (a body's width and height about each one's hips), or in toward the
    /// look-at where it stands off the arena, and only where [`eye_fits`] (a wider view or an eye past those places
    /// shows what Tekken 4's own camera never does: Jungle's water cut by its fades, its bank's floor layers).
    pub(super) fn brawl_camera(&self, b: &Brawl) -> (Vec3, Vec3, Option<f32>) {
        if matches!(self.phase, Phase::Intro(..)) {
            return if b.intro_mates { b.mates.duel_camera() } else { self.duel_camera() };
        }
        if let (Phase::Replay(..), Some(pair)) = (self.phase, b.finisher) {
            let (e, t, v) = self.replay_view(self.replay_ground(b, pair) / tekken::UNITS);
            return (self.clear_eye(e, t), t, v);
        }
        if let Some((a, n)) = self.brawl_winner(b) {
            let (h, k) = half(a);
            let (e, t) = if h == 0 { self.front(k, n) } else { b.mates.front(k, n) };
            return (self.clear_eye(e, t), t, None);
        }
        let g = self.brawl_ground(&b.melee);
        let ground = Vec3::Y * (if g.is_finite() { g } else { 0.0 }) / tekken::UNITS;
        let (place, at) = b.melee.camera();
        let (place, at) = (Vec3::from(place), Vec3::from(at));
        let back = Vec3::new(place.x - at.x, 0.0, place.z - at.z).normalize_or_zero();
        let moved = |d: f32| place + back * d;
        // (tan of half the view: the fight's 224 rows at 640.49 up and down, across as wide as the picture shown)
        let tan_v = 224.0 / 640.4927;
        let tan_h = tan_v * self.aspect;
        // The fight camera is relative to the lower of the two framed floors. Check the
        // other actors at their rendered heights too, including on stairs and banks.
        let [a, c] = self.hips();
        let [d, e] = b.mates.hips();
        let bodies = [a, d, c, e].map(|v| (v - ground) * tekken::UNITS);
        let all_in = |e: Vec3, s: f32| {
            let (tan_h, tan_v) = (tan_h * s, tan_v * s);
            let f = (at - e).normalize_or_zero();
            let r = f.cross(Vec3::Y).normalize_or_zero();
            let u = r.cross(f);
            b.melee.actors.iter().zip(bodies).filter(|(a, _)| a.health > 0).all(|(_, hips)| {
                let v = hips - e;
                let z = v.dot(f);
                z > BODY && (v.dot(r).abs() + BODY) / z <= tan_h && (v.dot(u).abs() + HEIGHT) / z <= tan_v
            })
        };
        // (the least `d` in `lo..hi` where `ok` holds, by halves: the eye glides)
        let least = |lo: f32, hi: f32, ok: &dyn Fn(f32) -> bool| {
            let (mut lo, mut hi) = (lo, hi);
            for _ in 0..12 {
                let m = (lo + hi) / 2.0;
                if ok(m) {
                    hi = m;
                } else {
                    lo = m;
                }
            }
            hi
        };
        let fits = |d: f32| self.floor.as_deref().is_none_or(|fl| eye_fits(fl, moved(d).to_array(), at.to_array()));
        let reach = place.distance(at) * MAX_IN;
        let d = if !fits(0.0) {
            // in, as far as it must
            if fits(-reach) {
                -least(0.0, reach, &|d| fits(-d))
            } else {
                0.0
            }
        } else if all_in(place, 1.0) {
            0.0
        } else {
            // back, as far as all four need and the arena lets it
            let need = least(0.0, MAX_BACK, &|d| all_in(moved(d), 1.0));
            // (the last that fits: a step short of the first that does not)
            if fits(need) {
                need
            } else {
                (least(0.0, need, &|d| !fits(d)) - need / 4096.0).max(0.0)
            }
        };
        // (the view widened as little as brings them all in, where the eye could not stand back far enough)
        let s = if all_in(moved(d), 1.0) { 1.0 } else { least(1.0, WIDEST, &|s| all_in(moved(d), s)) };
        (moved(d) / tekken::UNITS + ground, at / tekken::UNITS + ground, (s > 1.0).then(|| 2.0 * (tan_v * s).atan()))
    }

    /// A round's result: the actor its camera stands before (the first of the winning team standing) and the result's
    /// frame (255: the match's).
    fn brawl_winner(&self, b: &Brawl) -> Option<(usize, u32)> {
        let (w, n) = match self.phase {
            Phase::Result(Some(w), n) => (w, n),
            Phase::Won(w) => (w, 255),
            _ => return None,
        };
        Some((b.members(w).find(|&a| b.melee.standing(a))?, n))
    }

    /// TAG BRAWL's fighters the arena's people nearer than are hidden ([`crate::tekken::people_cut`]), their places on the
    /// floor (m): the living, or the winner its result's camera stands before (the main fight's two alone left people
    /// between the eye and the others, the eye among the crowd); none standing, the main fight's.
    pub fn brawl_grounds(&self) -> Option<Vec<Vec3>> {
        let b = self.brawl.as_ref()?;
        let ground = |a: usize| {
            let (h, k) = half(a);
            if h == 0 {
                self.grounds()[k]
            } else {
                b.mates.grounds()[k]
            }
        };
        if let Phase::Intro(k, _) = self.phase {
            return Some(vec![ground(2 * k + usize::from(b.intro_mates))]);
        }
        if let (Phase::Replay(..), Some(pair)) = (self.phase, b.finisher) {
            return Some(pair.map(ground).to_vec());
        }
        Some(match self.brawl_winner(b) {
            Some((a, _)) => vec![ground(a)],
            None => (0..b.melee.actors.len()).filter(|&a| b.melee.standing(a)).map(ground).collect(),
        })
        .filter(|g| !g.is_empty())
    }

    /// The fights' bodies to draw (the first members', then the mates'): body `m`'s fight and side.
    pub fn body(&self, m: usize) -> Option<(&T4Fight, usize)> {
        match (m, &self.brawl, &self.force) {
            (0 | 1, ..) => Some((self, m)),
            (2 | 3, Some(b), _) => Some((&b.mates, m - 2)),
            (m, _, Some(f)) => f.pairs.get((m - 2) / 2).map(|p| (p, (m - 2) % 2)),
            _ => None,
        }
    }

    /// The four as the melee has them into the two fights that draw them (their frame count, the main one the objects).
    fn show_brawl(&mut self, b: &mut Brawl) {
        self.track_melee(&mut b.melee, |_| true);
        let m = &b.melee;
        let a = &m.actors;
        self.fight = m.fight.clone();
        self.fight.p = [a[0].clone(), a[2].clone()];
        b.mates.fight = m.fight.clone();
        (b.mates.fight.p, b.mates.fight.breaks) = ([a[1].clone(), a[3].clone()], Default::default());
    }

    /// Is the round on for actor `a` (standing in a running fight)?
    fn brawl_live(&self, b: &Brawl, a: usize) -> bool {
        self.phase == Phase::Fight && b.melee.standing(a)
    }

    /// Play the intro shots on the two existing render groups while the melee stays at its
    /// starting positions. A skip from any slot travels through the same input stream as a move.
    fn brawl_intro(&mut self, b: &mut Brawl, skip: bool) {
        if skip {
            // Each shot consumes one outcome roll. Advance the skipped shots too so the next
            // round's victory poses and random state are independent of the skip frame.
            if let Phase::Intro(k, _) = self.phase {
                if !b.intro_mates {
                    for _ in k + 1..2 {
                        self.random();
                    }
                }
                let played = if b.intro_mates { k + 1 } else { 0 };
                for _ in played..2 {
                    b.mates.random();
                }
            }
        } else {
            loop {
                self.hidden = [b.intro_mates; 2];
                b.mates.hidden = [!b.intro_mates; 2];
                let f = if b.intro_mates { &mut b.mates } else { &mut *self };
                f.step([Pad::default(); 2]);
                if f.phase == Phase::Intro(1, 0) {
                    // Place the incoming actor before the renderer switches to it.
                    f.step([Pad::default(); 2]);
                }
                if b.intro_mates {
                    self.phase = b.mates.phase;
                    self.sounds.clear();
                    self.sounds.append(&mut b.mates.sounds);
                }
                if matches!(self.phase, Phase::Intro(..)) {
                    return;
                }
                if b.intro_mates {
                    break;
                }
                b.intro_mates = true;
                b.mates.phase = Phase::Intro(0, 0);
            }
        }
        for f in [&mut *self, &mut b.mates] {
            f.hidden = [false; 2];
            f.shot = None;
            f.sounds.clear();
            f.result_cam = None;
        }
        b.intro_mates = false;
        self.show_brawl(b);
        self.phase = Phase::Start(0);
        b.mates.phase = Phase::Fight;
    }

    /// TAG BRAWL's frame: the four's pads (slot order), the melee, each pair's sounds and effects, the round's flow.
    pub fn step_brawl(&mut self, pads: [Pad; 4]) {
        let Some(mut b) = self.brawl.take() else { return };
        self.sounds.clear();
        b.mates.sounds.clear();
        let skip = pads.iter().any(|p| p.start || p.buttons & 15 != 0);
        if matches!(self.phase, Phase::Intro(..)) {
            self.brawl_intro(&mut b, skip);
            self.brawl = Some(b);
            return;
        }
        self.banners.iter_mut().for_each(|x| x.age += 1);
        self.banners.retain(|x| x.age < 2 * FADE + x.hold);
        let replay = matches!(self.phase, Phase::Replay(..));
        let held = replay || matches!(self.phase, Phase::Won(_));
        if !held {
            let pads: Vec<Pad> = (0..4).map(|a| if self.brawl_live(&b, a) && b.cpus[a].is_none() { pads[a] } else { Pad::default() }).collect();
            b.melee.cpu_control = self.phase == Phase::Fight;
            // (a CPU down plays no more)
            for a in 0..4 {
                if !b.melee.standing(a) {
                    b.melee.cpu[a] = None;
                }
            }
            let own: Vec<Arc<MoveList>> = (0..4).map(|a| b.own(self, a).clone()).collect();
            let own: Vec<&MoveList> = own.iter().map(|l| &**l).collect();
            let lent = &b.lent;
            let lent = |i: usize, j: usize| -> &MoveList { lent.get(i).and_then(|r| r.get(j)).map_or(own[i], |l| &**l) };
            let mut melee = std::mem::take(&mut b.melee);
            melee.fight.eye_floor(self.brawl_under(&melee));
            melee.step(&own, &lent, &pads);
            // Throw damage runs on the linked pair's move commands, outside the
            // strike list. Keep the two actor IDs even if a new target is chosen.
            if self.phase == Phase::Fight {
                for &(a, v) in &melee.links {
                    let (prev, k) = self.replay_actor(&b, v);
                    if prev.fight.p[k].health > 0 && melee.actors[v].health <= 0 {
                        b.finisher = Some([a, v]);
                    }
                }
            }
            // Hold each winner independently. A short victory motion may end
            // while the partner's pose and the announcer are still playing.
            if let Phase::Result(Some(w), n) = self.phase {
                if n > 0 && b.wins[w] >= self.rounds_to_win {
                    for a in b.members(w) {
                        let (prev, k) = self.replay_actor(&b, a);
                        let old = &prev.fight.p[k];
                        let current = &mut melee.actors[a];
                        let stance = own[a].stance();
                        if old.health > 0 && old.mv != stance && (current.mv == stance || current.mv == old.mv && current.frame < old.frame) {
                            current.clone_from(old);
                        }
                    }
                }
            }
            b.melee = melee;
            self.show_brawl(&mut b);
            if matches!(self.phase, Phase::Fight | Phase::Over(..)) {
                self.record_frame();
                b.mates.record_frame();
            }
            // (the brawl back in place while my move's sounds look who is drawn: the phase holds a team, not a side)
            self.brawl = Some(b);
            self.move_sounds();
            let Some(back) = self.brawl.take() else { return };
            b = back;
            b.mates.move_sounds();
            for &(s, v, d, guarded) in &b.melee.hits.clone() {
                let ((hs, ks), (hv, kv)) = (half(s), half(v));
                let mut hits = [None; 2];
                hits[ks] = Some((d, guarded));
                if hs == 0 {
                    self.hit_sounds(hits);
                } else {
                    b.mates.hit_sounds(hits);
                }
                if !guarded {
                    if self.phase == Phase::Fight && b.melee.actors[v].health <= 0 {
                        b.finisher = Some([s, v]);
                    }
                    if hv == 0 {
                        self.damage_voice(kv, d);
                    } else {
                        b.mates.damage_voice(kv, d);
                    }
                }
            }
        }
        let next = self.brawl_flow(&mut b, pads.iter().any(|p| p.start));
        if let (Phase::Replay(_, n), Some(pair)) = (self.phase, b.finisher) {
            b.mates.phase = Phase::Replay(None, n);
            b.melee.hits.clear();
            self.step_brawl_replay(&b, pair, n == 0);
        } else if replay {
            b.mates.phase = Phase::Fight;
            self.banners.retain(|x| x.kind != 2);
        }
        if matches!(self.phase, Phase::Result(_, 0)) {
            self.history.clear();
            b.mates.history.clear();
        }
        for f in [&mut *self, &mut b.mates] {
            f.step_chains();
            f.step_effects();
        }
        self.sounds.append(&mut b.mates.sounds);
        self.brawl = Some(b);
        if next {
            self.round += 1;
            self.brawl_round();
        }
    }

    /// The round's flow (as [`T4Fight::step_round`]'s by the fight UI's `timeline`): a team is out once both (each for
    /// themselves: its one) are down; time up, the most health left wins.
    fn brawl_flow(&mut self, b: &mut Brawl, skip: bool) -> bool {
        let mut next = false;
        let timeline = self.ui["timeline"].clone();
        let t = |k: &str| timeline[k].as_u64().unwrap_or(0) as u32;
        let teams = b.wins.len();
        let health = |t: usize| b.members(t).map(|a| b.melee.actors[a].health.max(0)).sum::<i32>();
        let last = teams as u32 * (self.rounds_to_win - 1) + 1;
        self.phase = match self.phase {
            Phase::Start(n) => {
                if n == t("round_voice") {
                    let v = if self.round == last { self.ui["voices"]["final_round"].as_u64() } else { self.ui["voices"]["round_base"].as_u64().map(|b| b + u64::from(self.round) - 1) };
                    v.into_iter().for_each(|v| self.say(v));
                }
                if n == t("round_banner") {
                    if self.round == last {
                        self.banner("final_round", "FINAL ROUND".into(), None, None);
                    } else {
                        self.banner("round", format!("ROUND {}", self.round), None, None);
                    }
                    self.banner("ready", "READY?".into(), None, None);
                }
                if n == t("fight_banner") {
                    self.banner("fight", "FIGHT!".into(), None, None);
                }
                if n == t("fight_voice") {
                    self.se(0xCA);
                }
                if n + 1 >= t("control") {
                    Phase::Fight
                } else {
                    Phase::Start(n + 1)
                }
            }
            Phase::Fight => {
                self.clock = self.clock.saturating_sub(1);
                let up: Vec<usize> = (0..teams).filter(|&t| health(t) > 0).collect();
                // the K.O. table 0x30B998: 0 K.O., 1 TIME UP, 2 DOUBLE K.O., 3 PERFECT (the winners untouched)
                let full = |t: usize| b.members(t).all(|a| b.melee.actors[a].health >= self.max_health);
                match up[..] {
                    [] => Phase::Over(None, 2, 0),
                    [w] => Phase::Over(Some(w), if full(w) { 3 } else { 0 }, 0),
                    _ if self.clock == 0 => {
                        let best = up.iter().map(|&t| health(t)).max().unwrap_or(0);
                        let top: Vec<usize> = up.into_iter().filter(|&t| health(t) == best).collect();
                        Phase::Over((top.len() == 1).then(|| top[0]), 1, 0)
                    }
                    _ => Phase::Fight,
                }
            }
            Phase::Over(w, ko, n) => {
                let e = self.ui["ko_table"][ko].clone();
                if n == 0 {
                    match w {
                        Some(w) => b.wins[w] += 1,
                        // (a draw: a round to both teams; each for themselves, to nobody)
                        None if teams == 2 => b.wins.iter_mut().for_each(|w| *w += 1),
                        None => {}
                    }
                    log::info!("Tekken 4 TAG BRAWL round {} over: team {w:?}, wins {:?}", self.round, b.wins);
                    e["voice"].as_u64().into_iter().for_each(|v| self.say(v));
                    e["se"].as_u64().into_iter().for_each(|v| self.se(v));
                }
                if n == t("ko_banner") {
                    self.banner("ko", e["text"].as_str().unwrap_or("K.O.").into(), e["palette"].as_u64(), None);
                }
                if n + 1 < t("replay") {
                    Phase::Over(w, ko, n + 1)
                } else if ko != 1 && b.finisher.is_some() && !self.history.is_empty() {
                    self.replay_banner();
                    Phase::Replay(w, 0)
                } else {
                    Phase::Result(w, 0)
                }
            }
            Phase::Replay(w, n) if !skip && (n as usize + 1) < 2 * self.history.len() => Phase::Replay(w, n + 1),
            Phase::Replay(w, _) => Phase::Result(w, 0),
            Phase::Result(w, n) => {
                let won = w.filter(|&w| b.wins[w] >= self.rounds_to_win);
                // the winners standing to their round moves where they stand, the others to theirs from the floor (as VS:
                // the loser's lose move on the result's first frame, PCSX2; else nothing on screen moved for its 2.5 s)
                if let (0, Some(w)) = (n, w) {
                    for a in 0..b.teams.len() {
                        let win = b.teams[a] == w;
                        if win && !b.melee.standing(a) {
                            continue;
                        }
                        let (h, k) = half(a);
                        let f = if h == 0 { &mut *self } else { &mut b.mates };
                        f.play(
                            k,
                            match (win, won.is_some()) {
                                (true, true) => "win",
                                (true, false) => "round_win",
                                (false, true) => "lose",
                                (false, false) => "round_lose",
                            },
                        );
                        f.shot = None;
                        b.melee.actors[a] = f.fight.p[k].clone();
                    }
                }
                let res = self.ui["banners"]["result"].clone();
                match w {
                    None if n == t("result_text") => {
                        self.banner("result", "DRAW".into(), res["palette_draw"].as_u64(), None);
                        self.se(0xD2);
                    }
                    None => {}
                    Some(w) => {
                        // (the winners' roster rows; the match's end as Tekken 3's brawl: YOU WIN / YOU LOSE when one team
                        // has players, else two on two the team's number)
                        let humans: Vec<usize> = (0..teams).filter(|&t| b.members(t).any(|a| b.cpus[a].is_none())).collect();
                        let you = match (won, &humans[..]) {
                            (Some(_), &[h]) => Some(h == w),
                            _ => None,
                        };
                        let rows: Vec<Value> = b.members(w).filter_map(|a| b.own(self, a).roster).map(|r| self.ui["roster"][r].clone()).collect();
                        if n == t("result_text") {
                            // (the winners' short names: one a line)
                            let (names, word) = match you {
                                Some(win) => (vec!["YOU".to_string()], if win { "WIN" } else { "LOSE" }),
                                None if won.is_some() && teams == 2 => (vec![format!("TEAM {}", w + 1)], "WINS"),
                                None => (rows.iter().map(|r| r["short"].as_str().unwrap_or("").to_string()).collect(), "WINS"),
                            };
                            let (y, pal) = (self.ui["banners"]["wins"]["y"].clone(), res["palette_win"].as_u64());
                            let first = y[0].as_f64().unwrap_or(194.0);
                            let step = y[1].as_f64().unwrap_or(first + 40.0) - first;
                            for (i, name) in names.iter().enumerate() {
                                self.banner("wins", name.clone(), pal, Some(first + step * i as f64 - step * (names.len() as f64 - 1.0)));
                            }
                            self.banner("wins", word.into(), pal, y[1].as_f64());
                        }
                        // (the announcer as VS's 0x1BBAB8: YOU WIN / YOU LOSE SE 0xC6 / 0xC7; else each winner's name voice
                        // after the one before, its row's frames to the next, then "wins" SE 0xC8. The disc's announcer
                        // bank has no team call, so two on two names the team's two, as its banner)
                        match you {
                            Some(win) if n == t("result_text") => self.se(if win { 0xC6 } else { 0xC7 }),
                            Some(_) => {}
                            None => {
                                let mut at = t("result_text");
                                for r in &rows {
                                    if n == at {
                                        r["voice"].as_u64().into_iter().for_each(|v| self.say(v));
                                    }
                                    at += r["wins_delay"].as_u64().unwrap_or(0) as u32;
                                }
                                if n == at {
                                    self.se(0xC8);
                                }
                            }
                        }
                    }
                }
                // (the match's result stays up till its setup again)
                if n == t("result_text") && won.is_some() {
                    self.banners.iter_mut().for_each(|x| x.hold += 600);
                }
                match (n + 1 >= t("round_end"), won) {
                    (false, _) => Phase::Result(w, n + 1),
                    (true, Some(w)) => Phase::Won(w),
                    (true, None) => {
                        next = true;
                        Phase::Result(w, n)
                    }
                }
            }
            p => p,
        };
        next
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::indexing_slicing)] // tests: a failure stops them
mod tests {
    use super::*;

    /// `OK_T4_PACK=<a Tekken 4 pack>`: two on two with the CPU in all four slots (Paul and Law against Lei and King)
    /// plays the same twice over, frame by frame, the four land hits on the other team only, and a round ends in its time.
    #[test]
    fn two_on_two_is_deterministic() {
        let Some(p) = std::env::var_os("OK_T4_PACK") else {
            eprintln!("skipped: OK_T4_PACK unset");
            return;
        };
        let root = Path::new(&p).join("assets");
        let run = || {
            let mut f = T4Fight::load(&root, [0, 2], [1, 1], None, Arc::default()).unwrap();
            let mates = T4Fight::load(&root, [1, 3], [1, 1], None, Arc::default()).unwrap();
            let level = Some(Level { mode: 2, difficulty: 2, stage: 0 });
            f.brawl(mates, vec![0, 0, 1, 1], [level; 4]);
            f.step_brawl([Pad { start: true, ..Pad::default() }; 4]);
            let (mut trace, mut hits, mut over) = (Vec::new(), Vec::new(), false);
            // (the round's start and its 60 s: by K.O. or TIME UP)
            for _ in 0..60 * 65 {
                f.step_brawl([Pad::default(); 4]);
                let b = f.brawl.as_ref().unwrap();
                hits.extend(b.melee.hits.iter().map(|h| (h.0, h.1)));
                over |= matches!(f.phase, Phase::Over(..));
                trace.push(format!("{:?}", b.melee.actors.iter().map(|a| (a.hips, a.health, a.mv, a.frame)).collect::<Vec<_>>()));
            }
            (trace, hits, over)
        };
        let (a, hits, over) = run();
        let (b, ..) = run();
        assert!(a == b, "the runs part at frame {:?}", a.iter().zip(&b).position(|(x, y)| x != y));
        let team = |a: usize| a / 2;
        assert!(!hits.is_empty(), "nobody landed a hit");
        assert!(hits.iter().all(|&(s, v)| team(s) != team(v)), "a hit within a team: {hits:?}");
        assert!(over, "no round ended in its time");
    }

    /// `OK_T4_PACK`: each for themselves, Julia, Bryan, Kuma and Yoshimitsu as the test video's, the four players' button
    /// loops of its scripts: nobody with life left stays in one move 20 s. A reaction played from the wrong list is a move
    /// without motion, down for good: struck by another than the one faced (Bryan by Yoshimitsu facing Kuma), or in a
    /// trade read against the hitter's list as its own walk left it (Bryan and Yoshimitsu).
    #[test]
    fn free_for_all_nobody_stays_down() {
        let Some(p) = std::env::var_os("OK_T4_PACK") else {
            eprintln!("skipped: OK_T4_PACK unset");
            return;
        };
        let root = Path::new(&p).join("assets");
        // (the scripts' loops: "n*k" k frames of nothing, else buttons 1-4 and f / b / u / d held a frame)
        let loops = [
            "n*20,1,n*8,1,n*8,2,n*35,4,n*30,1+2,n*45,d+4,n*40,3+4,n*50,2,n*8,1,n*35,u+3,n*55,1,n*8,2,n*8,4,n*40,d+1+2,n*50",
            "n*35,2,n*8,1,n*30,3,n*8,4,n*40,d+3,n*35,1+2,n*45,u+4,n*55,1,n*8,1,n*8,1,n*40,3+4,n*50,d+2,n*40",
            "n*25,1,n*8,2,n*40,d+4,n*35,3,n*8,3,n*45,f+2,n*40,1+4,n*50,2,n*8,2,n*35,d+1,n*45,4,n*8,4,n*50",
            "n*30,3,n*30,1,n*8,2,n*8,1,n*40,b+1,n*45,2+3,n*50,d+3,n*35,1,n*8,1,n*8,2,n*45,u+1+2,n*55",
        ];
        let pads: Vec<Vec<Pad>> = loops
            .iter()
            .map(|l| {
                l.split(',')
                    .flat_map(|t| match t.strip_prefix("n*") {
                        Some(k) => vec![Pad::default(); k.parse().unwrap()],
                        None => vec![t.split('+').fold(Pad::default(), |p, k| match k {
                            "f" => Pad { right: true, ..p },
                            "b" => Pad { left: true, ..p },
                            "u" => Pad { up: true, ..p },
                            "d" => Pad { down: true, ..p },
                            b => Pad { buttons: p.buttons | 1 << (b.parse::<u8>().unwrap() - 1), ..p },
                        })],
                    })
                    .collect()
            })
            .collect();
        let mut f = T4Fight::load(&root, [10, 11], [1, 1], None, Arc::default()).unwrap();
        let mates = T4Fight::load(&root, [12, 4], [1, 1], None, Arc::default()).unwrap();
        f.brawl(mates, vec![0, 1, 2, 3], [None; 4]);
        let mut held = [(0, 0); 4];
        for i in 0..60 * 60 * 6 {
            f.step_brawl(std::array::from_fn(|a| pads[a][i % pads[a].len()]));
            if f.match_won() {
                break;
            }
            let b = f.brawl.as_ref().unwrap();
            for (a, x) in b.melee.actors.iter().enumerate() {
                held[a] = if f.phase == Phase::Fight && x.health > 0 && x.mv == held[a].0 { (x.mv, held[a].1 + 1) } else { (x.mv, 0) };
                assert!(held[a].1 < 60 * 20, "actor {a} in move {} since frame {} (round {})", x.mv, i - held[a].1, f.round);
            }
        }
        assert!(f.match_won(), "no match's end in six minutes");
    }

    /// `OK_T4_PACK`: each for themselves, slot 3 and then slot 4 the last one standing wins its round and the match
    /// (rounds won by team, the phase holding a team past the fight's two sides) through its result to the win pose, the
    /// others to their lose moves.
    #[test]
    fn slots_3_and_4_win_free_for_all() {
        let Some(p) = std::env::var_os("OK_T4_PACK") else {
            eprintln!("skipped: OK_T4_PACK unset");
            return;
        };
        let root = Path::new(&p).join("assets");
        for w in [2, 3] {
            let mut f = T4Fight::load(&root, [0, 2], [1, 1], None, Arc::default()).unwrap();
            let mates = T4Fight::load(&root, [1, 3], [1, 1], None, Arc::default()).unwrap();
            f.rounds_to_win = 1;
            f.brawl(mates, vec![0, 1, 2, 3], [None; 4]);
            f.step_brawl([Pad { start: true, ..Pad::default() }; 4]);
            for _ in 0..600 {
                if f.phase == Phase::Fight {
                    break;
                }
                f.step_brawl([Pad::default(); 4]);
            }
            for (a, x) in f.brawl.as_mut().unwrap().melee.actors.iter_mut().enumerate() {
                if a != w {
                    x.health = 0;
                }
            }
            // (the match's result line as VS's: the K.O.'s frames, then the result's to its line; the app's setup 300 later)
            let timeline = f.ui["timeline"].clone();
            let t = |k: &str| timeline[k].as_u64().unwrap() as usize;
            let mut line = None;
            for i in 0..60 * 20 {
                f.step_brawl([Pad::default(); 4]);
                let _ = (f.camera(), f.visible(0), f.visible(1));
                // (the losers to their lose moves from the floor on the result's first frame, as VS)
                if f.phase == Phase::Result(Some(w), 1) {
                    let b = f.brawl.as_ref().unwrap();
                    for a in (0..4).filter(|&a| a != w) {
                        let (h, k) = half(a);
                        let data = if h == 0 { &f.data[k] } else { &b.mates.data[k] };
                        let lose: Vec<u64> = data.rounds["lose"].as_array().unwrap().iter().filter_map(|o| o["chain"][0]["move"].as_u64()).collect();
                        assert!(lose.contains(&u64::from(b.melee.actors[a].mv)), "slot {} loser {a}: move {} not one of {lose:?}", w + 1, b.melee.actors[a].mv);
                    }
                }
                if f.match_won() && line.is_none() {
                    line = Some(i);
                }
            }
            assert_eq!(line, Some(t("replay") + t("result_text")), "slot {}", w + 1);
            assert_eq!(f.phase, Phase::Won(w), "slot {}", w + 1);
            let mut wins = vec![0; 4];
            wins[w] = 1;
            assert_eq!(f.brawl.as_ref().unwrap().wins, wins);
        }
    }

    /// `OK_T4_PACK`: the match's result calls as VS's: each for themselves the winner's name voice on the result's line,
    /// "wins" (SE 0xC8) its row's frames later; two on two the team's two names one after the other, then "wins"; one
    /// team of players YOU WIN / YOU LOSE (SE 0xC6 / 0xC7), no name.
    #[test]
    fn result_calls_the_winners_names() {
        let Some(p) = std::env::var_os("OK_T4_PACK") else {
            eprintln!("skipped: OK_T4_PACK unset");
            return;
        };
        let root = Path::new(&p).join("assets");
        let cpu = Some(Level { mode: 2, difficulty: 2, stage: 0 });
        for (teams, cpus, w) in [(vec![0, 1, 2, 3], [cpu; 4], 2), (vec![0, 0, 1, 1], [cpu; 4], 1), (vec![0, 1, 2, 3], [None, cpu, cpu, cpu], 0), (vec![0, 1, 2, 3], [None, cpu, cpu, cpu], 3)] {
            let mut f = T4Fight::load(&root, [0, 2], [1, 1], None, Arc::default()).unwrap();
            let mates = T4Fight::load(&root, [1, 3], [1, 1], None, Arc::default()).unwrap();
            f.rounds_to_win = 1;
            f.brawl(mates, teams.clone(), cpus);
            f.step_brawl([Pad { start: true, ..Pad::default() }; 4]);
            for _ in 0..600 {
                if f.phase == Phase::Fight {
                    break;
                }
                f.step_brawl([Pad::default(); 4]);
            }
            let b = f.brawl.as_mut().unwrap();
            for (a, x) in b.melee.actors.iter_mut().enumerate() {
                if teams[a] != w {
                    x.health = 0;
                }
            }
            let b = f.brawl.as_ref().unwrap();
            let rows: Vec<Value> = b.members(w).map(|a| f.ui["roster"][b.own(&f, a).roster.unwrap()].clone()).collect();
            let ui = f.ui.clone();
            let iop = |v: &Value| ui["voices"]["iop"][v.as_u64().unwrap() as usize].as_str().unwrap().to_string();
            let se = |id: &str| ui["voices"]["se"][id]["file"].as_str().unwrap().to_string();
            let t = |k: &str| ui["timeline"][k].as_u64().unwrap() as usize;
            let mut expected = Vec::new();
            // (the step drawing the result's line: the one after match_won's)
            let mut at = t("replay") + t("result_text") + 1;
            match cpus[0] {
                None => expected.push((at, se(if w == 0 { "0xc6" } else { "0xc7" }))),
                Some(_) => {
                    for r in &rows {
                        expected.push((at, iop(&r["voice"])));
                        at += r["wins_delay"].as_u64().unwrap() as usize;
                    }
                    expected.push((at, se("0xc8")));
                }
            }
            let mut calls = Vec::new();
            for i in 0..60 * 10 {
                f.sounds.clear();
                f.step_brawl([Pad::default(); 4]);
                // (the announcer from the result on: the K.O.'s calls before it)
                let said = f.sounds.iter().filter_map(|s| s.file.strip_prefix(&f.root).ok()).map(|s| s.to_string_lossy().into_owned());
                calls.extend(said.filter(|s| i >= t("replay") && s.contains("announcer")).map(|s| (i, s)));
            }
            assert_eq!(calls, expected, "teams {teams:?}, players {:?}, winner {w}", cpus.map(|c| c.is_none()));
        }
    }

    /// Arena `k` of the pack at `root`: its floor (with the camera polygons), walls and start area, as the app sets them.
    fn on_arena(root: &Path, k: usize, ids: [[usize; 2]; 2], teams: Vec<usize>) -> T4Fight {
        let st = kumite_assets::Stage::load(&root.join(format!("t4/stage_{k:02}.glb"))).unwrap();
        let units = |t: &Vec<[Vec3; 3]>| t.iter().map(|t| t.map(|v| v * tekken::UNITS)).collect();
        let floor = Arc::new(kumite_sim::Floor { triangles: units(&st.floor), rise: units(&st.t4_rise), wet: units(&st.t4_wet), water: units(&st.t4_water), cam: units(&st.t4_cam) });
        let walls: Arc<[kumite_sim::t4::Wall]> = st.t4_quads.iter().map(|q| (std::array::from_fn(|k| [q[3 * k], q[3 * k + 1], q[3 * k + 2]]), [q[12], q[13], q[14]])).collect();
        let m: serde_json::Value = serde_json::from_slice(&std::fs::read(root.join("../manifest.json")).unwrap()).unwrap();
        let e = m["stages"].as_array().unwrap().iter().find(|s| s["id"] == k).unwrap();
        let area = e["areas"][e["start"].as_u64().unwrap() as usize].as_array().unwrap().iter().map(|v| v.as_f64().unwrap() as f32).collect::<Vec<_>>();
        let load = |ids| T4Fight::load(root, ids, [1, 1], Some(floor.clone()), Arc::default()).unwrap();
        let mut f = load(ids[0]);
        let mut mates = load(ids[1]);
        for f in [&mut f, &mut mates] {
            f.set_walls(walls.clone());
            f.set_stage(k);
            f.set_area(area.clone().try_into().unwrap());
        }
        let level = Some(Level { mode: 2, difficulty: 2, stage: 0 });
        f.brawl(mates, teams, [level; 4]);
        f
    }

    #[test]
    fn head_follows_the_selected_opponent_across_render_pairs() {
        let Some(p) = std::env::var_os("OK_T4_PACK") else { return };
        let mut f = on_arena(&Path::new(&p).join("assets"), 3, [[5, 6], [7, 8]], vec![0, 1, 2, 3]);
        let mut skip = [Pad::default(); 4];
        skip[3].start = true;
        f.step_brawl(skip);
        let mut b = f.brawl.take().unwrap();
        b.melee.target[0] = 3;
        b.melee.actors[3].crossover_down(&b.mates.lists[1]);
        let mut expected = b.melee.actors[0].clone();
        for opponent in [3, 2] {
            if opponent == 2 {
                b.melee.links.push((0, 2));
            }
            let mut target = b.melee.actors[opponent].bone(4);
            f.show_brawl(&mut b);
            target[1] += if opponent == 3 { b.mates.floor_y(1) } else { f.floor_y(1) };
            target[1] -= f.floor_y(0);
            expected.track_head(Some(target));
            assert_eq!(f.fight.p[0].facing_mats(f.list(0)), expected.facing_mats(f.list(0)));
        }
    }

    #[test]
    fn introductions_and_replay_follow_all_four_slots() {
        let Some(p) = std::env::var_os("OK_T4_PACK") else { return };
        let mut f = on_arena(&Path::new(&p).join("assets"), 3, [[5, 6], [7, 8]], vec![0, 1, 2, 3]);
        let mut skip = [Pad::default(); 4];
        skip[3].start = true;
        let mut short = f.clone();
        short.step_brawl(skip);
        assert_eq!(short.phase, Phase::Start(0));
        let mut seen = [false; 4];
        for _ in 0..4 * 901 {
            if !matches!(f.phase, Phase::Intro(..)) {
                break;
            }
            let visible: Vec<_> = (0..4).filter(|&i| f.body(i).is_some_and(|(pair, k)| pair.visible(k))).collect();
            assert_eq!(visible.len(), 1);
            seen[visible[0]] = true;
            let (e, t, _) = f.camera();
            assert!(e.is_finite() && t.is_finite() && e.distance(t) > 0.1);
            assert!(!f.hud_shown());
            assert_eq!(f.clock, f.round_frames);
            f.step_brawl([Pad::default(); 4]);
        }
        assert!(seen.into_iter().all(|x| x));
        assert_eq!(f.phase, Phase::Start(0));
        assert_eq!(f.net_hash(), short.net_hash());
        for _ in 0..600 {
            if f.phase == Phase::Fight {
                break;
            }
            f.step_brawl([Pad::default(); 4]);
        }
        assert_eq!(f.phase, Phase::Fight);
        // A finisher by slot 4 against slot 1 crosses render groups. Test both
        // a complete playback and a synchronized skip from the fourth pad.
        let b = f.brawl.as_mut().unwrap();
        b.finisher = Some([3, 0]);
        for a in &mut b.melee.actors[..3] {
            a.health = 0;
        }
        for _ in 0..600 {
            f.step_brawl([Pad::default(); 4]);
            if matches!(f.phase, Phase::Replay(..)) {
                break;
            }
        }
        assert_eq!(f.phase, Phase::Replay(Some(3), 0));
        let mut short = f.clone();
        short.step_brawl(skip);
        assert_eq!(short.phase, Phase::Result(Some(3), 0));
        for n in 0..2 * f.history.len() {
            let b = f.brawl.as_ref().unwrap();
            assert_eq!(b.mates.phase, Phase::Replay(None, n as u32));
            for pair in [&f, &b.mates] {
                assert!(std::ptr::eq(pair.shown(), &*pair.history[n / 2]));
            }
            let (e, t, v) = f.camera();
            assert!(e.is_finite() && t.is_finite() && v.is_some());
            assert_eq!(f.clock, short.clock);
            f.step_brawl([Pad::default(); 4]);
        }
        assert_eq!(f.phase, short.phase);
        assert_eq!(f.net_hash(), short.net_hash());
        assert!(f.history.is_empty() && f.brawl.as_ref().unwrap().mates.history.is_empty());
    }

    /// The fight's camera over a CPU match (fight frames only): the most it turns in a frame and in a second (degrees,
    /// past the cuts: over 90 degrees in a frame), the cuts, the most the aim's speed changes in a frame (mm) and the
    /// share of frames some living fighter's body (0.4 m beside its hips, 0.9 m above and below) leaves the picture as shown, 16:9.
    fn camera_turns(f: &mut T4Fight) -> (f32, f32, u32, f32, f32) {
        let (mut yaws, mut aims, mut out, mut n) = (Vec::<f32>::new(), Vec::<Vec3>::new(), 0, 0);
        let (mut frame, mut second, mut cuts, mut jerk) = (0.0f32, 0.0f32, 0, 0.0f32);
        for _ in 0..60 * 60 * 4 {
            f.step_brawl([Pad::default(); 4]);
            if f.match_won() {
                break;
            }
            if f.phase != Phase::Fight {
                (yaws, aims) = (Vec::new(), Vec::new());
                continue;
            }
            let (e, t, fov) = f.camera();
            let yaw = (e.x - t.x).atan2(e.z - t.z).to_degrees();
            if let Some(&y) = yaws.last() {
                let d = (yaw - y + 540.0).rem_euclid(360.0) - 180.0;
                if d.abs() > 90.0 {
                    cuts += 1;
                    (yaws, aims) = (Vec::new(), Vec::new());
                } else {
                    frame = frame.max(d.abs());
                }
            }
            yaws.push(yaw);
            if yaws.len() > 60 {
                second = second.max(yaws.windows(2).rev().take(60).map(|w| ((w[1] - w[0] + 540.0).rem_euclid(360.0) - 180.0).abs()).sum::<f32>());
            }
            aims.push(t * tekken::UNITS);
            if let [.., a, b, c] = aims[..] {
                jerk = jerk.max((c - 2.0 * b + a).length());
            }
            let fw = (t - e).normalize();
            let r = fw.cross(Vec3::Y).normalize();
            let u = r.cross(fw);
            let tan_v = fov.map_or(224.0 / 640.4927, |v| (v / 2.0).tan());
            let tan_h = tan_v * f.aspect;
            let b = f.brawl.as_ref().unwrap();
            n += 1;
            out += u32::from(b.melee.actors.iter().enumerate().filter(|(_, a)| a.health > 0).any(|(a, _)| {
                let (h, k) = half(a);
                let v = if h == 0 { f.hips()[k] } else { b.mates.hips()[k] } - e;
                let z = v.dot(fw);
                z <= 0.4 || (v.dot(r).abs() + 0.4) / z > tan_h || (v.dot(u).abs() + 0.9) / z > tan_v
            }));
        }
        (frame, second, cuts, jerk, out as f32 / n.max(1) as f32)
    }

    /// `OK_T4_PACK`: CPU matches of two on two and each for themselves on five arenas: the camera turns at most 1 degree
    /// a frame and 50 a second (the last two's, or off the camera polygons; 6 among more), cuts at most twice a match and
    /// keeps the living's whole bodies in the 16:9 picture 97% of the time (the camera that framed the two furthest apart
    /// swung 4-90 degrees a frame with every new pair, up to 200 a second, and cut 17-32 times on Jungle and Laboratory;
    /// framing for 4:3 cut bodies 4-10% of the time there), and starts each with the four apart across it (a mate beside
    /// its partner stood hidden behind it).
    #[test]
    fn brawl_camera_holds_its_side() {
        let Some(p) = std::env::var_os("OK_T4_PACK") else {
            eprintln!("skipped: OK_T4_PACK unset");
            return;
        };
        let root = Path::new(&p).join("assets");
        for (k, ids) in [(0, [[0, 2], [1, 3]]), (3, [[5, 6], [7, 8]]), (5, [[10, 11], [12, 4]]), (6, [[13, 14], [15, 9]]), (7, [[16, 17], [18, 2]])] {
            for teams in [vec![0, 0, 1, 1], vec![0, 1, 2, 3]] {
                let mut f = on_arena(&root, k, ids, teams.clone());
                f.aspect = 16.0 / 9.0;
                let start = apart(&f.brawl.as_ref().unwrap().melee);
                let (frame, second, cuts, jerk, out) = camera_turns(&mut f);
                eprintln!("arena {k} teams {teams:?}: most {frame:.2} deg a frame, {second:.1} a second, {cuts} cuts, aim jerk {jerk:.1} mm, {:.1}% out, {start:.3} apart at the start", out * 100.0);
                assert!(frame <= 1.0 && second <= 50.0 && cuts <= 2 && out <= 0.03 && start >= 0.08, "arena {k} teams {teams:?}");
            }
        }
    }
}
