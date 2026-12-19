//! Cross-fight Arcade: one player against a ladder of CPU fighters drawn from every installed game, a boss last.
//!
//! The start menu's ARCADE opens the Cross-fight picker; its FIGHT adds `--arcade` to the command line, and
//! [`begin`] turns that into a ladder. Every fight is an ordinary Cross-fight launch (the player against the stage's
//! opponent in that opponent's own arena): a win launches the next one straight away, a loss or leaving the fight
//! returns to the picker with CONTINUE (the same fight again) and GIVE UP; beating the boss clears the ladder.

use super::Roster;

/// Opponents before the boss.
pub const REGULAR: usize = 7;

/// The final opponents by game (the choice's prefix), the first one found standing for the game. The names are
/// compared without case, spaces or punctuation, by their start ("JINPACHI MISHIMA").
const BOSSES: &[(&str, &[&str])] = &[
    ("t3", &["trueogre", "ogre"]),
    ("ttt", &["unknown"]),
    ("t4", &["jinpachi"]),
    ("vf4", &["dural"]),
    ("doa2", &["tengu"]),
    ("br2", &["uranus"]),
    ("br3", &["uranus", "kohryu"]),
    ("tobal2", &["udan"]),
    ("sc2", &["inferno"]),
];

/// The game a choice or arena identifier belongs to ("sc2:3:1": "sc2").
fn kind(id: &str) -> &str {
    id.split(':').next().unwrap_or_default()
}

/// A choice without its costume ("sc2:3:1": "sc2:3"): the fighter.
fn fighter(id: &str) -> &str {
    id.rsplit_once(':').map_or(id, |(f, _)| f)
}

fn norm(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// The boss rank of a fighter of game `kind` (its place in [`BOSSES`]), None for a regular fighter.
fn boss_rank(kind: &str, label: &str) -> Option<usize> {
    let name = norm(label);
    let (_, names) = BOSSES.iter().find(|(k, _)| *k == kind)?;
    names.iter().position(|b| name.starts_with(b))
}

/// The game's rand (PsyQ's LCG), enough to shuffle a ladder.
fn rand(seed: &mut u32, n: usize) -> usize {
    *seed = seed.wrapping_mul(0x41C6_4E6D).wrapping_add(12345);
    ((*seed >> 16) & 0x7FFF) as usize % n.max(1)
}

#[derive(Clone, Debug, PartialEq)]
pub struct Stage {
    /// The opponent's choice ("doa2:tengu:01"), shown name, arena identifier.
    pub opponent: String,
    pub name: String,
    pub arena: String,
    pub boss: bool,
}

/// A champion's own ending.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Finale {
    /// Played by the fighter's game (Tekken 3, Tekken Tag, Soulcalibur II) with its command line
    /// (`--arcade-ending FIGHTER:COSTUME`).
    Game(kumite_catalog::Game, Vec<String>),
    /// Soulcalibur (Dreamcast): fighter group N's illustrated ending, in the picker's window ([`super::story`]).
    Soulcalibur(usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// A fight of the ladder is on.
    Fighting,
    /// The last fight was lost or left: CONTINUE or GIVE UP.
    Lost,
    /// The boss is beaten.
    Cleared,
}

#[derive(Clone, Debug)]
pub struct Run {
    pub player: String,
    pub player_name: String,
    pub ladder: Vec<Stage>,
    /// The stage being fought (or lost, or the boss's once cleared).
    pub index: usize,
    pub continues: u32,
    pub state: State,
    /// The champion's ending was handed out ([`Run::ending`]).
    ending_shown: bool,
    /// Player two jumped into the last fight and won it.
    pub challenger_won: bool,
    /// Options carried into every fight (`--rounds N`, `--round-time N`, ...).
    extra: Vec<String>,
}

impl Run {
    /// A ladder for `player` (a choice id) from `games` and `arenas` (every fighter, locked ones too: bosses are
    /// fought before they are earned). Up to [`REGULAR`] fighters taken in turn from the games in a shuffled order,
    /// none twice and never the player's own fighter, then one boss.
    pub fn new(player: &str, games: &[Roster], arenas: &[(String, String)], extra: Vec<String>, mut seed: u32) -> Self {
        let mine = fighter(player);
        let mut player_name = String::new();
        // (kind, label, choices) of the regular fighters and the bosses, per game
        let mut pools: Vec<Vec<(String, &[String])>> = Vec::new();
        let mut bosses: Vec<(usize, String, &[String])> = Vec::new();
        for g in games {
            let mut pool = Vec::new();
            let mut best: Option<(usize, String, &[String])> = None;
            for f in &g.fighters {
                let Some(first) = f.choices.first() else { continue };
                if fighter(first) == mine {
                    player_name = f.label.clone();
                    continue;
                }
                match boss_rank(kind(first), &f.label) {
                    Some(rank) => {
                        if best.as_ref().is_none_or(|b| rank < b.0) {
                            best = Some((rank, f.label.clone(), &f.choices));
                        }
                    }
                    None => pool.push((f.label.clone(), f.choices.as_slice())),
                }
            }
            if !pool.is_empty() {
                pools.push(pool);
            }
            bosses.extend(best);
        }
        // the games' order, then a fighter from each in turn
        let mut order: Vec<usize> = (0..pools.len()).collect();
        for i in (1..order.len()).rev() {
            order.swap(i, rand(&mut seed, i + 1));
        }
        let arena = |seed: &mut u32, id: &str| {
            let own: Vec<&(String, String)> = arenas.iter().filter(|a| kind(&a.1) == kind(id)).collect();
            let pick = if own.is_empty() { arenas.get(rand(seed, arenas.len())) } else { Some(own[rand(seed, own.len())]) };
            pick.map(|a| a.1.clone()).unwrap_or_default()
        };
        let mut ladder = Vec::new();
        while ladder.len() < REGULAR && pools.iter().any(|p| !p.is_empty()) {
            for &g in &order {
                if ladder.len() == REGULAR || pools[g].is_empty() {
                    continue;
                }
                let k = rand(&mut seed, pools[g].len());
                let (name, choices) = pools[g].swap_remove(k);
                let opponent = choices[rand(&mut seed, choices.len())].clone();
                let arena = arena(&mut seed, &opponent);
                ladder.push(Stage { opponent, name, arena, boss: false });
            }
        }
        // the boss: one from another game than the player's when there is one
        let other: Vec<_> = bosses.iter().filter(|b| b.2.first().is_some_and(|c| kind(c) != kind(player))).collect();
        let from = if other.is_empty() { bosses.iter().collect() } else { other };
        if !from.is_empty() {
            let (_, name, choices) = from[rand(&mut seed, from.len())];
            let opponent = choices[0].clone();
            let arena = arena(&mut seed, &opponent);
            ladder.push(Stage { opponent, name: name.clone(), arena, boss: true });
        } else if let Some(last) = ladder.last_mut() {
            // (no boss installed: the last opponent closes the ladder)
            last.boss = true;
        }
        Self { player: player.into(), player_name, ladder, index: 0, continues: 0, state: State::Fighting, ending_shown: false, challenger_won: false, extra }
    }

    pub fn stage(&self) -> Option<&Stage> {
        self.ladder.get(self.index)
    }

    /// The command line of the stage's fight: the player on side 1, the CPU on side 2.
    pub fn args(&self) -> Option<Vec<String>> {
        let s = self.stage()?;
        let mut args: Vec<String> =
            ["openkumite", "--mode", "crossover", "--player", &self.player, "--opponent", &s.opponent, "--stage", &s.arena, "--ai", "2", "--challenger"].map(String::from).into();
        args.extend(self.extra.iter().cloned());
        Some(args)
    }

    /// A fight ended: `winner` the side that won the match (None: left before its end, or it failed), `challenged`
    /// whether player two had jumped in. Some(args): launch the next fight. A challenger's win is the ladder player's
    /// loss (CONTINUE carries on from the same stage).
    pub fn after(&mut self, winner: Option<usize>, challenged: bool) -> Option<Vec<String>> {
        if self.state != State::Fighting {
            return None;
        }
        self.challenger_won = challenged && winner == Some(1);
        if winner != Some(0) {
            self.state = State::Lost;
            return None;
        }
        if self.index + 1 >= self.ladder.len() {
            self.state = State::Cleared;
            return None;
        }
        self.index += 1;
        self.args()
    }

    /// CONTINUE: the lost fight again.
    pub fn resume(&mut self) -> Option<Vec<String>> {
        (self.state == State::Lost).then_some(())?;
        self.continues += 1;
        self.state = State::Fighting;
        self.args()
    }

    /// Once cleared, the champion's own ending, where its game has one: given once.
    pub fn ending(&mut self) -> Option<Finale> {
        if self.state != State::Cleared || self.ending_shown {
            return None;
        }
        self.ending_shown = true;
        let (kind, fighter) = self.player.split_once(':')?;
        if kind == "sc1" {
            return Some(Finale::Soulcalibur(fighter.split(':').next()?.parse().ok()?));
        }
        let game = ending_game(kind)?;
        Some(Finale::Game(game, ["openkumite", "--arcade-ending", fighter].map(String::from).into()))
    }

    /// The picker's line while the run waits.
    pub fn prompt(&self) -> String {
        let count = self.ladder.len();
        match (self.state, self.stage()) {
            (State::Cleared, _) => {
                let with = match self.continues {
                    0 => "without a continue".to_owned(),
                    1 => "with 1 continue".to_owned(),
                    n => format!("with {n} continues"),
                };
                format!("Arcade clear! {} beat all {count} opponents {with}.", self.player_name)
            }
            (_, Some(s)) if self.challenger_won => format!("Player 2 won the challenge with {} at stage {} of {count}. Continue?", s.name, self.index + 1),
            (_, Some(s)) if s.boss => format!("Lost to the boss, {}. Continue?", s.name),
            (_, Some(s)) => format!("Lost to {} at stage {} of {count}. Continue?", s.name, self.index + 1),
            _ => "Arcade".into(),
        }
    }
}

/// The games whose arcade endings play in their own game (a browser: none yet, its page starts each game afresh).
fn ending_game(kind: &str) -> Option<kumite_catalog::Game> {
    use kumite_catalog::Game;
    if cfg!(target_arch = "wasm32") {
        return None;
    }
    match kind {
        "t3" => Some(Game::T3),
        "ttt" => Some(Game::Ttt),
        "sc2" => Some(Game::Sc2),
        _ => None,
    }
}

/// The opponents are taken from every fighter of the installed games, the locked ones too.
pub fn begin(root: Option<&std::path::Path>, menu_games: &[Roster], menu_stages: &[(String, String)], args: &[String], seed: u32) -> Option<Run> {
    args.iter().any(|a| a == "--arcade").then_some(())?;
    let player = args.iter().position(|a| a == "--player").and_then(|i| args.get(i + 1))?;
    // options to keep: those of the picker's line after the fighters, arena, CPU and the flag itself
    let mut extra = Vec::new();
    let mut i = 1;
    while i < args.len() {
        let a = args[i].as_str();
        let value = args.get(i + 1).filter(|v| !v.starts_with("--"));
        match a {
            "--arcade" | "--teams" | "--challenger" => {}
            "--mode" | "--player" | "--opponent" | "--player3" | "--player4" | "--stage" | "--ai" => i += usize::from(value.is_some()),
            _ => {
                extra.push(args[i].clone());
                if let Some(v) = value {
                    extra.push(v.clone());
                    i += 1;
                }
            }
        }
        i += 1;
    }
    let full = root.map(|r| crate::crossover::rosters(r, true));
    let (games, stages) = full.as_ref().map_or((menu_games, menu_stages), |(g, s)| (g.as_slice(), s.as_slice()));
    let run = Run::new(player, games, stages, extra, seed);
    (!run.ladder.is_empty()).then_some(run)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gamedata::cross::Character;
    use kumite_catalog::Game;

    fn roster(game: Game, kind: &str, names: &[&str]) -> Roster {
        let fighters = names.iter().map(|n| Character { label: n.to_string(), choices: (1..=2).map(|c| format!("{kind}:{}:{c}", norm(n))).collect() }).collect();
        Roster { game, fighters }
    }

    fn games() -> Vec<Roster> {
        vec![
            roster(Game::T4, "t4", &["Paul", "Law", "Jinpachi Mishima", "Steve"]),
            roster(Game::Vf4, "vf4", &["Akira", "Sarah", "Dural"]),
            roster(Game::Doa2, "doa2", &["Kasumi", "Ryu", "Tengu"]),
            roster(Game::Sc2, "sc2", &["Taki", "Kilik", "Inferno"]),
        ]
    }

    fn arenas() -> Vec<(String, String)> {
        ["t4:203", "vf4:NOH", "doa2:stage36", "sc2:20", "sc2:160"].iter().map(|a| (a.to_string(), a.to_string())).collect()
    }

    #[test]
    fn ladder_mixes_the_games_and_ends_with_a_boss() {
        for seed in 0..50 {
            let run = Run::new("t4:paul:1", &games(), &arenas(), vec![], seed);
            assert_eq!(run.player_name, "Paul");
            assert_eq!(run.ladder.len(), REGULAR + 1, "seed {seed}");
            let (regular, boss) = run.ladder.split_at(REGULAR);
            // never the player, never a boss before the end, nobody twice
            assert!(regular.iter().all(|s| !s.boss && fighter(&s.opponent) != "t4:paul" && boss_rank(kind(&s.opponent), &s.name).is_none()));
            let mut seen: Vec<_> = regular.iter().map(|s| fighter(&s.opponent)).collect();
            seen.sort();
            seen.dedup();
            assert_eq!(seen.len(), REGULAR);
            // every game in the first four stages
            let mut first: Vec<_> = regular[..4].iter().map(|s| kind(&s.opponent)).collect();
            first.sort();
            assert_eq!(first, ["doa2", "sc2", "t4", "vf4"]);
            // a boss of another game, each fighter in an arena of its own game
            assert!(boss[0].boss && kind(&boss[0].opponent) != "t4" && ["Dural", "Tengu", "Inferno"].contains(&boss[0].name.as_str()));
            assert!(run.ladder.iter().all(|s| kind(&s.arena) == kind(&s.opponent)));
        }
    }

    #[test]
    fn wins_climb_losses_continue_and_the_boss_clears() {
        let mut run = Run::new("vf4:akira:2", &games(), &arenas(), vec!["--rounds".into(), "3".into()], 7);
        let first = run.args().unwrap();
        assert_eq!(first[..5], ["openkumite", "--mode", "crossover", "--player", "vf4:akira:2"]);
        assert!(first.ends_with(&["--ai".into(), "2".into(), "--challenger".into(), "--rounds".into(), "3".into()]));
        assert!(run.after(Some(0), false).is_some());
        assert_eq!(run.index, 1);
        // a loss or leaving waits for CONTINUE, which replays the same stage
        assert!(run.after(Some(1), false).is_none());
        assert_eq!(run.state, State::Lost);
        assert!(run.prompt().contains("stage 2 of 8"));
        assert!(run.after(Some(0), false).is_none(), "nothing runs while waiting");
        assert_eq!(run.resume().unwrap()[6], run.ladder[1].opponent);
        assert!(run.after(None, false).is_none());
        run.resume();
        // player two jumps in and wins: P1's loss, at the same stage
        assert!(run.after(Some(1), true).is_none());
        assert!(run.challenger_won && run.prompt().starts_with("Player 2 won the challenge"));
        run.resume();
        assert_eq!(run.continues, 3);
        for _ in 1..REGULAR {
            assert!(run.after(Some(0), false).is_some());
        }
        assert!(run.stage().unwrap().boss);
        assert!(run.after(Some(0), false).is_none());
        assert_eq!(run.state, State::Cleared);
        assert_eq!(run.prompt(), "Arcade clear! Akira beat all 8 opponents with 3 continues.");
        assert!(run.resume().is_none());
        // a VF4 champion: no ending of its own yet; a Soulcalibur II one's, once
        assert!(run.ending().is_none());
        let mut sc2 = Run::new("sc2:taki:2", &games(), &arenas(), vec![], 1);
        assert!(sc2.ending().is_none(), "not before the clear");
        sc2.state = State::Cleared;
        sc2.ending_shown = false;
        assert_eq!(sc2.ending(), Some(Finale::Game(Game::Sc2, vec!["openkumite".into(), "--arcade-ending".into(), "taki:2".into()])));
        assert!(sc2.ending().is_none());
        // a Soulcalibur (Dreamcast) champion's: its group's illustrated ending
        let mut sc1 = Run::new("sc1:12:3", &games(), &arenas(), vec![], 1);
        sc1.state = State::Cleared;
        assert_eq!(sc1.ending(), Some(Finale::Soulcalibur(12)));
    }

    #[test]
    fn small_rosters_and_no_boss() {
        let two = vec![roster(Game::T4, "t4", &["Paul", "Law"]), roster(Game::Vf4, "vf4", &["Akira"])];
        let run = Run::new("t4:paul:1", &two, &arenas(), vec![], 1);
        assert_eq!(run.ladder.len(), 2);
        assert!(run.ladder[1].boss && !run.ladder[0].boss);
        // only bosses of the player's own game: that one
        let own = vec![roster(Game::T4, "t4", &["Paul", "Jinpachi Mishima"]), roster(Game::Vf4, "vf4", &["Akira"])];
        let run = Run::new("vf4:akira:1", &own, &[], vec![], 1);
        assert_eq!(run.ladder.last().unwrap().name, "Jinpachi Mishima");
        assert_eq!(run.ladder[0].arena, "");
    }

    #[test]
    fn begin_keeps_the_match_options() {
        let args: Vec<String> = "openkumite --mode crossover --player t4:paul:1 --opponent vf4:akira:1 --stage vf4:NOH --ai 2 --rounds 3 --no-intros --arcade".split(' ').map(String::from).collect();
        let run = begin(None, &games(), &arenas(), &args, 3).unwrap();
        assert_eq!(run.extra, ["--rounds", "3", "--no-intros"]);
        assert!(begin(None, &games(), &arenas(), &args[..args.len() - 1], 3).is_none());
    }
}
