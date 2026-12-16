//! Local and network games consume the same ordered set of pads per tick.
//! Resolve contacts from one snapshot, then commit damage (including trades).
use super::*;
use crate::tobal2::quest::Quest;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rule {
    Free,
    Teams,
    Quest,
}
impl Rule {
    pub fn team(self, seat: usize, count: usize) -> usize {
        match self {
            Self::Free => seat,
            Self::Teams => seat % 2,
            Self::Quest => usize::from(seat + 1 == count),
        }
    }
}
pub struct Group {
    pub rule: Rule,
    pub players: Vec<Fighter>,
    pub missiles: Vec<Option<Projectile>>,
    pub ticks: u32,
    pub ended: u16,
    pub winning_team: Option<usize>,
    pub flash: Option<(Vec3, bool, u8)>,
    pub capture: Option<(usize, i32)>,
    pub hits: [u16; 5],
    throwing: [bool; 4],
}
impl Group {
    pub fn load(root: &Path, picks: &[Pick], rule: Rule) -> Result<Self> {
        ensure!(
            match rule {
                Rule::Teams => picks.len() == 4,
                Rule::Free => (2..=4).contains(&picks.len()),
                Rule::Quest => (3..=5).contains(&picks.len()),
            },
            "wrong party size"
        );
        let mut players = Vec::new();
        for pair in picks.chunks(2) {
            let f = Fight::matchup(root, [pair[0], pair.get(1).copied().unwrap_or_default()])?;
            players.extend(f.players.into_iter().take(pair.len()));
        }
        Ok(Self::new(players, rule))
    }
    fn new(mut players: Vec<Fighter>, rule: Rule) -> Self {
        let n = players.len();
        for (i, a) in players.iter_mut().enumerate() {
            let z = if rule == Rule::Quest {
                if i == n - 1 {
                    0.
                } else {
                    (i as f32 - (n - 2) as f32 * 0.5) * 1200.
                }
            } else if n == 3 && i == 2 {
                1200.
            } else if n > 2 {
                if i < 2 {
                    -800.
                } else {
                    800.
                }
            } else {
                0.
            };
            a.side = if (rule == Rule::Quest && i + 1 < n) || (rule != Rule::Quest && i % 2 == 0) { 1. } else { -1. };
            a.face = Vec2::X * a.side;
            let offset = if rule == Rule::Quest {
                if i + 1 == n {
                    1380.
                } else {
                    840. + (i % 2) as f32 * 1110.
                }
            } else if i >= 2 {
                2020.
            } else {
                980.
            };
            a.pos = Vec2::new(-a.side * offset, z);
        }
        Self { rule, players, missiles: vec![None; n], ticks: 0, ended: 0, winning_team: None, flash: None, capture: None, hits: [0; 5], throwing: [false; 4] }
    }
    fn team(&self, i: usize) -> usize {
        self.rule.team(i, self.players.len())
    }
    pub fn target(&self, i: usize) -> Option<usize> {
        let a = &self.players[i];
        self.players
            .iter()
            .enumerate()
            .filter(|(j, b)| b.hp > 0 && self.team(i) != self.team(*j))
            .min_by(|(_, b), (_, c)| a.pos.distance_squared(b.pos).total_cmp(&a.pos.distance_squared(c.pos)))
            .map(|(j, _)| j)
    }
    pub fn cpu(&self, i: usize, level: usize) -> Pad {
        self.target(i).map_or_else(Pad::default, |j| Fight::think(&self.players[i], &self.players[j], i, self.ticks, self.hits[i], level))
    }
    pub fn step(&mut self, input: [Pad; 4], heroes: &mut [&mut Quest]) {
        if let Some((p, b, t)) = self.flash {
            self.flash = (t > 1).then(|| (p, b, t - 1));
        }
        if self.ended > 0 {
            self.ended = self.ended.saturating_add(1);
            return;
        }
        let n = self.players.len();
        let mut pos = [Vec2::ZERO; 5];
        let mut startup = [false; 5];
        let mut targets = [None; 5];
        for (i, a) in self.players.iter().enumerate() {
            pos[i] = a.pos;
            startup[i] = a.state == State::Strike && a.pose.phase == Phase::Startup;
            if a.hp > 0 {
                targets[i] = self.target(i);
            }
        }
        for (i, j) in targets.iter().copied().enumerate().take(n) {
            let Some(j) = j else { continue };
            let mut pad = if self.rule == Rule::Quest && i + 1 == n { self.cpu(i, 2) } else { input[i] };
            let a = &mut self.players[i];
            a.side = if pos[j].x >= pos[i].x { 1. } else { -1. };
            if let Some(q) = heroes.get_mut(i) {
                q.pack.other_ticks = q.pack.other_ticks.saturating_add(1);
                let held = pad.buttons & 12 == 12;
                if held {
                    pad.buttons = 0;
                    if !self.throwing[i] && q.stones() > 0 && a.state == State::Idle && self.missiles[i].is_none() {
                        q.throw();
                        let mut stone = Projectile::cast(a, 9);
                        stone.stone = true;
                        stone.velocity = (self.players[j].target(0) - stone.pos).normalize_or_zero() * 128.;
                        self.missiles[i] = Some(stone);
                    }
                }
                self.throwing[i] = held;
            }
            self.players[i].advance(pad, pos[j]);
        }
        for i in 0..n {
            for j in i + 1..n {
                let (left, right) = self.players.split_at_mut(j);
                let (a, b) = (&mut left[i], &mut right[0]);
                if a.hp == 0 || b.hp == 0 {
                    continue;
                }
                let d = b.pos - a.pos;
                let push = d.try_normalize().unwrap_or(Vec2::X) * (a.radius() + b.radius() - d.length()).max(0.) * 0.5;
                a.pos -= push;
                b.pos += push;
            }
        }
        let mut hits = Vec::with_capacity(n);
        for (i, &target) in targets.iter().enumerate().take(n) {
            let Some(j) = target else { continue };
            let a = &self.players[i];
            let b = &self.players[j];
            let missile = &mut self.missiles[i];
            if a.state == State::Strike
                && !a.connected
                && missile.is_none()
                && let Some((at, damage)) = a.library.clips[&a.id].cast
                && a.frame == at
            {
                *missile = Some(Projectile::cast(a, damage));
            }
            let mut contact = a.hit(b);
            let mut melee = true;
            if let Some(p) = missile {
                if let Some(hit) = p.step(b) {
                    if p.stone && !hit.2 && b.hp <= p.damage && self.capture.is_none() {
                        self.capture = Some((i, b.hp));
                    }
                    contact = Some(hit);
                    melee = false;
                }
                if p.life == 0 {
                    *missile = None;
                }
            }
            if let Some((mut damage, point, guard)) = contact {
                if let Some(q) = heroes.get_mut(i).filter(|q| q.dungeon != 4) {
                    damage = Fight::quest_damage(&mut q.pack, a, true, guard, self.capture.is_some(), point, damage);
                }
                if let Some(q) = heroes.get_mut(j).filter(|q| q.dungeon != 4) {
                    damage = Fight::quest_damage(&mut q.pack, b, false, guard, false, point, damage);
                }
                if melee && startup[j] {
                    damage += damage / 2;
                }
                hits.push((i, j, damage, point, guard, melee));
            }
        }
        for &(i, _, _, _, guard, melee) in &hits {
            if melee {
                self.players[i].connect(guard);
            }
        }
        for (i, j, damage, point, guard, _) in hits {
            let face = self.players[i].face;
            let b = &mut self.players[j];
            b.pos += face * if guard { 110. } else { 270. };
            self.flash = Some((point, guard, 10));
            if !guard {
                self.hits[i] = self.hits[i].saturating_add(1);
                b.hp = (b.hp - damage).max(0);
                b.begin(58, State::Hit);
                b.stun = 14;
            }
        }
        self.ticks += 1;
        let mut total = [0; 4];
        for (i, a) in self.players.iter_mut().enumerate() {
            if a.pos.abs().max_element() > EDGE && a.hp > 0 {
                a.hp = 0;
                a.begin(if a.pos.dot(a.face) > 0. { 265 } else { 264 }, State::Falling);
            } else if a.hp == 0 && !matches!(a.state, State::Down | State::Falling) {
                a.begin(4, State::Down);
            }
            total[self.rule.team(i, n)] += a.hp;
        }
        if total.iter().filter(|&&hp| hp > 0).count() < 2 || (self.rule != Rule::Quest && self.ticks >= 5400) {
            self.ended = 1;
            let best = total.iter().max().unwrap_or(&0);
            if total.iter().filter(|&hp| hp == best).count() == 1 {
                self.winning_team = total.iter().position(|hp| hp == best);
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn game(rule: Rule) -> Result<Group> {
        let a = super::super::tests::battle()?.players;
        Ok(Group::new(a.iter().cloned().cycle().take(4).collect(), rule))
    }
    #[test]
    fn ally_cannot_be_targeted_and_ko_does_not_end_a_team_round() -> Result<()> {
        let mut g = game(Rule::Teams)?;
        g.players[2].pos = g.players[0].pos;
        assert_eq!(g.target(0), Some(1));
        g.players[1].hp = 0;
        g.step(Default::default(), &mut []);
        assert_eq!(g.target(0), Some(3));
        assert_eq!(g.ended, 0);
        g.players[3].pos.x = EDGE + 200.;
        g.step(Default::default(), &mut []);
        assert_eq!(g.winning_team, Some(0));
        Ok(())
    }
    #[test]
    fn free_for_all_last_survivor_and_draw() -> Result<()> {
        for survivor in [None, Some(3)] {
            let mut g = game(Rule::Free)?;
            for (i, a) in g.players.iter_mut().enumerate() {
                if Some(i) != survivor {
                    a.hp = 0;
                }
            }
            g.step(Default::default(), &mut []);
            assert_eq!((g.ended, g.winning_team), (1, survivor));
        }
        Ok(())
    }
}
