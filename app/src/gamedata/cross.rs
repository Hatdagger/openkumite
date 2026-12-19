//! Same row navigation, pointer hit testing and gamepad as the Game data screen.
//! A page of ten entries keeps large rosters reachable on small windows.
use super::*;
pub(crate) mod arcade;
mod art;
mod feedback;
mod paint;
mod picks;
pub(crate) mod story;
use picks::{Op, Phase, Picker, MAX};

// Controller cycling, pointer hit targets and stage matching share the same order.
const ARENA_TABS: &[(&str, &str)] = &[("ALL", ""), ("T4", "t4:"), ("TAG", "ttt:"), ("VF4", "vf4:"), ("DOA2", "doa2:"), ("TOBAL 2", "tobal2:")];
const PER_PAGE: usize = 10;
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Field {
    Game(usize),
    Fighter(usize),
    Costume(usize),
    Arena,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Action {
    Leave,
    Edit(Field),
    Pick(usize),
    Next(usize),
    Control(usize),
    Swap,
    Start,
    Online,
    EditRoom(bool),
    Key(char),
    Delete,
    Clear,
    Connect(bool),
    /// Arcade: the lost fight again; leave the ladder.
    Continue,
    GiveUp,
}

pub(crate) struct Character {
    pub label: String,
    pub choices: Vec<String>,
}
pub(crate) struct Roster {
    pub game: Game,
    pub fighters: Vec<Character>,
}
#[derive(Clone, Copy, Default)]
struct Seat {
    game: usize,
    fighter: usize,
    costume: usize,
    cpu: bool,
}
/// Rounds to win (0: endless, a new match each round) and round seconds (0: no limit), in the order START's options cycle them.
pub(super) const ROUNDS: [u32; 6] = [1, 2, 3, 4, 5, 0];
pub(super) const TIMES: [u32; 5] = [30, 45, 60, 99, 0];
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Rules {
    pub rounds: u32,
    pub seconds: u32,
    /// The announcer locked for the round calls and for the results (None:
    /// the set leader's game).
    pub calls: Option<kumite_catalog::Part>,
    pub results: Option<kumite_catalog::Part>,
}
impl Default for Rules {
    fn default() -> Self {
        Self { rounds: 2, seconds: 60, calls: None, results: None }
    }
}
/// The games whose announcer Cross-fight can play, in the menu's order.
pub(super) const ANNOUNCERS: [kumite_catalog::Part; 5] = [kumite_catalog::Part::T3, kumite_catalog::Part::Ttt, kumite_catalog::Part::Doa2, kumite_catalog::Part::Sc2, kumite_catalog::Part::Sc1];
/// The next announcer lock: AUTO, then each game in turn.
pub(super) fn next_announcer(now: Option<kumite_catalog::Part>) -> Option<kumite_catalog::Part> {
    match now.and_then(|p| ANNOUNCERS.iter().position(|&a| a == p)) {
        None => Some(ANNOUNCERS[0]),
        Some(i) => ANNOUNCERS.get(i + 1).copied(),
    }
}
pub(super) fn announcer_label(p: Option<kumite_catalog::Part>) -> &'static str {
    use kumite_catalog::Part;
    match p {
        None => "AUTO",
        Some(Part::T3) => "TEKKEN 3",
        Some(Part::Ttt) => "TEKKEN TAG",
        Some(Part::Doa2) => "DOA2",
        Some(Part::Sc2) => "SOULCALIBUR II",
        Some(Part::Sc1) => "SOULCALIBUR",
        Some(_) => "AUTO",
    }
}
const KEYS: &str = "1234567890qwertyuiopasdfghjkl:zxcvbnm.-/";
pub(super) const COLUMNS: usize = 10;

#[derive(Default)]
pub(crate) struct Menu {
    pub games: Vec<Roster>,
    pub stages: Vec<(String, String)>,
    seats: [Seat; MAX],
    picker: Picker,
    stage: usize,
    editing: Option<Field>,
    start: usize,
    online: bool,
    editing_server: Option<bool>,
    room: String,
    signal: String,
    rules: Rules,
    /// Consecutive wins per seat this session, shown in the match's lower corners.
    streak: [u32; MAX],
    /// Seats whose fighter came from Random: they roll again before each endless round.
    rolled: [bool; MAX],
    /// Endless: start the next round as soon as the picker is back.
    again: bool,
    /// The seat that won the last finished match (`--last-winner`, 1-based in the flag).
    last_winner: Option<usize>,
    /// The Arcade ladder under way (kept across its fights).
    pub(crate) arcade: Option<arcade::Run>,
    /// What the menu opened the picker for (Arcade and Training: a flag on the fight's command line).
    pub(super) flow: crate::gamedata::Flow,
    /// A Soulcalibur (Dreamcast) Arcade champion's ending, playing.
    pub(crate) story: Option<story::Story>,
}

impl Menu {
    pub fn new(games: Vec<Roster>, stages: Vec<(String, String)>) -> Self {
        let seats = std::array::from_fn(|i| Seat { game: i % games.len().max(1), cpu: i == 1, ..Default::default() });
        Self { games, stages, seats, signal: kumite_net::online::DEFAULT_SIGNAL.into(), ..Default::default() }
    }
    fn fighter(&self, s: Seat) -> &Character {
        &self.games[s.game].fighters[s.fighter]
    }
    fn count(&self) -> usize {
        self.picker.count.max(2)
    }
    fn pick(&self, i: usize) -> &str {
        let seat = self.seats[i];
        &self.fighter(seat).choices[seat.costume]
    }
    fn ready(&self) -> bool {
        self.games.len() >= 2 && !self.stages.is_empty()
    }
    fn selected(&self, field: Field) -> usize {
        match field {
            Field::Game(i) => self.seats[i].game,
            Field::Fighter(i) => self.seats[i].fighter,
            Field::Costume(i) => self.seats[i].costume,
            Field::Arena => self.stage,
        }
    }
    fn choose(&mut self, field: Field, value: usize) {
        match field {
            Field::Game(i) => {
                if self.seats[1 - i].game == value {
                    self.swap();
                } else if self.seats[i].game != value {
                    self.seats[i] = Seat { game: value, cpu: self.seats[i].cpu, ..Seat::default() };
                }
            }
            Field::Fighter(i) => {
                self.seats[i].fighter = value;
                self.seats[i].costume = 0;
            }
            Field::Costume(i) => self.seats[i].costume = value,
            Field::Arena => self.stage = value,
        }
    }
    fn swap(&mut self) {
        let cpu = self.seats.map(|s| s.cpu);
        self.seats.swap(0, 1);
        for (s, control) in self.seats.iter_mut().zip(cpu) {
            s.cpu = control;
        }
    }
    fn args(&self, host: Option<bool>) -> Vec<String> {
        let [a, b] = [0, 1].map(|i| self.pick(i).to_owned());
        let mut args = vec!["openkumite".into(), "--mode".into(), "crossover".into(), "--player".into(), a, "--opponent".into(), b, "--stage".into(), self.stages[self.stage].1.clone()];
        if let Some(host) = host {
            args.extend(["--online".into(), self.room.clone(), "--signal".into(), self.signal.clone()]);
            if host {
                args.push("--host-room".into());
            }
            return args;
        }
        for i in 2..self.count() {
            args.extend([format!("--player{}", i + 1), self.pick(i).to_owned()]);
        }
        // (the match's own defaults, 2 rounds of 60 seconds, need no flags)
        let rounds = if self.rules.rounds == 0 { 1 } else { self.rules.rounds };
        if rounds != Rules::default().rounds {
            args.extend(["--rounds".into(), rounds.to_string()]);
        }
        if self.rules.seconds != Rules::default().seconds {
            args.extend(["--round-time".into(), self.rules.seconds.to_string()]);
        }
        if self.streak[..self.count()].iter().any(|&n| n > 0) {
            args.extend(["--streak".into(), self.streak[..self.count()].iter().map(u32::to_string).collect::<Vec<_>>().join(",")]);
        }
        for (key, lock) in [("--announcer-calls", self.rules.calls), ("--announcer-results", self.rules.results)] {
            if let Some(p) = lock {
                args.extend([key.into(), p.kind().into()]);
            }
        }
        if let Some(w) = self.last_winner.filter(|&w| w < self.count()) {
            args.extend(["--last-winner".into(), (w + 1).to_string()]);
        }
        args.extend(self.format().args().iter().map(|&a| a.to_owned()));
        if self.count() == 3 && self.format().squad() && self.picker.solo_left {
            args.extend(["--solo".into(), "1".into()]);
        }
        if let Some(flag) = self.flow.flag() {
            args.push(flag.into())
        }
        let ai: Vec<_> = self.seats[..self.count()].iter().enumerate().filter(|(_, s)| s.cpu).map(|(i, _)| (i + 1).to_string()).collect();
        if !ai.is_empty() {
            args.extend(["--ai".into(), ai.join(",")]);
        }
        args
    }
    /// A match ended (`Some(winner seat)`, `Some(None)` a draw) or was left (`None`). Count the streak;
    /// in endless mode roll the random seats again and queue the next round.
    pub(crate) fn finish(&mut self, result: Option<Option<usize>>) {
        let Some(winner) = result else {
            self.again = false;
            return;
        };
        self.last_winner = winner;
        for (i, n) in self.streak.iter_mut().enumerate() {
            *n = if Some(i) == winner { *n + 1 } else { 0 };
        }
        self.again = self.rules.rounds == 0 && self.show_picker();
        if self.again {
            for i in 0..self.count() {
                if self.rolled[i] {
                    self.reroll(i)
                }
            }
        }
    }
    fn entry(&mut self) -> Option<&mut String> {
        Some(if self.editing_server? { &mut self.signal } else { &mut self.room })
    }
    fn type_char(&mut self, c: char) {
        match self.editing_server {
            Some(false) if self.room.len() < kumite_net::lockstep::webrtc::MAX_ROOM && c.is_ascii_alphanumeric() => self.room.push(c.to_ascii_uppercase()),
            Some(true) if self.signal.len() < 256 && c.is_ascii_graphic() && !matches!(c, '?' | '#' | '@' | '\\') => self.signal.push(c),
            _ => {}
        }
    }
    pub(super) fn keyboard(&self) -> bool {
        self.editing_server.is_some()
    }
    pub(super) fn input(&self) -> Option<String> {
        if !self.online {
            return None;
        }
        let s = match self.editing_server {
            Some(true) => &self.signal,
            Some(false) => &self.room,
            None => return None,
        };
        let end = s.get(s.len().saturating_sub(39)..).unwrap_or_default();
        Some(format!("{end}_"))
    }
    pub(super) fn text_key(&mut self, key: &PhysicalKey, text: Option<&str>) -> bool {
        if !self.keyboard() {
            return false;
        }
        match key {
            PhysicalKey::Code(KeyCode::Backspace) => {
                if let Some(s) = self.entry() {
                    s.pop();
                }
            }
            _ => {
                let Some(s) = text.filter(|s| s.chars().any(|c| c.is_ascii_graphic())) else { return false };
                for c in s.chars() {
                    self.type_char(c);
                }
            }
        }
        true
    }
    /// An Arcade run waiting on the picker: after a loss, or cleared.
    pub(super) fn arcade_waiting(&self) -> Option<&arcade::Run> {
        self.arcade.as_ref().filter(|a| a.state != arcade::State::Fighting)
    }
    pub(super) fn prompt(&self) -> std::borrow::Cow<'static, str> {
        if let Some(a) = self.arcade_waiting() {
            return a.prompt().into();
        }
        if self.games.len() < 2 {
            "Convert fighters from two different games first.".into()
        } else if self.stages.is_empty() {
            "Convert a Tekken Tag, Tekken 4, VF4 or DOA2 arena first.".into()
        } else if let Some(server) = self.editing_server {
            if server {
                "Enter the Matchbox server URL. Use wss:// on HTTPS.".into()
            } else {
                "Enter a shared room code of up to 16 letters or digits.".into()
            }
        } else if self.online {
            "Choose identical fighters, outfits and arena on both devices. Each player controls one fighter.".into()
        } else if self.editing.is_some() {
            "Choose an entry. Selecting the other player's game swaps the fighters.".into()
        } else {
            "Choose fighters and an arena. Play locally or join an online room.".into()
        }
    }
    pub(super) fn rows(&self) -> Vec<Row> {
        let mut rows = Vec::new();
        let mut push = |text: String, act: Action, note: Option<String>| rows.push(Row { text, on: true, act: Act::Cross(act), right: note.map(|s| (s, GOLD)) });
        if let Some(a) = self.arcade_waiting() {
            if a.state == arcade::State::Lost {
                let stage = a.stage().map(|s| s.name.to_uppercase());
                push("CONTINUE".into(), Action::Continue, stage);
            }
            push(if a.state == arcade::State::Lost { "GIVE UP" } else { "DONE" }.into(), Action::GiveUp, None);
            return rows;
        }
        if let Some(server) = self.editing_server {
            for c in KEYS.chars() {
                push(if server { c } else { c.to_ascii_uppercase() }.to_string(), Action::Key(c), None);
            }
            push("DELETE".into(), Action::Delete, None);
            push("CLEAR".into(), Action::Clear, None);
            rows.push(Row { text: "DONE".into(), on: true, act: Act::Back, right: None });
            if !server {
                for r in &mut rows {
                    if let Act::Cross(Action::Key(c)) = r.act {
                        r.on = c.is_ascii_alphanumeric();
                    }
                }
            }
            return rows;
        } else if self.online {
            push("ROOM CODE".into(), Action::EditRoom(false), Some(if self.room.is_empty() { "ENTER CODE".into() } else { self.room.clone() }));
            let signal = if self.signal.len() > 28 { format!("{}...", self.signal.get(..25).unwrap_or_default()) } else { self.signal.clone() };
            push("SERVER".into(), Action::EditRoom(true), Some(signal));
            let ready = kumite_net::lockstep::webrtc::Room::new(&self.signal, &self.room).is_ok();
            for (host, text) in [(true, "HOST AS P1"), (false, "JOIN AS P2")] {
                rows.push(Row { text: text.into(), on: ready, act: Act::Cross(Action::Connect(host)), right: None });
            }
        } else if let Some(field) = self.editing {
            let count = match field {
                Field::Game(_) => self.games.len(),
                Field::Fighter(i) => self.games[self.seats[i].game].fighters.len(),
                Field::Costume(i) => self.fighter(self.seats[i]).choices.len(),
                Field::Arena => self.stages.len(),
            };
            for n in self.start..(self.start + PER_PAGE).min(count) {
                let label = match field {
                    Field::Game(_) => self.games[n].game.part().name().to_uppercase(),
                    Field::Fighter(i) => self.games[self.seats[i].game].fighters[n].label.to_uppercase(),
                    Field::Costume(_) => format!("COSTUME {}", n + 1),
                    Field::Arena => self.stages[n].0.to_uppercase(),
                };
                push(label, Action::Pick(n), (self.selected(field) == n).then(|| "SELECTED".into()));
            }
            if count > PER_PAGE {
                let pages = count.div_ceil(PER_PAGE);
                let page = self.start / PER_PAGE;
                push("NEXT PAGE".into(), Action::Next((page + 1) % pages), Some(format!("{} / {}", page + 1, pages)));
                push("PREVIOUS PAGE".into(), Action::Next((page + pages - 1) % pages), None);
            }
        } else if self.ready() {
            for (i, s) in self.seats[..2].iter().copied().enumerate() {
                let key = format!("P{}", i + 1);
                push(format!("{key} GAME"), Action::Edit(Field::Game(i)), Some(self.games[s.game].game.part().name().into()));
                push(format!("{key} FIGHTER"), Action::Edit(Field::Fighter(i)), Some(self.fighter(s).label.to_uppercase()));
                if self.fighter(s).choices.len() > 1 {
                    push(format!("{key} COSTUME"), Action::Edit(Field::Costume(i)), Some((s.costume + 1).to_string()));
                }
                push(format!("{key} CONTROL"), Action::Control(i), Some(if s.cpu { "CPU" } else { "PLAYER" }.into()));
            }
            push("ARENA".into(), Action::Edit(Field::Arena), Some(self.stages[self.stage].0.clone()));
            push("SWAP FIGHTERS".into(), Action::Swap, None);
            push("FIGHT".into(), Action::Start, None);
            push("ONLINE".into(), Action::Online, None);
        }
        rows.push(Row { text: "BACK".into(), on: true, act: Act::Back, right: None });
        rows
    }
}
impl Screen {
    pub(crate) fn suspend_cross(&mut self, inactive: bool) {
        self.cross.picker.fx.suspend(inactive);
    }
    /// Keep a successful launch's choices across the renderer handoff.
    /// No live window, input state or game data jobs belong to this menu.
    pub(crate) fn take_cross(&mut self) -> Menu {
        self.cross.picker.clear_session();
        self.cross.online = false;
        if self.cross.show_picker() {
            self.cross.picker.phase = Phase::Fighters;
            self.cross.picker.ready.fill(false);
        }
        std::mem::take(&mut self.cross)
    }
    pub(crate) fn open_cross(&mut self, menu: Menu, status: &Status) {
        self.cross = menu;
        // (as the menu's side select or mode set it up: the players, 2 vs 2, the CPU's seats; back from a fight, as
        // it was)
        self.sides.flow = match self.sides.setup {
            Some(_) => self.sides.flow,
            None => self.cross.flow,
        };
        self.cross.flow = self.sides.flow;
        if let Some(setup) = self.sides.setup.take() {
            self.cross.picker.count = setup.count;
            // (two a side: a tag battle, as the side select's boxes show; the picker's format button still cycles)
            self.cross.picker.format = if setup.teams { picks::Format::Tag } else { picks::Format::Free };
            for (seat, cpu) in self.cross.seats.iter_mut().zip(setup.cpu) {
                seat.cpu = cpu;
            }
            // (the pads already there: no seat turns human by itself as the picker first sees them)
            if let Some(pads) = &self.gamepads {
                self.cross.picker.pads = pads.held().map(|h| h.is_some());
            }
        }
        self.go(Page::Cross, None, status);
    }
    /// A Cross-fight ended (`winner`: the side that won the match; `challenged`: player two had jumped in): an Arcade run's next fight, if it goes on.
    pub(crate) fn arcade_after(&mut self, winner: Option<usize>, challenged: bool) -> Option<Vec<String>> {
        self.cross.arcade.as_mut()?.after(winner, challenged)
    }
    /// An Arcade run just cleared: its champion's ending (the game, its command line), once.
    /// A Soulcalibur (Dreamcast) champion's ending plays here instead (once the picker shows).
    pub(crate) fn arcade_ending(&mut self) -> Option<(kumite_catalog::Game, Vec<String>)> {
        match self.cross.arcade.as_mut()?.ending()? {
            arcade::Finale::Game(game, args) => Some((game, args)),
            arcade::Finale::Soulcalibur(group) => {
                let dir = self.cross.picker.root.as_ref()?.join("packs").join(Part::Sc1.kind());
                self.cross.story = story::Story::load(&dir, group);
                None
            }
        }
    }
    /// Out of the picker: back to the menu's row it came from (Versus: its side select).
    fn leave_cross(&mut self, status: &Status) {
        match self.sides.flow {
            crate::gamedata::Flow::Versus => self.go(Page::Sides, None, status),
            flow => self.go(Page::Home, Some(flow.act()), status),
        }
    }
    pub(super) fn back_cross(&mut self, status: &Status) {
        if self.cross.arcade_waiting().is_some() {
            self.cross.arcade = None;
            self.go(Page::Cross, None, status);
        } else if let Some(server) = self.cross.editing_server.take() {
            self.go(Page::Cross, Some(Act::Cross(Action::EditRoom(server))), status);
        } else if self.cross.online {
            self.cross.online = false;
            self.go(Page::Cross, Some(Act::Cross(Action::Online)), status);
        } else if self.cross.picker.list && self.cross.editing.is_none() {
            self.cross.picker.list = false;
            self.go(Page::Cross, None, status);
        } else if let Some(f) = self.cross.editing.take() {
            self.go(Page::Cross, Some(Act::Cross(Action::Edit(f))), status);
        } else {
            self.leave_cross(status);
        }
    }
    pub(super) fn select_cross(&mut self, a: Action, status: &Status) {
        match a {
            Action::Leave => self.leave_cross(status),
            Action::Edit(f) => {
                self.cross.editing = Some(f);
                let n = self.cross.selected(f);
                self.cross.start = n / PER_PAGE * PER_PAGE;
                self.go(Page::Cross, Some(Act::Cross(Action::Pick(n))), status);
            }
            Action::Pick(n) => {
                if let Some(f) = self.cross.editing {
                    self.cross.choose(f, n);
                    self.back_cross(status);
                }
            }
            Action::Next(n) => {
                self.cross.start = n * PER_PAGE;
                self.go(Page::Cross, None, status);
            }
            Action::Control(i) => self.cross.seats[i].cpu ^= true,
            Action::Swap => {
                self.cross.swap();
                self.go(Page::Cross, Some(Act::Cross(a)), status);
            }
            Action::Online => {
                self.cross.online = true;
                self.go(Page::Cross, None, status);
            }
            Action::EditRoom(server) => {
                self.cross.editing_server = Some(server);
                self.go(Page::Cross, None, status);
            }
            Action::Key(c) => self.cross.type_char(c),
            Action::Delete => {
                if let Some(s) = self.cross.entry() {
                    s.pop();
                }
            }
            Action::Clear => {
                if let Some(s) = self.cross.entry() {
                    s.clear();
                }
            }
            // (ONLINE from the menu: the lineup chosen, on to the room)
            Action::Start if self.cross.flow == crate::gamedata::Flow::Online && !self.cross.online => {
                self.cross.online = true;
                self.go(Page::Cross, None, status);
            }
            Action::Start | Action::Connect(_) => {
                let host = if let Action::Connect(host) = a { Some(host) } else { None };
                if self.cross.ready() {
                    let mut args = self.cross.args(host);
                    self.cross.arcade = None;
                    if host.is_none() {
                        let m = &self.cross;
                        let seed = picks::getrandom_seed() as u32;
                        if let Some(run) = arcade::begin(m.picker.root.as_deref(), &m.games, &m.stages, &args, seed) {
                            args = run.args().unwrap_or(args);
                            self.cross.arcade = Some(run);
                        }
                    }
                    self.commands.push(Command::PlayCross(args));
                }
            }
            Action::Continue => {
                if let Some(args) = self.cross.arcade.as_mut().and_then(arcade::Run::resume) {
                    self.commands.push(Command::PlayCross(args));
                }
            }
            Action::GiveUp => {
                self.cross.arcade = None;
                self.go(Page::Cross, None, status);
            }
        }
    }
}

pub(crate) fn color(i: usize) -> Color32 {
    let [r, g, b] = [[100, 203, 255], [255, 115, 89], [97, 231, 176], [198, 153, 255]][i];
    Color32::from_rgb(r, g, b)
}

impl Screen {
    pub(crate) fn render(&mut self, r: &mut kumite_render::Renderer, ui: &mut dyn kumite_render::Overlay, commands: &[Command]) -> anyhow::Result<()> {
        // Hand the renderer straight to the fight. The highlight may have
        // just settled, so avoid loading the same arena twice on this frame.
        if commands.iter().any(|c| matches!(c, Command::PlayCross(_))) {
            self.cross.picker.art.preview = None;
            self.cross.picker.art.showcase = None;
            return Ok(());
        }
        if self.visual_cross()
            && self.cross.picker.phase != Phase::Fighters
            && let Some(root) = self.cross.picker.root.as_deref()
        {
            let id = &self.cross.stages[self.cross.stage].1;
            return crate::crossover::Preview::show(&mut self.cross.picker.art.preview, r, ui, root, id, self.cross.picker.fx.still);
        }
        self.cross.picker.art.preview = None;
        let m = &mut self.cross;
        if self.page == Page::Cross
            && m.show_picker()
            && m.picker.phase == Phase::Fighters
            && m.picker.settings.is_none()
            && let (Some(root), Some(boxes)) = (m.picker.root.clone(), m.picker.boxes.filter(|_| m.count() == 2))
        {
            let keys = [m.pick(0).to_owned(), m.pick(1).to_owned()];
            let locked = [m.picker.ready[0], m.picker.ready[1]];
            let art = &mut m.picker.art;
            return crate::crossover::Showcase::show(&mut art.showcase, &mut art.failed, r, ui, &root, keys.each_ref().map(String::as_str), locked, &boxes, m.picker.fx.still);
        }
        let cam = kumite_render::Camera::new(glam::Vec3::Z, glam::Vec3::ZERO, 1.);
        r.render_with(&cam, &[], &[], &[], None, &[], Some(ui))?;
        Ok(())
    }
}
