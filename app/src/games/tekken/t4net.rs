//! Tekken 4 rooms use the common ordered lobby and GGRS transport. One session and
//! one independently playable replay per VS match, team pairing, Tag Brawl or Force stage.
use crate::netplay::NetGame;
use crate::room::OnlineMode as Mode;
use crate::*;
use kumite_game::tekken;
use kumite_game::tekken::bout::{StepInput, Tape};
use kumite_game::tekken::t4::{Phase as T4Phase, T4Fight};
use serde::{Deserialize, Serialize};

const NAMES: [&str; 19] =
    ["Paul", "Law", "Lei", "King", "Yoshimitsu", "Nina", "Hwoarang", "Xiaoyu", "Christie", "Jin", "Julia", "Kuma", "Bryan", "Heihachi", "Kazuya", "Violet", "Steve", "Marduk", "Combot"];
const ARENAS: [(usize, &str); 12] = [
    (0, "Airport"),
    (1, "Building"),
    (2, "Mall"),
    (3, "Jungle"),
    (4, "Shinjuku"),
    (5, "Beach"),
    (6, "Laboratory"),
    (7, "Parking Area"),
    (8, "Underground"),
    (9, "Arena"),
    (10, "Statue"),
    (16, "Hon-Maru"),
];
type Pick = (usize, u8);
/// Model index selected by each attack button, including buttons that alias the same outfit.
type Costumes = [[usize; 4]; NAMES.len()];

fn outfit(costumes: &Costumes, (id, button): Pick) -> (usize, usize) {
    (id, costumes[id][usize::from(button - 1)])
}

/// Picks and network pads stay in room order, followed by any CPU picks.
/// The melee groups actors by team. Only the host's choice of partner is
/// needed to reconstruct that order, including for replays.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
struct Lineup {
    humans: usize,
    partner: Option<usize>,
}
impl Lineup {
    fn new(mode: Mode, humans: usize) -> Option<Self> {
        match mode {
            Mode::T4TagTeams => Some(Self { humans, partner: Some(2) }),
            Mode::T4TagFree => Some(Self { humans, partner: None }),
            _ => None,
        }
    }
    fn order(self) -> [usize; 4] {
        match self.partner {
            Some(2) => [0, 2, 1, 3],
            Some(3) => [0, 3, 1, 2],
            _ => [0, 1, 2, 3],
        }
    }
    fn player(self, actor: usize) -> Option<usize> {
        let p = self.order()[actor];
        (p < self.humans).then_some(p)
    }
    fn name(self, p: usize) -> String {
        if p < self.humans {
            format!("{}P", p + 1)
        } else {
            format!("CPU {}", p + 1 - self.humans)
        }
    }
    fn actor(self, player: usize) -> usize {
        self.order().iter().position(|&p| p == player).unwrap_or(player)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Setup {
    mode: Mode,
    arena: usize,
    picks: Vec<Vec<Pick>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    lineup: Option<Lineup>,
}
impl Setup {
    fn players(&self) -> usize {
        self.lineup.map_or(self.picks.len(), |l| l.humans)
    }
    fn actors(&self, lineup: Lineup) -> [Pick; 4] {
        lineup.order().map(|p| self.picks[p][0])
    }
    pub fn valid(&self) -> bool {
        let n = self.picks.first().map_or(0, Vec::len);
        let valid_lineup = match (self.mode, self.lineup) {
            (Mode::T4TagTeams, Some(Lineup { partner: Some(1..=3), .. })) | (Mode::T4TagFree, Some(Lineup { partner: None, .. })) => self.picks.len() == 4,
            (Mode::T4TagTeams | Mode::T4TagFree, _) => false,
            (_, l) => l.is_none(),
        };
        valid_lineup
            && Mode::T4.contains(&self.mode)
            && self.mode.fits(self.players())
            && if self.mode == Mode::T4Team { (2..=8).contains(&n) } else { n == 1 }
            && if self.mode == Mode::T4Force { self.arena == 12 } else { ARENAS.iter().any(|a| a.0 == self.arena) }
            && self.picks.iter().all(|t| t.len() == n && t.iter().enumerate().all(|(k, &(id, b))| id < NAMES.len() && (1..=4).contains(&b) && !t[..k].contains(&(id, b))))
    }

    /// Check the submitted lineup against the installed pack as well as its
    /// shape. Two different buttons can request exactly the same fighter model.
    pub(crate) fn distinct(&self, costumes: &Costumes) -> bool {
        let mut used = std::collections::HashSet::new();
        self.valid() && self.picks.iter().flatten().all(|&pick| used.insert(outfit(costumes, pick)))
    }

    pub fn fits(&self, mode: Option<Mode>, players: usize) -> bool {
        mode == Some(self.mode) && self.players() == players && self.valid()
    }
}

pub struct Select {
    mode: Mode,
    arena: usize,
    size: usize,
    choosing_rules: bool,
    lineup: Option<Lineup>,
    pub local: std::ops::Range<usize>,
    pub(crate) costumes: Costumes,
    cursor: [usize; 4],
    picks: Vec<Vec<Pick>>,
}
impl Select {
    pub fn new(mode: Mode, seed: u32) -> Self {
        let lineup = Lineup::new(mode, 2);
        Self {
            local: 0..0,
            costumes: Default::default(),
            mode,
            arena: seed as usize % ARENAS.len(),
            size: if mode == Mode::T4Team { 2 } else { 1 },
            choosing_rules: matches!(mode, Mode::T4Team | Mode::T4TagTeams),
            lineup,
            cursor: [0, 1, 2, 3],
            picks: vec![vec![]; if lineup.is_some() { 4 } else { 2 }],
        }
    }
    pub fn seats(&mut self, players: usize) {
        if let Some(l) = &mut self.lineup {
            l.humans = players;
        } else {
            self.picks.resize_with(players.min(4), Vec::new);
        }
    }
    fn advance(&mut self, p: usize, delta: usize) {
        self.cursor[p] = (self.cursor[p] + delta) % NAMES.len();
    }
    fn free(&self, id: usize, button: u8) -> bool {
        let wanted = outfit(&self.costumes, (id, button));
        !self.picks.iter().flatten().any(|&pick| outfit(&self.costumes, pick) == wanted)
    }
    fn free_buttons(&self, id: usize) -> impl Iterator<Item = u8> + '_ {
        (1..=4).filter(move |&b| self.free(id, b))
    }
    // Attack buttons request an exact outfit. Start may use any free one.
    // Only unattended picks can move on to another fighter.
    fn lock(&mut self, p: usize, button: Option<u8>, automatic: bool) -> bool {
        for _ in 0..NAMES.len() {
            let id = self.cursor[p];
            let pick = match button {
                Some(b) => self.free(id, b).then_some(b),
                None => self.free_buttons(id).next(),
            };
            if let Some(b) = pick {
                self.picks[p].push((id, b));
                self.advance(p, 1);
                return true;
            }
            if !automatic {
                break;
            }
            self.advance(p, 1);
        }
        false
    }
    fn next_cpu(&self) -> Option<usize> {
        let humans = self.lineup?.humans;
        (humans..4).find(|&i| self.picks[i].is_empty())
    }
    pub fn key(&mut self, p: usize, key: Key) -> Outcome {
        let humans = self.lineup.map_or(self.picks.len(), |l| l.humans);
        if p >= humans || p >= self.picks.len() {
            return Outcome::None;
        }
        // After locking in, 1P chooses the remaining CPU fighters in turn.
        let host = p == 0;
        let p = if host && self.lineup.is_some() && !self.picks[0].is_empty() {
            let next = self.next_cpu().unwrap_or(4);
            if key == Key::Back {
                if next == humans {
                    0
                } else {
                    next - 1
                }
            } else if next == 4 {
                return Outcome::None;
            } else {
                next
            }
        } else {
            p
        };
        if key == Key::Back {
            if let Some((id, _)) = self.picks[p].pop() {
                self.cursor[p] = id;
                return Outcome::None;
            }
            if host && self.mode == Mode::T4TagTeams && !self.choosing_rules && self.picks.iter().all(Vec::is_empty) {
                self.choosing_rules = true;
                return Outcome::None;
            }
            return Outcome::Quit;
        }
        if self.choosing_rules {
            if host {
                if let Some(Lineup { partner: Some(partner), .. }) = &mut self.lineup {
                    match key {
                        Key::Left | Key::Down => *partner = if *partner == 1 { 3 } else { *partner - 1 },
                        Key::Right | Key::Up => *partner = *partner % 3 + 1,
                        Key::Button(_) | Key::Start => self.choosing_rules = false,
                        _ => {}
                    }
                    return Outcome::None;
                }
                match key {
                    Key::Left | Key::Down => self.size = if self.size == 2 { 8 } else { self.size - 1 },
                    Key::Right | Key::Up => self.size = if self.size == 8 { 2 } else { self.size + 1 },
                    Key::Button(_) | Key::Start => self.choosing_rules = false,
                    _ => {}
                }
            }
            return Outcome::None;
        }
        if self.picks[p].len() == self.size {
            return Outcome::None;
        }
        match key {
            Key::Left => self.advance(p, NAMES.len() - 1),
            Key::Right => self.advance(p, 1),
            Key::Up | Key::Down if host && self.mode != Mode::T4Force => {
                self.arena = (self.arena + if key == Key::Up { 1 } else { ARENAS.len() - 1 }) % ARENAS.len();
            }
            Key::Start | Key::Button(_) => {
                let button = if let Key::Button(k) = key { Some(k.min(3) as u8 + 1) } else { None };
                if !self.lock(p, button, p >= humans && key == Key::Start) {
                    return Outcome::None;
                }
                if host && self.lineup.is_some() && key == Key::Start {
                    for i in humans..4 {
                        if self.picks[i].is_empty() {
                            self.lock(i, None, true);
                        }
                    }
                }
                if self.picks.iter().all(|t| t.len() == self.size) {
                    return self.finish();
                }
            }
            _ => {}
        }
        Outcome::None
    }
    pub fn finish(&mut self) -> Outcome {
        for p in 0..self.picks.len() {
            while self.picks[p].len() < self.size {
                if !self.lock(p, None, true) {
                    return Outcome::Quit;
                }
            }
        }
        let arena = if self.mode == Mode::T4Force { 12 } else { ARENAS[self.arena].0 };
        Outcome::StartT4(Box::new(Setup { mode: self.mode, arena, picks: self.picks.clone(), lineup: self.lineup }))
    }
    pub fn draw(&self, painter: &egui::Painter, v: &art::Screen) {
        use egui::{Align2, Color32, FontId};
        let ice = Color32::from_rgb(156, 214, 251);
        let gold = Color32::from_rgb(255, 183, 84);
        let centre = |y, sz, t: &str, c| painter.text(v.pos(art::CENTRE, y), Align2::CENTER_CENTER, t, FontId::proportional(sz * v.rect.height() / 480.), c);
        painter.rect_filled(v.rect, 0., Color32::from_rgb(8, 16, 29));
        centre(47., 14., "TEKKEN 4    /    ONLINE", ice);
        centre(78., 27., &self.mode.name(&serde_json::Value::Null), Color32::WHITE);
        if self.choosing_rules {
            if let Some(l) = self.lineup {
                let [a, b, c, d] = l.order().map(|p| l.name(p));
                centre(159., 18., "1P   /   CHOOSE TEAMS", ice);
                centre(215., 25., &format!("<   {a} + {b}   >"), gold);
                centre(257., 15., "VS", ice);
                centre(299., 25., &format!("{c} + {d}"), Color32::WHITE);
                centre(402., 16., "Left and right to change     Start to confirm", ice);
                return;
            }
            centre(196., 18., "1P   /   TEAM SIZE", ice);
            centre(245., 38., &format!("<   {}   >", self.size), gold);
            centre(402., 16., "Left and right to change     Start to confirm", ice);
            return;
        }
        let force = self.mode == Mode::T4Force;
        let stage = if force { "Co-op    /    Stage 1 of 4".to_owned() } else { format!("Arena    /    {}", ARENAS[self.arena].1) };
        centre(112., 18., &stage, gold);
        for (p, picks) in self.picks.iter().enumerate() {
            let y = if force || self.lineup.is_some() { 164. + p as f32 * 56. } else { 182. + p as f32 * 104. };
            let ready = picks.len() == self.size;
            let at = picks.len().min(self.size - 1);
            let id = self.cursor[p];
            let label = if ready { format!("{}    /    READY", NAMES[picks[at].0]) } else { format!("<    {}    >", NAMES[id]) };
            let (detail, colour) = if ready {
                (format!("COSTUME {}", outfit(&self.costumes, picks[at]).1 + 1), ice)
            } else {
                let buttons = self.free_buttons(id).map(|b| b.to_string()).collect::<Vec<_>>();
                match buttons.len() {
                    0 => ("FULL   /   Choose another fighter".to_owned(), gold),
                    4 => ("Attack   1   2   3   4".to_owned(), ice),
                    _ => (format!("Free buttons   {}", buttons.join("   ")), gold),
                }
            };
            let pos = if self.size > 1 { format!("   {} / {}", at + 1, self.size) } else { String::new() };
            let choosing_cpu = self.next_cpu() == Some(p) && !self.picks[0].is_empty();
            let mine = self.local.contains(&p) || (choosing_cpu && self.local.contains(&0));
            let bg = if mine { Color32::from_rgb(23, 67, 101) } else { Color32::from_rgb(22, 46, 69) };
            painter.rect_filled(v.rect(23., y - 20., 322., 40.), 4., bg);
            if mine {
                painter.rect_filled(v.rect(23., y - 20., 3., 40.), 1., ice);
            }
            let seat = self.lineup.map_or_else(|| format!("{}P", p + 1), |l| l.name(p));
            if let Some(l) = self.lineup.filter(|l| l.partner.is_some()) {
                let (team, colour) = if l.actor(p) < 2 { ("A", Color32::from_rgb(255, 143, 133)) } else { ("B", ice) };
                painter.text(v.pos(39., y), Align2::CENTER_CENTER, team, FontId::proportional(16. * v.rect.height() / 480.), colour);
            }
            centre(
                y - 8.,
                16.,
                &format!(
                    "{seat}{}{}     {label}",
                    if choosing_cpu {
                        " • 1P"
                    } else if mine {
                        " • YOU"
                    } else {
                        ""
                    },
                    pos
                ),
                if ready { gold } else { Color32::WHITE },
            );
            centre(y + 10., 14., &detail, colour);
            if self.size > 1 {
                for (k, line) in picks.chunks(4).enumerate() {
                    let names = line.iter().map(|&pick| format!("{} #{}", NAMES[pick.0], outfit(&self.costumes, pick).1 + 1)).collect::<Vec<_>>();
                    centre(y + 34. + k as f32 * 17., 13., &names.join("    "), ice);
                }
            }
        }
        if self.lineup.is_some_and(|l| l.humans < 4) {
            centre(374., 14., "1P picks CPU fighters or uses Start for defaults", gold);
        }
        centre(396., 15., "Left / Right to choose     Attack to lock     Start for a free costume", ice);
        if !force {
            centre(419., 15., "1P changes arena with up and down", ice);
        }
        centre(447., 15., "Back to undo or return to room", Color32::WHITE);
    }
}

/// Keep the tape and the end timer in the rollback snapshot. Resimulation
/// replaces predicted inputs, including the frame that decided the winner.
#[derive(Clone)]
pub struct State {
    inner: T4Fight,
    lineup: Option<Lineup>,
    tape: Tape,
    playback: Option<Playback>,
    end: u32,
}
#[derive(Clone)]
struct Playback {
    inputs: Arc<[StepInput]>,
    at: usize,
    history: Vec<kumite_sim::input::InputState>,
}

impl std::ops::Deref for State {
    type Target = T4Fight;
    fn deref(&self) -> &T4Fight {
        &self.inner
    }
}
impl std::ops::DerefMut for State {
    fn deref_mut(&mut self) -> &mut T4Fight {
        &mut self.inner
    }
}
impl From<T4Fight> for State {
    fn from(inner: T4Fight) -> Self {
        Self { inner, lineup: None, tape: Tape::default(), playback: None, end: 0 }
    }
}
impl State {
    fn start_brawl(&mut self, mates: T4Fight, lineup: Lineup) {
        let mode = if lineup.partner.is_some() { tagrun::TagMode::Teams } else { tagrun::TagMode::Free };
        let level = kumite_sim::t4::cpu::Level { mode: 2, difficulty: t4front::DIFFICULTY_DEFAULT, stage: 7 };
        self.inner.brawl(mates, mode.teams(), std::array::from_fn(|a| lineup.player(a).is_none().then_some(level)));
        self.lineup = Some(lineup);
    }
    pub(crate) fn brawl_player(&self, actor: usize) -> Option<usize> {
        self.lineup?.player(actor)
    }
    pub fn play(&mut self, inputs: Arc<[StepInput]>) {
        let players = self.lineup.map_or_else(|| self.force.as_ref().map_or(2, |f| f.players.len()), |l| l.humans);
        self.playback = Some(Playback { inputs, at: 0, history: vec![Default::default(); players] });
    }
    pub fn played(&self) -> usize {
        self.playback.as_ref().map_or_else(|| self.tape.len(), |p| p.at)
    }
    pub fn finished(&self) -> bool {
        self.playback.as_ref().is_some_and(|p| p.at >= p.inputs.len())
    }
    pub fn history(&self) -> Vec<(String, &kumite_sim::input::InputState)> {
        self.playback.iter().flat_map(|p| &p.history).enumerate().map(|(k, s)| (format!("{}P", k + 1), s)).collect()
    }
    fn done(&self) -> bool {
        self.end >= if self.force.is_some() { 120 } else { 300 }
    }
    pub fn playback_step(&mut self) {
        let Some(p) = self.playback.as_mut() else { return };
        let Some(i) = p.inputs.get(p.at).copied() else { return };
        for (k, (state, pad)) in p.history.iter_mut().zip(Self::pads(i)).enumerate() {
            let left = if let Some(f) = &self.inner.force {
                !f.melee.actors[f.players[k]].right
            } else if let (Some(b), Some(l)) = (&self.inner.brawl, self.lineup) {
                !b.melee.actors[l.actor(k)].right
            } else {
                self.inner.on_left(k)
            };
            state.update(pad, left);
        }
        p.at += 1;
        self.advance(i);
    }
    fn inputs(&mut self, pads: &[Pad]) {
        if self.end > 0 {
            return self.advance(StepInput::default());
        }
        self.advance(StepInput { pads: [pads[0], pads[1]], more: [pads.get(2).copied(), pads.get(3).copied()], ..Default::default() });
    }
    fn pads(i: StepInput) -> [Pad; 4] {
        [i.pads[0], i.pads[1], i.more[0].unwrap_or_default(), i.more[1].unwrap_or_default()]
    }
    fn advance(&mut self, i: StepInput) {
        if self.playback.is_none() {
            self.tape.push(i);
        }
        if let Some(lineup) = self.lineup {
            let pads = Self::pads(i);
            self.step_brawl(lineup.order().map(|p| if p < lineup.humans { pads[p] } else { Pad::default() }));
        } else if self.force.is_some() {
            self.step_force(&Self::pads(i));
        } else {
            self.step(i.pads);
        }
        // The outcome is held much longer than the prediction window. Late
        // inputs cannot change it by the time the room changes session.
        if self.force.as_ref().map_or_else(|| matches!(self.phase, T4Phase::Won(_)), |f| f.over.is_some()) {
            self.end += 1;
        }
    }
}
impl NetGame for State {
    fn wrap(self) -> netplay::NetState {
        netplay::NetState::T4(Box::new(self))
    }
    fn unwrap(s: netplay::NetState) -> Option<Self> {
        if let netplay::NetState::T4(f) = s {
            Some(*f)
        } else {
            None
        }
    }
    fn checksum(&self) -> u64 {
        self.inner.net_hash() ^ u64::from(self.end).rotate_left(45) ^ self.played() as u64
    }
}

/// All inputs needed to reload this leg without playing the previous ones.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Series {
    setup: Setup,
    seed: u32,
    member: [usize; 2],
    carry: [Option<i32>; 2],
    stage: usize,
    score: u32,
}
impl Series {
    pub fn new(setup: Setup, seed: u32) -> Self {
        Self { setup, seed, member: [0; 2], carry: [None; 2], stage: 0, score: 0 }
    }
    pub fn valid(&self) -> bool {
        if !self.setup.valid() {
            return false;
        }
        let team = self.setup.mode == Mode::T4Team;
        let force = self.setup.mode == Mode::T4Force;
        self.member.iter().all(|&n| n < self.setup.picks[0].len())
            && self.carry.iter().all(|h| h.is_none_or(|x| team && (1..=t4front::Mode::Team.full_health()).contains(&x)))
            && self.stage < t4front::FORCE_STAGES.len()
            && self.score <= 999_999
            && (force || (self.stage == 0 && self.score == 0))
    }
    fn pair(&self) -> [Pick; 2] {
        if let Some(l) = self.setup.lineup {
            let [a, _, c, _] = self.setup.actors(l);
            return [a, c];
        }
        [0, 1].map(|p| self.setup.picks[p][self.member[p]])
    }
    fn choice(&self, f: &mut t4front::Front) -> t4front::Choice {
        let pair = self.pair();
        if self.setup.mode == Mode::T4Force {
            return f.online_force(self.seed, pair[0].0, pair[0].1, self.stage);
        }
        let mode = if self.setup.mode == Mode::T4Team { t4front::Mode::Team } else { t4front::Mode::Vs };
        let fighters = pair.map(|p| p.0);
        t4front::Choice { mode, fighters, buttons: pair.map(|p| p.1), rosters: fighters.map(|id| f.roster(id)), stage: ttt::T4_ARENA + self.setup.arena, area: None }
    }
    fn team_next(&mut self, w: usize, health: i32) -> bool {
        let loser = 1 - w;
        self.member[loser] += 1;
        self.carry[loser] = None;
        self.carry[w] = Some(t4front::team_carry(health, t4front::Mode::Team.full_health()));
        self.member[loser] < self.setup.picks[loser].len()
    }
    fn next(&mut self, f: &T4Fight) -> bool {
        match (self.setup.mode, f.phase, f.force.as_deref()) {
            (Mode::T4Team, T4Phase::Won(w), _) => self.team_next(w, f.ended[w]),
            (Mode::T4Force, _, Some(s)) if s.over == Some(true) => {
                let health = s.players.iter().map(|&a| s.melee.actors[a].health).max().unwrap_or_default();
                self.score = t4front::force_bonus(s.score, (s.timer, health, f.max_health, s.taken)).0;
                self.stage += 1;
                self.stage < t4front::FORCE_STAGES.len()
            }
            _ => false,
        }
    }
    fn save(&self, data: &str, s: &State) {
        if s.played() as u64 > replay::MAX_STEPS {
            log::warn!("Tekken 4 match exceeds the replay length limit");
            return;
        }
        let pads = s.tape.to_vec();
        let (title, result) = if let (Some(b), Some(l)) = (&s.brawl, self.setup.lineup) {
            let names = self.setup.actors(l).map(|(id, _)| NAMES[id]);
            let fighters = if l.partner.is_some() { format!("{} + {} vs {} + {}", names[0], names[1], names[2], names[3]) } else { names.join(" / ") };
            let score = b.wins.iter().map(u32::to_string).collect::<Vec<_>>().join("–");
            (format!("TEKKEN 4 {} · {fighters}", self.setup.mode.name(&serde_json::Value::Null)), score)
        } else if let Some(f) = &s.force {
            let players = self.setup.picks.iter().map(|t| NAMES[t[0].0]).collect::<Vec<_>>().join(" + ");
            let status = if f.over == Some(true) { "CLEAR" } else { "GAME OVER" };
            (format!("TEKKEN FORCE {} · {players}", self.stage + 1), format!("{status} · {}", f.score))
        } else {
            let [a, b] = self.pair().map(|p| NAMES[p.0]);
            let title = self.setup.mode.name(&serde_json::Value::Null);
            (format!("TEKKEN 4 {title} · {a} vs {b}"), format!("{}–{}", s.wins[0], s.wins[1]))
        };
        let file = replay::ReplayFile {
            version: replay::VERSION,
            engine: env!("CARGO_PKG_VERSION").into(),
            data: data.into(),
            recorded: replay::now(),
            title,
            result,
            online: true,
            kept: false,
            game: replay::Match::T4(Box::new(self.clone())),
            steps: pads.len() as u64,
            hash: s.checksum(),
            inputs: replay::encode(&pads),
            ai: [None; 4],
        };
        if let Err(e) = replay::save(&file) {
            log::warn!("Tekken 4 replay: {e:#}")
        }
    }
}

/// The front end is suspended, so local saves, CPU seats and menu input can't
/// affect a network match. The lobby also uses it to restore Mode Select.
pub struct Online {
    pub front: t4front::Front,
    pub data: String,
    pub(crate) costumes: Costumes,
    series: Option<Series>,
}
impl Online {
    pub fn team_marks(&self) -> Option<([u32; 2], u32)> {
        let r = self.series.as_ref().filter(|r| r.setup.mode == Mode::T4Team)?;
        Some(([r.member[1] as u32, r.member[0] as u32], r.setup.picks[0].len() as u32))
    }
}

// The native and browser converters can differ by one bit in facial
// animation quaternions. Keep the other fields verbatim, including physics,
// without building the large motion tables a second time.
fn fighter_fields(bytes: &[u8]) -> Result<std::collections::BTreeMap<&str, &serde_json::value::RawValue>> {
    let mut fields = serde_json::from_slice::<std::collections::BTreeMap<&str, &serde_json::value::RawValue>>(bytes)?;
    fields.remove("faces");
    Ok(fields)
}

/// T4 is an asset layer. Its base Tag pack's manifest doesn't identify it.
/// Include the disc, converter format and simulation files, excluding movies,
/// paths and local settings. Read each file separately to bound peak memory.
pub(crate) fn room_data(root: &Path) -> Result<(String, Costumes)> {
    let mut costumes = Costumes::default();
    let m = ttt::t4_manifest(root);
    let disc = m["source"]["disc"].as_str().context("missing Tekken 4 disc ID")?;
    let format = m["format"].as_u64().context("missing Tekken 4 format")?;
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    let mut feed = |file: &str, fighter: Option<usize>| -> Result<()> {
        let path = root.join("t4").join(file);
        let bytes = kumite_fs::read(&path).with_context(|| format!("reading {file}"))?;
        let mut add = |part: &[u8]| {
            for &b in part.iter().chain([&0]) {
                hash = (hash ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
            }
        };
        add(file.as_bytes());
        if let Some(id) = fighter {
            for (key, value) in fighter_fields(&bytes)? {
                if key == "costumes" {
                    let list = kumite_sim::t4::MoveList { costumes: serde_json::from_str(value.get())?, ..Default::default() };
                    costumes[id] = [1, 2, 3, 4].map(|b| tekken::t4::costume(&list, id, b, None));
                }
                add(key.as_bytes());
                add(value.get().as_bytes());
            }
        } else {
            add(&bytes)
        }
        Ok(())
    };
    for f in ["cpu.json", "camera.json", "ui/hud.json"] {
        feed(f, None)?;
    }
    for i in 0..NAMES.len() {
        feed(&format!("fighters/{i:02}.json"), Some(i))?;
    }
    for i in 0..5 {
        feed(&format!("force/soldier_{i}.json"), None)?;
    }
    for (id, _) in t4front::FORCE_STAGES {
        feed(&format!("force/stage_{id:02}.json"), None)?;
    }
    Ok((format!("t4-{format}-{disc}-{hash:016x}"), costumes))
}

impl App {
    pub(crate) fn init_t4_online(&mut self) -> Result<()> {
        if self.t4_online.is_none() {
            let (data, costumes) = room_data(&self.assets.root)?;
            let front = self.t4front.take().or_else(|| t4front::Front::load(&self.assets.root, self.records.t4.as_ref())).context("Tekken 4 front end missing")?;
            self.t4_online = Some(Box::new(Online { front, data, costumes, series: None }));
        }
        Ok(())
    }
    pub(crate) fn t4_menu(&mut self) {
        let Some(front) = self.t4front.as_mut() else { return };
        let replays = std::mem::take(&mut front.replays);
        front.online = false;
        if let Err(e) = self.init_t4_online() {
            self.debug.say(format!("Tekken 4 online: {e:#}"));
            return;
        }
        if replays {
            self.replays = Some(replay_view::Browser::new(self.match_data(), None));
        } else {
            self.screen = Some(Screen::Online(Box::new(onlinemenu::OnlineMenu::new(self.seed, 1))));
        }
    }
    pub(crate) fn match_data(&self) -> String {
        self.t4_online.as_ref().map_or_else(|| self.assets.fingerprint(), |o| o.data.clone())
    }
    pub(crate) fn return_t4_menu(&mut self) {
        if let Some(o) = self.t4_online.take() {
            self.t4front = Some(o.front);
            self.screen = None;
        }
    }
    pub(crate) fn clear_t4_session(&mut self) {
        if let Some(o) = &mut self.t4_online {
            self.t4 = None;
            o.series = None;
        }
    }
    pub(crate) fn load_t4_session(&mut self, series: Series) -> Result<()> {
        anyhow::ensure!(series.valid(), "invalid Tekken 4 setup");
        let o = self.t4_online.as_mut().context("no Tekken 4 room")?;
        anyhow::ensure!(series.setup.distinct(&o.costumes), "costume already in use");
        let choice = series.choice(&mut o.front);
        let file = ttt::t4_file(choice.stage).context("unknown Tekken 4 arena")?;
        anyhow::ensure!(kumite_fs::exists(&self.assets.root.join(file)), "Tekken 4 arena missing");
        if let Some(lineup) = series.setup.lineup {
            let slots = series.setup.actors(lineup);
            self.start_t4_with(Some(choice))?;
            let (run, mates) = self.load_t4_mates([slots[1].0, slots[3].0], [slots[1].1, slots[3].1])?;
            run.fight.start_brawl(mates, lineup);
            log::info!("Tekken 4 online {:?}: fighters {:?}, room order {:?}", series.setup.mode, slots.map(|s| s.0), lineup.order());
        } else if series.setup.mode == Mode::T4Force {
            self.start_t4_force(choice)?;
            let run = self.t4.as_mut().context("missing Tekken Force fight")?;
            let force = run.fight.force.as_mut().context("missing Tekken Force stage")?;
            force.score = series.score;
            for slot in &series.setup.picks[1..] {
                let (id, b) = slot[0];
                let (c, l, _) = T4Fight::load_fighter(&self.assets.root, id, b, None)?;
                run.fight.force_join(c, l, false);
            }
        } else {
            self.start_t4_with(Some(choice))?;
            let run = self.t4.as_mut().context("missing Tekken 4 fight")?;
            run.fight.solo = false;
            run.fight.start_health = series.carry.map(|h| h.unwrap_or(run.fight.max_health));
        }
        self.net_start = [false; 2];
        if let Some(o) = self.t4_online.as_mut() {
            o.series = Some(series);
        }
        Ok(())
    }
    pub(crate) fn step_t4_session(&mut self) {
        let mut pads = self.pads();
        self.tapped.clear();
        let Some(run) = self.t4.as_mut() else { return };
        let watching = self.replay_view.is_some();
        if watching {
            if run.fight.finished() {
                return self.replay_ended();
            }
            run.fight.playback_step();
        } else if let (Some(net), Some(room)) = (self.net.as_mut(), self.room.as_mut()) {
            netplay_ready(net, room);
            for (pad, &held) in pads.iter_mut().zip(&self.net_start) {
                pad.start |= held;
            }
            let requests = net.tick(&pads);
            let (steps, fresh) = netplay::apply(net, &mut run.fight, requests, &mut State::inputs);
            if net.gone.is_some_and(|g| g >= 180) {
                let why = room.why_over(&net.status);
                self.online_room(Some(why));
                return;
            }
            if steps == 0 || !fresh {
                return;
            }
            self.net_start = [false; 2];
        } else {
            return;
        }
        run.frame = run.fight.played();
        run.won = run.fight.end;
        if let Some(a) = self.audio.as_mut() {
            run.fight.sounds.iter().for_each(|s| a.sound(s));
            if run.fight.force.as_ref().is_some_and(|s| s.song && s.over.is_none()) {
                a.music(self.t4_online.as_ref().and_then(|o| o.front.song("force_boss")).as_ref());
            }
        }
        if watching {
            if run.fight.finished() {
                self.replay_ended();
            }
            return;
        }
        if !run.fight.done() {
            return;
        }
        let Some(o) = self.t4_online.as_mut() else { return };
        let Some(mut series) = o.series.take() else { return };
        series.save(&o.data, &run.fight);
        let more = series.next(&run.fight);
        self.t4 = None;
        self.scene = None;
        if more {
            self.linger_net();
            match self.load_t4_session(series) {
                Ok(()) => self.room_session(),
                Err(e) => self.load_failed("Tekken 4", &e),
            }
        } else {
            self.online_room_setup();
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use super::*;
    use crate::netplay::tests::{play, same_everywhere};

    fn setup(mode: Mode, seats: usize) -> Setup {
        let mut s = Select::new(mode, 7);
        s.seats(seats);
        let Outcome::StartT4(t) = s.finish() else { panic!() };
        *t
    }

    #[test]
    fn fingerprint_ignores_render_only_faces_but_keeps_physics() {
        let fields = fighter_fields(br#"{"faces":[0.123456789],"physics":[0.25],"moves":{"a":1}}"#).unwrap();
        assert!(!fields.contains_key("faces"));
        assert_eq!(fields["physics"].get(), "[0.25]");
        assert_eq!(fields["moves"].get(), r#"{"a":1}"#);
    }

    #[test]
    fn lobby_limits_and_untrusted_starts() {
        for mode in Mode::T4 {
            for seats in 0..=4 {
                let t = setup(mode, seats);
                assert_eq!(t.valid(), seats == 2 || matches!(mode, Mode::T4Force | Mode::T4TagTeams | Mode::T4TagFree) && seats > 2);
                assert!(!t.fits(Some(mode), seats + 1));
                assert!(!t.fits(Some(Mode::Versus), seats));
                let wire = serde_json::to_vec(&room::MatchSetup::T4(Box::new(t.clone()))).unwrap();
                let room::MatchSetup::T4(back) = serde_json::from_slice(&wire).unwrap() else { panic!() };
                assert_eq!(t, *back);
            }
        }
        let mut bad = setup(Mode::T4Team, 2);
        bad.picks[1][1] = bad.picks[1][0];
        assert!(!bad.valid());
        for wrong in [(NAMES.len(), 1), (0, 0), (0, 5), (usize::MAX, 2)] {
            let mut bad = setup(Mode::T4Force, 4);
            bad.picks[3][0] = wrong;
            assert!(!bad.valid());
        }
        let mut bad = setup(Mode::T4Vs, 2);
        bad.arena = 12;
        assert!(!bad.valid());
        let mut bad = Series::new(setup(Mode::T4Force, 4), 1);
        bad.stage = 4;
        assert!(!bad.valid());
    }

    #[test]
    fn all_seats_choose_costumes_and_can_undo() {
        let mut s = Select::new(Mode::T4Force, 0);
        s.costumes[3] = [0, 0, 1, 1];
        s.seats(4);
        for p in 0..3 {
            s.key(p, Key::Button(p));
        }
        s.key(2, Key::Back);
        s.key(2, Key::Right);
        s.key(2, Key::Button(1));
        let Outcome::StartT4(t) = s.key(3, Key::Button(3)) else { panic!() };
        assert!(t.valid());
        assert_eq!(t.picks, [vec![(0, 1)], vec![(1, 2)], vec![(3, 2)], vec![(3, 4)]]);
    }

    #[test]
    fn team_can_return_to_a_fighter_for_an_unused_costume() {
        let mut s = Select::new(Mode::T4Team, 0);
        s.costumes[0] = [0, 0, 1, 1];
        s.key(0, Key::Start);
        s.key(0, Key::Button(0));
        s.key(0, Key::Left);
        s.key(0, Key::Button(1));
        assert_eq!(s.picks[0], [(0, 1)]);
        s.key(0, Key::Button(2));
        assert_eq!(s.picks[0], [(0, 1), (0, 3)]);
        let Outcome::StartT4(team) = s.finish() else { panic!() };
        assert!(team.distinct(&s.costumes));
    }

    #[test]
    fn team_timeout_and_winner_carry() {
        let mut s = Select::new(Mode::T4Team, 0);
        s.key(0, Key::Left);
        s.key(0, Key::Start);
        s.key(0, Key::Up);
        s.key(1, Key::Button(3));
        let Outcome::StartT4(t) = s.finish() else { panic!() };
        assert!(t.valid());
        assert_eq!((t.picks[0].len(), t.picks[1][0], t.arena), (8, (1, 4), 1));
        let mut r = Series::new(*t, 7);
        for _ in 0..7 {
            assert!(r.team_next(0, 45));
            assert_eq!(r.carry, [Some(t4front::team_carry(45, t4front::Mode::Team.full_health())), None]);
            assert!(r.team_next(1, 30));
            assert!(r.valid());
        }
        assert!(!r.team_next(1, 10));
        assert!(!r.valid());
    }

    #[test]
    fn brawl_teams_cpu_picks_and_room_validation() {
        for humans in 2..=4 {
            for (direction, order) in [(Key::Left, [0, 1, 2, 3]), (Key::Right, [0, 3, 1, 2]), (Key::Start, [0, 2, 1, 3])] {
                let mut s = Select::new(Mode::T4TagTeams, 0);
                s.seats(humans);
                s.key(1, Key::Left);
                s.key(0, direction);
                if direction != Key::Start {
                    s.key(0, Key::Start);
                }
                s.key(0, Key::Up);
                for p in 1..humans {
                    s.key(p, Key::Button(p));
                }
                let Outcome::StartT4(t) = s.key(0, Key::Start) else { panic!() };
                assert!(t.fits(Some(Mode::T4TagTeams), humans));
                assert_eq!(t.arena, 1);
                let l = t.lineup.unwrap();
                assert_eq!(l.order(), order);
                for (a, p) in order.into_iter().enumerate() {
                    assert_eq!(l.player(a), (p < humans).then_some(p));
                    assert_eq!(t.actors(l)[a], (p, if p < humans { p as u8 + 1 } else { 1 }));
                }
            }
        }
        let mut s = Select::new(Mode::T4TagFree, 1);
        s.seats(2);
        s.key(0, Key::Button(1));
        s.key(0, Key::Right);
        s.key(0, Key::Button(3));
        s.key(0, Key::Back);
        s.key(0, Key::Right);
        s.key(0, Key::Button(2));
        s.key(0, Key::Button(0));
        let Outcome::StartT4(mut t) = s.key(1, Key::Start) else { panic!() };
        assert_eq!(t.picks, vec![vec![(0, 2)], vec![(1, 1)], vec![(4, 3)], vec![(3, 1)]]);
        assert!(t.fits(Some(Mode::T4TagFree), 2));
        assert!(!t.fits(Some(Mode::T4TagFree), 4));
        t.lineup.as_mut().unwrap().partner = Some(1);
        assert!(!t.valid());
        t.mode = Mode::T4TagTeams;
        for partner in [None, Some(0), Some(4), Some(usize::MAX)] {
            t.lineup.as_mut().unwrap().partner = partner;
            assert!(!t.valid());
        }
        t.lineup.as_mut().unwrap().partner = Some(2);
        t.picks.pop();
        assert!(!t.valid());
        t.lineup = None;
        assert!(!t.valid());
        let mut vs = setup(Mode::T4Vs, 2);
        vs.lineup = Lineup::new(Mode::T4TagFree, 2);
        assert!(!vs.valid());
    }

    #[test]
    fn identical_costumes_are_blocked_even_when_the_buttons_differ() {
        for mode in Mode::T4 {
            let mut s = Select::new(mode, 0);
            s.seats(2);
            s.costumes[2] = [0, 0, 1, 1];
            if s.choosing_rules {
                s.key(0, Key::Start);
            }
            s.cursor = [2; 4];
            s.key(0, Key::Button(0));
            for b in [0, 1] {
                s.key(1, Key::Button(b));
                assert!(s.picks[1].is_empty());
                assert_eq!(s.cursor[1], 2);
            }
            s.key(0, Key::Back);
            s.key(1, Key::Button(1));
            assert_eq!(s.picks[1], [(2, 2)]);
            let Outcome::StartT4(mut t) = s.finish() else { panic!() };
            assert!(t.distinct(&s.costumes));
            assert_eq!(t.picks[0][0], (2, 3));
            t.picks[0][0] = (2, 1);
            assert!(!t.distinct(&s.costumes));
        }
    }

    #[test]
    fn brawl_avoids_duplicate_models_for_players_cpus_and_timeouts() {
        let mut s = Select::new(Mode::T4TagFree, 0);
        s.costumes[2] = [0, 0, 1, 1];
        s.cursor = [2; 4];
        s.key(1, Key::Button(1));
        s.key(0, Key::Button(0));
        assert_eq!(s.picks[1], [(2, 2)]);
        assert!(s.picks[0].is_empty());
        assert_eq!(s.free_buttons(2).collect::<Vec<_>>(), [3, 4]);
        s.key(0, Key::Button(2));
        assert_eq!(s.picks[0], [(2, 3)]);
        s.key(0, Key::Button(0));
        assert!(s.picks[2].is_empty());
        s.key(1, Key::Back);
        s.key(0, Key::Start);
        let Outcome::StartT4(t) = s.finish() else { panic!() };
        assert!(t.distinct(&s.costumes));
        assert_eq!(t.picks, vec![vec![(2, 3)], vec![(4, 1)], vec![(2, 1)], vec![(3, 1)]]);

        let mut s = Select::new(Mode::T4TagTeams, 0);
        s.seats(4);
        s.costumes[15] = [2, 0, 3, 1];
        s.cursor = [15; 4];
        let Outcome::StartT4(t) = s.finish() else { panic!() };
        assert_eq!(t.picks, vec![vec![(15, 1)], vec![(15, 2)], vec![(15, 3)], vec![(15, 4)]]);
        if let Some(root) = root() {
            let (_, costumes) = room_data(&root).unwrap();
            assert_eq!(costumes[2], [0, 0, 1, 1]);
            assert_eq!(costumes[15], [2, 0, 3, 1]);
        }
    }

    #[test]
    fn brawl_rollback_and_replay_follow_room_players() {
        let Some(root) = root() else {
            eprintln!("skipped: OK_T4_PACK unset");
            return;
        };
        let first = T4Fight::load(&root, [0, 4], [1, 3], None, Arc::default()).unwrap();
        let mates = T4Fight::load(&root, [2, 3], [2, 1], None, Arc::default()).unwrap();
        for (humans, partner) in [(2, Some(1)), (2, Some(2)), (3, Some(3)), (4, Some(2)), (2, None), (3, None), (4, None)] {
            let l = Lineup { humans, partner };
            let mut s = State::from(first.clone());
            s.start_brawl(mates.clone(), l);
            let b = s.brawl.as_ref().unwrap();
            assert_eq!(b.melee.cpu.len(), 4);
            for (a, cpu) in b.melee.cpu.iter().enumerate() {
                assert_eq!(cpu.is_some(), l.player(a).is_none());
            }
            assert_eq!(b.wins.len(), if partner.is_some() { 2 } else { 4 });
            let frames = if humans == 2 { 1080 } else { 600 };
            let (sums, rollbacks) = play(s.clone(), humans, frames, &State::inputs);
            same_everywhere(&sums, rollbacks, frames);
            let mut watch = s.clone();
            let mut reference = s.inner.clone();
            for frame in 0..390 {
                let pads: [Pad; 4] = std::array::from_fn(|p| Pad { buttons: if frame % 17 == 0 { 16 } else { 1 << p }, left: p % 2 == 1, right: p % 2 == 0, ..Default::default() });
                reference.step_brawl(std::array::from_fn(|a| l.player(a).map_or(Pad::default(), |p| pads[p])));
                s.inputs(&pads[..humans]);
                assert_eq!(s.net_hash(), reference.net_hash());
            }
            watch.play(replay::decode(&replay::encode(&s.tape.to_vec())).into());
            while !watch.finished() {
                watch.playback_step();
            }
            assert_eq!(watch.checksum(), s.checksum());
            assert_eq!(watch.history().len(), humans);
            for (p, (_, h)) in watch.history().iter().enumerate() {
                assert_eq!(h.held, 1 << p);
            }
            let before = s.checksum();
            s.brawl.as_mut().unwrap().melee.actors[3].health -= 1;
            assert_ne!(s.checksum(), before);
            s.brawl.as_mut().unwrap().melee.actors[3].health += 1;
            s.brawl.as_mut().unwrap().wins[1] += 1;
            assert_ne!(s.checksum(), before);
        }
    }

    fn root() -> Option<std::path::PathBuf> {
        let p = std::env::var_os("OK_T4_PACK")?;
        Some(Path::new(&p).join("assets"))
    }

    #[test]
    fn vs_and_team_rollback_and_replay() {
        let Some(root) = root() else {
            eprintln!("skipped: OK_T4_PACK unset");
            return;
        };
        let mut s = State::from(T4Fight::load(&root, [0, 4], [1, 3], None, Arc::default()).unwrap());
        for mode in [t4front::Mode::Vs, t4front::Mode::Team] {
            s.rounds_to_win = mode.rounds();
            s.max_health = mode.full_health();
            s.start_health = [s.max_health; 2];
            let (sums, rollbacks) = play(s.clone(), 2, 1080, &State::inputs);
            same_everywhere(&sums, rollbacks, 1080);
            eprintln!("VS / Team: {rollbacks} rollbacks, 1080 equal frames");
        }
        let mut watch = s.clone();
        for k in 0..720 {
            s.inputs(&[Pad { buttons: (k % 7) as u8, start: k == 10, ..Default::default() }, Pad { right: k % 2 == 0, ..Default::default() }]);
        }
        watch.play(replay::decode(&replay::encode(&s.tape.to_vec())).into());
        while !watch.finished() {
            watch.playback_step();
        }
        assert_eq!(watch.checksum(), s.checksum());
    }

    #[test]
    fn force_four_way_rollback_and_replay() {
        let Some(root) = root() else {
            eprintln!("skipped: OK_T4_PACK unset");
            return;
        };
        let mut f = T4Fight::load(&root, [0, 1], [1, 1], None, Arc::default()).unwrap();
        let (stage, kinds) = tekken::t4::force::Force::load(&root, 12).unwrap();
        f.force(stage, kinds);
        for id in [2, 3, 4] {
            let (c, l, _) = T4Fight::load_fighter(&root, id, 1, None).unwrap();
            f.force_join(c, l, false);
        }
        let mut s = State::from(f);
        let (sums, rollbacks) = play(s.clone(), 4, 480, &State::inputs);
        same_everywhere(&sums, rollbacks, 480);
        eprintln!("Force: {rollbacks} rollbacks, 480 equal frames");
        let mut watch = s.clone();
        for _ in 0..180 {
            s.inputs(&[Pad::default(), Pad::default(), Pad { up: true, ..Default::default() }, Pad { buttons: 1, right: true, ..Default::default() }]);
        }
        watch.play(replay::decode(&replay::encode(&s.tape.to_vec())).into());
        while !watch.finished() {
            watch.playback_step();
        }
        assert_eq!(watch.checksum(), s.checksum());
        assert_eq!(watch.history().len(), 4);
        assert_eq!(watch.history()[3].1.held, 1);
        let mut series = Series::new(setup(Mode::T4Force, 4), 1234);
        assert!(!series.next(&s));
        s.force.as_mut().unwrap().over = Some(true);
        for k in 1..=4 {
            assert_eq!(series.next(&s), k < 4);
            assert_eq!(series.stage, k);
            assert!(series.score > 0);
        }
        let old = s.checksum();
        let force = s.force.as_mut().unwrap();
        force.melee.actors[force.players[3]].health -= 1;
        assert_ne!(s.checksum(), old);
    }
}
