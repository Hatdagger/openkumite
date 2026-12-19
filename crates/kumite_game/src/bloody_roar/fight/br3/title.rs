//! The PS2 game's front end screens (engine addition): what a screen's start sets up before it runs the screen's
//! script (`title_start`, `select_start`), and the engine's own flow between the screens (`front_frame`): the
//! screens' scripts draw them as the game does; which screen follows which is the engine's (the game's own flow
//! logic is not ported, only what is on screen has to match).
//!
//! State: in the RAM, and `Machine::screen`

use super::heap;
use super::ram_map::SYSTEM_TASKS;
use super::Machine;

/// 8 list heads of 6 words (the effects' lists).
const EFFECT_LISTS: u32 = 0x001f_5090;
/// The shared UI set's record and its image table (0x24 bytes per image: a copy of its texture entries, the CLUT
/// pointer replaced by a 0xc-byte record of its own at `UI_CLUTS`).
const UI_SET: u32 = 0x0020_dfc8;
const UI_IMAGES: u32 = 0x0021_0700;
const UI_CLUTS: u32 = 0x0021_0790;
/// The mode words the screens' scripts read (system variable 0x3c): flags, the game mode (2: arcade), the screen.
const MODE_FLAGS: u32 = 0x001f_5288;
const GAME_MODE: u32 = 0x001f_5294;
/// What the title's start sets, and the select's (as the PS2 game has them on its select screen: flags 9, the
/// mode 6, arcade, screen 4).
const TITLE_MODE: [(u32, u16); 3] = [(MODE_FLAGS, 1), (GAME_MODE, 1), (0x001f_5296, 2)];
const SELECT_MODE: [(u32, u16); 4] = [(MODE_FLAGS, 9), (0x001f_5292, 6), (GAME_MODE, 2), (0x001f_5296, 4)];

/// The options (system variable 0x39), the players' records (4 × 0x58 bytes), the table the players' +0x1c comes
/// from, the arcade's stages (0xc bytes each, from 0x1f52d4).
const OPTIONS: u32 = 0x001f_4bb0;
/// The CPU battle's skills (`Machine::cpu_skill`): both computers at the highest, 255 (as a Cross-fight guest's).
const WATCH_SKILL: [Option<i32>; 4] = [Some(255), Some(255), None, None];
const PLAYERS: u32 = 0x001f_5394;
const PLAYER_TABLE: u32 = 0x001f_5d20;
const LADDER: u32 = 0x001f_52d4;

/// A mode word of the fighting modes (2 arcade, 3 versus, 4 practice, 5 survival).
fn fighting_mode(m: u16) -> bool {
    (2..=5).contains(&m)
}

/// The frames the VS screen's last picture stays while the fight loads (the PS2's disc loading, about 3 seconds).
const VERSUS_LOAD_FRAMES: u32 = 180;

/// A fight the front end chose: each side's character (the game's number, 1..=14 in its character order) and
/// costume (0..), the stage's number (1..).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FightChoice {
    pub fighters: [(u32, u8); 2],
    pub stage: u32,
}

/// The front end's screen (`front_frame`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Screen {
    #[default]
    Title,
    Select,
    /// the fight (`battle`)
    Fight,
    /// the title left alone: the VS demo (the game's main loop state 4, 0x16d168), a fight of two computers
    Demo,
    /// the main loop's own screens and movies around the title (`boot`: the card's check and save, the legal text)
    Boot,
    /// the 4-fighter modes' screens (`multi_menu`): the mode, the fighters, the stage, the match's result
    MultiMode,
    MultiSelect,
    MultiStage,
    MultiResult,
    /// after a fight: an empty screen while the game's flow (the system task's 0x12cb04) takes its next step
    /// itself: the select started again (a continue), the screen ended (GAME OVER, 0xf0) or the next stage's fight
    Flow,
}

/// The battle manager's flow word (+0xa its state: 1 / 4 back to the select, 3 the fight).
const FLOW: u32 = 0x001f_5288;
/// The frames `Screen::Flow` waits for the game's flow at most.
const FLOW_FRAMES: u32 = 600;

impl Machine {
    /// The game's start as its main loop (0x1bade0) runs it (`boot`): the memory card's check, the regional logo movies,
    /// the legal text, the opening movie (BR, any button skips), then the title.
    pub fn boot_start(&mut self) -> u32 {
        self.boot_steps_start();
        1
    }

    /// Between screens for the main loop's own screens (`boot`): the memory as at the start and every screen's set
    /// up.
    pub(crate) fn front_reset_for_boot(&mut self) {
        self.front_reset();
        self.screen_setup();
    }

    /// The title screen's start (module header): its task data, 0 when the title script is missing.
    pub fn title_start(&mut self) -> u32 {
        self.screen = Screen::Title;
        self.screen_setup();
        for (a, v) in TITLE_MODE {
            self.ram.w16(a, v);
        }
        let t = self.run_script("isshiki/title/title", 0x19, 0);
        self.screen_shown();
        t
    }

    /// The title's mode words (`TITLE_MODE`).
    pub(super) fn title_mode_words(&mut self) {
        for (a, v) in TITLE_MODE {
            self.ram.w16(a, v);
        }
    }

    /// A screen set up: its state byte 1 (shown), as the game's screens set it once their setup is done (the
    /// system tasks' frames read it: the players' records and their overlays run only while it is 1).
    pub(super) fn screen_shown(&mut self) {
        self.ram.w8(super::ram_map::SCREEN_STATE, 1);
    }

    /// The character select screen: its script as the game starts it after the main menu (the mode words it reads:
    /// arcade, one player in), 0 when the script is missing.
    pub fn select_start(&mut self) -> u32 {
        self.screen = Screen::Select;
        self.screen_setup();
        self.arcade_entry();
        self.texset_load("isshiki/loading", 0x10010);
        let t = self.run_script_in("isshiki/select/select", 3, 0, true);
        if t != 0 {
            // the script's first thread's word: 1 = started from the menus
            let v = self.ram.r32(t + 0x18);
            self.ram.w32(v + 0x68, 1);
        }
        self.screen_shown();
        t
    }

    /// The game's state as a fighting mode's character select has it (the mode word kept; versus with player 2 in): the options' defaults, the mode words' and
    /// the players' records with player 1 in, the arcade's opponents (the game's own setters, ported; the select's
    /// scripts read them).
    fn arcade_entry(&mut self) {
        self.flow_defaults();
        // player 1 in: flags 2 (in) and 4 (the first), state 2 (playing)
        let r = PLAYERS;
        self.ram.w16(r, self.ram.r16(r) | 1 | 2 | 4);
        self.ram.w16(r + 6, 2);
        self.ram.w16(r + 0x10, 1);
        // the game's start: the options into the modes, the opponents' order, the ladder
        let o = OPTIONS;
        for (to, from) in [(0x52c4, 0x34), (0x52c2, 0x32), (0x52c6, 0x36), (0x52c8, 0x38), (0x52ca, 0x3a)] {
            self.ram.w16(0x001f_0000 + to, self.ram.r16(o + from));
        }
        for k in 0..4u32 {
            let i = self.ram.r16(o + 0x3c + 2 * k) as i16 as u32;
            let w = self.ram.r32(PLAYER_TABLE + 4 * i);
            self.ram.w32(PLAYERS + 0x58 * k + 0x1c, w);
        }
        let health = match self.ram.r16(o + 0x30) {
            0 => 0x7d,
            1 => 0x73,
            2 => 0x69,
            3 => 100,
            4 => 0x5f,
            5 => 0x5a,
            6 => 0x55,
            _ => 0x50,
        };
        self.ram.w16(0x001f_52b4, health);
        for k in 0..4u32 {
            self.ram.w32(PLAYERS + 0x58 * k + 0x2c, health as u32);
        }
        self.arcade_ladder();
        let mode = self.ram.r16(GAME_MODE);
        for (a, v) in SELECT_MODE {
            self.ram.w16(a, v);
        }
        let mode = if fighting_mode(mode) { mode } else { 2 };
        self.ram.w16(GAME_MODE, mode);
        // versus: player 2 in as well
        let mut players = 1;
        if mode == 3 {
            let r = PLAYERS + 0x58;
            self.ram.w16(r, self.ram.r16(r) | 1 | 2);
            self.ram.w16(r + 6, 2);
            self.ram.w16(r + 0x10, 1);
            players = 2;
        }
        self.ram.w16(0x001f_5298, players);
    }

    /// The modes' words and the players' records as the game's boot makes them (0x12ac2c, which the system task
    /// runs at boot): pad k's record, the first one's character 0xc, the others' 7.
    pub fn flow_defaults(&mut self) {
        for (a, v) in [(0x52ac, 0x10), (0x52ae, 7), (0x52b2, 1), (0x52b4, 0x4b), (0x52b6, 9), (0x52c0, 4)] {
            self.ram.w16(0x001f_0000 + a, v);
        }
        for k in 0..4u32 {
            self.player_record_init(PLAYERS + 0x58 * k, k);
        }
    }

    /// The options' defaults (the game's boot sets them, `OPTIONS`; `Machine::new`).
    pub fn options_defaults(&mut self) {
        const HALVES: [(u32, u16); 31] = [
            (4, 3),
            (6, 1),
            (8, 100),
            (0xa, 100),
            (0xc, 100),
            (0xe, 1),
            (0x10, 1),
            (0x12, 1),
            (0x14, 1),
            (0x16, 1),
            (0x18, 1),
            (0x1a, 1),
            (0x1c, 0),
            (0x30, 3),
            (0x32, 2),
            (0x34, 2),
            (0x36, 3),
            (0x38, 0),
            (0x3a, 6),
            (0x3c, 1),
            (0x3e, 1),
            (0x40, 1),
            (0x42, 1),
            (0x44, 1),
            (0x46, 0),
            (0x48, 0),
            (0x4a, 0),
            (0, 0),
            (2, 0),
            (0x1e, 0),
            (0x2e, 0),
        ];
        self.ram.fill(OPTIONS, 0, 0x4c);
        for (a, v) in HALVES {
            self.ram.w16(OPTIONS + a, v);
        }
    }

    /// The arcade's opponents: three lists shuffled, then the 9 stages' entries (0xc bytes each from `LADDER`: flags,
    /// opponent, stage, time), the boss stages last.
    fn arcade_ladder(&mut self) {
        for (list, n) in [(0x001f_5150u32, 7u32), (0x001f_5160, 8), (0x001f_5170, 0xb)] {
            for i in 0..n.saturating_sub(1) {
                let j = i + ((self.rand() >> 16) % (n - i));
                let (a, b) = (list + 2 * i, list + 2 * j);
                let (va, vb) = (self.ram.r16(a), self.ram.r16(b));
                self.ram.w16(a, vb);
                self.ram.w16(b, va);
            }
        }
        let stages = self.ram.r16(0x001f_52b6) as i16 as i32;
        let level = self.ram.r16(OPTIONS + 4) as i16 as u32;
        let time = |m: &Self, i: i32| ((m.ram.r16(0x001f_5188 + level * 0x20 + 2 * i as u32) as i16) << 4) as u16;
        let entry = |i: i32| LADDER + 0xc * i as u32;
        for i in 0..stages - 1 {
            let who = if i == stages - 2 { 8 } else { self.ram.r16(0x001f_5150 + 2 * i as u32) };
            self.ram.w16(entry(i) + 4, who);
            self.ram.w16(entry(i) + 6, self.ram.r16(0x001f_5170 + 2 * i as u32));
            let t = time(self, i);
            self.ram.w16(entry(i) + 8, t);
        }
        self.ram.w32(entry(0), self.ram.r32(entry(0)) | 1);
        let last = stages - 1;
        self.ram.w32(entry(last), self.ram.r32(entry(last)) | 6);
        self.ram.w16(entry(last) + 4, 9);
        self.ram.w16(entry(last) + 6, 9);
        let t = time(self, last);
        self.ram.w16(entry(last) + 8, t);
        self.ram.w32(entry(stages), self.ram.r32(entry(stages)) | 0x46);
        self.ram.w16(entry(stages) + 4, 9);
        self.ram.w16(entry(stages) + 6, 0xe);
        let t = time(self, stages);
        self.ram.w16(entry(stages) + 8, t);
        // the ladder's cursor at its first stage
        self.ram.w32(0x001f_52d0, LADDER + 0xc);
        self.ram.w16(0x001f_52b8, self.ram.r16(LADDER + 0x10));
        self.ram.w16(0x001f_52ae, self.ram.r16(LADDER + 0x12));
        self.ram.w16(0x001f_52b0, 0);
        let be = self.ram.r16(self.ram.r32(0x001f_52d0) + 8);
        self.ram.w16(0x001f_52be, be);
    }

    /// One frame of the front end: the screen's tasks, and the next screen once they all ended.
    pub fn front_frame(&mut self) {
        // a movie showing holds the game (the stream library's loop runs nothing else)
        if self.movie_frame() {
            return;
        }
        if self.screen == Screen::Boot {
            self.boot_frame();
            return;
        }
        // the fight loading behind the VS screen's last picture (`versus_loading`)
        if self.hold_frames > 0 {
            self.hold_frames -= 1;
            self.draws = self.versus_draws.clone();
            self.draws3d.clear();
            return;
        }
        // a fighting mode taken in the main menu (its cursor on it sets the mode word: 2 arcade, 3 versus, 4
        // practice, 5 survival; cross or start pressed on pad 1): every task told to end (message 1), the screen
        // follows once they have
        let pressed = self.ram.r16(super::ram_map::PADS + 0xc);
        if self.screen == Screen::Title && fighting_mode(self.ram.r16(GAME_MODE)) && pressed & 0x840 != 0 {
            self.tasks_message(1);
        }
        // the 4-fighter modes (`multi_menu`): SELECT on pad 1 in the main menu ends the title, their screens follow
        if self.screen == Screen::Title && pressed & 0x100 != 0 && self.multi_menu.next.is_none() && self.title_main_menu() {
            self.play_sound(0x300, 9);
            self.multi_menu.next = Some(Screen::MultiMode);
            self.multi_menu_enter();
            self.tasks_message(1);
        }
        // the options' CPU battle started: the title ends, the computer's fight follows
        if self.screen == Screen::Title && self.watch.is_some() && self.live_tasks() > 0 {
            self.tasks_message(1);
        }
        // the screen's end as the title loop (0x16cf4c, which holds the select and the fight too) does it: state
        // 0xf0 (set by the game, e.g. 0x12cb04 after GAME OVER) tells every task to end (message 1) and becomes
        // 0xf1; the screen's tasks then end and the next screen follows
        if self.ram.r8(super::ram_map::SCREEN_STATE) == 0xf0 {
            self.tasks_message(1);
            self.ram.w8(super::ram_map::SCREEN_STATE, 0xf1);
        }
        self.run_tasks();
        // a 4-fighter fight: the HUD of slots 2 and 3 (`multi_hud`)
        if self.multi_on() {
            self.multi_hud_frame();
        }
        // the main menu's hint of the 4-fighter modes
        if self.screen == Screen::Title && self.multi_menu.next.is_none() && self.title_main_menu() {
            self.multi_hint();
        }
        self.versus_hold();
        // the frame's end (0x11e788): the sound requests' queue run (0x1c5250)
        self.f_1c5250();
        // the game's flow started a screen's scripts: the select again after a continue (0x12b8ac, state 6) or the
        // next stage's fight (0x12b964 with the fighters made by 0x12aedc, state 3)
        if self.screen == Screen::Flow && self.live_tasks() > 0 {
            let next = if self.ram.ri16(FLOW + 0xa) == 3 { Screen::Fight } else { Screen::Select };
            log::info!("br3: front end Flow -> {next:?} (the game's flow, state {})", self.ram.ri16(FLOW + 0xa));
            self.screen = next;
        }
        if self.live_tasks() > 0 {
            return;
        }
        // state 0xf1: the screen ends once the fade is over (0x12c914, which also clears it)
        if self.ram.r8(super::ram_map::SCREEN_STATE) == 0xf1 && self.f_12c914() != 0 {
            return;
        }
        // the game's flow still to take its step (the flow word's 0x40: 0x12cb04 each frame until no fade is pending)
        if self.screen == Screen::Flow {
            self.flow_frames += 1;
            // (0xf0: the flow ended the screen, its fade follows as on any screen)
            let ending = self.ram.r8(super::ram_map::SCREEN_STATE) == 0xf0;
            if (self.ram.r32(FLOW) & 0x40 != 0 || ending) && self.flow_frames < FLOW_FRAMES {
                return;
            }
        }
        let multi_screens = matches!(self.screen, Screen::Title | Screen::MultiMode | Screen::MultiSelect | Screen::MultiStage | Screen::MultiResult);
        let next = match self.screen {
            // the 4-fighter modes' screens: the one they chose; a 4-fighter fight's end: its result screen (not the
            // game's arcade flow)
            _ if multi_screens && self.multi_menu.next.is_some() => self.multi_menu.next.take().unwrap_or_default(),
            Screen::Fight if self.multi.is_some() => {
                self.multi_result_take();
                Screen::MultiResult
            }
            // the main menu's choice: arcade (the mode word 2) goes to the character select; the rest is not ported
            Screen::Title if fighting_mode(self.ram.r16(GAME_MODE)) => Screen::Select,
            // the options' CPU battle: the computers' fight (the game's watch mode)
            Screen::Title if self.watch.is_some() => Screen::Fight,
            // a screen's end the game's flow takes (the flow word's 0x40) other than the select's choice (state 6):
            // its step on an empty screen (a fight's end: the continue's select, GAME OVER, the next stage; the
            // select after a continue runs the fight itself)
            Screen::Fight | Screen::Select if self.ram.r32(FLOW) & 0x40 != 0 => Screen::Flow,
            // the title's time out (the main loop's state 3 to 4): the VS demo; the demo's end: the title (the game
            // plays the opening movie first, not ported)
            Screen::Title => Screen::Demo,
            Screen::Demo => Screen::Title,
            // a character chosen: the scripts' flow event 3 (on to the fight)
            Screen::Select if self.flow_event == Some(3) => Screen::Fight,
            // the flow's step done: the next stage's fight (state 3, the ladder's next entry) through the VS screen
            Screen::Flow if self.ram.ri16(FLOW + 0xa) == 3 => Screen::Fight,
            _ => Screen::Title,
        };
        log::info!(
            "br3: front end {:?} -> {next:?} (flow event {:?}, screen state {:#x}, mode {}, flow {:#x} state {})",
            self.screen,
            self.flow_event,
            self.ram.r8(super::ram_map::SCREEN_STATE),
            self.ram.r16(GAME_MODE),
            self.ram.r32(0x001f_5288),
            self.ram.ri16(0x001f_5292)
        );
        self.flow_event = None;
        if next == Screen::Title && multi_screens && self.screen != Screen::Title {
            self.multi_menu_leave();
        }
        self.front_reset();
        match next {
            Screen::Select => self.select_start(),
            // the demo's end: the main loop's state 4 to 2 (the opening movie); a mode's flow ended (the main loop's
            // state 6 over: the card's save when due, then state 3); else the title
            Screen::Title if self.screen == Screen::Demo => {
                self.boot_opening();
                1
            }
            Screen::Title if self.screen == Screen::Flow => {
                self.boot_mode_over();
                1
            }
            Screen::Title => self.title_start(),
            Screen::Flow => self.flow_start(),
            Screen::Demo => self.demo_start(),
            Screen::Boot => self.boot_start(),
            Screen::MultiMode | Screen::MultiSelect | Screen::MultiStage | Screen::MultiResult => self.multi_screen_start(next),
            Screen::Fight => match self.multi_menu.fight.take() {
                // the 4-fighter modes' fight
                Some(mf) => self.multi_menu_fight(mf),
                None => {
                    // the options' CPU battle (CPU against CPU, OpenKumite's): both computers at the highest skill
                    // (their slots' own, `cpu_skill_of`), given back to the options' DIFFICULTY at the next fight
                    let watched = self.watch.take();
                    if watched.is_some() {
                        self.cpu_skill = WATCH_SKILL;
                    } else if self.cpu_skill == WATCH_SKILL {
                        self.cpu_skill = [None; 4];
                    }
                    let choice = watched.unwrap_or_else(|| self.chosen_fight());
                    self.fight_start(choice)
                }
            },
        };
    }

    /// The VS demo's start (0x16d168's set up, ported): the versus set, the modes' words (the flow word 1, the
    /// mode 1 "DEMONSTRATION", 0x1f5296 3, 0x1f52be 0xff), the common script (0x12fc74), a random stage (1..9)
    /// and two random computer fighters (0x136b78: characters 1..10, or more with the hidden ones open, costumes
    /// k and k + 1 of 3), both marked the demo's (+0x124 bit 2). The fight's script shows the VS screen first.
    fn demo_start(&mut self) -> u32 {
        self.screen = Screen::Demo;
        self.screen_setup();
        self.texset_load("isshiki/versus", 0x10010);
        self.ram.w32(FLOW, 1);
        self.ram.w16(GAME_MODE, 1);
        self.ram.w16(0x001f_5296, 3);
        self.ram.w16(0x001f_52be, 0xff);
        let costume = (self.f_1ebc38() as i32 >> 8) % 3;
        let mut n = 0xc;
        if self.ram.r32(0x001f_5518) != 0 {
            n = 0xd;
        }
        if self.ram.r32(0x001f_551c) != 0 {
            n = 0xe;
        }
        let stage = self.f_1ebc38();
        // ((r & 0x7fff) * k) / 0x8000 (the program's rounding towards 0 of a non negative product)
        let pick = |r: u32, k: i32| (((r & 0x7fff) as i32 * k) >> 15) + 1;
        let c1 = pick(self.f_1ebc38(), n - 2);
        let c2 = pick(self.f_1ebc38(), n - 2);
        self.f_12fc74();
        self.ram.w16(0x001f_52b8, pick(stage, 9) as u16);
        self.f_136b78(0, 0x10, c1 as u32, costume as u32, 0, 0x4b, 0);
        self.f_136b78(1, 0x10, c2 as u32, ((costume + 1) % 3) as u32, 0, 0x4b, 0);
        for k in 0..2 {
            let f = self.ram.r32(FLOW + 0x270 + 4 * k);
            if f != 0 {
                self.ram.w32(f + 0x124, self.ram.r32(f + 0x124) | 2);
            }
        }
        self.screen_shown();
        1
    }

    /// The screen after a fight while the game's flow takes its step (`Screen::Flow`): nothing of its own, the
    /// select's loading set ready as `select_start` has it, shown (the flow runs only while 0x1f421a is 1).
    fn flow_start(&mut self) -> u32 {
        self.screen = Screen::Flow;
        self.flow_frames = 0;
        self.screen_setup();
        self.texset_load("isshiki/loading", 0x10010);
        self.screen_shown();
        0
    }

    /// The fight the select chose as the game keeps it: player 1's character and costume (+0xa / +0xc of its
    /// record), the opponent's (0x1f52ae / 0x1f52b0) and the stage (0x1f52b8).
    fn chosen_fight(&self) -> FightChoice {
        FightChoice {
            fighters: [(self.ram.r16(PLAYERS + 0xa) as u32, self.ram.r16(PLAYERS + 0xc) as u8), (self.ram.r16(0x001f_52ae) as u32, self.ram.r16(0x001f_52b0) as u8)],
            stage: self.ram.r16(0x001f_52b8) as u32,
        }
    }

    /// The game's VS screen (the task 0x1af68c the fight's common script starts) ended: the PS2 then loads the
    /// fight's files at once, its display held on the VS screen's last picture ("NOW LOADING..."); the engine's
    /// loads take no time, so that picture is kept `VERSUS_LOAD_FRAMES` frames.
    pub(crate) fn versus_loading(&mut self) {
        if !self.versus_draws.is_empty() {
            self.hold_frames = VERSUS_LOAD_FRAMES;
        }
    }

    /// The frame's end for the VS screen: its picture kept while it shows; the held picture in place of the frame's
    /// draws once it ended (`versus_loading`).
    fn versus_hold(&mut self) {
        if self.versus_shown {
            self.versus_shown = false;
            self.versus_draws = self.draws.clone();
        } else if self.hold_frames > 0 {
            self.draws = std::mem::take(&mut self.versus_draws);
            self.draws3d.clear();
            self.versus_draws = self.draws.clone();
        } else {
            self.versus_draws.clear();
        }
    }

    /// The fight screen: the arcade's state as the select leaves it, the stage's number, then the fight's start.
    pub fn fight_start(&mut self, choice: FightChoice) -> u32 {
        self.fight_screen_enter(choice);
        let t = self.battle_start(choice);
        self.screen_shown();
        t
    }

    /// The fight screen's set up before its fighters are made: the arcade's state as the select leaves it (made
    /// when no player is in yet), the stage's number.
    pub(super) fn fight_screen_enter(&mut self, choice: FightChoice) {
        self.screen = Screen::Fight;
        self.screen_setup();
        if self.ram.r16(PLAYERS + 6) != 2 {
            self.arcade_entry();
            self.ram.w16(PLAYERS + 0xa, choice.fighters[0].0 as u16);
            self.ram.w16(PLAYERS + 0xc, choice.fighters[0].1 as u16);
            self.ram.w16(0x001f_52ae, choice.fighters[1].0 as u16);
        }
        self.ram.w16(0x001f_52b8, choice.stage as u16);
    }

    /// The screen's tasks still running (with an update; the system tasks, which run across the screens, left out).
    fn live_tasks(&self) -> u32 {
        let head = super::ram_map::TASK_HEAD;
        let (mut node, mut n) = (self.ram.r32(head), 0);
        while node != head {
            let update = self.ram.r32(node + 8);
            n += (update != 0 && !SYSTEM_TASKS.iter().any(|(u, _)| *u == update)) as u32;
            node = self.ram.r32(node);
        }
        n
    }

    /// The system tasks' data (8 bytes each, `SYSTEM_TASKS` order; None when one is not running).
    fn system_tasks_data(&self) -> [Option<[u8; 8]>; 2] {
        let head = super::ram_map::TASK_HEAD;
        let mut out = [None; 2];
        let mut node = self.ram.r32(head);
        while node != head {
            let update = self.ram.r32(node + 8);
            if let Some(k) = SYSTEM_TASKS.iter().position(|(u, _)| *u == update) {
                let mut d = [0u8; 8];
                d.copy_from_slice(self.ram.slice(node + 0x10, 8));
                out[k] = Some(d);
            }
            node = self.ram.r32(node);
        }
        out
    }

    /// Between screens: the memory as at the start (the pool, the task ring, the tables made anew; the system tasks
    /// made again with their data as it was, since the game's run across the screens) and the textures' copies
    /// dropped.
    fn front_reset(&mut self) {
        let system = self.system_tasks_data();
        heap::init_game(&mut self.ram);
        super::task::init(&mut self.ram);
        for ((update, prio), data) in SYSTEM_TASKS.iter().zip(system) {
            if let Some(d) = data {
                let t = super::task::create(&mut self.ram, *prio, *update, 8);
                self.ram.write(t, &d);
            }
        }
        self.ti_copies.clear();
        self.textures_generation += 1;
        self.build_sine_table();
        // a 4-fighter fight's rules end with its screen
        self.multi = None;
    }

    /// What every screen's start sets up: the texture and sprite sets' lists, the screens' and effects' lists, the
    /// shared UI set.
    pub(super) fn screen_setup(&mut self) {
        self.texsets_init(0x400);
        // the motion banks' list
        self.motions_init(100);
        self.model_objects_init();
        // the 3D on (0x11e490, every screen's setup)
        self.ram.w32(0x001f_427c, 1);
        for k in 0..8u32 {
            let h = EFFECT_LISTS + 24 * k;
            self.ram.w32(h, 1);
            self.ram.w32(h + 4, h);
            self.ram.w32(h + 8, h);
            for w in 3..6 {
                self.ram.w32(h + 4 * w, 0);
            }
        }
        self.load_common_ui();
    }

    /// The shared UI set (`isshiki/cmn`) and its image table (module consts).
    fn load_common_ui(&mut self) {
        let set = self.texset_load("isshiki/cmn", 0x1200c);
        self.ram.w32(UI_SET, set);
        if set == 0 {
            return;
        }
        let images = self.ram.ri32(set + super::texsets::R_IMAGES);
        // the copies draw from the set's file too
        if let Some(bytes) = self.ti_copies.get(&self.ram.r32(set + super::texsets::R_TABLE)).cloned() {
            self.ti_copies.insert(UI_IMAGES, bytes);
        }
        let table = self.ram.r32(set + super::texsets::R_TABLE);
        for i in 0..images.max(0) as u32 {
            let src = table + 0x24 * i;
            let dst = UI_IMAGES + 0x24 * i;
            let ent = self.ram.slice(src, 0x24).to_vec();
            self.ram.write(dst, &ent);
            let clut = self.ram.r32(dst);
            if clut != 0 {
                self.ram.w16(UI_CLUTS + 0xc * i + 6, self.ram.r16(clut + 6));
                self.ram.w16(UI_CLUTS + 0xc * i + 8, self.ram.r16(clut + 8));
                self.ram.w32(dst, UI_CLUTS + 0xc * i);
            }
        }
    }
}
