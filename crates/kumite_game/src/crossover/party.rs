//! Local Cross-fight for three or four players. A seat stays tied to its
//! controller even when targeting changes or a native throw takes two actors.
use super::*;
use anyhow::ensure;
use sparring::Sparring;

pub use kumite_catalog::MAX_PLAYERS as MAX;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rules {
    Free,
    Teams,
}

impl Rules {
    pub fn side(self, seat: usize) -> usize {
        if self == Self::Teams {
            seat % 2
        } else {
            seat
        }
    }
    fn winner(self, health: &[i32], timeout: bool) -> Option<Option<usize>> {
        let mut totals = [0; MAX];
        for (i, &hp) in health.iter().enumerate() {
            totals[self.side(i)] += hp.max(0);
        }
        let best = *totals.iter().max()?;
        if !timeout && totals.iter().filter(|&&h| h > 0).count() > 1 {
            return None;
        }
        let mut top = totals.iter().enumerate().filter(|(_, h)| **h == best);
        let candidate = top.next()?.0;
        Some((top.next().is_none()).then_some(candidate))
    }
}

struct Guest {
    fighter: Fighter,
    view: View,
    pose: Option<Vec<glam::Mat4>>,
}
struct Link {
    seats: [usize; 2],
    pair: grapple::Pair,
}
pub struct Party {
    guests: Vec<Guest>,
    links: Vec<Link>,
    drivers: [Sparring; MAX],
    pub rules: Rules,
    pub wins: [u32; MAX],
    pub winner: Option<usize>,
    pub out: [bool; MAX],
    knockout: [u8; MAX],
    pub targets: [usize; MAX],
    pub hits: Vec<(usize, usize, Contact)>,
}
impl Party {
    pub fn new(game: &mut Match, fighters: Vec<Fighter>, rules: Rules) -> Result<Self> {
        ensure!((1..=MAX - 2).contains(&fighters.len()), "expected three or four fighters");
        ensure!(rules == Rules::Free || fighters.len() == 2, "2v2 requires four fighters");
        let mut p = Self {
            guests: fighters.into_iter().map(|fighter| Guest { view: fighter.view(), fighter, pose: None }).collect(),
            links: vec![],
            drivers: Default::default(),
            rules,
            wins: [0; MAX],
            winner: None,
            out: [false; MAX],
            knockout: [0; MAX],
            targets: [0; MAX],
            hits: vec![],
        };
        p.restart(game);
        Ok(p)
    }
    pub fn count(&self) -> usize {
        2 + self.guests.len()
    }
    pub fn fighter<'a>(&'a self, game: &'a Match, i: usize) -> &'a Fighter {
        if i < 2 {
            &game.fighters[i]
        } else {
            &self.guests[i - 2].fighter
        }
    }
    pub fn fighter_mut<'a>(&'a mut self, game: &'a mut Match, i: usize) -> &'a mut Fighter {
        if i < 2 {
            &mut game.fighters[i]
        } else {
            &mut self.guests[i - 2].fighter
        }
    }
    pub fn view<'a>(&'a self, game: &'a Match, i: usize) -> &'a View {
        if i < 2 {
            &game.views[i]
        } else {
            &self.guests[i - 2].view
        }
    }
    fn put(&mut self, game: &mut Match, i: usize, v: View) {
        if i < 2 {
            game.views[i] = v
        } else {
            self.guests[i - 2].view = v
        }
    }
    pub fn pose<'a>(&'a self, game: &'a Match, i: usize) -> Option<&'a [glam::Mat4]> {
        if i < 2 {
            game.pose_override[i].as_deref()
        } else {
            self.guests[i - 2].pose.as_deref()
        }
    }
    pub fn health(&self, game: &Match, i: usize) -> i32 {
        if self.out[i] || self.knockout[i] != 0 {
            0
        } else {
            self.view(game, i).health.clamp(0, 10000)
        }
    }
    pub fn restart(&mut self, game: &mut Match) {
        self.wins = [0; MAX];
        self.reset(game)
    }
    fn reset(&mut self, game: &mut Match) {
        self.hits.clear();
        self.links.clear();
        self.winner = None;
        self.out.fill(false);
        self.knockout.fill(0);
        self.drivers = Default::default();
        game.wins = [0; 2];
        game.reset_arena();
        let z = game.screen_right.cross(Vec3::Y);
        let (a, b) = (game.spawn[0], game.spawn[1]);
        let mid = (a + b) * 0.5;
        let layout = if self.count() == 3 { [a - z * 0.55, b - z * 0.55, mid + z * 1.35, mid] } else { [a - z * 0.82, b - z * 0.82, a + z * 0.82, b + z * 0.82] };
        let spawn: [Vec3; MAX] = std::array::from_fn(|i| {
            let origin = game.spawn[i % 2];
            let p = game.bound_position(origin, layout[i]).0;
            p.with_y(game.ground_height(p, i % 2))
        });
        for i in 0..self.count() {
            let j = if i == 2 && self.count() == 3 { 0 } else { i ^ 1 };
            self.targets[i] = j;
            let first = self.wins == [0; MAX];
            self.fighter_mut(game, i).reset(spawn[i], spawn[j], first);
            let v = self.fighter(game, i).view();
            self.put(game, i, v);
        }
        for g in &mut self.guests {
            g.pose = None;
        }
    }

    // Borrow the two native controller slots for a directed interaction. Only
    // the actor, its completed view and the authored pose move. Scores, pad
    // assignments and the arena remain in the shared round.
    fn exchange(&mut self, game: &mut Match, a: usize, b: usize) {
        if a == b {
            return;
        }
        if b < 2 {
            game.fighters.swap(a, b);
            game.views.swap(a, b);
            game.pose_override.swap(a, b);
        } else {
            let guest = &mut self.guests[b - 2];
            std::mem::swap(&mut game.fighters[a], &mut guest.fighter);
            std::mem::swap(&mut game.views[a], &mut guest.view);
            std::mem::swap(&mut game.pose_override[a], &mut guest.pose);
        }
    }
    fn together<T>(&mut self, game: &mut Match, [a, b]: [usize; 2], f: impl FnOnce(&mut Match) -> T) -> T {
        debug_assert_ne!(a, b);
        let other = if b == 0 { a } else { b };
        self.exchange(game, 0, a);
        self.exchange(game, 1, other);
        let value = f(game);
        self.exchange(game, 1, other);
        self.exchange(game, 0, a);
        value
    }
    fn target(&self, game: &Match, i: usize) -> Option<usize> {
        let d = |j| self.view(game, i).position.distance_squared(self.view(game, j).position);
        (0..self.count()).filter(|&j| self.rules.side(i) != self.rules.side(j) && self.health(game, j) > 0).min_by(|&a, &b| {
            let score = |j| d(j) * if j == self.targets[i] { 0.8 } else { 1. };
            score(a).total_cmp(&score(b))
        })
    }
    fn advance(&mut self, game: &mut Match, mut pads: [Pad; MAX], ai: [bool; MAX], busy: &[bool; MAX]) {
        let axis = game.screen_right;
        let phase = game.phase;
        for i in 0..self.count() {
            if busy[i] || self.out[i] {
                continue;
            }
            let Some(j) = self.target(game, i) else { continue };
            self.targets[i] = j;
            let auto = ai[i] && phase == Phase::Fight && self.health(game, i) > 0;
            let assist = self.fighter_mut(game, i).set_cpu(auto, phase == Phase::Fight);
            if assist {
                let mut brain = std::mem::take(&mut self.drivers[i]);
                pads[i] = self.together(game, [i, j], |g| brain.pads(g, [true, false])[0]);
                self.drivers[i] = brain;
            }
            if self.health(game, i) == 0 || phase != Phase::Fight {
                pads[i] = Pad::default()
            }
            self.together(game, [i, j], |g| g.fighters[0].advance(pads[i], &g.state.views[1], axis, phase));
        }
    }

    fn place(&mut self, game: &mut Match, before: [Vec3; MAX], busy: &[bool; MAX]) {
        let mut delta = [Vec3::ZERO; MAX];
        let n = self.count();
        let bodies: Vec<_> = (0..n).map(|i| self.fighter(game, i).body()).collect();
        for i in 0..n {
            if busy[i] || self.health(game, i) == 0 {
                continue;
            }
            for j in i + 1..n {
                if busy[j] || self.health(game, j) == 0 {
                    continue;
                }
                let gap = (self.fighter(game, j).position() - self.fighter(game, i).position()).with_y(0.);
                let axis = gap.normalize_or(game.screen_right);
                let overlap = kumite_sim::crossover::body_overlap(&bodies[i], &bodies[j], axis);
                let push = axis * (0.72 - gap.length()).max((overlap * 0.5).min(0.2)).max(0.) * 0.5;
                delta[i] -= push;
                delta[j] += push;
            }
        }
        for i in 0..n {
            if busy[i] || self.out[i] {
                continue;
            }
            let old = self.fighter(game, i).position();
            let (p, _) = game.bound_position(before[i], old + delta[i]);
            let floor = game.ground_height(p, i % 2);
            let terrain = game.doa2_ground.is_some();
            let f = self.fighter_mut(game, i);
            f.shift(p - old);
            f.floor(floor, terrain);
            let mut v = f.view();
            if game.vf4_walls && !game.enclosed {
                if let Some(arena) = game.vf_mut() {
                    let offset = v.position - before[i];
                    let body: Vec<_> = v.hurt.iter().map(|b| kumite_sim::crossover::Sweep { from: b.to - offset, ..*b }).collect();
                    let (push, _) = arena.fight.crossover_external_walls(&arena.setup, &body, false);
                    if push.length_squared() > 1e-8 {
                        self.fighter_mut(game, i).shift(push);
                        v = self.fighter(game, i).view()
                    }
                }
                if game.phase == Phase::Fight && game.vf().is_some_and(|a| a.setup.stage.crossover_ringout(&v.hurt)) {
                    self.out[i] = true;
                }
            }
            if game.phase == Phase::Fight && game.outside_square(v.position) {
                self.out[i] = true;
            }
            // Just as in a duel, a moving target can cross an attack between ticks.
            v.sweep_from(&self.view(game, i).hurt);
            self.put(game, i, v);
        }
    }
    fn strikes(&mut self, game: &mut Match, busy: &[bool; MAX]) {
        // Sample every collision before any damage is applied so trades survive.
        let mut pending = vec![];
        for i in 0..self.count() {
            if self.health(game, i) == 0 || busy[i] {
                continue;
            }
            for (j, &locked) in busy.iter().enumerate().take(self.count()).skip(i + 1) {
                if locked || self.health(game, j) == 0 || self.rules.side(i) == self.rules.side(j) {
                    continue;
                }
                for h in contacts([self.view(game, i), self.view(game, j)]) {
                    let (a, b) = if h.attacker == 0 { (i, j) } else { (j, i) };
                    pending.push((a, b, h))
                }
            }
        }
        for (a, _, h) in &mut pending {
            self.fighter_mut(game, *a).confirm(h)
        }
        for (a, b, h) in &pending {
            self.together(game, [*a, *b], |g| {
                if let Fighter::Tekken4(t) = &mut g.fighters[0] {
                    t.crossover_hit(1, h)
                }
                g.fighters[1].receive(h, &g.state.views[0])
            });
        }
        if !pending.is_empty() {
            for (i, &locked) in busy.iter().enumerate().take(self.count()) {
                if !locked {
                    self.put(game, i, self.fighter(game, i).view())
                }
            }
        }
        self.hits.extend(pending)
    }
    fn link(&mut self, game: &mut Match, seats: [usize; 2], busy: &mut [bool; MAX], f: impl FnOnce(&mut Match)) {
        let (pair, hits) = self.together(game, seats, |g| {
            f(g);
            if g.state.pair.is_some() {
                g.refresh();
                g.grapple_pose();
            }
            g.state.pose_fade = None;
            (g.state.pair.take(), std::mem::take(&mut g.state.hits))
        });
        for h in hits {
            self.hits.push((seats[h.attacker], seats[1 - h.attacker], h))
        }
        if let Some(pair) = pair {
            self.links.push(Link { seats, pair });
            for i in seats {
                busy[i] = true
            }
        }
    }
    fn throws(&mut self, game: &mut Match, busy: &mut [bool; MAX]) {
        for i in 0..self.count() {
            let j = self.targets[i];
            if busy[i] || busy[j] || self.health(game, i) == 0 || self.health(game, j) == 0 {
                continue;
            }
            let drive = match self.fighter(game, i) {
                Fighter::Psx(b) if b.sim.guest_holds() => Some(b.motion()),
                Fighter::BloodyRoar(b) if b.driving() => Some(format!("br3_drive_{}", b.motion())),
                Fighter::Doa(d, _) if d.held => Some("doa2_hold".into()),
                _ => None,
            };
            if let Some(name) = drive {
                self.link(game, [i, j], busy, |g| g.begin_pair(0, name, true))
            } else if !self.hits.iter().any(|(a, b, _)| [i, j].contains(a) || [i, j].contains(b)) {
                self.link(game, [i, j], busy, Match::try_grab)
            }
        }
    }
    pub fn step(&mut self, game: &mut Match, pads: [Pad; MAX], ai: [bool; MAX]) {
        if game.phase == Phase::Over {
            return;
        }
        game.frame += 1;
        game.phase_frame += 1;
        self.hits.clear();
        if game.phase == Phase::Ko && game.phase_frame >= 120 && self.links.is_empty() {
            if self.wins.iter().any(|&v| v >= game.rounds) {
                game.phase = Phase::Over
            } else {
                self.reset(game)
            }
            return;
        }
        if game.phase == Phase::Ready && game.phase_frame >= game.state.ready_frames {
            game.phase = Phase::Fight;
            game.phase_frame = 0
        }
        let mut before = [Vec3::ZERO; MAX];
        for (i, p) in before.iter_mut().enumerate().take(self.count()) {
            *p = self.view(game, i).position
        }
        let mut busy = [false; MAX];
        for Link { seats, pair } in std::mem::take(&mut self.links) {
            for i in seats {
                busy[i] = true
            }
            let mut out = None;
            self.link(game, seats, &mut busy, |g| {
                g.state.pair = Some(pair);
                g.step_grapple(seats.map(|i| pads[i]));
                if g.state.pair.is_some() {
                    out = g.grapple_boundaries(seats.map(|i| before[i]))
                }
            });
            if let Some(k) = out {
                self.out[seats[k]] = true;
            }
        }
        self.advance(game, pads, ai, &busy);
        self.place(game, before, &busy);
        if game.phase == Phase::Fight {
            self.strikes(game, &busy);
            self.throws(game, &mut busy);
            game.clock = game.clock.saturating_sub(1);
            let health: Vec<_> = (0..self.count()).map(|i| self.health(game, i)).collect();
            if let Some(winner) = self.rules.winner(&health, game.clock == 0) {
                self.winner = winner;
                if let Some(side) = winner {
                    self.wins[side] += 1
                }
                game.phase = Phase::Ko;
                game.phase_frame = 0;
            }
        }
        // Native controllers can recover into a standing loop when their
        // own duel has no result sequence. Keep the impact visible briefly,
        // finishing paired moves first, then retire the actor until reset.
        for (i, &linked) in busy.iter().enumerate().take(self.count()) {
            if self.out[i] {
                continue;
            }
            if self.health(game, i) == 0 {
                if !linked || self.knockout[i] == 0 {
                    self.knockout[i] += 1;
                }
                if self.knockout[i] >= 35 {
                    self.out[i] = true;
                    continue;
                }
            }
            if let Fighter::Tekken4(g) = self.fighter_mut(game, i) {
                g.crossover_visual_step()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn team_elimination_and_timeouts() {
        assert_eq!(Rules::Teams.winner(&[0, 200, 100, 0], false), None);
        assert_eq!(Rules::Teams.winner(&[0, 0, 100, 0], false), Some(Some(0)));
        assert_eq!(Rules::Teams.winner(&[700, 200, 0, 600], true), Some(Some(1)));
        assert_eq!(Rules::Free.winner(&[0, 0, 100], false), Some(Some(2)));
        assert_eq!(Rules::Free.winner(&[0, 0, 0], false), Some(None));
        assert_eq!(Rules::Free.winner(&[900, 100, 900, 0], true), Some(None));
    }
}
