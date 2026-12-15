//! The PS2 game's program, ported (engine addition, the separate game `br3`): its memory as the game lays it out
//! (`ram`, `ram_map`), its memory pool (`heap`), its tasks (`task`) and its script VM (`vm`, `op_layout`). Every
//! function is rewritten in Rust from what the game does; nothing of the console is emulated.
//!
//! State: `Machine` (its RAM is the game's state)

pub mod battle;
pub mod boot;
pub mod cpu;
pub mod demo;
pub mod display;
pub mod draw;
pub(crate) mod guest;
pub mod heap;
pub mod memcard;
pub mod menu;
pub mod model;
pub mod motion;
pub mod movie;
pub mod multi;
pub mod multi_hud;
pub mod multi_menu;
pub mod op_layout;
mod ops;
mod ops_ai;
mod ops_fight;
mod ops_more;
pub mod options;
mod prog;
pub mod ram;
pub mod ram_map;
pub mod scene3d;
pub mod secrets;
pub mod sound;
pub mod sprite;
pub mod task;
pub mod texsets;
pub mod title;
pub mod vm;

use std::collections::BTreeMap;

/// Where the game's files come from: by the name the game asks for (`isshiki/title/title.seq`), the bytes of the
/// install's copy (`game/image00/ISSHIKI/TITLE/TITLE.SEQ`).
pub trait GameFiles {
    fn read(&self, name: &str) -> Option<Vec<u8>>;
    /// A movie's file by its name on the disc (`BR`: the install's `movies/BR.PSS`); None when it has none.
    fn movie(&self, name: &str) -> Option<Vec<u8>> {
        let _ = name;
        None
    }
    /// The memory card in slot 1 the install keeps (`memcard`): None for a card in memory only.
    fn card(&self) -> Option<Box<dyn memcard::CardStore>> {
        None
    }
}

/// Read-only image for a converted pack. Guests never open a memory card.
pub struct GameImage(pub std::path::PathBuf);

impl GameImage {
    pub fn read_at(root: &std::path::Path, name: &str) -> Option<Vec<u8>> {
        if !crate::bloody_roar::assets::br3::safe_path(name) {
            return None;
        }
        kumite_fs::read(&root.join("game/image00").join(name.to_ascii_uppercase())).ok()
    }
}

impl GameFiles for GameImage {
    fn read(&self, name: &str) -> Option<Vec<u8>> {
        Self::read_at(&self.0, name)
    }
}

/// The ported program's state.
pub struct Machine {
    pub ram: ram::Ram,
    pub files: Box<dyn GameFiles>,
    /// script instructions met that the port does not run yet: (op, sub-op) → times
    pub unported: BTreeMap<(u8, u8), u32>,
    /// the program's functions called that the port does not have yet (`prog`): address → times
    pub unported_calls: BTreeMap<u32, u32>,
    /// the texture files' bytes by their set's texture table (`texsets`: the engine draws from them)
    pub ti_copies: BTreeMap<u32, Vec<u8>>,
    /// what the frame drew (`draw`), cleared at its start: its 2D and its models
    pub draws: Vec<draw::Draw2d>,
    pub draws3d: Vec<draw::Draw3d>,
    /// the models the game made part of every frame's drawing: (set, matrices, one part, draw state)
    pub live_models: Vec<(u32, u32, Option<u32>, u32)>,
    /// the models' draw state (op 10.09's flags)
    pub model_prim: u32,
    /// the GS's blend equation (its ALPHA register's A, B, C, D) and alpha test (TEST) the 2D primitives draw with, as
    /// the game's scripts set them (op 16): the engine's draw state, not memory of the game's
    pub gs_alpha: u64,
    pub gs_test: u64,
    /// the GS's registers as the program's 2D library last set them (by register number: 0x42 ALPHA_1, 0x47 TEST_1,
    /// 0x46 COLCLAMP, 0x3b TEXA, 0x3d FOGCOL, 0x4e ZBUF_1, ...; `prog::bgfx`): the engine's draw state
    pub gs_regs: [u64; 0x64],
    /// the commands the sound driver received (`sound`), taken by the engine's audio
    pub sound_cmds: Vec<sound::SoundCmd>,
    /// the last flow event the scripts sent (message 2 to every task, its code at `ram_map::FLOW_EVENT`): the engine's
    /// flow reads it (`title`)
    pub flow_event: Option<u32>,
    /// the front end's screen (`title`)
    pub screen: title::Screen,
    /// a CPU-against-CPU fight the options' CPU battle chose (the game's watch mode, `options`)
    pub watch: Option<title::FightChoice>,
    /// the frames `title::Screen::Flow` has waited for the game's flow
    pub flow_frames: u32,
    /// the VS screen task (0x1af68c) showed this frame (`title::versus_hold`)
    pub versus_shown: bool,
    /// the frames the VS screen's last picture is kept on screen while the fight "loads" (`title::versus_hold`)
    pub hold_frames: u32,
    /// the VS screen's last picture (its draws)
    pub versus_draws: Vec<draw::Draw2d>,
    /// the movie showing (`movie`) and those asked for while it shows (name, skip check, looped)
    pub movie: Option<movie::MoviePlay>,
    pub movie_queue: Vec<(String, u32, bool)>,
    /// (engine) the CPU players' randomness: 0 the game's own (every fight the same from the same inputs, as the
    /// port starts the seeds), else a seed the CPU players' random numbers and the C library's are drawn from at each
    /// fight (the app gives the clock's: the variety a PS2's player timing gives)
    pub cpu_entropy: u64,
    /// (engine) the CPU players' variety, 0 (the game's) .. 4: their weighted choices (moves, approaches) evened out
    /// by that many quarters towards their mean, the choices the game rules out (weight 0) kept out
    pub cpu_variety: u8,
    /// (engine) a CPU skill of its own per fighter slot (0..4) in place of the fight's (the settings' +0x1c; 0..0xff),
    /// e.g. a demo's player 1 played by the game's AI; and the fighter whose AI is deciding now (`cpu`)
    pub cpu_skill: [Option<i32>; 4],
    /// (engine) every secret open (`secrets`): the hidden characters, the cleared characters' pictures, the extra
    /// modes; the app's default (`--locked`: the save's own)
    pub secrets_open: bool,
    /// (engine) the VS screen's portraits and names past the program's own two (a 4-fighter fight's), ended with it
    pub vs_extra_sprites: Vec<u32>,
    pub cpu_fighter: u32,
    /// Crossover torso/head samples for op 2c.c5 when there are no native models.
    pub cpu_nodes: Option<[[[f32; 4]; 2]; 2]>,
    /// the main loop's steps left and the screen of the one showing (`boot`)
    pub boot_steps: std::collections::VecDeque<boot::BootStep>,
    pub boot_screen: Option<boot::BootScreen>,
    /// bumped when the textures' copies are dropped (the engine's texture caches start over)
    pub textures_generation: u32,
    /// instructions still to log (`vm::exec`; the debug tools' trace)
    pub trace: u32,
    /// the last instructions run (VM, address, op, sub-op), a ring for the debug tools' reports
    pub recent: [(u32, u32, u8, u8); 32],
    pub recent_at: usize,
    /// the memory card in slot 1 as libmc's calls find it (`memcard`, `prog::w4d`): its storage, the open files'
    /// handles, the current directory (the platform's side of the card; the game's state stays in its RAM)
    pub card: memcard::Card,
    /// a 4-fighter fight's rules while one runs (`multi`; None in the game's own fights): its mode, the fighters'
    /// teams, FREE FOR ALL's round wins
    pub multi: Option<multi::MultiState>,
    // External singles use the same fighter tasks, with an external arena and referee.
    external_match: bool,
    /// the 4-fighter modes' choices between their screens (`multi_menu`)
    pub multi_menu: multi_menu::MultiMenu,
}

impl Machine {
    /// Game ticks per second. Only the verified SLES-50203 program uses PAL timing.
    /// Authored motion tracks keep their own timebase on both discs.
    pub fn frame_rate(&self) -> u32 {
        if self.ram.europe {
            50
        } else {
            60
        }
    }

    /// Scoreboard time. Divide frames into seconds before splitting minutes.
    fn score_time(&self, ticks: i32) -> (i32, i32) {
        let hz = self.frame_rate() as i32;
        (ticks / hz, (ticks % hz) * 100 / hz)
    }

    /// The program at its start: its data sections loaded from `program` (the executable), the pool and the task
    /// ring made.
    pub fn new(program: &[u8], files: Box<dyn GameFiles>) -> Result<Machine, String> {
        let mut ram = ram::Ram::default();
        ram.load_program(program)?;
        let card = files.card();
        let mut m = Machine::with_ram(ram, files);
        if let Some(store) = card {
            m.card = memcard::Card::new(store);
        }
        m.build_sine_table();
        m.display_init();
        // the pads as the engine connects them (pad 1 the keyboard, pad 2 ready for a second player)
        m.pads_update([Some(0), Some(0), None, None]);
        // the boot's init as the main loop's start (0x1bade0) orders it: the file layer on the disc (0x119b48 1), the debug and display settings (0x1bb310),
        // the options' defaults (0x1bb24c), the sound driver started with the common banks (0x1c3fe8) and the sound
        // flags (0x1c50c8: both banks' effects and the music on), the system tasks made and run once (0x12a9a8 0:
        // their first frame resets the battle manager and the players' records, 0x12ac2c), the options applied
        // (0x1bb208: the game settings, the vibration, the music's and the effects' volumes, stereo), then the main
        // loop's state 0 (0x12a9a8 1)
        m.f_119b48(1);
        m.f_12d124();
        m.f_1bb310(0x001f_4b70);
        m.f_1c0d0c();
        m.f_1c131c(5, 0xc, 7);
        m.options_defaults();
        // (engine: every secret open, `secrets`)
        m.secrets_apply();
        m.pad_config_defaults();
        m.f_1c3fe8(u32::MAX);
        m.f_16d768(0x001f_4500);
        m.f_1c50c8(0x13);
        m.f_12a9a8(0);
        m.f_1bb208(0x001f_4bb0);
        m.f_12a9a8(1);
        Ok(m)
    }

    /// The machine on `ram` (the program's sections loaded, or none for the tests): the pool and the task ring made.
    pub fn with_ram(mut ram: ram::Ram, files: Box<dyn GameFiles>) -> Machine {
        heap::init_game(&mut ram);
        task::init(&mut ram);
        Machine {
            ram,
            files,
            unported: BTreeMap::new(),
            unported_calls: BTreeMap::new(),
            ti_copies: BTreeMap::new(),
            trace: 0,
            recent: [(0, 0, 0, 0); 32],
            recent_at: 0,
            draws: Vec::new(),
            draws3d: Vec::new(),
            live_models: Vec::new(),
            model_prim: 0,
            sound_cmds: Vec::new(),
            gs_alpha: 0x44,
            gs_test: 0,
            gs_regs: [0; 0x64],
            flow_event: None,
            screen: title::Screen::Title,
            watch: None,
            flow_frames: 0,
            versus_shown: false,
            hold_frames: 0,
            versus_draws: Vec::new(),
            movie: None,
            movie_queue: Vec::new(),
            cpu_entropy: 0,
            cpu_variety: 0,
            cpu_skill: [None; 4],
            secrets_open: true,
            vs_extra_sprites: Vec::new(),
            cpu_fighter: 0,
            cpu_nodes: None,
            boot_steps: Default::default(),
            boot_screen: None,
            textures_generation: 0,
            card: memcard::Card::new(Box::new(memcard::MemoryCard::default())),
            multi: None,
            external_match: false,
            multi_menu: Default::default(),
        }
    }

    /// A file of the game loaded into the pool: its address, None when missing or memory is short.
    pub fn load_file(&mut self, name: &str) -> Option<u32> {
        let bytes = self.files.read(name)?;
        let at = heap::alloc(&mut self.ram, bytes.len() as u32);
        if at == 0 {
            log::warn!("br3: no memory for {name} ({} bytes)", bytes.len());
            return None;
        }
        self.ram.write(at, &bytes);
        Some(at)
    }

    /// One frame of the task ring: every task's update in ring order (the walk follows the links as they are when it
    /// gets there: an update may add or remove tasks).
    pub fn run_tasks(&mut self) {
        self.draws.clear();
        self.draws3d.clear();
        self.tasks_message_until(0, 0);
    }

    /// The game's message to every task (its broadcast; message 0 is the frame's update).
    pub fn tasks_message(&mut self, msg: u32) {
        self.tasks_message_until(msg, 0);
    }

    /// `tasks_message`, stopping once `n` tasks took it (`message_taken`; 0: every task). The walk follows the links as
    /// they are when it gets there: an update may add or remove tasks.
    pub fn tasks_message_until(&mut self, msg: u32, n: i32) {
        if msg & 2 != 0 {
            self.flow_event = Some(self.ram.r32(ram_map::FLOW_EVENT));
            log::debug!("br3: flow event {:?}", self.flow_event);
        }
        self.ram.w32(ram_map::MESSAGE_TAKEN, 0);
        let head = ram_map::TASK_HEAD;
        let mut node = self.ram.r32(head);
        let mut guard = 0;
        while node != head && guard < 100_000 {
            let next = self.ram.r32(node);
            let update = self.ram.r32(node + 8);
            if update != 0 {
                self.update(update, node + 0x10, msg);
                if n != 0 && n <= self.ram.ri32(ram_map::MESSAGE_TAKEN) {
                    return;
                }
            }
            node = next;
            guard += 1;
        }
    }

    /// A task's update run with `msg` (the game's single-task message; 0 its frame).
    pub fn task_update(&mut self, data: u32, msg: u32) -> bool {
        let update = self.ram.r32(data.wrapping_sub(8));
        update != 0 && self.update(update, data, msg)
    }

    /// A task telling the broadcast it took the message (`tasks_message_until`).
    pub fn message_taken(&mut self) {
        let n = self.ram.r32(ram_map::MESSAGE_TAKEN);
        self.ram.w32(ram_map::MESSAGE_TAKEN, n.wrapping_add(1));
    }

    /// A task's update by the function the game stores for it.
    fn update(&mut self, update: u32, data: u32, msg: u32) -> bool {
        match update {
            ram_map::UPDATE_SCRIPT => self.update_script_task(data, msg),
            sprite::UPDATE_SPRITE => self.update_sprite_task(data, msg),
            menu::UPDATE_MENU => self.update_menu_task(data, msg),
            options::UPDATE_PAD_CONFIG => self.update_pad_config(data, msg),
            options::UPDATE_EASY_SETTINGS => self.update_easy_settings(data, msg),
            multi_hud::UPDATE_MULTI_HUD => self.update_multi_hud(data, msg),
            multi_menu::UPDATE_MULTI_MENU => self.update_multi_menu(data, msg),
            other => {
                if let Some(r) = self.prog_call(other, [data, msg, 0, 0, 0, 0, 0, 0], [0.0; 8]) {
                    return r != 0;
                }
                self.not_ported(other);
                log::trace!("br3: task update {other:#x} not ported");
                false
            }
        }
    }
}

#[cfg(test)]
mod regional_tests {
    use super::*;

    struct Empty;

    impl GameFiles for Empty {
        fn read(&self, _: &str) -> Option<Vec<u8>> {
            None
        }
    }

    #[test]
    fn round_timer_and_score_follow_the_disc() {
        let mut m = Machine::with_ram(Default::default(), Box::new(Empty));
        let round = 0x400000;
        for (pal, times) in [(false, [1200, 2400, 3600, 5400, u32::MAX, 60, u32::MAX]), (true, [1000, 2000, 3000, 4500, u32::MAX, 50, u32::MAX])] {
            m.ram.europe = pal;
            m.ram.w16(ram_map::GAME_MODE, 3);
            for (setting, ticks) in times.into_iter().enumerate() {
                m.ram.w16(0x1f52c4, setting as u16);
                m.f_12f9b0(round, 0);
                assert_eq!(m.ram.r32(round + 0x10), ticks);
                for _ in 0..m.frame_rate() {
                    m.f_12fcd8(round);
                }
                assert_eq!(m.ram.r32(round + 0x10), if ticks == u32::MAX { ticks } else { ticks - m.frame_rate() });
            }
            m.ram.w16(ram_map::GAME_MODE, 5);
            m.f_12f9b0(round, 0);
            assert_eq!(m.ram.r32(round + 0x10), times[2]);
            assert_eq!(m.score_time(if pal { 3025 } else { 3630 }), (60, 50));
        }
    }
}
