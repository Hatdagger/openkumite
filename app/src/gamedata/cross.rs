//! Same row navigation, pointer hit testing and gamepad as the Game data screen.
//! A page of ten entries keeps large rosters reachable on small windows.
use super::*;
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
    Open,
    Edit(Field),
    Pick(usize),
    Next(usize),
    Control(usize),
    Swap,
    Start,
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
#[derive(Default)]
pub(crate) struct Menu {
    pub games: Vec<Roster>,
    pub stages: Vec<(String, String)>,
    seats: [Seat; 2],
    stage: usize,
    editing: Option<Field>,
    start: usize,
}

impl Menu {
    pub fn new(games: Vec<Roster>, stages: Vec<(String, String)>) -> Self {
        let seats = [Seat::default(), Seat { game: 1, cpu: true, ..Default::default() }];
        Self { games, stages, seats, ..Default::default() }
    }
    fn fighter(&self, s: Seat) -> &Character {
        &self.games[s.game].fighters[s.fighter]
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
    fn args(&self) -> Vec<String> {
        let [a, b] = self.seats.map(|s| self.fighter(s).choices[s.costume].clone());
        let mut args = vec!["openkumite".into(), "--mode".into(), "crossover".into(), "--player".into(), a, "--opponent".into(), b, "--stage".into(), self.stages[self.stage].1.clone()];
        let ai: Vec<_> = self.seats.iter().enumerate().filter(|(_, s)| s.cpu).map(|(i, _)| (i + 1).to_string()).collect();
        if !ai.is_empty() {
            args.extend(["--ai".into(), ai.join(",")]);
        }
        args
    }
    pub(super) fn prompt(&self) -> &'static str {
        if self.games.len() < 2 {
            "Convert fighters from two different games first."
        } else if self.stages.is_empty() {
            "Convert a Tekken Tag, Tekken 4, VF4 or DOA2 arena first."
        } else if self.editing.is_some() {
            "Choose an entry. Selecting the other player's game swaps the fighters."
        } else {
            "P1 uses WASD and U I O P. P2 uses the arrows and J K L H. Escape returns to Game data."
        }
    }
    pub(super) fn rows(&self) -> Vec<Row> {
        let mut rows = Vec::new();
        let mut push = |text: String, act: Action, note: Option<String>| rows.push(Row { text, on: true, act: Act::Cross(act), right: note.map(|s| (s, GOLD)) });
        if let Some(field) = self.editing {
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
            for (i, s) in self.seats.iter().copied().enumerate() {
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
        }
        rows.push(Row { text: "BACK".into(), on: true, act: Act::Back, right: None });
        rows
    }
}
impl Screen {
    /// Keep a successful launch's choices across the renderer handoff.
    /// No live window, input state or game data jobs belong to this menu.
    pub(crate) fn take_cross(&mut self) -> Menu {
        std::mem::take(&mut self.cross)
    }
    pub(crate) fn open_cross(&mut self, menu: Menu, status: &Status) {
        self.cross = menu;
        self.go(Page::Cross, None, status);
    }
    pub(super) fn back_cross(&mut self, status: &Status) {
        if let Some(f) = self.cross.editing.take() {
            self.go(Page::Cross, Some(Act::Cross(Action::Edit(f))), status);
        } else {
            self.go(Page::Home, Some(Act::Cross(Action::Open)), status);
        }
    }
    pub(super) fn select_cross(&mut self, a: Action, status: &Status) {
        match a {
            Action::Open => self.commands.push(Command::Cross),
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
            Action::Start => {
                if self.cross.ready() {
                    self.commands.push(Command::PlayCross(self.cross.args()));
                }
            }
        }
    }
}
