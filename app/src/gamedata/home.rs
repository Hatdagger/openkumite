//! The main menu (HOME: what the program opens on) and Versus's side select, drawn as the Cross-fight picker is.
//!
//! HOME lists the ways to play, then OPTIONS, MANAGE GAMES (the games' conversions, [`Page::Library`]) and EXIT.
//! ARCADE ORIGINAL starts one game as it shipped ([`Page::MainGame`]); ARCADE, VERSUS and TRAINING go through the
//! Cross-fight picker, which tells the fight which of them it is ([`Flow`]).
//!
//! The side select comes before Versus's picker: every controller (and the keyboard, or touch) starts in the middle
//! and moves left or right into one of four boxes, two a side. Two on one side makes it a tag battle (empty boxes the CPU's); a side
//! nobody takes is the CPU's, so nobody moving at all is CPU against CPU.
use super::*;

/// What the Cross-fight picker was opened for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Flow {
    #[default]
    Versus,
    Arcade,
    Survival,
    Training,
    /// Two players on two devices: the picker, then a room (Cross-fight's rollback netplay).
    Online,
}

/// Cross-game Arcade (a ladder of CPU opponents from every game, the boss last, the fighter's own ending), Survival
/// (one life against waves of opponents, a little health back between them, the count of opponents beaten) and
/// Training (no damage, no rounds, positions reset) are built on their own: their rows stay SOON until the fight
/// takes the flag ([`Flow::flag`]).
pub(crate) const ARCADE_READY: bool = true;
pub(crate) const SURVIVAL_READY: bool = true;
pub(crate) const TRAINING_READY: bool = true;

impl Flow {
    /// The crossover command line's flag for it.
    pub fn flag(self) -> Option<&'static str> {
        match self {
            Flow::Versus | Flow::Online => None,
            Flow::Arcade => Some("--arcade"),
            Flow::Survival => Some("--survival"),
            Flow::Training => Some("--training"),
        }
    }

    pub(super) fn act(self) -> Act {
        match self {
            Flow::Versus => Act::Versus,
            Flow::Arcade => Act::Arcade,
            Flow::Survival => Act::Survival,
            Flow::Training => Act::Training,
            Flow::Online => Act::Online,
        }
    }
}

/// How the picker opens: its players, 2 vs 2, and which seats the CPU plays.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Setup {
    pub count: usize,
    pub teams: bool,
    pub cpu: [bool; SEATS],
}

impl Setup {
    /// One player against the CPU (Arcade, Training).
    pub fn solo() -> Self {
        Self { count: 2, teams: false, cpu: [false, true, true, true] }
    }
}

const SEATS: usize = crate::input::LOCAL_PORTS;
/// The keyboard (or touch, or the mouse) among the controllers: after the gamepads' slots.
const KEYS: usize = SEATS;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Side {
    Left,
    Right,
}

/// The side select: where each controller stands (None: the middle), in the order they arrived there.
#[derive(Default)]
pub(crate) struct Sides {
    at: [Option<(Side, u64)>; SEATS + 1],
    tick: u64,
    /// Each gamepad's direction last frame (a move is the press, not the hold).
    held: [i8; SEATS],
    /// The controllers shown: the keyboard, and each gamepad once it has pressed a button.
    pub(super) present: [bool; SEATS + 1],
    cells: Vec<(Rect, Hit)>,
    pub(super) setup: Option<Setup>,
    pub(super) flow: Flow,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Hit {
    Side(Side),
    Middle,
    Continue,
    Back,
}

impl Sides {
    fn reset(&mut self) {
        self.at = Default::default();
        self.held = [0; SEATS];
    }

    /// Controllers on `side`, the keyboard first (its keys play the top box: P1's WASD, P2's arrows), then in the
    /// order they arrived.
    fn on(&self, side: Side) -> Vec<usize> {
        let mut v: Vec<(usize, u64)> = self.at.iter().enumerate().filter_map(|(d, a)| a.filter(|a| a.0 == side).map(|a| (d, a.1))).collect();
        v.sort_by_key(|&(d, t)| (d != KEYS, t));
        v.into_iter().map(|(d, _)| d).collect()
    }

    /// Controller `d` steps one place: from the middle to a side with room, from a side back to the middle.
    pub(super) fn step(&mut self, d: usize, toward: Side) -> bool {
        match self.at[d] {
            None if self.on(toward).len() < 2 => {
                self.tick += 1;
                self.at[d] = Some((toward, self.tick));
                true
            }
            Some((s, _)) if s != toward => {
                self.at[d] = None;
                true
            }
            _ => false,
        }
    }

    /// The seats as the boxes are filled: (left's top, right's top, left's bottom, right's bottom) are P1..P4.
    fn seats(&self) -> [Option<usize>; SEATS] {
        let (l, r) = (self.on(Side::Left), self.on(Side::Right));
        [l.first(), r.first(), l.get(1), r.get(1)].map(|d| d.copied())
    }

    fn setup(&self) -> Setup {
        let seats = self.seats();
        let teams = seats[2].is_some() || seats[3].is_some();
        Setup { count: if teams { 4 } else { 2 }, teams, cpu: seats.map(|d| d.is_none()) }
    }

    /// Who plays whom, in words.
    fn summary(&self) -> String {
        let s = self.setup();
        let side = |a: usize, b: usize| {
            let humans = [a, b].iter().filter(|&&k| !s.cpu[k]).count();
            match (s.teams, humans) {
                (false, 0) | (true, 0) => "CPU".to_string(),
                (false, _) => format!("P{}", a + 1),
                (true, 1) => format!("P{} + CPU", if s.cpu[a] { b + 1 } else { a + 1 }),
                (true, _) => format!("P{} + P{}", a + 1, b + 1),
            }
        };
        format!("{}   VS   {}", side(0, 2), side(1, 3))
    }

    /// The pads' new players: the one in each box plays its seat, the rest the seats left, in their order.
    fn reseat(&self) -> [usize; SEATS] {
        let seats = self.seats();
        let mut to = [usize::MAX; SEATS];
        for (seat, d) in seats.iter().enumerate() {
            if let Some(d) = d.filter(|&d| d < SEATS) {
                to[d] = seat;
            }
        }
        let taken = to;
        let mut free = (0..SEATS).filter(|s| !taken.contains(s));
        for t in &mut to {
            if *t == usize::MAX {
                *t = free.next().unwrap_or(0);
            }
        }
        to
    }
}

impl Screen {
    /// HOME's rows.
    pub(super) fn home_rows(&self, status: &Status) -> Vec<Row> {
        let busy = status.job.is_some() || status.copy.is_some() || status.loading;
        let mixed = Game::ALL.into_iter().filter(|g| status.decision(g.part()).playable()).count() >= 2;
        let row = |text: &str, on: bool, act, note: Option<&str>| Row { text: text.into(), on, act, right: note.map(|n| (n.to_string(), GREY)) };
        let soon = |ready: bool| if ready { None } else { Some("SOON") };
        let mut v = vec![
            row("ARCADE", ARCADE_READY && mixed && !busy, Act::Arcade, soon(ARCADE_READY).or((!mixed).then_some("2 GAMES"))),
            row("ARCADE ORIGINAL", !busy, Act::MainGame, None),
            row("VERSUS", mixed && !busy, Act::Versus, (!mixed).then_some("2 GAMES")),
            row("SURVIVAL", SURVIVAL_READY && mixed && !busy, Act::Survival, soon(SURVIVAL_READY).or((!mixed).then_some("2 GAMES"))),
            row("TRAINING", TRAINING_READY && mixed && !busy, Act::Training, soon(TRAINING_READY).or((!mixed).then_some("2 GAMES"))),
            row("ONLINE", mixed && !busy, Act::Online, (!mixed).then_some("2 GAMES")),
            row("OPTIONS", !busy, Act::Options, None),
            row("MANAGE GAMES", !status.loading, Act::Library, None),
        ];
        if status.can.quit {
            v.push(row("EXIT", status.job.is_none(), Act::Quit, None));
        }
        v
    }

    /// The row HOME opens on: the first way to play there is, else MANAGE GAMES.
    pub(super) fn home_focus(status: &Status, rows: &[Row]) -> usize {
        let none = !Game::ALL.into_iter().any(|g| status.decision(g.part()).playable());
        let want = if none { Act::Library } else { Act::MainGame };
        rows.iter().position(|r| r.act == want).unwrap_or(0)
    }

    pub(super) fn home_act(&mut self, a: Act, status: &Status) {
        match a {
            Act::Versus => {
                self.sides.reset();
                self.go(Page::Sides, None, status);
            }
            Act::Arcade | Act::Survival | Act::Training | Act::Online => {
                self.sides.flow = match a {
                    Act::Arcade => Flow::Arcade,
                    Act::Survival => Flow::Survival,
                    Act::Online => Flow::Online,
                    _ => Flow::Training,
                };
                // (online: both seats human, one on each device; the room says which)
                self.sides.setup = Some(if a == Act::Online { Setup { cpu: [false; SEATS], ..Setup::solo() } } else { Setup::solo() });
                self.commands.push(Command::Cross);
            }
            Act::Options => self.go(Page::Options, None, status),
            Act::Library => {
                // (on the game that keeps the main game from starting, when one does)
                let next = status.decision(status.main).required_part().map(Act::Part);
                self.go(Page::Library, next, status);
            }
            _ => {}
        }
    }

    /// HOME drawn: the title bar, the modes on the left, what the chosen one does on the right, the controls below.
    pub(super) fn draw_home(&mut self, ctx: &egui::Context, status: &Status, rows: &[Row]) {
        let screen = ctx.content_rect();
        let p = ctx.layer_painter(egui::LayerId::background());
        let u = (screen.width() / 1400.).min(screen.height() / 810.).max(0.5);
        let t = self.started.elapsed().as_secs_f32();
        let portrait = screen.height() > screen.width();
        let bar = (screen.height() * if portrait { 0.065 } else { 0.087 }).max(34.);
        let body = Rect::from_min_max(pos2(screen.left(), screen.top() + bar), pos2(screen.right(), screen.bottom() - bar));
        backdrop_ink(&p, screen, body, t);
        // the title bar
        let head = Rect::from_min_size(screen.min, vec2(screen.width(), bar));
        p.rect_filled(head, 0., INK);
        p.line_segment([head.left_bottom(), head.right_bottom()], Stroke::new(1., EDGE));
        let pad = (screen.width() * 0.03).max(12.);
        let logo = p.text(pos2(head.left() + pad, head.center().y), Align2::LEFT_CENTER, "OPENKUMITE", display(bar * 0.6), LIGHT);
        p.text(pos2(logo.right() + 18. * u, head.center().y), Align2::LEFT_CENTER, "MAIN MENU", prose((15. * u).max(11.)), MUTED);
        let converted = Game::ALL.into_iter().filter(|g| status.present(g.part())).count();
        let size: u64 = status.parts.iter().map(|p| p.size).sum();
        let info = if status.loading {
            "LOOKING AT THE GAME DATA…".to_string()
        } else if converted == 0 {
            "NO GAMES CONVERTED".to_string()
        } else {
            format!("{converted} {} · {}", if converted == 1 { "GAME" } else { "GAMES" }, gb(size))
        };
        p.text(pos2(head.right() - pad, head.center().y), Align2::RIGHT_CENTER, info, prose((15. * u).max(11.)), MUTED);
        // the modes
        let list_w = if portrait { body.width() - 2. * pad } else { (body.width() * 0.4).clamp(260., 560. * u.max(1.)) };
        let detail_h = if portrait { body.height() * 0.3 } else { 0. };
        let list = Rect::from_min_max(pos2(body.left() + pad, body.top() + bar * 0.45), pos2(body.left() + pad + list_w, body.bottom() - bar * 0.35 - detail_h));
        let gap = (list.height() * 0.018).max(3.);
        let n = rows.len().max(1) as f32;
        let h = ((list.height() - gap * (n - 1.)) / n).min(84. * u.max(0.7));
        self.hits.clear();
        let pulse = 0.5 + 0.5 * (t * 3.).sin();
        for (k, r) in rows.iter().enumerate() {
            let rect = Rect::from_min_size(pos2(list.left(), list.top() + k as f32 * (h + gap)), vec2(list.width(), h));
            self.hits.push(rect);
            let chosen = k == self.focus && r.on;
            let fill = if chosen { GOLD } else { PANEL };
            p.rect_filled(rect, 4., fill);
            if !chosen {
                p.rect_stroke(rect, 4., Stroke::new(1., EDGE), egui::StrokeKind::Inside);
            } else {
                p.rect_stroke(rect.expand(2. + pulse * 2. * u), 6., Stroke::new(1.5, GOLD.gamma_multiply(0.35 + 0.3 * pulse)), egui::StrokeKind::Outside);
            }
            let ink = if chosen {
                INK
            } else if r.on {
                LIGHT
            } else {
                Color32::from_rgb(92, 95, 110)
            };
            let num = p.text(pos2(rect.left() + 16. * u.max(0.7), rect.center().y), Align2::LEFT_CENTER, format!("{:02}", k + 1), prose(h * 0.3), if chosen { INK } else { MUTED });
            p.text(pos2(num.right() + 14. * u.max(0.7), rect.center().y), Align2::LEFT_CENTER, &r.text, display(h * 0.56), ink);
            if let Some((note, _)) = &r.right {
                let tag = p.layout_no_wrap(note.clone(), prose(h * 0.26), if chosen { INK } else { MUTED });
                let box_ = Rect::from_min_size(pos2(rect.right() - tag.size().x - 26. * u.max(0.7), rect.center().y - tag.size().y * 0.6), tag.size() + vec2(14. * u.max(0.7), tag.size().y * 0.2));
                p.rect_stroke(box_, 3., Stroke::new(1., if chosen { INK } else { EDGE }), egui::StrokeKind::Inside);
                p.galley(box_.center() - tag.size() / 2., tag, LIGHT);
            }
        }
        // what the chosen mode does
        let detail = if portrait {
            Rect::from_min_max(pos2(body.left() + pad, list.bottom() + bar * 0.4), pos2(body.right() - pad, body.bottom() - bar * 0.25))
        } else {
            Rect::from_min_max(pos2(list.right() + pad * 1.4, list.top()), pos2(body.right() - pad, list.bottom()))
        };
        if let Some(r) = rows.get(self.focus) {
            self.home_detail(&p, detail, status, r, u.max(0.7));
        }
        // the controls
        let foot = Rect::from_min_max(pos2(screen.left(), screen.bottom() - bar), screen.max);
        p.rect_filled(foot, 0., INK);
        p.line_segment([foot.left_top(), foot.right_top()], Stroke::new(1., EDGE));
        let hint = match self.device {
            Device::Keys => "UP  DOWN   Choose         ENTER   Select         ESC   Back",
            Device::Pad => "UP  DOWN   Choose         A   Select         B   Back",
            Device::Pointer => "Click to select",
            Device::Touch => "Tap to select",
        };
        p.text(pos2(foot.left() + pad, foot.center().y), Align2::LEFT_CENTER, hint, prose((16. * u).max(11.)), MUTED);
        if let Some(m) = &status.message {
            let g = p.layout(sentence(m), prose((15. * u).max(11.)), RED, foot.width() * 0.5);
            p.galley(pos2(foot.right() - pad - g.size().x, foot.center().y - g.size().y / 2.), g, RED);
        } else if !status.loading
            && let Some(hint) = status.launch_hint()
        {
            p.text(pos2(foot.right() - pad, foot.center().y), Align2::RIGHT_CENTER, hint, prose((15. * u).max(11.)), GOLD);
        }
    }

    fn home_detail(&self, p: &egui::Painter, r: Rect, status: &Status, row: &Row, u: f32) {
        p.rect_filled(r, 4., Color32::from_black_alpha(110));
        p.rect_stroke(r, 4., Stroke::new(1., EDGE), egui::StrokeKind::Inside);
        let inner = r.shrink((r.width() * 0.05).max(12.));
        let title = p.text(inner.left_top(), Align2::LEFT_TOP, &row.text, display((inner.height() * 0.16).min(76. * u)), if row.on { GOLD } else { MUTED });
        let mut y = title.bottom() + 10. * u;
        let say = |y: &mut f32, s: &str, size: f32, c: Color32| {
            let g = p.layout(s.to_string(), prose(size), c, inner.width());
            let h = g.size().y;
            if *y + h <= inner.bottom() {
                p.galley(pos2(inner.left(), *y), g, c);
            }
            *y += h + 8. * u;
        };
        let body = (20. * u).clamp(12., 26.);
        let mixed = Game::ALL.into_iter().filter(|g| status.decision(g.part()).playable()).count() >= 2;
        let about = match row.act {
            Act::Arcade => "Pick any fighter you have converted and fight your way through opponents from every game, a boss last, then your fighter's own ending.",
            Act::MainGame => "One game as it shipped: its own arcade mode against its own cast, with its cutscenes and endings.",
            Act::Versus => "Fighters from every game you have converted. Each controller picks a side, up to two a side for tag and team matches. A side nobody picks is the CPU's.",
            Act::Survival => "One life against wave after wave of opponents from every game. A little health comes back between fights. How many can you beat?",
            Act::Training => "Pick a fighter, an opponent and an arena. No damage, no rounds; reset the positions whenever you like.",
            Act::Online => {
                "Fight someone on another device: both pick the same fighters and arena, then meet in a room with the same code. Only the controls travel; each side plays its own converted games."
            }
            Act::Options => "Settings for every game.",
            Act::Library => "Convert the games you own, once, on this device. Nothing is uploaded. Remove a game or add what you left out.",
            Act::Quit => "Close OpenKumite.",
            _ => "",
        };
        say(&mut y, about, body, LIGHT);
        let note = match row.act {
            Act::Arcade | Act::Survival | Act::Training if !mixed => Some(("Needs two converted games.", ORANGE)),
            Act::Arcade if !ARCADE_READY => Some(("Coming soon.", MUTED)),
            Act::Survival if !SURVIVAL_READY => Some(("Coming soon.", MUTED)),
            Act::Training if !TRAINING_READY => Some(("Coming soon.", MUTED)),
            Act::Versus | Act::Online if !mixed => Some(("Needs two converted games: convert another in MANAGE GAMES.", ORANGE)),
            _ => None,
        };
        if let Some((n, c)) = note {
            say(&mut y, n, body * 0.9, c);
        }
        y += 6. * u;
        // the games, as a strip of chips: converted ones bright
        if matches!(row.act, Act::MainGame | Act::Library | Act::Versus | Act::Arcade | Act::Survival | Act::Training | Act::Online) {
            let chip_h = (body * 1.5).max(18.);
            let mut x = inner.left();
            for g in Game::ALL {
                let has = status.present(g.part());
                let on = status.decision(g.part()).playable();
                let label = short(g);
                let gal = p.layout_no_wrap(label.into(), prose(chip_h * 0.6), if on { INK } else { MUTED });
                let w = gal.size().x + chip_h * 0.7;
                if x + w > inner.right() {
                    x = inner.left();
                    y += chip_h + 6. * u;
                }
                if y + chip_h > inner.bottom() {
                    break;
                }
                let chip = Rect::from_min_size(pos2(x, y), vec2(w, chip_h));
                if on {
                    p.rect_filled(chip, 3., if g.part() == status.main && row.act == Act::MainGame { GOLD } else { LIGHT });
                } else {
                    p.rect_stroke(chip, 3., Stroke::new(1., if has { ORANGE } else { EDGE }), egui::StrokeKind::Inside);
                }
                p.galley(chip.center() - gal.size() / 2., gal, LIGHT);
                x += w + 6. * u;
            }
        }
    }

    // ---- the side select ----

    /// The side select's frame: the controllers read, then drawn.
    pub(super) fn sides_frame(&mut self, ctx: &egui::Context, status: &Status) {
        self.sides.present[KEYS] = true;
        let mut moves: Vec<(usize, Option<Side>, bool, bool)> = Vec::new(); // (controller, step, confirm, back)
        if let Some(pads) = &mut self.gamepads {
            let held = pads.held();
            for (k, h) in held.iter().enumerate() {
                if h.is_none() {
                    // (a pad gone: back to the middle)
                    self.sides.present[k] = false;
                    self.sides.at[k] = None;
                }
            }
            for (k, b, _) in pads.poll(&self.controls) {
                if k >= SEATS {
                    continue;
                }
                self.device = Device::Pad;
                self.sides.present[k] = true;
                match b {
                    PadButton::South | PadButton::Start => moves.push((k, None, true, false)),
                    PadButton::East | PadButton::Select | PadButton::Home => moves.push((k, None, false, true)),
                    _ => {}
                }
            }
            for (k, pad) in pads.frame_pads(&self.controls).iter().enumerate() {
                let dir = pad.map_or(0, |p| i8::from(p.right) - i8::from(p.left));
                if dir != 0 && self.sides.held[k] != dir && self.sides.present[k] {
                    moves.push((k, Some(if dir < 0 { Side::Left } else { Side::Right }), false, false));
                }
                self.sides.held[k] = dir;
            }
        }
        // (the keyboard's moves before its Enter or Esc of the same frame)
        for s in std::mem::take(&mut self.side_keys) {
            moves.push((KEYS, Some(s), false, false));
        }
        for n in std::mem::take(&mut self.nav) {
            match n {
                Nav::Go => moves.push((KEYS, None, true, false)),
                Nav::Back => moves.push((KEYS, None, false, true)),
                _ => {}
            }
        }
        // a click or a tap
        if let Some(hit) = self.side_tap.take().and_then(|at| self.sides.cells.iter().rev().find(|(r, _)| r.contains(at)).map(|c| c.1)) {
            match hit {
                Hit::Side(s) => {
                    if self.sides.at[KEYS].is_some_and(|a| a.0 == s) {
                        self.sides.at[KEYS] = None;
                    } else {
                        self.sides.at[KEYS] = None;
                        self.sides.step(KEYS, s);
                    }
                }
                Hit::Middle => self.sides.at[KEYS] = None,
                Hit::Continue => moves.push((KEYS, None, true, false)),
                Hit::Back => moves.push((usize::MAX, None, false, true)),
            }
        }
        for (d, step, confirm, back) in moves {
            if let Some(s) = step {
                self.sides.step(d, s);
            } else if confirm {
                self.sides_confirm();
                return;
            } else if back {
                if d < self.sides.at.len() && self.sides.at[d].is_some() {
                    self.sides.at[d] = None;
                } else {
                    self.go(Page::Home, Some(Act::Versus), status);
                    return;
                }
            }
        }
        self.draw_sides(ctx);
    }

    fn sides_confirm(&mut self) {
        let setup = self.sides.setup();
        if let Some(pads) = &mut self.gamepads {
            pads.seats.reseat(self.sides.reseat());
        }
        self.sides.flow = Flow::Versus;
        self.sides.setup = Some(setup);
        self.commands.push(Command::Cross);
    }

    /// A key on the side select: the keyboard's own moves (true: taken).
    pub(super) fn side_key(&mut self, physical: &PhysicalKey) -> bool {
        let s = match physical {
            PhysicalKey::Code(KeyCode::ArrowLeft | KeyCode::KeyA) => Side::Left,
            PhysicalKey::Code(KeyCode::ArrowRight | KeyCode::KeyD) => Side::Right,
            PhysicalKey::Unidentified(NativeKeyCode::Android(21)) => Side::Left,
            PhysicalKey::Unidentified(NativeKeyCode::Android(22)) => Side::Right,
            _ => return false,
        };
        self.device = Device::Keys;
        self.side_keys.push(s);
        true
    }

    fn draw_sides(&mut self, ctx: &egui::Context) {
        let screen = ctx.content_rect();
        let p = ctx.layer_painter(egui::LayerId::background());
        let u = (screen.width() / 1400.).min(screen.height() / 810.).max(0.5);
        let t = self.started.elapsed().as_secs_f32();
        let bar = (screen.height() * if screen.height() > screen.width() { 0.065 } else { 0.087 }).max(34.);
        let body = Rect::from_min_max(pos2(screen.left(), screen.top() + bar), pos2(screen.right(), screen.bottom() - bar));
        let mut cells = Vec::new();
        p.rect_filled(screen, 0., INK);
        let pad = (screen.width() * 0.03).max(12.);
        // the title bar
        let head = Rect::from_min_size(screen.min, vec2(screen.width(), bar));
        let back = Rect::from_min_size(pos2(head.left() + pad * 0.6, head.top() + bar * 0.19), vec2(bar * 0.62 * 1.2, bar * 0.62));
        p.rect_filled(back, 4., PANEL);
        p.rect_stroke(back, 4., Stroke::new(1., EDGE), egui::StrokeKind::Inside);
        p.text(back.center(), Align2::CENTER_CENTER, "<", display(bar * 0.42), LIGHT);
        cells.push((back, Hit::Back));
        let logo = p.text(pos2(back.right() + pad * 0.6, head.center().y), Align2::LEFT_CENTER, "VERSUS", display(bar * 0.6), LIGHT);
        p.text(pos2(logo.right() + 18. * u, head.center().y), Align2::LEFT_CENTER, "CHOOSE A SIDE", prose((15. * u).max(11.)), GOLD);
        p.line_segment([head.left_bottom(), head.right_bottom()], Stroke::new(1., EDGE));
        // the sides
        let mid_w = body.width() * 0.24;
        let side_w = (body.width() - mid_w) / 2.;
        let seats = self.sides.seats();
        let setup = self.sides.setup();
        let label = |d: usize| -> String {
            if d == KEYS {
                match self.device {
                    Device::Touch => "TOUCH".into(),
                    Device::Pointer => "MOUSE".into(),
                    _ => "KEYBOARD".into(),
                }
            } else {
                format!("PAD {}", d + 1)
            }
        };
        for (k, side) in [Side::Left, Side::Right].into_iter().enumerate() {
            let x = if k == 0 { body.left() } else { body.right() - side_w };
            let r = Rect::from_min_size(pos2(x, body.top()), vec2(side_w, body.height()));
            let tint = cross::color(k);
            shade(&p, r, tint.gamma_multiply(0.42), tint.gamma_multiply(0.1));
            for n in 0..3 {
                let x = r.left() + r.width() * (0.3 + 0.18 * n as f32);
                p.line_segment([pos2(x, r.bottom()), pos2(x + 0.24 * r.width(), r.top())], Stroke::new(0.05 * r.width(), Color32::from_white_alpha(8)));
            }
            cells.push((r, Hit::Side(side)));
            p.text(pos2(r.center().x, r.top() + r.height() * 0.08), Align2::CENTER_CENTER, if k == 0 { "LEFT SIDE" } else { "RIGHT SIDE" }, prose((18. * u).max(12.)), LIGHT);
            for slot in 0..2 {
                let seat = k + 2 * slot;
                let b = Rect::from_min_size(pos2(r.left() + r.width() * 0.1, r.top() + r.height() * (0.16 + 0.4 * slot as f32)), vec2(r.width() * 0.8, r.height() * 0.34));
                let who = seats[seat];
                let counts = slot == 0 || setup.teams;
                p.rect_filled(b, 6., if who.is_some() { Color32::from_black_alpha(170) } else { Color32::from_black_alpha(90) });
                p.rect_stroke(b, 6., Stroke::new(if who.is_some() { 3. * u.max(0.7) } else { 1. }, if who.is_some() { tint } else { EDGE }), egui::StrokeKind::Inside);
                let badge = Rect::from_min_size(b.min + vec2(12. * u, 12. * u), vec2((b.height() * 0.36).min(b.width() * 0.24), (b.height() * 0.24).min(b.width() * 0.16)));
                p.rect_filled(badge, 3., if counts { tint } else { EDGE });
                p.text(badge.center(), Align2::CENTER_CENTER, format!("P{}", seat + 1), display(badge.height() * 0.8), INK);
                let (name, colour) = match who {
                    Some(d) => (label(d), LIGHT),
                    None if counts => ("CPU".to_string(), MUTED),
                    None => ("+ PARTNER".to_string(), Color32::from_rgb(92, 95, 110)),
                };
                let size = if who.is_some() || counts { 0.3 } else { 0.16 };
                p.text(b.center() + vec2(0., b.height() * 0.06), Align2::CENTER_CENTER, name, display((b.height() * size).min(b.width() * 0.16)), colour);
                if who == Some(KEYS) && self.device == Device::Keys {
                    let keys = if seat == 0 { "WASD · F / G" } else { "ARROWS · ENTER / BACKSPACE" };
                    p.text(pos2(b.center().x, b.bottom() - b.height() * 0.14), Align2::CENTER_CENTER, keys, prose((14. * u).max(10.)), MUTED);
                }
            }
        }
        // the middle: the controllers not on a side
        let m = Rect::from_min_size(pos2(body.left() + side_w, body.top()), vec2(mid_w, body.height()));
        cells.push((m, Hit::Middle));
        p.text(pos2(m.center().x, m.top() + m.height() * 0.08), Align2::CENTER_CENTER, "VS", display((m.height() * 0.1).min(m.width() * 0.4)), GOLD);
        let waiting: Vec<usize> = (0..=SEATS).filter(|&d| self.sides.present[d] && self.sides.at[d].is_none()).collect();
        let th = (m.height() * 0.09).min(56. * u.max(0.7));
        for (j, d) in waiting.iter().enumerate() {
            let r = Rect::from_center_size(pos2(m.center().x, m.top() + m.height() * 0.2 + j as f32 * (th + 8. * u)), vec2(m.width() * 0.86, th));
            p.rect_filled(r, 4., PANEL);
            p.rect_stroke(r, 4., Stroke::new(1., EDGE), egui::StrokeKind::Inside);
            let wob = (t * 4.).sin() * 3. * u;
            p.text(pos2(r.left() + 10. * u - wob, r.center().y), Align2::LEFT_CENTER, "<", display(th * 0.6), cross::color(0));
            p.text(r.center(), Align2::CENTER_CENTER, label(*d), display(th * 0.52), LIGHT);
            p.text(pos2(r.right() - 10. * u + wob, r.center().y), Align2::RIGHT_CENTER, ">", display(th * 0.6), cross::color(1));
        }
        let note = if self.gamepads.is_some() { "Press a button on a controller to join" } else { "" };
        let g = p.layout(note.into(), prose((14. * u).max(10.)), MUTED, m.width() * 0.9);
        p.galley(pos2(m.center().x - g.size().x / 2., m.top() + m.height() * 0.2 + waiting.len() as f32 * (th + 8. * u) + 6. * u), g, MUTED);
        // who plays whom, and go
        let go = Rect::from_center_size(pos2(m.center().x, m.bottom() - m.height() * 0.12), vec2(m.width() * 0.86, th * 1.1));
        p.text(pos2(m.center().x, go.top() - th * 0.7), Align2::CENTER_CENTER, self.sides.summary(), display((th * 0.5).min(m.width() * 0.1)), LIGHT);
        p.rect_filled(go, 4., GOLD);
        p.text(go.center(), Align2::CENTER_CENTER, "CONTINUE  >", display(go.height() * 0.5), INK);
        cells.push((go, Hit::Continue));
        // the controls
        let foot = Rect::from_min_max(pos2(screen.left(), screen.bottom() - bar), screen.max);
        p.rect_filled(foot, 0., INK);
        p.line_segment([foot.left_top(), foot.right_top()], Stroke::new(1., EDGE));
        let hint = match self.device {
            Device::Keys => "LEFT  RIGHT   Move your controller         ENTER   Continue         ESC   Back",
            Device::Pad => "LEFT  RIGHT   Move your controller         A   Continue         B   Back",
            _ => "Tap a side to play it, the middle to leave it",
        };
        p.text(pos2(foot.left() + pad, foot.center().y), Align2::LEFT_CENTER, hint, prose((16. * u).max(11.)), MUTED);
        p.text(pos2(foot.right() - pad, foot.center().y), Align2::RIGHT_CENTER, "An empty side is the CPU", prose((16. * u).max(11.)), GOLD);
        self.sides.cells = cells;
    }
}

/// The picker's colours (cross/paint.rs).
const INK: Color32 = Color32::from_rgb(13, 14, 20);
const EDGE: Color32 = Color32::from_rgb(54, 57, 70);
const PANEL: Color32 = Color32::from_rgb(32, 34, 45);
const MUTED: Color32 = Color32::from_rgb(181, 183, 198);
const LIGHT: Color32 = Color32::from_rgb(251, 250, 248);

/// The picker's small text: the proportional face (cross/paint.rs).
fn prose(size: f32) -> FontId {
    FontId::proportional(size)
}

fn short(game: Game) -> &'static str {
    match game {
        Game::T3 => "TEKKEN 3",
        Game::Ttt => "TAG",
        Game::T4 => "TEKKEN 4",
        Game::Vf4 => "VF4 EVO",
        Game::Doa2 => "DOA2",
        Game::Tobal2 => "TOBAL 2",
        Game::Sc1 => "SOULCALIBUR",
        Game::Sc2 => "SOULCALIBUR II",
        Game::Br1 => "BR1",
        Game::Br2 => "BR2",
        Game::Br3 => "BR3",
    }
}

fn shade(p: &egui::Painter, r: Rect, a: Color32, b: Color32) {
    let mut mesh = egui::Mesh::default();
    for (q, c) in [(r.left_top(), a), (r.right_top(), a), (r.right_bottom(), b), (r.left_bottom(), b)] {
        mesh.colored_vertex(q, c)
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(2, 3, 0);
    p.add(mesh);
}

/// HOME's background: the picker's ink, a gold haze from the top, slow streaks across.
fn backdrop_ink(p: &egui::Painter, screen: Rect, body: Rect, t: f32) {
    p.rect_filled(screen, 0., INK);
    shade(p, body, Color32::from_rgb(38, 32, 22), INK);
    for n in 0..4 {
        let w = body.width();
        let x = body.left() + ((0.18 * n as f32 + t * 0.012 * (1. + n as f32 * 0.3)).fract() * 1.4 - 0.2) * w;
        p.line_segment([pos2(x, body.bottom()), pos2(x + 0.22 * w, body.top())], Stroke::new(0.05 * w, Color32::from_white_alpha(5)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sides_make_the_match() {
        let mut s = Sides::default();
        assert_eq!(s.setup(), Setup { count: 2, teams: false, cpu: [true; 4] });
        assert_eq!(s.summary(), "CPU   VS   CPU");
        // pad 2 goes left, the keyboard right: P1 is pad 2, P2 the keyboard
        assert!(s.step(1, Side::Left));
        assert!(s.step(KEYS, Side::Right));
        assert_eq!(s.seats(), [Some(1), Some(KEYS), None, None]);
        assert_eq!(s.setup().cpu, [false, false, true, true]);
        assert_eq!(s.reseat(), [1, 0, 2, 3]);
        // two on the left: two against two, the right's partner the CPU
        assert!(s.step(0, Side::Left));
        assert!(!s.step(2, Side::Left));
        let up = s.setup();
        assert!(up.teams && up.count == 4);
        assert_eq!(up.cpu, [false, false, false, true]);
        assert_eq!(s.summary(), "P1 + P3   VS   P2 + CPU");
        assert_eq!(s.reseat(), [2, 0, 1, 3]);
        // back to the middle
        assert!(s.step(0, Side::Right));
        assert_eq!(s.setup().count, 2);
        // the keyboard keeps the top box of its side
        assert!(s.step(3, Side::Right));
        assert_eq!(s.seats()[1], Some(KEYS));
    }
}
