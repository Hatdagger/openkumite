//! Cross-fight's tag battle and team battle (engine additions). Seats pair up as in 2 vs 2: seat `k` is on side
//! `k % 2`, so P1 and P3 face P2 and P4. One member of each side is in the match at a time, in the match's own seat
//! (the side's number); the others wait on the bench.
//!
//! - Tag battle ([`Format::Tag`], Tekken Tag's rule): the tag button swaps the side's fighter for its partner when it is free to act. The partner comes in
//!   where it stood, with the health it left with. A benched fighter gets back half the damage it took in its last
//!   turn, a little each frame. A knockout of either member loses the round. Each round starts again from the first
//!   members at full health.
//! - Relay tag battle ([`Format::Relay`], Dead or Alive's rule): the same tags, but a knockout brings the partner
//!   straight in, where the fallen fighter lay, and the round goes on. A side loses the round when every member is
//!   down.
//! - Team battle: one round per bout. The loser's fighter is out and its side's next member comes in. The winner stays
//!   with the health it had left, plus [`TEAM_RECOVERY`]. The last side with a member left wins. A drawn bout is fought
//!   again.
//!
//! A side may play one fighter against two (P3 or P4 left out). The lone fighter takes [`SOLO_DAMAGE`] of each hit,
//! as Tekken Tag gives its lone boss half again the life of a tag fighter.
use super::*;
use anyhow::ensure;
use kumite_sim::input::TAG;

pub use super::party::MAX;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Tag,
    Relay,
    Team,
}
impl Format {
    /// The tag button works.
    pub fn tags(self) -> bool {
        self != Self::Team
    }
}

/// The share of each hit a lone fighter takes against a pair, in percent (Tekken Tag's lone Unknown has 1.5 times a
/// tag fighter's life, 0x3C1350).
pub const SOLO_DAMAGE: i32 = 67;

/// Frames after a tag before the same side can tag again.
pub const TAG_COOLDOWN: u32 = 45;
/// Frames after taking a hit before a fighter can tag out (no tagging out of a combo).
pub const HIT_LOCK: u32 = 20;
/// Health a benched fighter gets back each frame, in basis points of full health (5 s for a quarter bar).
pub const RECOVERY: i32 = 8;
/// Health a team battle's winner gets back before the next bout.
pub const TEAM_RECOVERY: i32 = 1000;
/// The CPU tags out when its fighter is below this and its partner has at least [`CPU_TAG_MARGIN`] more.
pub const CPU_TAG_BELOW: i32 = 4000;
pub const CPU_TAG_MARGIN: i32 = 3000;

/// A fighter change in one of the match's two seats.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Swap {
    /// The match seat (the side).
    pub side: usize,
    /// The squad seats (0..count) coming in and going to the bench.
    pub incoming: usize,
    pub outgoing: usize,
}

pub struct Squad {
    pub format: Format,
    count: usize,
    /// Per squad seat: a fighter plays it (P3 or P4 may be left out).
    present: [bool; MAX],
    /// Benched fighters by squad seat (`None` for the two in the match).
    bench: [Option<Fighter>; MAX],
    /// Per side: the squad seat in the match.
    pub active: [usize; 2],
    /// Per squad seat: health at the last change (the fighters in the match read theirs from the match's views).
    health: [i32; MAX],
    /// Per squad seat: health a benched tag partner can still get back.
    red: [i32; MAX],
    /// Per squad seat: health when it last came in.
    entry: [i32; MAX],
    /// Per squad seat: knocked out of a team battle.
    pub out: [bool; MAX],
    cooldown: [u32; 2],
    hit_lock: [u32; 2],
    held: [bool; 2],
    /// Team battle: each decided bout's winning side.
    pub bouts: Vec<usize>,
    /// Team battle: the side that won the match, once a side has no one left.
    pub champion: Option<usize>,
    intros: bool,
    /// Team battle: a bout winner's carried health, set once the next bout reaches Ready (an entrance's end resets
    /// the round, and with it every fighter's health).
    carried: [Option<i32>; 2],
}

impl Squad {
    /// `partners` are P1's and P2's partners (squad seats 2 and 3); either may be left out for a lone fighter.
    /// `intros` plays the entrances again before each team battle bout.
    pub fn new(game: &mut Match, partners: [Option<Fighter>; 2], format: Format, intros: bool) -> Result<Self> {
        ensure!(partners.iter().any(Option::is_some), "tag and team battles need a partner on at least one side");
        let present = [true, true, partners[0].is_some(), partners[1].is_some()];
        let count = MAX;
        let mut bench: [Option<Fighter>; MAX] = Default::default();
        for (i, f) in partners.into_iter().enumerate() {
            bench[2 + i] = f;
        }
        if format == Format::Team {
            game.rounds = 1;
        }
        let mut s = Self {
            format,
            count,
            present,
            bench,
            active: [0, 1],
            health: [10000; MAX],
            red: [0; MAX],
            entry: [10000; MAX],
            out: [false; MAX],
            cooldown: [0; 2],
            hit_lock: [0; 2],
            held: [false; 2],
            bouts: vec![],
            champion: None,
            intros,
            carried: [None; 2],
        };
        s.restart(game);
        Ok(s)
    }
    pub fn count(&self) -> usize {
        self.count
    }
    pub fn side(seat: usize) -> usize {
        seat % 2
    }
    /// A side's squad seats in order.
    pub fn members(&self, side: usize) -> impl Iterator<Item = usize> + '_ {
        (side..self.count).step_by(2).filter(|&k| self.present[k])
    }
    /// A side plays one fighter against a pair.
    pub fn solo(&self, side: usize) -> bool {
        self.members(side).count() == 1 && self.members(1 - side).count() > 1
    }
    /// A squad seat's fighter, in the match or on the bench.
    pub fn fighter<'a>(&'a self, game: &'a Match, seat: usize) -> Option<&'a Fighter> {
        let side = Self::side(seat);
        if self.active[side] == seat {
            Some(&game.fighters[side])
        } else {
            self.bench.get(seat)?.as_ref()
        }
    }
    /// A squad seat's remaining health in basis points.
    pub fn health(&self, game: &Match, seat: usize) -> i32 {
        let side = Self::side(seat);
        if self.out[seat] {
            0
        } else if self.active[side] == seat {
            game.views[side].health.clamp(0, 10000)
        } else {
            self.health[seat]
        }
    }
    /// The side's other member a tag can bring in.
    pub fn partner(&self, side: usize) -> Option<usize> {
        self.members(side).find(|&s| s != self.active[side] && !self.out[s])
    }
    /// The match seat a squad seat plays from while it is in.
    pub fn is_active(&self, seat: usize) -> bool {
        self.active[Self::side(seat)] == seat
    }

    /// Back to the first members at full health, then the match's rematch.
    pub fn restart(&mut self, game: &mut Match) -> Vec<Swap> {
        let swaps = (0..2).filter_map(|side| self.bring_in(game, side, side)).collect();
        self.health = [10000; MAX];
        self.red = [0; MAX];
        self.entry = [10000; MAX];
        self.out = [false; MAX];
        self.cooldown = [0; 2];
        self.hit_lock = [0; 2];
        self.bouts.clear();
        self.champion = None;
        self.carried = [None; 2];
        game.rematch();
        if self.intros {
            game.start_intros();
        }
        swaps
    }

    /// Between rounds: put `seat` in its side's match seat.
    fn bring_in(&mut self, game: &mut Match, side: usize, seat: usize) -> Option<Swap> {
        let outgoing = self.active[side];
        if outgoing == seat {
            return None;
        }
        let incoming = self.bench[seat].take()?;
        self.bench[outgoing] = Some(game.exchange(side, incoming));
        self.active[side] = seat;
        Some(Swap { side, incoming: seat, outgoing })
    }

    fn can_tag(&self, game: &Match, side: usize) -> bool {
        let v = &game.views[side];
        game.phase == Phase::Fight
            && game.clock > 0
            && game.grappling().is_none()
            && game.pose_override[side].is_none()
            && self.cooldown[side] == 0
            && self.hit_lock[side] == 0
            && v.health > 0
            && !(v.attacking || v.down || v.air || v.invulnerable || v.windup.is_some())
            && self.partner(side).is_some_and(|p| self.health[p] > 0)
    }

    fn tag(&mut self, game: &mut Match, side: usize, partner: usize) -> Option<Swap> {
        let outgoing = self.active[side];
        let incoming = self.bench[partner].take()?;
        let left = game.views[side].health.clamp(0, 10000);
        self.red[outgoing] = recoverable(self.red[outgoing], self.entry[outgoing], left);
        self.health[outgoing] = left;
        self.bench[outgoing] = Some(game.tag_in(side, incoming, self.health[partner]));
        self.entry[partner] = self.health[partner];
        self.active[side] = partner;
        self.cooldown[side] = TAG_COOLDOWN;
        log::info!("crossover tag battle frame {}: side {} tags P{} out for P{}", game.frame, side + 1, outgoing + 1, partner + 1);
        Some(Swap { side, incoming: partner, outgoing })
    }

    /// One match frame. `pads` and `cpu` are per side (the controls of the side's fighter in the match). Returns
    /// the fighter changes, in order, for the presentation to follow.
    pub fn step(&mut self, game: &mut Match, pads: [Pad; 2], cpu: [bool; 2]) -> Vec<Swap> {
        let mut swaps = vec![];
        let before = game.phase;
        for side in 0..2 {
            let press = pads[side].buttons & TAG != 0;
            let edge = press && !self.held[side];
            self.held[side] = press;
            if !self.format.tags() || game.phase != Phase::Fight {
                continue;
            }
            self.cooldown[side] = self.cooldown[side].saturating_sub(1);
            self.hit_lock[side] = self.hit_lock[side].saturating_sub(1);
            let want = if cpu[side] { self.partner(side).is_some_and(|p| cpu_wants_tag(game.views[side].health, self.health[p])) } else { edge };
            if want
                && self.can_tag(game, side)
                && let Some(p) = self.partner(side)
            {
                swaps.extend(self.tag(game, side, p));
            }
        }
        let before_health = game.views.each_ref().map(|v| v.health);
        // Tekken Tag reads its tag button natively; the squad owns it here.
        game.step_pads(pads.map(|mut p| {
            p.buttons &= !TAG;
            p
        }));
        for h in &game.hits {
            self.hit_lock[1 - h.attacker] = HIT_LOCK;
        }
        if matches!(game.phase, Phase::Fight | Phase::Ko) && swaps.is_empty() {
            self.soften(game, before, before_health);
        }
        if before == Phase::Fight && game.phase == Phase::Ko && self.format.tags() {
            self.decide_round(game, &mut swaps);
        }
        match self.format {
            Format::Tag | Format::Relay => {
                if game.phase == Phase::Fight {
                    for seat in 0..self.count {
                        if !self.is_active(seat) {
                            (self.health[seat], self.red[seat]) = recover(self.health[seat], self.red[seat]);
                        }
                    }
                }
                // The match reset the round: both sides start again from their first members.
                if before == Phase::Result && game.phase == Phase::Ready {
                    self.out = [false; MAX];
                    self.health = [10000; MAX];
                    self.red = [0; MAX];
                    self.entry = [10000; MAX];
                    let changed: Vec<_> = (0..2).filter_map(|side| self.bring_in(game, side, side)).collect();
                    if !changed.is_empty() {
                        game.reset_round();
                    }
                    swaps.extend(changed);
                }
            }
            Format::Team if before != Phase::Over && game.phase == Phase::Over => self.end_bout(game, &mut swaps),
            Format::Team => {}
        }
        if game.phase == Phase::Ready {
            for (side, carried) in self.carried.iter_mut().enumerate() {
                if let Some(health) = carried.take() {
                    game.set_health(side, health);
                }
            }
        }
        swaps
    }

    /// A lone fighter against a pair takes [`SOLO_DAMAGE`] of each hit.
    fn soften(&mut self, game: &mut Match, before: Phase, health: [i32; 2]) {
        for (side, was) in health.into_iter().enumerate() {
            let now = game.views[side].health;
            if self.solo(side) && before == Phase::Fight && now < was {
                let kept = was - (was - now) * SOLO_DAMAGE / 100;
                // (a knockout stays one: the match already called it)
                if now > 0 {
                    game.set_health(side, kept);
                }
            }
        }
    }

    /// The match just called a knockout or time up. A relay brings in a fallen fighter's partner and fights on; at
    /// time up both tag rules compare each side's health summed over its members.
    fn decide_round(&mut self, game: &mut Match, swaps: &mut Vec<Swap>) {
        if game.clock == 0 {
            let totals: [i32; 2] = std::array::from_fn(|side| self.members(side).map(|k| self.health(game, k)).sum());
            let winner = match totals[0].cmp(&totals[1]) {
                std::cmp::Ordering::Greater => Some(0),
                std::cmp::Ordering::Less => Some(1),
                std::cmp::Ordering::Equal => None,
            };
            if winner != game.winner {
                if let Some(w) = game.winner {
                    game.wins[w] -= 1;
                }
                if let Some(w) = winner {
                    game.wins[w] += 1;
                }
                game.winner = winner;
            }
            return;
        }
        if self.format != Format::Relay || game.ring_out.is_some() {
            return;
        }
        let fallen: Vec<usize> = (0..2).filter(|&side| game.views[side].health <= 0).collect();
        let relieved: Vec<(usize, usize)> = fallen.iter().filter_map(|&side| self.partner(side).filter(|&p| self.health[p] > 0).map(|p| (side, p))).collect();
        // A side with no one left loses: the knockout stands.
        if relieved.len() < fallen.len() {
            return;
        }
        if let Some(w) = game.winner {
            game.wins[w] -= 1;
        }
        game.winner = None;
        game.release_grapple();
        game.phase = Phase::Fight;
        game.phase_frame = 0;
        for (side, partner) in relieved {
            let down = self.active[side];
            self.out[down] = true;
            self.health[down] = 0;
            let incoming = self.bench[partner].take();
            if let Some(incoming) = incoming {
                self.bench[down] = Some(game.tag_in(side, incoming, self.health[partner]));
                self.entry[partner] = self.health[partner];
                self.active[side] = partner;
                self.cooldown[side] = TAG_COOLDOWN;
                log::info!("crossover relay frame {}: P{} is down, P{} comes in", game.frame, down + 1, partner + 1);
                swaps.push(Swap { side, incoming: partner, outgoing: down });
            }
        }
    }

    fn end_bout(&mut self, game: &mut Match, swaps: &mut Vec<Swap>) {
        let Some(w) = game.winner else { return };
        self.bouts.push(w);
        let loser = self.active[1 - w];
        self.out[loser] = true;
        self.health[loser] = 0;
        let stays = self.active[w];
        self.health[stays] = (game.views[w].health.clamp(0, 10000) + TEAM_RECOVERY).min(10000);
        let next: [Option<usize>; 2] = std::array::from_fn(|side| self.members(side).find(|&s| !self.out[s]));
        let [Some(a), Some(b)] = next else {
            self.champion = Some(w);
            log::info!("crossover team battle over: side {} wins, bouts {:?}", w + 1, self.bouts);
            return;
        };
        swaps.extend([a, b].into_iter().enumerate().filter_map(|(side, seat)| self.bring_in(game, side, seat)));
        game.wins = [0; 2];
        if self.intros {
            game.start_intros();
        } else {
            game.reset_round();
        }
        if self.health[stays] < 10000 {
            self.carried[w] = Some(self.health[stays]);
        }
        log::info!("crossover team battle bout {}: side {} wins, next P{} vs P{}", self.bouts.len(), w + 1, a + 1, b + 1);
    }
}

/// The health a fighter tagging out can get back on the bench: what it could already, plus half the damage of this
/// turn, never past full health.
fn recoverable(red: i32, entry: i32, left: i32) -> i32 {
    (red + (entry - left).max(0) / 2).min(10000 - left).max(0)
}

/// One frame on the bench.
fn recover(health: i32, red: i32) -> (i32, i32) {
    let r = red.clamp(0, RECOVERY);
    ((health + r).min(10000), red - r)
}

fn cpu_wants_tag(active: i32, partner: i32) -> bool {
    active < CPU_TAG_BELOW && partner - active >= CPU_TAG_MARGIN
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bench_recovers_half_of_the_last_turn() {
        // In at 8000, out at 4000: 2000 to get back.
        let red = recoverable(0, 8000, 4000);
        assert_eq!(red, 2000);
        let (mut hp, mut red) = (4000, red);
        for _ in 0..1000 {
            (hp, red) = recover(hp, red);
        }
        assert_eq!((hp, red), (6000, 0));
    }

    #[test]
    fn recovery_never_passes_full_health() {
        assert_eq!(recoverable(3000, 10000, 9000), 1000);
        assert_eq!(recover(9995, 50), (10000, 42));
        // A turn that ended with more health than it started (a heal) owes nothing.
        assert_eq!(recoverable(0, 5000, 6000), 0);
    }

    #[test]
    fn cpu_tags_out_when_hurt_and_partner_is_healthier() {
        assert!(cpu_wants_tag(3000, 9000));
        assert!(!cpu_wants_tag(3000, 5000));
        assert!(!cpu_wants_tag(6000, 10000));
    }
}
