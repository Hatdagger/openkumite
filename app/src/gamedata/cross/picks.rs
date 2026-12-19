//! Input is dispatched once per frame. Resolve all confirmations against the
//! same set of reservations, independent of device enumeration and event order.
use super::*;
pub(super) use kumite_catalog::MAX_PLAYERS as MAX;
use std::collections::HashMap;
#[derive(Default, Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Phase {
    #[default]
    Fighters,
    Arena,
}
/// How three or four players fight: everyone for themselves, two pairs at once (four only), or two sides taking
/// turns, P1 and P3 against P2 and P4 (with three, one side fights alone). Tag battles go by Tekken Tag's rule (a
/// knockout of either member loses the round) or Dead or Alive's (the partner comes in and the round goes on).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(super) enum Format {
    #[default]
    Free,
    Teams,
    Tag,
    Relay,
    Team,
}
impl Format {
    pub fn label(self) -> &'static str {
        match self {
            Self::Free => "FREE FOR ALL",
            Self::Teams => "2 VS 2",
            Self::Tag => "TAG · TEKKEN RULE",
            Self::Relay => "TAG · DOA RULE",
            Self::Team => "TEAM BATTLE",
        }
    }
    /// The next format a count of players can use.
    fn next(self, count: usize) -> Self {
        let next = match self {
            Self::Free => Self::Teams,
            Self::Teams => Self::Tag,
            Self::Tag => Self::Relay,
            Self::Relay => Self::Team,
            Self::Team => Self::Free,
        };
        if next.fits(count) {
            next
        } else {
            next.next(count)
        }
    }
    /// Two pairs at once need four players; the turn-taking formats three or four.
    pub fn fits(self, count: usize) -> bool {
        match self {
            Self::Free => true,
            Self::Teams => count == MAX,
            _ => count >= 3,
        }
    }
    /// The sides are pairs.
    pub fn paired(self) -> bool {
        self != Self::Free
    }
    /// One fighter of each side at a time.
    pub fn squad(self) -> bool {
        matches!(self, Self::Tag | Self::Relay | Self::Team)
    }
    /// The launch flags.
    pub fn args(self) -> &'static [&'static str] {
        match self {
            Self::Free => &[],
            Self::Teams => &["--teams"],
            Self::Tag => &["--tag"],
            Self::Relay => &["--tag", "--tag-rule", "doa"],
            Self::Team => &["--team-battle"],
        }
    }
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Op {
    Move(isize, isize),
    Game(isize),
    Games,
    Title(usize),
    Pick(usize),
    Page(isize),
    Outfit(isize),
    Random,
    Confirm,
    Back,
    Count(usize),
    Cpu,
    Teams,
    /// Three players' tag or team battle: P3 partners P1 or P2.
    Partner,
    Swap,
    Settings,
    Join,
    Online,
    List,
    Exit,
    Filter(usize),
    Setup(usize),
    Toggle(feedback::Toggle),
    /// Match options: cycle rounds to win, cycle the round time.
    Rounds,
    Time,
    /// The announcer locks for the round calls and the results.
    Calls,
    Results,
}
struct Press {
    start: Pos2,
    tap: Option<(usize, Op)>,
    swipe: Option<usize>,
    moved: bool,
}
#[derive(Default)]
pub(super) struct Picker {
    pub root: Option<PathBuf>,
    pub count: usize,
    pub phase: Phase,
    pub ready: [bool; MAX],
    pub pads: [bool; MAX],
    pub format: Format,
    /// Three players' tag or team battle: P3 partners P2 and P1 fights alone.
    pub solo_left: bool,
    pub list: bool,
    pub titles: [Option<usize>; MAX],
    pub settings: Option<usize>,
    pub filter: usize,
    pub cells: Vec<(Rect, usize, Op)>,
    pub inputs: Vec<(usize, Op)>,
    pub message: Option<(String, Instant)>,
    pub art: art::Art,
    pub fx: feedback::Feedback,
    pub lanes: Vec<(Rect, usize)>,
    /// Where the two portrait boxes are (2P), for the fighters drawn behind them.
    pub boxes: Option<crate::crossover::Boxes>,
    pressed: HashMap<Option<u64>, Press>,
    repeat: [Option<(Op, Instant)>; MAX],
    history: [HashMap<usize, usize>; MAX],
    seed: usize,
}
impl Picker {
    pub fn clear_session(&mut self) {
        self.fx.stop();
        self.art = Default::default();
        self.cells.clear();
        self.lanes.clear();
        self.inputs.clear();
        self.pressed.clear();
        self.repeat.fill(None);
        self.pads.fill(false);
        self.message = None;
        self.settings = None;
    }
    fn notify(&mut self, msg: impl Into<String>) {
        self.message = Some((msg.into(), Instant::now()))
    }
    fn random(&mut self, n: usize) -> usize {
        self.seed = self.seed.wrapping_mul(1664525).wrapping_add(1013904223);
        (self.seed >> 8) % n
    }
}
fn shift(n: usize, d: isize, len: usize) -> usize {
    (n as isize + d).rem_euclid(len as isize) as usize
}
fn page(n: usize, d: isize, len: usize, per: usize) -> usize {
    (shift(n / per, d, len.div_ceil(per)) * per + n % per).min(len - 1)
}

impl Menu {
    pub(crate) fn with_art(mut self, root: &std::path::Path) -> Self {
        self.picker.root = Some(root.to_owned());
        self.seats[1].cpu = false;
        self.picker.seed = getrandom_seed();
        for (i, (game, name)) in [(Game::T4, "Yoshimitsu"), (Game::Br3, "Bakuryu"), (Game::Ttt, "Xiaoyu"), (Game::Vf4, "Akira")].iter().enumerate() {
            if let Some(g) = self.games.iter().position(|r| r.game == *game) {
                let fighter = self.games[g].fighters.iter().position(|f| f.label.to_lowercase().contains(&name.to_lowercase())).unwrap_or(0);
                self.seats[i] = Seat { game: g, fighter, ..Default::default() };
            }
        }
        if self.games.len() >= 2 && self.seats[0].game == self.seats[1].game {
            self.seats[1] = Seat { game: (self.seats[0].game + 1) % self.games.len(), ..Default::default() }
        }
        self
    }
    pub(super) fn show_picker(&self) -> bool {
        self.story.is_some() || (self.ready() && self.picker.root.is_some() && !self.picker.list && !self.online && self.arcade_waiting().is_none())
    }
    pub(in crate::gamedata) fn pointer_event(&mut self, event: &WindowEvent, scale: f32, mouse: Option<Pos2>) -> bool {
        let (id, p, action) = match event {
            WindowEvent::MouseInput { button: MouseButton::Left, state, .. } => (None, mouse, if *state == ElementState::Pressed { TouchPhase::Started } else { TouchPhase::Ended }),
            WindowEvent::Touch(t) => (Some(t.id), Some(pos2(t.location.x as f32, t.location.y as f32) * scale), t.phase),
            _ => return false,
        };
        self.gesture(id, p, action);
        true
    }
    fn gesture(&mut self, id: Option<u64>, p: Option<Pos2>, action: TouchPhase) {
        const DEAD_ZONE: f32 = 24.;
        let Some(at) = p else {
            self.picker.pressed.remove(&id);
            return;
        };
        let hit = self.picker.cells.iter().rev().find(|(r, _, _)| r.contains(at)).map(|&(_, i, op)| (i, op));
        match action {
            TouchPhase::Started => {
                let swipe = self.picker.lanes.iter().find(|(r, _)| r.contains(at)).map(|&(_, i)| i);
                self.picker.pressed.insert(id, Press { start: at, tap: hit, swipe, moved: false });
            }
            TouchPhase::Moved => {
                if let Some(press) = self.picker.pressed.get_mut(&id) {
                    press.moved |= press.start.distance(at) >= DEAD_ZONE;
                }
            }
            TouchPhase::Ended => {
                let Some(press) = self.picker.pressed.remove(&id) else { return };
                let delta = press.start - at;
                if delta.length() >= DEAD_ZONE {
                    // Keep the finger's original seat even across panel boundaries.
                    if let Some(i) = press.swipe {
                        let op = if delta.x.abs() >= delta.y.abs() { Op::Move(delta.x.signum() as isize, 0) } else { Op::Move(0, delta.y.signum() as isize) };
                        self.picker.inputs.push((i, op));
                    }
                } else if !press.moved
                    && press.tap == hit
                    && let Some(h) = hit
                {
                    self.picker.inputs.push(h)
                }
            }
            TouchPhase::Cancelled => {
                self.picker.pressed.remove(&id);
            }
        }
    }
    pub(in crate::gamedata) fn key_press(&mut self, key: &PhysicalKey, repeat: bool) -> bool {
        use KeyCode::*;
        use Op::*;
        let PhysicalKey::Code(code) = key else { return false };
        let keys = [
            [KeyW, KeyS, KeyA, KeyD, KeyQ, KeyE, KeyF, KeyG, KeyX, KeyR, KeyT, KeyZ, KeyC, Digit1],
            [ArrowUp, ArrowDown, ArrowLeft, ArrowRight, BracketLeft, BracketRight, Enter, Backspace, Slash, Period, Quote, PageUp, PageDown, Digit2],
            [KeyI, KeyK, KeyJ, KeyL, KeyU, KeyO, KeyN, KeyM, KeyH, KeyY, KeyP, KeyB, KeyV, Digit3],
            [Numpad8, Numpad5, Numpad4, Numpad6, Numpad7, Numpad9, Numpad0, NumpadDecimal, Numpad1, Numpad3, Numpad2, NumpadSubtract, NumpadAdd, Digit4],
        ];
        let ops = [Move(0, -1), Move(0, 1), Move(-1, 0), Move(1, 0), Game(-1), Game(1), Confirm, Back, Outfit(1), Random, Games, Page(-1), Page(1), Cpu];
        let item = match code {
            Escape | BrowserBack => (0, Exit),
            Space => (0, Confirm),
            F1 | F2 | Tab => (0, Settings),
            NumpadEnter => (3, Confirm),
            _ => {
                let Some(it) = keys.iter().enumerate().find_map(|(i, r)| r.iter().position(|v| v == code).map(|k| (i, ops[k]))) else { return false };
                it
            }
        };
        if !repeat || matches!(item.1, Move(..)) {
            self.picker.inputs.push(item)
        }
        true
    }
    fn poll(&mut self, pads: &mut crate::gamepad::Gamepads, controls: &Controls) {
        use Op::*;
        let pressed = pads.poll(controls);
        let current = pads.held();
        let values = pads.frame_pads(controls);
        let direction = |x, y| Move(x, y);
        for (i, buttons) in current.iter().enumerate() {
            if self.picker.pads[i] && buttons.is_none() && i < self.count() && self.picker.phase == Phase::Fighters {
                self.picker.ready[i] = false;
                self.picker.titles[i] = None;
                self.picker.notify(format!("P{} disconnected. Reconnect or use the keyboard.", i + 1))
            }
            if !self.picker.pads[i] && buttons.is_some() && self.picker.phase == Phase::Fighters && !self.picker.ready[i] {
                self.seats[i].cpu = false
            }
            self.picker.pads[i] = buttons.is_some();
            let pad = values[i].unwrap_or_default();
            let d = if pad.left != pad.right {
                Some(direction(if pad.left { -1 } else { 1 }, 0))
            } else if pad.up != pad.down {
                Some(direction(0, if pad.up { -1 } else { 1 }))
            } else {
                None
            };
            let Some(dir) = d else {
                self.picker.repeat[i] = None;
                continue;
            };
            let now = Instant::now();
            let old = self.picker.repeat[i].filter(|(a, _)| *a == dir);
            if old.is_none_or(|(_, deadline)| now >= deadline) {
                self.picker.inputs.push((i, dir));
                self.picker.repeat[i] = Some((dir, now + std::time::Duration::from_millis(if old.is_some() { 110 } else { 310 })));
            }
        }
        for (i, button, _) in pressed {
            let op = match button {
                PadButton::South => Confirm,
                PadButton::East => Back,
                PadButton::West => Outfit(1),
                PadButton::North => Random,
                PadButton::L1 => Game(-1),
                PadButton::R1 => Game(1),
                PadButton::L2 => Page(-1),
                PadButton::R2 => Page(1),
                PadButton::L3 => Games,
                PadButton::R3 => {
                    if i != 0 {
                        continue;
                    }
                    if let Some(j) = (1..self.count()).find(|&j| !self.picker.pads[j] && !self.seats[j].cpu).or_else(|| (1..self.count()).rev().find(|&j| self.seats[j].cpu)) {
                        self.picker.inputs.push((j, Cpu))
                    }
                    continue;
                }
                PadButton::Start => {
                    if i >= self.count() {
                        Join
                    } else {
                        Settings
                    }
                }
                PadButton::Home | PadButton::Select => Exit,
                _ => continue,
            };
            self.picker.inputs.push((i, op))
        }
    }
    fn set_count(&mut self, n: usize) {
        if !(2..=MAX).contains(&n) || self.picker.phase != Phase::Fighters {
            return;
        }
        let old = self.count();
        self.picker.count = n;
        for i in n.min(old)..MAX {
            self.picker.ready[i] = false;
            self.picker.titles[i] = None
        }
        if n < old && self.picker.ready[..n].iter().all(|b| *b) {
            self.picker.ready.fill(false)
        }
        if n == 2 && self.seats[0].game == self.seats[1].game {
            self.picker.ready.fill(false)
        }
    }
    pub(super) fn taken(&self, i: usize, g: usize) -> bool {
        self.count() == 2 && self.picker.ready[1 - i] && self.seats[1 - i].game == g
    }
    fn change_game(&mut self, i: usize, g: usize) {
        if self.taken(i, g) {
            self.picker.notify("Game already reserved. Choose another game.");
            return;
        }
        self.picker.titles[i] = None;
        let s = &mut self.seats[i];
        if s.game == g {
            return;
        }
        self.picker.history[i].insert(s.game, s.fighter);
        s.game = g;
        s.fighter = self.picker.history[i].get(&g).copied().unwrap_or(0);
        s.costume = 0;
    }
    fn browse(&mut self, i: usize, op: Op, cols: usize, per: usize) {
        use Op::*;
        if matches!(op, Back) {
            if self.picker.titles[i].take().is_none() {
                self.picker.ready[i] = false
            }
            return;
        }
        if self.picker.ready[i] {
            return;
        }
        if let Some(g) = self.picker.titles[i] {
            match op {
                Move(x, y) => self.picker.titles[i] = Some(shift(g, x + y * cols as isize, self.games.len())),
                Game(d) | Page(d) => self.picker.titles[i] = Some(shift(g, d, self.games.len())),
                Confirm => self.change_game(i, g),
                Title(k) => self.change_game(i, k),
                Games => self.picker.titles[i] = None,
                _ => {}
            }
            return;
        }
        if matches!(op, Move(..) | Page(_) | Pick(_) | Game(_) | Title(_)) {
            self.rolled[i] = false
        }
        let s = self.seats[i];
        let len = self.games[s.game].fighters.len();
        // A single-column name list: left and right switch games, like LB / RB.
        let op = match op {
            Move(x, 0) if cols == 1 => Game(x),
            op => op,
        };
        let at = match op {
            Move(x, y) => shift(s.fighter, x + y * cols as isize, len),
            Page(d) => page(s.fighter, d, len, per),
            Pick(k) if k < len => k,
            Game(d) => {
                let mut g = shift(s.game, d, self.games.len());
                if self.taken(i, g) {
                    g = shift(g, d, self.games.len())
                }
                self.change_game(i, g);
                return;
            }
            Random => {
                self.rolled[i] = true;
                let mut g = self.picker.random(self.games.len());
                if self.taken(i, g) {
                    g = shift(g, 1, self.games.len())
                }
                self.change_game(i, g);
                self.picker.random(self.games[g].fighters.len())
            }
            Games => {
                self.picker.titles[i] = Some(s.game);
                return;
            }
            Outfit(d) => {
                self.seats[i].costume = shift(s.costume, d, self.fighter(s).choices.len());
                return;
            }
            Cpu => {
                self.seats[i].cpu ^= true;
                return;
            }
            _ => return,
        };
        if at != self.seats[i].fighter {
            self.seats[i].fighter = at;
            self.seats[i].costume = 0
        }
    }
    /// A random fighter for seat `i`; two players keep two different games.
    pub(super) fn reroll(&mut self, i: usize) {
        for _ in 0..16 {
            let g = self.picker.random(self.games.len());
            if self.count() == 2 && self.seats[1 - i].game == g && self.games.len() > 1 {
                continue;
            }
            let fighter = self.picker.random(self.games[g].fighters.len());
            self.seats[i] = Seat { game: g, fighter, costume: 0, cpu: self.seats[i].cpu };
            return;
        }
    }
    fn lock(&mut self, requests: [bool; MAX]) {
        let n = self.count();
        let mut next = self.picker.ready;
        for (i, &request) in requests.iter().enumerate().take(n) {
            if !request {
                continue;
            }
            let conflict = (0..n).any(|j| i != j && (self.picker.ready[j] || requests[j]) && if n == 2 { self.seats[i].game == self.seats[j].game } else { self.pick(i) == self.pick(j) });
            if conflict {
                self.picker.notify(if n == 2 { "Pick fighters from different games." } else { "Outfit taken. Use X to change outfit or pick another fighter." })
            } else {
                next[i] = true
            }
        }
        if next[..n].iter().all(|b| *b) {
            if self.seats[..n].iter().all(|s| s.game == self.seats[0].game) {
                self.picker.notify("Cross-fight needs two different games. Use LB / RB to switch.");
                return;
            }
            self.picker.phase = Phase::Arena;
        }
        self.picker.ready = next;
    }
    pub(super) fn filtered(&self) -> Vec<usize> {
        let k = ARENA_TABS[self.picker.filter].1;
        (0..self.stages.len()).filter(|&i| self.stages[i].1.starts_with(k)).collect()
    }
    fn arena(&mut self, op: Op, cols: usize) {
        let ids = self.filtered();
        let at = ids.iter().position(|&id| id == self.stage).unwrap_or(0);
        if ids.is_empty() {
            self.picker.filter = 0;
            return;
        }
        self.stage = match op {
            Op::Move(x, y) => ids[shift(at, x + y * cols as isize, ids.len())],
            Op::Page(d) => ids[page(at, d, ids.len(), cols * 2)],
            Op::Random => ids[self.picker.random(ids.len())],
            Op::Pick(k) if k < self.stages.len() => k,
            Op::Game(_) | Op::Filter(_) => {
                let d = match op {
                    Op::Game(d) => d,
                    _ => 1,
                };
                self.picker.filter = if let Op::Filter(k) = op { k } else { shift(self.picker.filter, d, ARENA_TABS.len()) };
                while self.filtered().is_empty() {
                    self.picker.filter = shift(self.picker.filter, d, ARENA_TABS.len())
                }
                let list = self.filtered();
                if list.contains(&self.stage) {
                    self.stage
                } else {
                    list[0]
                }
            }
            _ => self.stage,
        }
    }
    /// The format the current count of players plays.
    pub(super) fn format(&self) -> Format {
        let f = self.picker.format;
        if f.fits(self.count()) {
            f
        } else {
            Format::Free
        }
    }
    /// A seat's side in a paired format (0: P1's, 1: P2's).
    pub(super) fn team_of(&self, seat: usize) -> Option<usize> {
        let f = self.format();
        if !f.paired() || self.count() < 3 {
            None
        } else if seat == 2 && self.count() == 3 && self.picker.solo_left {
            Some(1)
        } else {
            Some(seat % 2)
        }
    }
    pub(super) fn options(&self) -> Vec<(String, Op)> {
        let mut rows = vec![("RESUME".into(), Op::Settings)];
        if self.picker.phase == Phase::Fighters {
            for n in 2..=MAX {
                rows.push((format!("{n} PLAYERS"), Op::Count(n)))
            }
            if self.count() >= 3 {
                rows.push((self.format().label().into(), Op::Teams))
            }
            if self.count() == 3 && self.format().squad() {
                rows.push((if self.picker.solo_left { "P3 PARTNERS P2" } else { "P3 PARTNERS P1" }.into(), Op::Partner))
            }
            if self.count() == 2 {
                rows.push(("TEXT MENU".into(), Op::List))
            }
        }
        if self.picker.phase == Phase::Arena && self.count() == 2 {
            rows.push(("ONLINE".into(), Op::Online))
        }
        if self.picker.phase == Phase::Fighters {
            let rounds = if self.rules.rounds == 0 { "ENDLESS".into() } else { self.rules.rounds.to_string() };
            rows.push((format!("ROUNDS TO WIN    {rounds}"), Op::Rounds));
            let time = if self.rules.seconds == 0 { "NO LIMIT".into() } else { format!("{} SEC", self.rules.seconds) };
            rows.push((format!("ROUND TIME    {time}"), Op::Time));
            rows.push((format!("ROUND CALLS    {}", announcer_label(self.rules.calls)), Op::Calls));
            rows.push((format!("RESULT CALLS    {}", announcer_label(self.rules.results)), Op::Results));
        }
        rows.extend(self.picker.fx.settings());
        rows.push(("GAME DATA".into(), Op::Exit));
        rows
    }
    fn back(&mut self) {
        self.picker.phase = Phase::Fighters;
        self.picker.ready.fill(false);
        self.picker.titles.fill(None);
    }
    pub(super) fn dispatch(&mut self, cols: usize, per: [usize; MAX], stage_cols: usize) -> Option<Action> {
        use Op::*;
        let mut inputs = std::mem::take(&mut self.picker.inputs);
        if inputs.is_empty() {
            return None;
        }
        self.picker.message = None;
        if let Some(k) = self.picker.settings {
            let opts = self.options();
            let mut op = inputs.first()?.1;
            match op {
                Move(x, y) => {
                    self.picker.settings = Some(shift(k, x + y, opts.len()));
                    return None;
                }
                Setup(v) => op = opts.get(v)?.1,
                Confirm => op = opts.get(k)?.1,
                Back | Exit | Settings => {
                    self.picker.settings = None;
                    return None;
                }
                _ => return None,
            }
            match op {
                Toggle(t) => {
                    self.picker.fx.toggle(t, self.picker.root.as_deref());
                    return None;
                }
                Rounds => {
                    self.rules.rounds = ROUNDS[(ROUNDS.iter().position(|&r| r == self.rules.rounds).unwrap_or(0) + 1) % ROUNDS.len()];
                    return None;
                }
                Time => {
                    self.rules.seconds = TIMES[(TIMES.iter().position(|&t| t == self.rules.seconds).unwrap_or(0) + 1) % TIMES.len()];
                    return None;
                }
                Calls => {
                    self.rules.calls = next_announcer(self.rules.calls);
                    return None;
                }
                Results => {
                    self.rules.results = next_announcer(self.rules.results);
                    return None;
                }
                _ => {}
            }
            self.picker.settings = None;
            match op {
                Exit => return Some(Action::Leave),
                Settings => return None,
                _ => inputs = vec![(0, op)],
            }
        } else if inputs.iter().any(|&(_, op)| op == Settings) {
            self.picker.settings = Some(0);
            return None;
        }
        if inputs.iter().any(|&(_, op)| op == Exit) {
            if self.picker.phase == Phase::Fighters {
                if self.picker.titles.iter().any(Option::is_some) {
                    self.picker.titles.fill(None);
                    return None;
                }
                return Some(Action::Leave);
            }
            self.back();
            return None;
        }
        if self.picker.phase != Phase::Fighters {
            if inputs.iter().any(|&(_, a)| a == Back) {
                self.back();
                return None;
            }
            if self.count() == 2 && inputs.iter().any(|&(_, op)| op == Online) {
                return Some(Action::Online);
            }
            // Confirm the arena already on screen, even if another player
            // still has their stick held. Back always cancels the selection.
            if inputs.iter().any(|&(_, op)| op == Confirm || op == Pick(self.stage)) {
                return Some(Action::Start);
            }
            if let Some((_, op)) = inputs.first() {
                self.arena(*op, stage_cols);
            }
            return None;
        }
        let mut requests = [false; MAX];
        for (mut i, op) in inputs {
            match op {
                Join if i >= self.count() => {
                    self.set_count(i + 1);
                    continue;
                }
                Count(n) => {
                    self.set_count(n);
                    continue;
                }
                Teams => {
                    self.picker.format = self.format().next(self.count());
                    continue;
                }
                Partner => {
                    self.picker.solo_left ^= true;
                    continue;
                }
                List if self.count() == 2 => {
                    self.picker.list = true;
                    self.picker.ready.fill(false);
                    self.picker.titles.fill(None);
                    if self.seats[0].game == self.seats[1].game {
                        self.change_game(1, (self.seats[1].game + 1) % self.games.len())
                    }
                    return None;
                }
                Swap if self.count() == 2 && !self.picker.ready.contains(&true) => {
                    self.swap();
                    continue;
                }
                _ => {}
            }
            if i >= self.count() {
                continue;
            }
            if i == 0
                && self.picker.ready[0]
                && op != Back
                && op != Cpu
                && let Some(j) = (1..self.count()).find(|&j| !self.picker.ready[j] && self.seats[j].cpu)
            {
                i = j;
            }
            if op == Confirm && !self.picker.ready[i] && self.picker.titles[i].is_none() {
                requests[i] = true
            } else {
                self.browse(i, op, cols, per[i])
            }
        }
        self.lock(requests);
        None
    }
}
pub(super) fn getrandom_seed() -> usize {
    let mut bytes = [0u8; 4];
    let _ = getrandom::getrandom(&mut bytes);
    u32::from_le_bytes(bytes) as usize
}

impl Screen {
    pub(in crate::gamedata) fn visual_cross(&self) -> bool {
        self.page == Page::Cross && self.cross.show_picker()
    }
    pub(in crate::gamedata) fn cross_frame(&mut self, ctx: &egui::Context, status: &Status) {
        if let Some(pads) = &mut self.gamepads {
            self.cross.poll(pads, &self.controls)
        }
        for n in std::mem::take(&mut self.nav) {
            if matches!(n, Nav::Back) {
                self.cross.picker.inputs.push((0, Op::Exit))
            }
        }
        self.hits.clear();
        self.drops.clear();
        self.pressed = None;
        // an Arcade champion's Soulcalibur ending: Confirm turns the page, Back or Exit ends it
        if let Some(story) = &mut self.cross.story {
            let mut on = true;
            for (_, op) in std::mem::take(&mut self.cross.picker.inputs) {
                match op {
                    Op::Confirm => on &= story.next(),
                    Op::Back | Op::Exit => on = false,
                    _ => {}
                }
            }
            if !on || !story.frame(ctx) {
                self.cross.story = None;
                self.go(Page::Cross, None, status);
            }
            return;
        }
        if std::mem::take(&mut self.cross.again) && self.visual_cross() {
            self.select_cross(Action::Start, status);
            return;
        }
        let layout = paint::Layout::new(ctx.content_rect(), self.cross.count());
        let before = (self.cross.picker.phase, self.cross.count(), self.cross.picker.settings);
        if let Some(action) = self.cross.interact(&layout) {
            self.select_cross(action, status)
        }
        if before != (self.cross.picker.phase, self.cross.count(), self.cross.picker.settings) || !self.visual_cross() {
            self.cross.picker.pressed.clear();
        }
        if self.visual_cross() {
            self.cross.paint(ctx, self.pointer, status.message.as_deref())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn menu() -> Menu {
        let games = [Game::T4, Game::Br3, Game::Doa2, Game::Vf4]
            .map(|game| Roster { game, fighters: (0..12).map(|i| Character { label: i.to_string(), choices: (1..=2).map(|o| format!("{}:{i}:{o}", game.part().kind())).collect() }).collect() });
        let mut m = Menu::new(games.into(), vec![("Cage".into(), "doa2:stage36".into()), ("Beach".into(), "t4:205".into())]).with_art(std::path::Path::new("unused"));
        m.picker.pads = [true; MAX];
        m
    }
    fn frame(m: &mut Menu, inputs: &[(usize, Op)]) -> Option<Action> {
        m.picker.inputs.extend(inputs.iter().copied());
        m.dispatch(3, [6; MAX], 5)
    }
    #[test]
    fn cycle_and_tap_tobal_arenas_without_other_packs() {
        let mut m = menu();
        m.stages = vec![("TOBAL 2 · 632".into(), "tobal2:632".into()), ("TOBAL 2 · 633".into(), "tobal2:633".into())];
        m.arena(Op::Game(1), 5);
        let tab = m.picker.filter;
        assert_eq!(ARENA_TABS[tab].1, "tobal2:");
        m.arena(Op::Game(1), 5);
        assert_eq!(m.picker.filter, 0);
        m.stages.push(("Beach".into(), "t4:205".into()));
        m.stage = 2;
        m.arena(Op::Filter(tab), 5);
        assert_eq!(m.filtered(), [0, 1]);
        assert_eq!(m.stage, 0);
    }
    #[test]
    fn simultaneous_swipes_keep_their_starting_seat_and_never_confirm() {
        use TouchPhase::*;
        let mut m = menu();
        m.set_count(4);
        let panel = |x, y| Rect::from_min_size(pos2(x, y), vec2(160., 220.));
        m.picker.lanes = vec![(panel(0., 0.), 0), (panel(160., 0.), 1), (panel(0., 220.), 2), (panel(160., 220.), 3)];
        m.picker.cells.push((panel(160., 220.), 3, Op::Confirm));
        let mut touch = |id, x, y, state| m.gesture(Some(id), Some(pos2(x, y)), state);
        touch(1, 180., 30., Started);
        touch(2, 180., 320., Started);
        touch(1, 120., 30., Ended);
        touch(2, 180., 245., Ended);
        assert_eq!(m.picker.inputs, [(1, Op::Move(1, 0)), (3, Op::Move(0, 1))]);
        m.dispatch(3, [6; MAX], 5);
        assert_eq!(m.seats.map(|s| s.fighter), [0, 1, 0, 3]);
        assert_eq!(m.picker.ready, [false; MAX]);
        let mut touch = |x, state| m.gesture(Some(5), Some(pos2(x, 320.)), state);
        touch(210., Started);
        touch(260., Moved);
        touch(210., Ended);
        touch(210., Started);
        touch(210., Cancelled);
        touch(210., Ended);
        assert!(m.picker.inputs.is_empty());
        m.gesture(Some(6), Some(pos2(210., 320.)), Started);
        m.gesture(Some(6), Some(pos2(212., 320.)), Ended);
        assert_eq!(m.picker.inputs, [(3, Op::Confirm)]);
    }
    #[test]
    fn independent_cursors_and_one_transition_per_frame() {
        use Op::*;
        let mut m = menu();
        frame(&mut m, &[(3, Join), (2, Join), (0, Move(1, 0)), (1, Page(1)), (2, Outfit(1)), (3, Games)]);
        assert_eq!(m.count(), 4);
        assert_eq!(m.seats[0].fighter, 1);
        assert_eq!(m.seats[1].fighter, 6);
        assert_eq!(m.seats[2].costume, 1);
        assert_eq!(m.picker.titles[3], Some(3));
        frame(&mut m, &[(3, Confirm), (0, Confirm), (1, Confirm), (2, Confirm)]);
        assert_eq!(m.picker.ready, [true, true, true, false]);
        frame(&mut m, &[(0, Game(1)), (3, Confirm)]);
        assert_eq!(m.picker.phase, Phase::Arena);
        frame(&mut m, &[(2, Move(1, 0))]);
        assert_eq!(m.stage, 1);
        assert_eq!(frame(&mut m, &[(0, Confirm), (3, Confirm)]), Some(Action::Start));
        assert_eq!(m.args(None).join(" "), "openkumite --mode crossover --player t4:1:1 --opponent br3:6:1 --stage t4:205 --player3 doa2:0:2 --player4 vf4:0:1");
    }
    #[test]
    fn simultaneous_reservations_are_symmetric_and_cpu_outfits_count() {
        use Op::*;
        for (a, b) in [(0, 2), (2, 0)] {
            let mut m = menu();
            m.set_count(3);
            m.change_game(2, 0);
            m.seats[2].cpu = true;
            frame(&mut m, &[(a, Confirm), (b, Confirm), (1, Confirm)]);
            assert_eq!(m.picker.ready, [false, true, false, false]);
            frame(&mut m, &[(a, Confirm)]);
            frame(&mut m, &[(b, Confirm)]);
            assert!(!m.picker.ready[b]);
            assert_eq!(m.seats[b].costume, 0);
            frame(&mut m, &[(b, Outfit(1)), (b, Confirm)]);
            assert_eq!(m.picker.phase, Phase::Arena);
            assert!(m.args(None).ends_with(&["--ai".into(), "3".into()]));
        }
    }
    #[test]
    fn ready_pad_never_steers_another_human_and_return_keeps_the_lineup() {
        use Op::*;
        let mut m = menu();
        m.picker.pads[1] = false;
        frame(&mut m, &[(0, Confirm)]);
        frame(&mut m, &[(0, Move(1, 0)), (0, Confirm)]);
        assert_eq!(m.seats[1].fighter, 0);
        assert!(!m.picker.ready[1]);
        frame(&mut m, &[(1, Cpu)]);
        frame(&mut m, &[(0, Move(1, 0)), (0, Confirm)]);
        assert_eq!(m.seats[1].fighter, 1);
        assert_eq!(m.picker.phase, Phase::Arena);
        frame(&mut m, &[(0, Confirm)]);
        let args = m.args(None);
        let mut screen = Screen::new();
        screen.open_cross(m, &Status::default());
        let returned = screen.take_cross();
        assert_eq!(returned.picker.phase, Phase::Fighters);
        assert_eq!(returned.picker.ready, [false; MAX]);
        assert_eq!(returned.args(None), args);
    }
    #[test]
    fn launch_plays_once_and_does_not_carry_inputs_into_the_fight() {
        let mut m = menu();
        let layout = paint::Layout::new(Rect::from_min_size(Pos2::ZERO, vec2(1280., 720.)), 2);
        m.picker.phase = Phase::Arena;
        m.picker.inputs.extend([(0, Op::Move(1, 0)), (1, Op::Confirm)]);
        assert_eq!(m.interact(&layout), Some(Action::Start));
        assert!(m.picker.inputs.is_empty());
        assert_eq!(m.interact(&layout), None);
    }
    #[test]
    fn four_to_two_drops_inactive_seats_and_keeps_the_room_pair_only() {
        use Op::*;
        let mut m = menu();
        m.set_count(4);
        frame(&mut m, &[(0, Teams), (2, Cpu), (2, Confirm), (3, Confirm)]);
        assert!(m.args(None).contains(&"--teams".to_owned()));
        frame(&mut m, &[(0, Teams)]);
        assert!(m.args(None).contains(&"--tag".to_owned()));
        assert!(!m.args(None).contains(&"--tag-rule".to_owned()));
        frame(&mut m, &[(0, Teams)]);
        assert!(m.args(None).windows(3).any(|w| w == ["--tag", "--tag-rule", "doa"]));
        frame(&mut m, &[(0, Teams)]);
        assert!(m.args(None).contains(&"--team-battle".to_owned()));
        assert!(!m.args(None).contains(&"--teams".to_owned()));
        // Three players: no 2 vs 2, and P3 can partner either side.
        m.set_count(3);
        assert_eq!(m.format(), Format::Team);
        assert!(!m.args(None).iter().any(|a| a == "--solo"));
        frame(&mut m, &[(0, Partner)]);
        assert!(m.args(None).windows(2).any(|w| w == ["--solo", "1"]));
        assert_eq!(m.team_of(2), Some(1));
        frame(&mut m, &[(0, Teams)]);
        assert_eq!(m.format(), Format::Free);
        frame(&mut m, &[(0, Teams)]);
        assert_eq!(m.format(), Format::Tag);
        m.set_count(4);
        frame(&mut m, &[(0, Teams), (0, Teams), (0, Teams), (0, Teams)]);
        assert!(m.args(None).contains(&"--teams".to_owned()));
        m.set_count(2);
        assert_eq!(m.picker.ready, [false; MAX]);
        m.change_game(1, 0);
        frame(&mut m, &[(0, Confirm), (1, Confirm)]);
        assert_eq!(m.picker.ready, [false; MAX]);
        frame(&mut m, &[(1, Game(1)), (0, Confirm), (1, Confirm)]);
        assert_eq!(m.picker.phase, Phase::Arena);
        assert_eq!(frame(&mut m, &[(0, Online)]), Some(Action::Online));
        assert!(!m.args(Some(true)).iter().any(|s| matches!(s.as_str(), "--player3" | "--player4" | "--ai" | "--teams")));
    }
    #[test]
    fn options_lock_each_kind_of_announcer_call() {
        use kumite_catalog::Part;
        use Op::*;
        let mut m = menu();
        frame(&mut m, &[(0, Settings)]);
        let at = |m: &Menu, op| m.options().iter().position(|o| o.1 == op).unwrap();
        let (calls, results) = (at(&m, Calls), at(&m, Results));
        assert!(!m.args(None).join(" ").contains("--announcer"));
        frame(&mut m, &[(0, Setup(calls))]);
        frame(&mut m, &[(0, Setup(results))]);
        frame(&mut m, &[(0, Setup(results))]);
        assert_eq!((m.rules.calls, m.rules.results), (Some(Part::T3), Some(Part::Ttt)));
        let args = m.args(None).join(" ");
        assert!(args.contains("--announcer-calls t3 --announcer-results ttt"), "{args}");
        for _ in 0..ANNOUNCERS.len() {
            frame(&mut m, &[(0, Setup(calls))]);
        }
        assert_eq!(m.rules.calls, None);
        assert!(m.options()[calls].0.ends_with("AUTO"));
    }
    #[test]
    fn options_set_rounds_and_time_and_endless_rolls_random_seats_again() {
        use Op::*;
        let mut m = menu();
        frame(&mut m, &[(0, Settings)]);
        let at = |m: &Menu, op| m.options().iter().position(|o| o.1 == op).unwrap();
        let (rounds, time) = (at(&m, Rounds), at(&m, Time));
        frame(&mut m, &[(0, Setup(rounds))]);
        frame(&mut m, &[(0, Setup(time))]);
        assert_eq!(m.rules, Rules { rounds: 3, seconds: 99, ..Rules::default() });
        assert!(m.picker.settings.is_some());
        let args = m.args(None).join(" ");
        assert!(args.contains("--rounds 3 --round-time 99"), "{args}");
        for _ in 0..3 {
            frame(&mut m, &[(0, Setup(rounds))]);
        }
        frame(&mut m, &[(0, Setup(time))]);
        assert_eq!(m.rules, Rules { rounds: 0, seconds: 0, ..Rules::default() });
        assert!(m.args(None).join(" ").contains("--rounds 1 --round-time 0"));
        frame(&mut m, &[(0, Back)]);
        frame(&mut m, &[(1, Random)]);
        assert!(m.rolled[1] && !m.rolled[0]);
        m.finish(Some(Some(1)));
        m.finish(Some(Some(1)));
        assert_eq!(m.streak[..2], [0, 2]);
        assert!(m.again);
        assert!(m.args(None).join(" ").contains("--streak 0,2 --last-winner 2"));
        assert_ne!(m.seats[0].game, m.seats[1].game);
        m.finish(Some(Some(0)));
        assert_eq!(m.streak[..2], [1, 0]);
        m.finish(None);
        assert!(!m.again);
        frame(&mut m, &[(1, Move(0, 1))]);
        assert!(!m.rolled[1]);
    }
    #[test]
    #[ignore = "requires all local converted game packs"]
    #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
    fn roster_art() {
        let root = PathBuf::from(std::env::var_os("OPENKUMITE_ASSETS").unwrap());
        let menu = crate::crossover::menu(&root);
        assert_eq!(menu.games.len(), kumite_game::crossover::registry::titles().count());
        let mut art = art::Art::default();
        let ctx = egui::Context::default();
        let mut missing = vec![];
        for r in &menu.games {
            for (i, f) in r.fighters.iter().enumerate() {
                if art.load(&ctx, &root, &f.choices[0], Some((i, false))).is_none() {
                    missing.push(&f.choices[0]);
                }
            }
        }
        assert!(missing.is_empty(), "{missing:?}");
        for (_, key) in menu.stages.iter().filter(|(_, key)| key.starts_with("tobal2:")) {
            assert!(art.load(&ctx, &root, key, None).is_some(), "{key}");
        }
    }
    #[test]
    #[ignore = "requires local converted packs and a GPU"]
    #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
    fn render_cross_fight_menu() -> anyhow::Result<()> {
        let root = PathBuf::from(std::env::var_os("OPENKUMITE_ASSETS").unwrap());
        let dir = PathBuf::from(std::env::var_os("OK_PICKER_SHOTS").unwrap_or_else(|| "target".into()));
        std::fs::create_dir_all(&dir)?;
        let mut screen = Screen::new();
        let status = Status::default();
        screen.open_cross(crate::crossover::menu(&root), &status);
        let mut r = kumite_render::Renderer::headless(1440, 900)?;
        let mut egui = crate::debug::EguiLayer::new(r.device(), r.overlay_format(), None);
        for (name, w, h, n, stage) in [
            ("duo", 1440, 900, 2, ""),
            ("roster", 1440, 900, 4, ""),
            ("small", 390, 844, 4, ""),
            ("wide", 844, 390, 4, ""),
            ("triple", 1280, 720, 3, ""),
            ("settings", 1440, 900, 4, ""),
            ("dural", 1280, 720, 2, "vf4:DUR"),
            ("shrine", 1440, 900, 4, "vf4:NOH"),
            ("rig", 1280, 720, 4, "doa2:stage44"),
            ("tag", 1280, 720, 4, "ttt:1"),
            ("beach", 1280, 720, 4, "t4:205"),
            ("mixed", 1920, 1080, 4, ""),
            ("options", 1920, 1080, 4, ""),
            ("tobal", 1920, 1080, 4, "tobal2:632"),
            ("castle", 1920, 1080, 4, "vf4:CAS"),
            ("sunset", 1920, 1080, 4, "doa2:stage38"),
            ("garden", 1920, 1080, 4, "vf4:GDN"),
            ("temple", 1920, 1080, 4, "vf4:NOH"),
            ("waves", 1920, 1080, 4, "t4:205"),
        ] {
            if r.size() != [w, h] {
                r = kumite_render::Renderer::headless(w, h)?;
                egui = crate::debug::EguiLayer::new(r.device(), r.overlay_format(), None);
                screen.cross.picker.clear_session()
            }
            let m = &mut screen.cross;
            m.picker.phase = Phase::Fighters;
            m.set_count(n);
            m.picker.pads.fill(true);
            m.picker.settings = match name {
                "settings" => Some(5),
                "options" => Some(3),
                _ => None,
            };
            if name == "mixed" {
                for (i, (id, label)) in [("t4", "Jin Kazama"), ("doa2", "KASUMI"), ("br3", "Bakuryu"), ("tobal2", "EPON")].into_iter().enumerate() {
                    let game = m.games.iter().position(|g| g.game.part().kind() == id).unwrap();
                    let fighter = m.games[game].fighters.iter().position(|f| f.label == label).unwrap();
                    m.seats[i] = Seat { game, fighter, ..Default::default() };
                }
            }
            m.picker.ready.fill(!stage.is_empty());
            if !stage.is_empty() {
                m.picker.phase = Phase::Arena;
                m.stage = m.stages.iter().position(|s| s.1 == stage).unwrap()
            }
            crate::gamedata::install_fonts(&egui.ctx);
            for k in 0..3 {
                let mut commands = Vec::new();
                let mut frame = egui.run(None, r.size(), |ctx| {
                    commands = screen.frame(ctx, &status);
                });
                screen.render(&mut r, &mut frame, &commands)?;
                drop(frame);
                if k == 0 && !stage.is_empty() {
                    std::thread::sleep(std::time::Duration::from_millis(160))
                }
            }
            if !stage.is_empty() {
                assert!(screen.cross.picker.art.preview.as_ref().is_some_and(|p| p.ready(stage)), "missing preview {stage}");
            }
            crate::write_png(&dir.join(format!("{name}.png")), &r.capture()?)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod mock_shots {
    use super::*;
    /// A picker with realistic roster sizes and no art, for layout screenshots without game packs.
    pub(super) fn mock() -> Menu {
        let sizes = [(Game::T3, 23), (Game::Ttt, 39), (Game::T4, 23), (Game::Vf4, 16), (Game::Doa2, 16), (Game::Br1, 14), (Game::Br2, 15), (Game::Br3, 16), (Game::Tobal2, 200), (Game::Sc2, 24)];
        let games = sizes.map(|(game, n)| Roster {
            game,
            fighters: (0..n)
                .map(|i| Character { label: format!("{} {}", game.part().kind().to_uppercase(), i + 1), choices: (1..=3).map(|o| format!("{}:{i}:{o}", game.part().kind())).collect() })
                .collect(),
        });
        let stages = (0..12).map(|i| (format!("VF4 · ARENA {i}"), format!("vf4:{i}"))).collect();
        Menu::new(games.into(), stages).with_art(std::path::Path::new("/nonexistent"))
    }
    #[test]
    #[ignore = "needs a GPU (lavapipe works)"]
    #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
    fn render_mock_picker() -> anyhow::Result<()> {
        let dir = PathBuf::from(std::env::var_os("OK_PICKER_SHOTS").unwrap_or_else(|| "target/picker".into()));
        std::fs::create_dir_all(&dir)?;
        let mut screen = Screen::new();
        let status = Status::default();
        screen.open_cross(mock(), &status);
        screen.cross.picker.fx.still = true;
        let mut r = kumite_render::Renderer::headless(1440, 900)?;
        let mut egui = crate::debug::EguiLayer::new(r.device(), r.overlay_format(), None);
        for (name, w, h, n) in
            [("duo", 1440, 900, 2), ("triple", 1280, 720, 3), ("quad", 1920, 1080, 4), ("phone", 390, 844, 2), ("phone4", 390, 844, 4), ("wide", 844, 390, 2), ("options", 1440, 900, 2)]
        {
            if r.size() != [w, h] {
                r = kumite_render::Renderer::headless(w, h)?;
                egui = crate::debug::EguiLayer::new(r.device(), r.overlay_format(), None);
            }
            let m = &mut screen.cross;
            m.picker.phase = Phase::Fighters;
            m.set_count(n);
            m.picker.pads.fill(true);
            m.picker.settings = (name == "options").then_some(5);
            m.seats[0] = Seat { game: 2, fighter: 4, ..Default::default() };
            m.seats[1] = Seat { game: 3, fighter: 7, costume: 1, ..Default::default() };
            m.seats[2] = Seat { game: 8, fighter: 130, ..Default::default() };
            m.seats[3] = Seat { game: 2, fighter: 9, cpu: true, ..Default::default() };
            crate::gamedata::install_fonts(&egui.ctx);
            for _ in 0..3 {
                let mut commands = Vec::new();
                let mut frame = egui.run(None, r.size(), |ctx| {
                    commands = screen.frame(ctx, &status);
                });
                screen.render(&mut r, &mut frame, &commands)?;
                drop(frame);
            }
            crate::write_png(&dir.join(format!("{name}.png")), &r.capture()?)?;
        }
        Ok(())
    }
    /// The 2P picker over real fighters from OPENKUMITE_ASSETS (padded with a mock roster to make two games).
    #[test]
    #[ignore = "needs converted packs and a GPU"]
    #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
    fn render_live_picker() -> anyhow::Result<()> {
        let root = PathBuf::from(std::env::var_os("OPENKUMITE_ASSETS").unwrap());
        let dir = PathBuf::from(std::env::var_os("OK_PICKER_SHOTS").unwrap_or_else(|| "target/picker".into()));
        std::fs::create_dir_all(&dir)?;
        let mut m = crate::crossover::menu(&root);
        let mut extra = mock();
        m.games.append(&mut extra.games);
        if m.stages.is_empty() {
            m.stages = extra.stages;
        }
        m.seats[0] = Seat { game: 0, fighter: 1, ..Default::default() };
        m.seats[1] = Seat { game: 0, fighter: 3, ..Default::default() };
        let mut screen = Screen::new();
        let status = Status::default();
        screen.open_cross(m, &status);
        let mut r = kumite_render::Renderer::headless(1440, 900)?;
        let mut egui = crate::debug::EguiLayer::new(r.device(), r.overlay_format(), None);
        crate::gamedata::install_fonts(&egui.ctx);
        for (name, ready) in [("live", false), ("live_ready", true)] {
            screen.cross.picker.ready = [ready, ready, false, false];
            for _ in 0..40 {
                let mut commands = Vec::new();
                let mut frame = egui.run(None, r.size(), |ctx| {
                    commands = screen.frame(ctx, &status);
                });
                screen.render(&mut r, &mut frame, &commands)?;
                drop(frame);
                std::thread::sleep(std::time::Duration::from_millis(16));
            }
            crate::write_png(&dir.join(format!("{name}.png")), &r.capture()?)?;
        }
        Ok(())
    }
}
