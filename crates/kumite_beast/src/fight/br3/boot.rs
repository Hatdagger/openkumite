//! The game's main loop around the title (engine addition, the screens ported): what 0x1bade0 runs before and
//! after the title loop, as a list of steps the front end goes through (`Machine::boot_steps`):
//! - the memory card's screen 0x16c2c4 (kind 5 at the start: the card job 5 the scripts' job task runs, its
//!   messages; kind 6 after a mode's end: the save when the records changed (0x12d194) and AUTO SAVE is on);
//! - the legal text screen 0x16c568 (kind 0: the copyright lines in the system font, 0x168 frames);
//! - the movies (ACT, HUDSONCI or VIRGIN, BR through 0x1c9d8c, `movie`), the opening's mark 0x12b7a8;
//! - the title.
//!
//! Each screen is its loop's states as the program has them: 0 its set up, 1 its frame, 0xf0 / 0xf1 its end once the
//! fade is over (0x12c914), the flow word's bit 0 set while it shows and restored after.
//!
//! State: logic (the steps left and the screen showing: `Machine::boot_steps`, `Machine::boot_screen`)

use super::Machine;
use super::ram_map::SCREEN_STATE;

/// The battle manager's flow word.
const FLOW: u32 = 0x001f_5288;
/// The game mode word.
const GAME_MODE: u32 = 0x001f_5294;
/// The card screen's owner word (the program's stack word: +3 the job's busy flag) and a line's buffer.
const OWNER: u32 = 0x01ed_fa00;
const LINE: u32 = 0x01ed_fa10;
/// The legal screen's lines (the program's strings): the copyright (kind 0) and the other edition's (kind 1).
const LEGAL_LINES: [u32; 8] = [0x0020_2c60, 0x0020_2c90, 0x0020_2cc0, 0x0020_2cf0, 0x0020_2d20, 0x0020_2cf0, 0x0020_2d50, 0x0020_2d80];
const LEGAL_LINES_1: [u32; 4] = [0x0020_2db0, 0x0020_2de0, 0x0020_2e10, 0x0020_2e38];
/// The movies' paths (the program's strings) and their skip checks.
const FIRST_LOGO: u32 = 0x0020_7018;
const HUDSONCI: u32 = 0x0020_7030;
const VIRGIN: u32 = 0x0020_7038;
const BR: u32 = 0x0020_7050;

/// A step of the main loop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BootStep {
    /// the memory card's screen 0x16c2c4 of this kind
    Card(u32),
    /// the legal text screen 0x16c568 of this kind
    Legal(u32),
    /// a movie (its path's address, its skip check)
    Movie(u32, u32),
    /// the opening's mark (0x12b7a8)
    Opening,
    /// the title
    Title,
}

/// The screen of a step showing.
#[derive(Clone, Copy, Debug)]
pub struct BootScreen {
    step: BootStep,
    /// the frames it has shown (the legal screen's count)
    count: i32,
    /// the flow word before it (restored at its end)
    flow: u32,
}

impl Machine {
    /// The game's start: the card's check, the logos, the legal text, the opening, the title.
    pub(crate) fn boot_steps_start(&mut self) {
        // The European main loop plays Hudson first, then the skippable Virgin logo and
        // the second set of legal lines. Its first movie path occupies the US ACT slot.
        let (second_logo, legal) = if self.ram.europe { (BootStep::Movie(VIRGIN, 1), 1) } else { (BootStep::Movie(HUDSONCI, 3), 0) };
        self.boot_run(&[
            BootStep::Card(5),
            BootStep::Movie(FIRST_LOGO, 3),
            second_logo,
            BootStep::Legal(legal),
            BootStep::Opening,
            BootStep::Movie(BR, 1),
            BootStep::Title,
        ]);
    }

    /// The main loop's state 2 after the demo: the opening, the title.
    pub(crate) fn boot_opening(&mut self) {
        self.boot_run(&[BootStep::Opening, BootStep::Movie(BR, 1), BootStep::Title]);
    }

    /// A mode's end (the main loop's state 6 over): the card's save when due, the title.
    pub(crate) fn boot_mode_over(&mut self) {
        self.boot_run(&[BootStep::Card(6), BootStep::Title]);
    }

    fn boot_run(&mut self, steps: &[BootStep]) {
        self.boot_steps = steps.iter().copied().collect();
        self.boot_screen = None;
        self.screen = super::title::Screen::Boot;
        self.boot_next();
    }

    /// The next steps: the movies asked for, up to the next screen, started.
    fn boot_next(&mut self) {
        while let Some(step) = self.boot_steps.pop_front() {
            match step {
                BootStep::Movie(path, skip) => {
                    self.f_1c9d8c(path, 0, skip);
                }
                BootStep::Opening => self.f_12b7a8(),
                BootStep::Title => {
                    self.title_start();
                    return;
                }
                BootStep::Card(k) => {
                    if self.card_screen_start(k) {
                        return;
                    }
                }
                BootStep::Legal(k) => {
                    self.legal_screen_start(k);
                    return;
                }
            }
        }
    }

    /// A screen's set up common to the loops (their state 0's library calls: the engine's screen set up).
    fn boot_screen_begin(&mut self, step: BootStep) {
        self.front_reset_for_boot();
        let flow = self.ram.r32(FLOW);
        self.ram.w32(FLOW, flow | 1);
        self.ram.w8(SCREEN_STATE + 1, 0);
        self.ram.w8(SCREEN_STATE, 0);
        self.boot_screen = Some(BootScreen { step, count: 0, flow });
    }

    /// 0x16c2c4's state 0: kind 6 only when the records changed and AUTO SAVE is on; the screen's sets, the mode
    /// 1, the owner's flag cleared and the card job `kind` started (0x1c7780). False when it does not show.
    fn card_screen_start(&mut self, kind: u32) -> bool {
        if kind == 6 && (self.f_12d194() == 0 || self.ram.r16(0x001f_4bcc) == 0) {
            return false;
        }
        self.boot_screen_begin(BootStep::Card(kind));
        self.f_110f78(1, 0x100);
        self.f_1110fc(0);
        self.ram.w16(GAME_MODE, 1);
        self.ram.w32(OWNER, 0);
        self.f_1c7780(OWNER, kind);
        self.ram.w8(SCREEN_STATE, 1);
        self.draws.clear();
        self.boot_tasks();
        true
    }

    /// 0x16c568's state 0: the screen's sets (kind 0: 2, else 1), the mode 1, the count 0, the fade in (0x12c8f0 1,
    /// 10).
    fn legal_screen_start(&mut self, kind: u32) {
        self.boot_screen_begin(BootStep::Legal(kind));
        self.f_110f78(if kind == 0 { 2 } else { 1 }, 0x100);
        self.ram.w16(GAME_MODE, 1);
        self.f_12c8f0(1, 10);
        self.ram.w8(SCREEN_STATE, 1);
        self.draws.clear();
        self.boot_tasks();
    }

    /// The loop's frame end (0x124c04, 0x11e788): the tasks (drawing after what the loop drew this frame), the
    /// sound queue.
    fn boot_tasks(&mut self) {
        self.tasks_message(0);
        self.f_1c5250();
    }

    /// A frame of the main loop's steps (`front_frame` while the screen is `Boot`).
    pub(crate) fn boot_frame(&mut self) {
        let Some(mut bs) = self.boot_screen else {
            self.boot_next();
            return;
        };
        self.draws.clear();
        self.draws3d.clear();
        match self.ram.r8(SCREEN_STATE) {
            1 => {
                self.f_111738(0, 1, 0);
                self.f_11176c(0, 5);
                self.f_111e68(0x11, 7, 0, 0);
                self.f_11c2d8();
                match bs.step {
                    BootStep::Card(_) => {
                        if self.ram.r8(OWNER + 3) == 0 {
                            self.ram.w8(SCREEN_STATE, 0xf0);
                        }
                    }
                    BootStep::Legal(kind) => {
                        bs.count += 1;
                        self.legal_lines(kind);
                        let pressed = (0..4u32).fold(0u16, |a, k| a | self.ram.r16(super::ram_map::PADS + 0x40 * k + 0xc));
                        // (engine addition: kind 0, which the game shows its whole time, ends on start or cross too)
                        let over =
                            if kind == 0 { bs.count > 0x168 || pressed & 0x840 != 0 } else { (bs.count > 0x1e && pressed & 0x840 != 0) || bs.count > 300 };
                        if over {
                            self.ram.w8(SCREEN_STATE, 0xf0);
                        }
                    }
                    _ => {}
                }
            }
            0xf0 => {
                if matches!(bs.step, BootStep::Legal(_)) {
                    self.f_12c8f0(u32::MAX, 10);
                }
                self.ram.w8(SCREEN_STATE, 0xf1);
            }
            0xf1 if self.f_12c914() == 0 => {
                self.f_111078();
                self.ram.w8(SCREEN_STATE, 0xff);
            }
            _ => {}
        }
        self.boot_screen = Some(bs);
        self.boot_tasks();
        if self.ram.r8(SCREEN_STATE) == 0xff {
            self.ram.w32(FLOW, bs.flow);
            self.boot_screen = None;
            self.boot_next();
        }
    }

    /// The legal screen's lines in the system font (kind 0 from (0x34, 0x24), kind 1 from (8, 0x90) past the
    /// display's offset; scale 1, grey), each through the 2D library (0x1112f0) and flushed.
    fn legal_lines(&mut self, kind: u32) {
        self.f_1110fc(if kind == 0 { 1 } else { 0 });
        self.ram.w32(0x001f_3f38, 0);
        self.ram.w32(0x001f_3f54, 0x8080_8080);
        let (dx, dy) = if kind == 0 { (0x34, 0x24) } else { (8, 0x90) };
        let x = self.ram.r16(0x001f_41b8).wrapping_add(dx);
        self.ram.w16(0x001f_4c0a, x);
        self.ram.w16(0x001f_4c16, self.ram.r16(0x001f_41ba).wrapping_add(dy));
        self.ram.wf32(0x001f_3f3c, 1.0);
        self.ram.wf32(0x001f_3f40, 1.0);
        self.ram.w16(0x001f_4c14, x);
        let lines: &[u32] = if kind == 0 { &LEGAL_LINES } else { &LEGAL_LINES_1 };
        for &s in lines {
            self.f_1ebd30(LINE, s, [0; 6]);
            self.f_1112f0(LINE);
            self.f_11c2d8();
        }
    }
}
