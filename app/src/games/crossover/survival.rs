//! Cross-fight Survival: one fighter against an endless line of CPU opponents from every installed game.
//!
//! Each fight is a single round. A win brings the next opponent in, and the fighter carries the health it won with
//! into that fight, plus [`RECOVERY`]. A loss, a draw or a time-out lost ends the run. The score is the number of
//! opponents beaten; the best one is kept beside the save.
//!
//! The run is a chain of ordinary Cross-fight launches: each fight loads with the same command line, the next
//! opponent in `--opponent`, and the run's state in `--survival-beaten`, `--survival-health` and `--survival-seed`.
//! So every opponent gets its whole game set up (HUD, sounds, effects), as in a two-player launch.
use super::*;
use egui::{pos2, Align2, Color32, FontId};

/// Health a fighter gets back between fights, in basis points of full health (10%).
pub(super) const RECOVERY: i32 = 1000;
/// Frames the run's final score stays up before the picker comes back (START leaves sooner).
const SCORE_FRAMES: u32 = 6 * 60;

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Survival {
    /// Opponents beaten so far in this run.
    pub beaten: u32,
    /// Seeds the order of the opponents, fixed for the run.
    pub seed: u64,
    /// The health the fighter starts each round of this fight with (basis points).
    pub health: i32,
    /// The best run before this one.
    pub best: u32,
    /// Whether this fight's carried health has been set since the round last reset.
    applied: bool,
    /// Frames since the run ended (its score shows).
    pub ended: Option<u32>,
}

/// What follows a finished fight.
#[derive(Debug, PartialEq)]
pub(super) enum Next {
    /// The fighter won: load this command line for the next fight.
    Fight(Vec<String>),
    /// The run is over: show the score.
    Over,
}

impl Survival {
    pub fn from_args(args: &[String]) -> Result<Option<Self>> {
        if !args.iter().any(|a| a == "--survival") {
            return Ok(None);
        }
        ensure!(arg(args, "--player3").is_none(), "--survival is one fighter against one opponent at a time");
        let beaten = number(args, "--survival-beaten", 0)?;
        let health = number(args, "--survival-health", 10000)?.clamp(1, 10000) as i32;
        let seed = match arg(args, "--survival-seed") {
            Some(s) => s.parse().context("--survival-seed N")?,
            None => web_time::SystemTime::now().duration_since(web_time::UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u64) | 1,
        };
        Ok(Some(Self { beaten, seed, health, best: crate::save::cross_survival_best(), applied: false, ended: None }))
    }

    /// Give the fighter its carried health whenever a round of this fight gets ready.
    pub fn carry(&mut self, game: &mut Match) {
        if game.phase != CrossPhase::Ready {
            self.applied = false;
        } else if !self.applied {
            self.applied = true;
            if self.health < 10000 {
                game.set_health(0, self.health);
            }
        }
    }

    /// The fight has ended (the match is over): the next fight's command line, or the end of the run.
    pub fn finish(&mut self, game: &Match, args: &[String], pool: &[Vec<String>]) -> Next {
        if self.ended.is_some() {
            return Next::Over;
        }
        let won = game.wins[0] >= game.rounds && game.wins[1] < game.rounds;
        if !won || pool.is_empty() {
            self.ended = Some(0);
            if self.beaten > self.best {
                crate::save::save_cross_survival_best(self.beaten);
            }
            log::info!("crossover survival over: {} opponents beaten (best {})", self.beaten, self.best.max(self.beaten));
            return Next::Over;
        }
        let beaten = self.beaten + 1;
        let health = (game.views[0].health.clamp(0, 10000) + RECOVERY).min(10000);
        let player = arg(args, "--player").unwrap_or_default();
        let opponent = opponent(pool, self.seed, beaten, &player);
        log::info!("crossover survival: {beaten} beaten, next {opponent} with {health} health");
        Next::Fight(next_args(args, &opponent, beaten, health, self.seed))
    }

    /// Count the score's frames; true once the picker should come back.
    pub fn step_score(&mut self, start: bool) -> bool {
        let Some(f) = self.ended.as_mut() else { return false };
        *f += 1;
        *f >= SCORE_FRAMES || (start && *f > 30)
    }
}

/// Every installed fighter's choices (outfits), the opponents a run can meet.
pub(super) fn pool(root: &Path) -> Vec<Vec<String>> {
    menu(root).games.into_iter().flat_map(|g| g.fighters).map(|f| f.choices).filter(|c| !c.is_empty()).collect()
}

/// The `n`th opponent (counted from 0) of a run: a fresh shuffle of the pool each time round, the player's own
/// fighter left out while there is anyone else, in a random outfit.
pub(super) fn opponent(pool: &[Vec<String>], seed: u64, n: u32, player: &str) -> String {
    let mut others: Vec<&Vec<String>> = pool.iter().filter(|c| !c.iter().any(|id| id == player)).collect();
    if others.is_empty() {
        others = pool.iter().collect();
    }
    let len = others.len() as u64;
    let lap = u64::from(n) / len;
    let mut order: Vec<usize> = (0..others.len()).collect();
    let mut rng = seed ^ lap.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    for i in (1..order.len()).rev() {
        let j = (mix(&mut rng) % (i as u64 + 1)) as usize;
        order.swap(i, j);
    }
    let choices = others[order[(u64::from(n) % len) as usize]];
    choices[(mix(&mut rng) % choices.len() as u64) as usize].clone()
}

/// SplitMix64.
fn mix(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// The command line of the next fight: the same launch with the next opponent and the run's state.
pub(super) fn next_args(args: &[String], opponent: &str, beaten: u32, health: i32, seed: u64) -> Vec<String> {
    const REPLACED: [&str; 5] = ["--opponent", "--survival-beaten", "--survival-health", "--survival-seed", "--ai"];
    let mut out = Vec::with_capacity(args.len() + 8);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        if REPLACED.contains(&a.as_str()) {
            it.next();
        } else {
            out.push(a.clone());
        }
    }
    let ai = arg(args, "--ai").unwrap_or_default();
    let mut seats: Vec<&str> = ai.split(',').filter(|s| !s.is_empty() && *s != "2").collect();
    seats.push("2");
    out.extend(
        ["--opponent", opponent, "--ai", &seats.join(","), "--survival-beaten", &beaten.to_string(), "--survival-health", &health.to_string(), "--survival-seed", &seed.to_string()].map(String::from),
    );
    out
}

/// The run's count under the timer while fighting, and its score once it is over.
pub(super) fn hud(ctx: &egui::Context, g: &Match, s: &Survival) {
    let screen = crate::hud::play_area(ctx);
    let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("survival")));
    let k = (screen.width() / 640.).min(screen.height() / 360.);
    let shadow = Color32::from_black_alpha(200);
    let text = |at: egui::Pos2, align: Align2, t: &str, size: f32, col: Color32| {
        p.text(at + egui::vec2(1.5 * k, 1.5 * k), align, t, FontId::proportional(size * k), shadow);
        p.text(at, align, t, FontId::proportional(size * k), col);
    };
    if s.ended.is_some() {
        p.rect_filled(screen, 0., Color32::from_black_alpha(150));
        let c = screen.center();
        text(pos2(c.x, c.y - 40. * k), Align2::CENTER_CENTER, "SURVIVAL OVER", 26., Color32::WHITE);
        let beaten = if s.beaten == 1 { "1 OPPONENT BEATEN".to_owned() } else { format!("{} OPPONENTS BEATEN", s.beaten) };
        text(pos2(c.x, c.y), Align2::CENTER_CENTER, &beaten, 20., Color32::from_rgb(255, 210, 90));
        let best = if s.beaten > s.best { "NEW BEST!".to_owned() } else { format!("BEST  {}", s.best) };
        text(pos2(c.x, c.y + 32. * k), Align2::CENTER_CENTER, &best, 14., Color32::WHITE);
        return;
    }
    if matches!(g.phase, CrossPhase::Fight | CrossPhase::Ready | CrossPhase::Ko | CrossPhase::Intro) {
        let at = pos2(screen.center().x, screen.top() + 52. * k);
        text(at, Align2::CENTER_TOP, &format!("SURVIVAL  ·  BEATEN {}", s.beaten), 9., Color32::WHITE);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strings(s: &str) -> Vec<String> {
        s.split_whitespace().map(String::from).collect()
    }

    #[test]
    fn the_next_fight_keeps_the_launch_and_brings_the_next_opponent() {
        let args = strings("openkumite --mode crossover --player ttt:paul --opponent vf4:AKI --stage t4:statue --survival --ai 1 --survival-beaten 2 --survival-health 4000 --survival-seed 9");
        let next = next_args(&args, "doa2:kasumi:00", 3, 5000, 9);
        assert_eq!(arg(&next, "--player").as_deref(), Some("ttt:paul"));
        assert_eq!(arg(&next, "--stage").as_deref(), Some("t4:statue"));
        assert_eq!(arg(&next, "--opponent").as_deref(), Some("doa2:kasumi:00"));
        assert_eq!(arg(&next, "--ai").as_deref(), Some("1,2"));
        assert_eq!(arg(&next, "--survival-beaten").as_deref(), Some("3"));
        assert_eq!(arg(&next, "--survival-health").as_deref(), Some("5000"));
        assert_eq!(next.iter().filter(|a| *a == "--opponent").count(), 1);
        assert!(next.iter().any(|a| a == "--survival"));
        let s = Survival::from_args(&next).unwrap().unwrap();
        assert_eq!((s.beaten, s.health, s.seed), (3, 5000, 9));
    }

    #[test]
    fn opponents_cover_the_pool_before_repeating_and_skip_the_player() {
        let pool: Vec<Vec<String>> = (0..6).map(|i| vec![format!("g:{i}:1"), format!("g:{i}:2")]).collect();
        let fighter = |id: &str| id.rsplit_once(':').unwrap().0.to_owned();
        for seed in [1, 7, 12345] {
            let lap: std::collections::BTreeSet<_> = (0..5).map(|n| fighter(&opponent(&pool, seed, n, "g:0:1"))).collect();
            assert_eq!(lap.len(), 5, "one lap meets every other fighter once");
            assert!(!lap.contains("g:0"));
            assert_eq!(opponent(&pool, seed, 3, "g:0:1"), opponent(&pool, seed, 3, "g:0:1"), "the order is fixed by the seed");
        }
        // Only the player's own fighter installed: a mirror match.
        assert_eq!(fighter(&opponent(&pool[..1], 3, 4, "g:0:2")), "g:0");
    }
}
