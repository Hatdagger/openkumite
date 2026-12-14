//! The 4-fighter modes' screens (engine addition, `multi`): the engine's own screens between the title and the
//! fights, drawn with the game's pictures (the title's background and menu bars, the select sets' faces, name plates
//! and stage pictures) and its fonts:
//!
//! - the entry: on the title's main menu (its five-item menu running) SELECT on pad 1 opens the modes; a hint is
//!   drawn there (`multi_hint`);
//! - `Screen::MultiMode`: 2 VS 2, FREE FOR ALL with 3 or with 4 (up / down, CROSS or START to take, TRIANGLE back to
//!   the title);
//! - `Screen::MultiSelect`: the fighters of the slots in use. Pad k plays slot k: pad 1 is in, another connected pad
//!   joins with START (TRIANGLE leaves before its pick); each human moves its cursor over the 14 faces and the random
//!   one, L1 / R1 the costume, CROSS takes it, TRIANGLE takes it back. The slots no pad joined are the computer's:
//!   the first human picks them in order after its own (SELECT: the rest at random). Everyone picked: the stage;
//! - `Screen::MultiStage`: the game's stages 1..9 or a random one (left / right; CROSS or START; TRIANGLE back);
//! - the fight (`Machine::multi_fight_start`); its end comes here instead of the game's arcade flow
//!   (`multi_result_take`);
//! - `Screen::MultiResult`: the winner (the fighter, or the team), then REMATCH / CHARACTER SELECT / TITLE.
//!
//! Each screen is one task of the engine's (`UPDATE_MULTI_MENU`) that ends when the screen does; the front end
//! (`title::front_frame`) then starts the screen it chose (`MultiMenu::next`).
//!
//! State: `Machine::multi_menu` (the choices between the screens), the task in the RAM

use super::Machine;
use super::multi::{MultiFight, MultiMode};
use super::ram_map::PADS;
use super::task;
use super::title::Screen;

/// The engine's screen task's update (not a program address: `Machine::update` runs `update_multi_menu`).
pub const UPDATE_MULTI_MENU: u32 = 0xe000_0002;

/// The pads' buttons (the game's bits, `menu::button`).
const B_L1: u16 = 4;
const B_R1: u16 = 8;
const B_TRIANGLE: u16 = 0x10;
const B_CROSS: u16 = 0x40;
const B_SELECT: u16 = 0x100;
const B_START: u16 = 0x800;
const B_UP: u16 = 0x1000;
const B_RIGHT: u16 = 0x2000;
const B_DOWN: u16 = 0x4000;
const B_LEFT: u16 = 0x8000;

/// The program's data the screens read: the screen's offset, the characters in the menus' order, the stages' names
/// (0x20 each), its texts (CHARACTER SELECT, STAGE SELECT, STAGE %d "%s", COSTUME).
const SCREEN_OFFSET: u32 = 0x001f_41b8;
const ORDER: u32 = 0x001f_8a78;
const STAGE_NAMES: u32 = 0x001f_8c88;
const T_CHARACTER_SELECT: u32 = 0x0020_6f18;
const T_STAGE_SELECT: u32 = 0x0020_6f30;
const T_STAGE_N: u32 = 0x0020_6f60;
const T_COSTUME: u32 = 0x0020_d788;
/// The screen's state byte (`ram_map::SCREEN_STATE`), the game mode word.
const SCREEN_STATE: u32 = super::ram_map::SCREEN_STATE;
const GAME_MODE: u32 = super::ram_map::GAME_MODE;
/// The screen fade's kind, frame and length (`prog::w4a` 0x12c6c8), the screens' fade in.
const FADE: u32 = 0x001f_4270;
const FADE_FRAMES: u32 = 16;
/// The game's state of its modes the 4-fighter fights change (the arcade's lists and ladder, the battle manager's
/// words, the players' records, the fighters' table): kept from the title and given back to it, so that its own
/// modes start as from the title.
const MODE_STATE: (u32, u32) = (0x001f_5080, 0x580);
/// A place for the screens' texts above the pool (as `options`).
const SCRATCH: u32 = 0x01ed_fe00;

/// The title's set: the main menu's background (image 10), its circle (3), its menu bars (12: the plain one above,
/// the lit one below).
const IMG_BACKGROUND: u32 = 10;
const IMG_CIRCLE: u32 = 3;
const IMG_BARS: u32 = 12;
/// The select's set: the fighters' name plates (images 10 and 11, 224 x 64 cells, two columns of four).
const IMG_PLATES: [u32; 2] = [10, 11];
/// The easy select's set: the faces (image 0, 32 x 32 by character number - 1), the frame (3).
const IMG_FACES: u32 = 0;
/// The stage select's set: stage k's picture image 3 + k, the random one 13, the arrow 2.
const IMG_STAGE_RANDOM: u32 = 13;
const IMG_ARROW: u32 = 2;

/// Each character's name plate in the select's set (by the game's character number 1..=14): image (0 / 1), column,
/// row; and the random one's.
const PLATES: [(usize, i32, i32); 14] =
    [(0, 0, 1), (1, 0, 0), (0, 1, 0), (0, 1, 3), (0, 1, 1), (0, 0, 2), (1, 0, 1), (1, 1, 0), (1, 1, 1), (0, 1, 2), (0, 0, 3), (0, 0, 0), (1, 1, 2), (1, 0, 3)];
const PLATE_RANDOM: (usize, i32, i32) = (1, 1, 3);

/// The players' colours (RGBA as the 2D draws take them, 0x80 = 1): P1 red, P2 blue, P3 green, P4 yellow.
const PLAYER_RGBA: [[u8; 4]; 4] = [[0x80, 0x20, 0x20, 0x80], [0x28, 0x40, 0x80, 0x80], [0x20, 0x80, 0x28, 0x80], [0x80, 0x78, 0x10, 0x80]];
const WHITE: u32 = 0x8080_8080;
const GREY: u32 = 0x8060_6060;

/// The modes' list (MultiMode's items): the mode and the fighters.
const MODES: [(MultiMode, usize); 3] = [(MultiMode::Team2v2, 4), (MultiMode::FreeForAll, 3), (MultiMode::FreeForAll, 4)];
/// The faces' grid: 14 characters (the menus' order) and the random one, 8 columns.
const CELLS: usize = 15;
const COLUMNS: usize = 8;
const RANDOM_CELL: usize = 14;
/// The frames everyone's picks stay on screen before the stage select.
const READY_FRAMES: u32 = 40;

/// How a 4-fighter match ended (`MultiMenu::result`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Winner {
    /// FREE FOR ALL: the slot that won
    Slot(usize),
    /// 2 VS 2: the team (0: slots 0 + 2, 1: slots 1 + 3)
    Team(usize),
    Draw,
}

/// The 4-fighter modes' choices between their screens (`Machine::multi_menu`).
#[derive(Clone, Debug, Default)]
pub struct MultiMenu {
    /// the screen to start when the current one's task ends
    pub next: Option<Screen>,
    /// the fight to start (the next screen is the fight)
    pub fight: Option<MultiFight>,
    /// the modes' cursor and the mode taken (its index in `MODES`)
    mode_cursor: usize,
    mode: usize,
    /// by slot: a pad plays it, its pick (character, costume), its cursor on the grid, its costume
    human: [bool; 4],
    pick: [Option<(u32, u8)>; 4],
    cursor: [usize; 4],
    costume: [u8; 4],
    /// the frames everyone has picked
    ready: u32,
    /// the stage's cursor (0 random, 1..9)
    stage_cursor: u32,
    /// the last fight (a rematch's), its stage random
    last: Option<MultiFight>,
    /// the last match's end and its wins by slot (FREE FOR ALL: rounds won; 2 VS 2: the team's rounds won)
    result: Option<(Winner, [u16; 4])>,
    result_cursor: usize,
    /// the screen's frames
    frame: u32,
    /// the game's modes' words and players' records as the title left them (`MODE_STATE`), given back when the
    /// modes go back to the title
    saved: Vec<u8>,
}

impl MultiMenu {
    /// The mode taken and its fighters.
    fn mode(&self) -> (MultiMode, usize) {
        MODES[self.mode.min(MODES.len() - 1)]
    }
}

/// A pad's held, pressed and repeating buttons, None when not connected.
fn pad(m: &Machine, k: usize) -> Option<(u16, u16, u16)> {
    let p = PADS + 0x40 * k as u32;
    if m.ram.ri16(p) < 0 {
        return None;
    }
    Some((m.ram.r16(p + 0xa), m.ram.r16(p + 0xc), m.ram.r16(p + 0x10)))
}

impl Machine {
    /// Whether the title's main menu is up: its five-item menu (one column of five) running and not chosen yet.
    pub(super) fn title_main_menu(&self) -> bool {
        let head = super::ram_map::TASK_HEAD;
        let mut node = self.ram.r32(head);
        let mut guard = 0;
        while node != head && guard < 100_000 {
            let d = node + 0x10;
            if self.ram.r32(node + 8) == super::menu::UPDATE_MENU
                && self.ram.r32(d) == 1
                && self.ram.r32(d + 0x20) == 1
                && self.ram.r32(d + 0x24) == 5
                && self.ram.r32(d + 4) & 0x1c_0000 == 0
            {
                return true;
            }
            node = self.ram.r32(node);
            guard += 1;
        }
        false
    }

    /// The main menu's hint: SELECT opens the 4-fighter modes.
    pub(super) fn multi_hint(&mut self) {
        self.mm_text_centred(1, b"SELECT: MULTI BATTLE", 320.0, 418.0, 0.6, 0x8060_6060);
    }

    /// The modes entered from the title: the game's modes' state kept (`MODE_STATE`).
    pub(super) fn multi_menu_enter(&mut self) {
        self.multi_menu.saved = self.ram.slice(MODE_STATE.0, MODE_STATE.1 as usize).to_vec();
    }

    /// The modes left for the title: the game's modes' state as the title left it.
    pub(super) fn multi_menu_leave(&mut self) {
        let saved = std::mem::take(&mut self.multi_menu.saved);
        if saved.len() == MODE_STATE.1 as usize {
            self.ram.write(MODE_STATE.0, &saved);
        }
        self.multi_menu.result = None;
        self.multi_menu.last = None;
    }

    /// One of the modes' screens started (the front end's memory reset done): the shared UI set, the pictures it
    /// shows, the title's mode words, its task.
    pub(super) fn multi_screen_start(&mut self, screen: Screen) -> u32 {
        self.screen = screen;
        self.screen_setup();
        self.texset_load("isshiki/title", 0x10);
        match screen {
            Screen::MultiSelect | Screen::MultiResult => {
                self.texset_load("isshiki/easysel", 0x10);
                self.texset_load("isshiki/chrsel", 0x10);
            }
            Screen::MultiStage => {
                self.texset_load("isshiki/stgsel", 0x10);
            }
            _ => {}
        }
        self.title_mode_words();
        // not shown as a game screen (the game's flow and the players' overlays stay idle)
        self.ram.w8(SCREEN_STATE, 0);
        // the screen fades in from black (the overlays task's fade, 0x12c6c8: kind 1, its frame, its length; a
        // fight's end leaves it black)
        self.ram.wi32(FADE, 1);
        self.ram.w32(FADE + 4, 0);
        self.ram.w32(FADE + 8, FADE_FRAMES);
        self.multi_menu.frame = 0;
        self.multi_menu.ready = 0;
        let t = task::create(&mut self.ram, 0x19, UPDATE_MULTI_MENU, 0x10);
        if t != 0 {
            self.ram.w32(t, 0);
        }
        log::info!("br3 multi: screen {screen:?}");
        t
    }

    /// The modes' screen task (`UPDATE_MULTI_MENU`): message bit 1 ends it; each frame its screen's step and
    /// picture; it ends (and the front end goes on to `MultiMenu::next`) once the screen chose.
    pub fn update_multi_menu(&mut self, t: u32, msg: u32) -> bool {
        if msg != 0 {
            if msg & 1 != 0 {
                task::remove(&mut self.ram, t);
                return true;
            }
            return false;
        }
        self.mm_background();
        match self.screen {
            Screen::MultiMode => self.mm_mode_frame(),
            Screen::MultiSelect => self.mm_select_frame(),
            Screen::MultiStage => self.mm_stage_frame(),
            Screen::MultiResult => self.mm_result_frame(),
            _ => {}
        }
        self.multi_menu.frame += 1;
        if self.multi_menu.next.is_some() {
            task::remove(&mut self.ram, t);
        }
        false
    }

    /// The fight chosen started (`multi_fight_start`): the game's state as at its start (the players' records), the
    /// arcade's words, a random stage drawn.
    pub(super) fn multi_menu_fight(&mut self, mut mf: MultiFight) -> u32 {
        self.multi_menu.last = Some(mf);
        if mf.stage == 0 {
            mf.stage = 1 + (self.rand() >> 8) % 9;
        }
        self.flow_defaults();
        self.ram.w16(GAME_MODE, 2);
        log::info!("br3 multi: fight {mf:?}");
        self.multi_fight_start(mf)
    }

    /// A 4-fighter fight's screen ended: its result kept for the result screen (FREE FOR ALL: the slot with the
    /// most rounds won; 2 VS 2: the team with the most rounds won).
    pub(super) fn multi_result_take(&mut self) {
        let Some(st) = self.multi.as_ref() else { return };
        let result = match st.mode {
            MultiMode::FreeForAll => {
                let wins = st.wins;
                let best = *wins.iter().max().unwrap_or(&0);
                let top: Vec<usize> = (0..4).filter(|&k| wins[k] == best && best > 0).collect();
                let w = if top.len() == 1 { Winner::Slot(top[0]) } else { Winner::Draw };
                (w, wins)
            }
            MultiMode::Team2v2 => {
                let [w0, w1] = st.team_wins;
                let w = if w0 > w1 {
                    Winner::Team(0)
                } else if w1 > w0 {
                    Winner::Team(1)
                } else {
                    Winner::Draw
                };
                (w, [w0, w1, w0, w1])
            }
        };
        log::info!("br3 multi: match over: {result:?}");
        self.multi_menu.result = Some(result);
        self.multi_menu.result_cursor = 0;
    }

    // ---- the screens

    /// The modes' list.
    fn mm_mode_frame(&mut self) {
        self.mm_title(b"MULTI BATTLE");
        let names: [&[u8]; 3] = [b"2 VS 2", b"FREE FOR ALL 3", b"FREE FOR ALL 4"];
        let cur = self.multi_menu.mode_cursor;
        for (i, name) in names.iter().enumerate() {
            let y = 160.0 + 72.0 * i as f32;
            self.mm_bar(330.0, y, i == cur);
            self.mm_text_centred(1, name, 350.0, y - 2.0, 1.1, if i == cur { WHITE } else { GREY });
        }
        let sub: &[u8] = match MODES[cur] {
            (MultiMode::Team2v2, _) => b"P1 + P3  VS  P2 + P4",
            (_, 3) => b"3 FIGHTERS, EACH ON THEIR OWN",
            _ => b"4 FIGHTERS, EACH ON THEIR OWN",
        };
        self.mm_text_centred(1, sub, 320.0, 360.0, 0.7, WHITE);
        self.mm_help(b"\xb2 OK   \xb4 BACK");
        let Some((_, pressed, repeat)) = pad(self, 0) else { return };
        if repeat & B_UP != 0 {
            self.play_sound(0x300, 10);
            self.multi_menu.mode_cursor = (cur + MODES.len() - 1) % MODES.len();
        }
        if repeat & B_DOWN != 0 {
            self.play_sound(0x300, 10);
            self.multi_menu.mode_cursor = (cur + 1) % MODES.len();
        }
        if pressed & (B_CROSS | B_START) != 0 {
            self.play_sound(0x300, 9);
            self.multi_menu.mode = self.multi_menu.mode_cursor;
            self.mm_select_reset(true);
            self.multi_menu.next = Some(Screen::MultiSelect);
        } else if pressed & B_TRIANGLE != 0 {
            self.play_sound(0x300, 9);
            self.multi_menu.next = Some(Screen::Title);
        }
    }

    /// The character select made ready: the picks cleared (`fresh`: only pad 1 in, the cursors on their first
    /// faces; else the humans and cursors kept).
    fn mm_select_reset(&mut self, fresh: bool) {
        let mm = &mut self.multi_menu;
        mm.pick = [None; 4];
        mm.ready = 0;
        if fresh {
            mm.human = [true, false, false, false];
            mm.cursor = [0, 1, 2, 3];
            mm.costume = [0; 4];
        }
    }

    /// The character select's step and picture.
    fn mm_select_frame(&mut self) {
        let (mode, n) = self.multi_menu.mode();
        // joins: a connected pad k (slot k in use) pressing START
        for k in 1..n {
            if let Some((_, pressed, _)) = pad(self, k)
                && pressed & B_START != 0
                && !self.multi_menu.human[k]
            {
                self.play_sound(0x300, 9);
                let mm = &mut self.multi_menu;
                mm.human[k] = true;
                mm.pick[k] = None;
                mm.ready = 0;
            }
        }
        // the first human picks the computer's slots after its own
        let first = (0..n).find(|&k| self.multi_menu.human[k]).unwrap_or(0);
        let target_of = |mm: &MultiMenu, k: usize| -> Option<usize> {
            if mm.pick[k].is_none() {
                return Some(k);
            }
            if k != first {
                return None;
            }
            (0..n).find(|&j| !mm.human[j] && mm.pick[j].is_none())
        };
        let mut back = false;
        for k in 0..n {
            if !self.multi_menu.human[k] {
                continue;
            }
            let Some((_, pressed, repeat)) = pad(self, k) else { continue };
            let target = target_of(&self.multi_menu, k);
            if let Some(tg) = target {
                let mut c = self.multi_menu.cursor[k];
                let (col, row) = (c % COLUMNS, c / COLUMNS);
                let rows = CELLS.div_ceil(COLUMNS);
                let width = |r: usize| if r + 1 == rows { CELLS - COLUMNS * r } else { COLUMNS };
                if repeat & B_LEFT != 0 {
                    c = row * COLUMNS + (col + width(row) - 1) % width(row);
                }
                if repeat & B_RIGHT != 0 {
                    c = row * COLUMNS + (col + 1) % width(row);
                }
                if repeat & (B_UP | B_DOWN) != 0 {
                    let r = (row + 1) % rows;
                    c = r * COLUMNS + col.min(width(r) - 1);
                }
                if c != self.multi_menu.cursor[k] {
                    self.play_sound(0x300, 10);
                    self.multi_menu.cursor[k] = c;
                }
                if pressed & (B_L1 | B_R1) != 0 {
                    self.play_sound(0x300, 0xb);
                    let s = self.multi_menu.costume[tg];
                    self.multi_menu.costume[tg] = if pressed & B_R1 != 0 { (s + 1) % 3 } else { (s + 2) % 3 };
                }
                if pressed & B_CROSS != 0 || (k == 0 && pressed & B_START != 0) {
                    self.play_sound(0x300, 9);
                    let ch = self.mm_cell_character(c);
                    let costume = self.multi_menu.costume[tg];
                    self.multi_menu.pick[tg] = Some((ch, costume));
                    continue;
                }
                if k == first && tg != k && pressed & B_SELECT != 0 {
                    self.play_sound(0x300, 9);
                    for j in 0..n {
                        if !self.multi_menu.human[j] && self.multi_menu.pick[j].is_none() {
                            let ch = self.mm_cell_character(RANDOM_CELL);
                            let costume = (self.rand() >> 8) as u8 % 3;
                            self.multi_menu.pick[j] = Some((ch, costume));
                        }
                    }
                    continue;
                }
            }
            if pressed & B_TRIANGLE != 0 {
                self.play_sound(0x300, 9);
                let mm = &mut self.multi_menu;
                mm.ready = 0;
                // back: the last computer pick of the first human, its own pick, leaving (pads 2..4), the modes (pad 1)
                if k == first
                    && let Some(j) = (0..n).rev().find(|&j| !mm.human[j] && mm.pick[j].is_some())
                {
                    mm.pick[j] = None;
                } else if mm.pick[k].is_some() {
                    mm.pick[k] = None;
                } else if k > 0 {
                    mm.human[k] = false;
                } else {
                    back = true;
                }
            }
        }
        if back {
            self.multi_menu.next = Some(Screen::MultiMode);
        }
        let all = (0..n).all(|k| self.multi_menu.pick[k].is_some());
        if all {
            self.multi_menu.ready += 1;
            if self.multi_menu.ready >= READY_FRAMES && self.multi_menu.next.is_none() {
                self.multi_menu.next = Some(Screen::MultiStage);
            }
        } else {
            self.multi_menu.ready = 0;
        }
        self.mm_select_draw(mode, n, first);
    }

    /// The game's character number of a grid cell (the menus' order; the random cell a random one of the 14).
    fn mm_cell_character(&mut self, c: usize) -> u32 {
        if c >= RANDOM_CELL {
            let i = 1 + (self.rand() >> 8) % 14;
            return self.ram.r8(ORDER + i) as u32;
        }
        self.ram.r8(ORDER + 1 + c as u32) as u32
    }

    /// A grid cell's centre.
    fn mm_cell_at(c: usize) -> (f32, f32) {
        let (col, row) = (c % COLUMNS, c / COLUMNS);
        let x0 = 320.0 - (COLUMNS as f32 - 1.0) * 26.0;
        let x = x0 + 52.0 * col as f32 + if row == 1 { 26.0 } else { 0.0 };
        (x, 104.0 + 54.0 * row as f32)
    }

    /// The character select's picture: the title, the grid of faces with the players' cursors, a panel per slot.
    fn mm_select_draw(&mut self, mode: MultiMode, n: usize, first: usize) {
        self.mm_title_at(T_CHARACTER_SELECT, 40.0);
        let faces = self.mm_image("isshiki/easysel", IMG_FACES);
        for c in 0..CELLS {
            let (x, y) = Self::mm_cell_at(c);
            self.mm_rect(x, y, 48.0, 48.0, [0x10, 0x10, 0x18, 0x60]);
            if c == RANDOM_CELL {
                self.mm_text_centred(2, b"?", x, y - 12.0, 0.9, WHITE);
            } else {
                let ch = self.ram.r8(ORDER + 1 + c as u32) as i32;
                let k = ch - 1;
                self.mm_pic(faces, [k % 4 * 32, k / 4 * 32, 32, 32], x, y, 44.0, 44.0, WHITE);
            }
        }
        // the cursors (the slot each one picks for)
        let frame = self.multi_menu.frame;
        for k in (0..n).rev() {
            if !self.multi_menu.human[k] {
                continue;
            }
            let mm = &self.multi_menu;
            let picking = mm.pick[k].is_none() || (k == first && (0..n).any(|j| !mm.human[j] && mm.pick[j].is_none()));
            if !picking {
                continue;
            }
            let (x, y) = Self::mm_cell_at(mm.cursor[k]);
            let mut rgba = PLAYER_RGBA[k];
            rgba[3] = if (frame / 8).is_multiple_of(2) { 0x80 } else { 0x60 };
            let d = 2.0 * k as f32;
            self.mm_frame(x, y, 52.0 + d, 52.0 + d, 3.0, rgba);
        }
        // the slots' panels
        for k in 0..n {
            let cx = 320.0 + (k as f32 - (n as f32 - 1.0) / 2.0) * 156.0;
            self.mm_slot_panel(k, cx, mode, first);
        }
        if self.multi_menu.ready > 0 {
            self.mm_text_centred(2, b"READY", 320.0, 196.0, 0.8, WHITE);
        }
        let help: &[u8] = if (0..n).any(|j| !self.multi_menu.human[j] && self.multi_menu.pick[j].is_none()) && self.multi_menu.pick[first].is_some() {
            b"\xb2 OK  \xb4 BACK  L1/R1 COLOR  SELECT: RANDOM CPU"
        } else {
            b"\xb2 OK  \xb4 BACK  L1/R1 COLOR  START: JOIN"
        };
        self.mm_help(help);
    }

    /// Slot `k`'s panel centred at x `cx`: P1..P4 and HUMAN / CPU, its team (2 VS 2), the face and name plate of its
    /// pick (or what its picker's cursor is on), the costume, OK when picked.
    fn mm_slot_panel(&mut self, k: usize, cx: f32, mode: MultiMode, first: usize) {
        let mm = self.multi_menu.clone();
        let (_, n) = mm.mode();
        let mut rgba = PLAYER_RGBA[k];
        rgba[3] = 0x50;
        self.mm_rect(cx, 330.0, 148.0, 176.0, [0x08, 0x08, 0x10, 0x60]);
        self.mm_rect(cx, 252.0, 148.0, 20.0, rgba);
        let label = format!("P{} {}", k + 1, if mm.human[k] { "HUMAN" } else { "CPU" });
        self.mm_text_centred(1, label.as_bytes(), cx, 244.0, 0.6, WHITE);
        if mode == MultiMode::Team2v2 {
            let team = format!("TEAM {}", k % 2 + 1);
            self.mm_text_centred(1, team.as_bytes(), cx, 268.0, 0.5, GREY);
        }
        // what to show: the pick, else the cursor of whoever picks for this slot
        let picker = if mm.human[k] {
            Some(k)
        } else {
            let next_cpu = (0..n).find(|&j| !mm.human[j] && mm.pick[j].is_none());
            (mm.pick[first].is_some() && next_cpu == Some(k)).then_some(first)
        };
        let shown: Option<(Option<u32>, u8)> = match (mm.pick[k], picker) {
            (Some((ch, cs)), _) => Some((Some(ch), cs)),
            (None, Some(p)) => {
                let c = mm.cursor[p];
                let ch = (c < RANDOM_CELL).then(|| self.ram.r8(ORDER + 1 + c as u32) as u32);
                Some((ch, mm.costume[k]))
            }
            _ => None,
        };
        match shown {
            Some((ch, costume)) => {
                if let Some(ch) = ch {
                    let faces = self.mm_image("isshiki/easysel", IMG_FACES);
                    let f = ch as i32 - 1;
                    self.mm_pic(faces, [f % 4 * 32, f / 4 * 32, 32, 32], cx, 306.0, 56.0, 56.0, WHITE);
                } else {
                    self.mm_text_centred(2, b"?", cx, 290.0, 1.0, WHITE);
                }
                let (img, col, row) = ch.map_or(PLATE_RANDOM, |c| PLATES[(c as usize - 1).min(13)]);
                let plates = self.mm_image("isshiki/chrsel", IMG_PLATES[img]);
                self.mm_pic(plates, [col * 224, row * 64, 224, 64], cx, 360.0, 144.0, 42.0, WHITE);
                let cs = format!("{}", costume + 1);
                self.mm_text_ram_centred(1, T_COSTUME, cs.as_bytes(), cx, 386.0, 0.5, GREY);
                if mm.pick[k].is_some() {
                    self.mm_text_centred(2, b"OK", cx, 400.0, 0.7, WHITE);
                }
            }
            None => {
                let text: &[u8] = if pad(self, k).is_some() { b"START: JOIN" } else { b"CPU" };
                self.mm_text_centred(1, text, cx, 340.0, 0.6, GREY);
            }
        }
    }

    /// The stage select's step and picture.
    fn mm_stage_frame(&mut self) {
        self.mm_title_at(T_STAGE_SELECT, 40.0);
        let st = self.multi_menu.stage_cursor.min(9);
        let img = if st == 0 { IMG_STAGE_RANDOM } else { 3 + st };
        let pic = self.mm_image("isshiki/stgsel", img);
        self.mm_pic(pic, [0, 0, 320, 192], 320.0, 216.0, 400.0, 240.0, WHITE);
        let arrow = self.mm_image("isshiki/stgsel", IMG_ARROW);
        let pulse = if (self.multi_menu.frame / 10).is_multiple_of(2) { 0x80 } else { 0x50 };
        self.mm_pic_flags(arrow, [0, 0, 64, 64], 84.0, 216.0, 48.0, 64.0, [0x80, 0x80, 0x80, pulse], 0);
        self.mm_pic_flags(arrow, [0, 0, 64, 64], 556.0, 216.0, 48.0, 64.0, [0x80, 0x80, 0x80, pulse], 0x20);
        let name = self.ram.cstr(STAGE_NAMES + 0x20 * st);
        let text = if st == 0 { name.into_bytes() } else { self.ram.cstr(T_STAGE_N).replacen("%d", &st.to_string(), 1).replace("%s", &name).into_bytes() };
        self.mm_text_centred(1, &text, 320.0, 354.0, 0.75, WHITE);
        self.mm_help(b"\xb2 OK   \xb4 BACK");
        let Some((_, pressed, repeat)) = pad(self, 0) else { return };
        if repeat & B_LEFT != 0 {
            self.play_sound(0x300, 0xb);
            self.multi_menu.stage_cursor = if st == 0 { 9 } else { st - 1 };
        }
        if repeat & B_RIGHT != 0 {
            self.play_sound(0x300, 0xb);
            self.multi_menu.stage_cursor = if st >= 9 { 0 } else { st + 1 };
        }
        if pressed & (B_CROSS | B_START) != 0 {
            self.play_sound(0x300, 9);
            let (mode, n) = self.multi_menu.mode();
            let mm = &self.multi_menu;
            let mut fighters = [None; 4];
            fighters[..n].copy_from_slice(&mm.pick[..n]);
            let mut human = [false; 4];
            human[..n].copy_from_slice(&mm.human[..n]);
            self.multi_menu.fight = Some(MultiFight { mode, fighters, human, stage: st });
            self.multi_menu.next = Some(Screen::Fight);
        } else if pressed & B_TRIANGLE != 0 {
            self.play_sound(0x300, 9);
            self.mm_select_reset(false);
            self.multi_menu.next = Some(Screen::MultiSelect);
        }
    }

    /// The result screen's step and picture: the winner, every slot's rounds, the three choices.
    fn mm_result_frame(&mut self) {
        let Some((winner, wins)) = self.multi_menu.result else {
            self.multi_menu.next = Some(Screen::Title);
            return;
        };
        let Some(last) = self.multi_menu.last else {
            self.multi_menu.next = Some(Screen::Title);
            return;
        };
        let title = match winner {
            Winner::Slot(k) => format!("P{} WINS", k + 1),
            Winner::Team(t) => format!("TEAM {} WINS", t + 1),
            Winner::Draw => "DRAW".to_string(),
        };
        self.mm_title(title.as_bytes());
        let won = |k: usize| match winner {
            Winner::Slot(w) => w == k,
            Winner::Team(t) => k % 2 == t,
            Winner::Draw => false,
        };
        let slots: Vec<usize> = (0..4).filter(|&k| last.fighters[k].is_some()).collect();
        let n = slots.len();
        for (i, &k) in slots.iter().enumerate() {
            let Some((ch, _)) = last.fighters[k] else { continue };
            let cx = 320.0 + (i as f32 - (n as f32 - 1.0) / 2.0) * 150.0;
            let a = if won(k) { 0x80 } else { 0x40 };
            let mut rgba = PLAYER_RGBA[k];
            rgba[3] = 0x50;
            self.mm_rect(cx, 102.0, 140.0, 20.0, rgba);
            let label = format!("P{} {}", k + 1, if last.human[k] { "HUMAN" } else { "CPU" });
            self.mm_text_centred(1, label.as_bytes(), cx, 94.0, 0.55, WHITE);
            let faces = self.mm_image("isshiki/easysel", IMG_FACES);
            let f = ch as i32 - 1;
            let size = if won(k) { 72.0 } else { 56.0 };
            self.mm_pic(faces, [f % 4 * 32, f / 4 * 32, 32, 32], cx, 156.0, size, size, u32::from_le_bytes([0x80, 0x80, 0x80, a]));
            let (img, col, row) = PLATES[(ch as usize - 1).min(13)];
            let plates = self.mm_image("isshiki/chrsel", IMG_PLATES[img]);
            self.mm_pic(plates, [col * 224, row * 64, 224, 64], cx, 214.0, 140.0, 40.0, u32::from_le_bytes([0x80, 0x80, 0x80, a]));
            let rounds = format!("{} {}", wins[k], if wins[k] == 1 { "ROUND" } else { "ROUNDS" });
            self.mm_text_centred(1, rounds.as_bytes(), cx, 236.0, 0.5, if won(k) { WHITE } else { GREY });
        }
        let items: [(Option<&[u8]>, Option<u32>); 3] = [(Some(b"REMATCH"), None), (None, Some(T_CHARACTER_SELECT)), (Some(b"TITLE"), None)];
        let cur = self.multi_menu.result_cursor;
        for (i, (text, ram)) in items.iter().enumerate() {
            let y = 284.0 + 54.0 * i as f32;
            self.mm_bar(330.0, y, i == cur);
            let colour = if i == cur { WHITE } else { GREY };
            match (text, ram) {
                (Some(t), _) => self.mm_text_centred(1, t, 350.0, y - 4.0, 0.75, colour),
                (_, Some(a)) => self.mm_text_ram_centred(1, *a, b"", 350.0, y - 4.0, 0.75, colour),
                _ => {}
            }
        }
        self.mm_help(b"\xb2 OK");
        // a moment before the choice takes the pad (the fight's buttons still held)
        if self.multi_menu.frame < 30 {
            return;
        }
        let Some((_, pressed, repeat)) = pad(self, 0) else { return };
        if repeat & B_UP != 0 {
            self.play_sound(0x300, 10);
            self.multi_menu.result_cursor = (cur + 2) % 3;
        }
        if repeat & B_DOWN != 0 {
            self.play_sound(0x300, 10);
            self.multi_menu.result_cursor = (cur + 1) % 3;
        }
        if pressed & (B_CROSS | B_START) != 0 {
            self.play_sound(0x300, 9);
            match cur {
                0 => {
                    self.multi_menu.fight = Some(last);
                    self.multi_menu.next = Some(Screen::Fight);
                }
                1 => {
                    // the cursors on the last picks
                    for k in 0..4 {
                        if let Some((ch, cs)) = last.fighters[k] {
                            let c = (0..RANDOM_CELL).find(|&c| self.ram.r8(ORDER + 1 + c as u32) as u32 == ch).unwrap_or(0);
                            self.multi_menu.cursor[k] = c;
                            self.multi_menu.costume[k] = cs;
                        }
                    }
                    self.mm_select_reset(false);
                    self.multi_menu.next = Some(Screen::MultiSelect);
                }
                _ => self.multi_menu.next = Some(Screen::Title),
            }
        }
    }

    // ---- drawing

    /// A set's image's texture entry (0 when the set is not loaded).
    fn mm_image(&self, set: &str, image: u32) -> u32 {
        let s = self.texset_find(set);
        if s == 0 {
            return 0;
        }
        self.ram.r32(s + super::texsets::R_TABLE) + 0x24 * image
    }

    /// A picture centred at (x, y) of w x h from the texture rectangle `uvwh` (`tex` 0: the colour alone).
    #[allow(clippy::too_many_arguments)]
    fn mm_pic(&mut self, tex: u32, uvwh: [i32; 4], x: f32, y: f32, w: f32, h: f32, rgba: u32) {
        self.mm_pic_flags(tex, uvwh, x, y, w, h, rgba.to_le_bytes(), 0);
    }

    #[allow(clippy::too_many_arguments)]
    fn mm_pic_flags(&mut self, tex: u32, uvwh: [i32; 4], x: f32, y: f32, w: f32, h: f32, rgba: [u8; 4], flags: u32) {
        let sx = self.ram.ri16(SCREEN_OFFSET) as i32;
        let sy = self.ram.ri16(SCREEN_OFFSET + 2) as i32;
        self.prim_scaled_uv(flags, x.round() as i32 + sx, y.round() as i32 + sy, 0xff_ffff, w.round() as i32, h.round() as i32, rgba, tex, uvwh);
    }

    /// A plain rectangle centred at (x, y).
    fn mm_rect(&mut self, x: f32, y: f32, w: f32, h: f32, rgba: [u8; 4]) {
        self.mm_pic_flags(0, [0, 0, w as i32, h as i32], x, y, w, h, rgba, 0);
    }

    /// A rectangle's outline (`t` thick) centred at (x, y).
    fn mm_frame(&mut self, x: f32, y: f32, w: f32, h: f32, t: f32, rgba: [u8; 4]) {
        self.mm_rect(x, y - h / 2.0 + t / 2.0, w, t, rgba);
        self.mm_rect(x, y + h / 2.0 - t / 2.0, w, t, rgba);
        self.mm_rect(x - w / 2.0 + t / 2.0, y, t, h, rgba);
        self.mm_rect(x + w / 2.0 - t / 2.0, y, t, h, rgba);
    }

    /// The screens' background: the title's main menu's (its picture, its circle).
    fn mm_background(&mut self) {
        let bg = self.mm_image("isshiki/title", IMG_BACKGROUND);
        self.mm_pic(bg, [0, 0, 640, 240], 320.0, 224.0, 640.0, 448.0, WHITE);
        let circle = self.mm_image("isshiki/title", IMG_CIRCLE);
        let a = 0x30 + ((self.multi_menu.frame / 4) % 32) as u8;
        self.mm_pic_flags(circle, [0, 0, 512, 256], 150.0, 250.0, 420.0, 420.0, [0x80, 0x80, 0x80, a], 0);
    }

    /// A menu bar of the main menu's (lit: the cursor's) centred at (x, y).
    fn mm_bar(&mut self, x: f32, y: f32, lit: bool) {
        let bars = self.mm_image("isshiki/title", IMG_BARS);
        let v = if lit { 32 } else { 0 };
        self.mm_pic(bars, [0, v, 256, 32], x, y, 420.0, 48.0, WHITE);
    }

    /// The screen's title (the 32-pixel font) at the top.
    fn mm_title(&mut self, text: &[u8]) {
        self.mm_text_centred(2, text, 320.0, 28.0, 0.9, WHITE);
    }

    /// A title from the program's strings.
    fn mm_title_at(&mut self, at: u32, y: f32) {
        self.mm_text_ram_centred(2, at, b"", 320.0, y - 12.0, 0.9, WHITE);
    }

    /// The buttons' help at the bottom.
    fn mm_help(&mut self, text: &[u8]) {
        self.mm_text_centred(1, text, 320.0, 428.0, 0.55, WHITE);
    }

    /// A text (bytes: the fonts' own codes) in the UI font `font` centred on x, its top at y.
    #[allow(clippy::too_many_arguments)]
    fn mm_text_centred(&mut self, font: u32, text: &[u8], x: f32, y: f32, scale: f32, colour: u32) {
        let n = text.len().min(127);
        self.ram.fill(SCRATCH, 0, 128);
        self.ram.write(SCRATCH, &text[..n]);
        self.mm_scratch_centred(font, x, y, scale, colour);
    }

    /// A text of the program's strings (`at`) followed by `more`, centred on x.
    #[allow(clippy::too_many_arguments)]
    fn mm_text_ram_centred(&mut self, font: u32, at: u32, more: &[u8], x: f32, y: f32, scale: f32, colour: u32) {
        let mut t = self.ram.cstr(at).into_bytes();
        if !more.is_empty() {
            t.push(b' ');
            t.extend_from_slice(more);
        }
        self.mm_text_centred(font, &t, x, y, scale, colour);
    }

    fn mm_scratch_centred(&mut self, font: u32, x: f32, y: f32, scale: f32, colour: u32) {
        let cell = if font & 1 != 0 { 24.0 } else { 32.0 };
        let w = self.text_width(font, SCRATCH) * scale;
        let left = x - w / 2.0 + cell * scale / 2.0;
        self.draw_text(font, [left, y + cell * scale / 2.0, 0.0], [scale, scale], colour, SCRATCH);
    }
}
