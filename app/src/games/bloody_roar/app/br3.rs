//! OpenKumite supplies the window, event loop and pack through `host::Player`.
//!
//! The game runs on `fight::br3::Machine` at 50 Hz (PAL) or 60 Hz (US), from boot through the menus and fights. F1 opens the stage
//! and fighter viewer or restarts the game. Older installs without the game scripts open the viewer directly.
//!
//! Viewer keys: Tab the side (P1 / P2), Left / Right its fighter, Up / Down its clip, B human / beast form, C costume,
//! Q / E the stage, Space pause, M music on / off, H the help, mouse drag / wheel the camera (R resets it), Esc returns to Game data.

use crate::games::bloody_roar::assets::br3::{Br3Data, Fighter};
use crate::games::bloody_roar::audio::Audio;
#[cfg(not(target_arch = "wasm32"))]
use crate::games::bloody_roar::fight::br3::memcard::CardEntry;
use crate::games::bloody_roar::fight::br3::memcard::CardStore;
use crate::games::bloody_roar::fight::br3::{GameFiles, Machine};
use crate::games::bloody_roar::present::br3_front::FrontView;
use crate::games::bloody_roar::present::br3_scene::{self, Br3Scene, Camera, FighterPose, Shown};
use crate::games::bloody_roar::render::ConsolePass;
use std::path::PathBuf;
use std::sync::Arc;
use winit::application::ApplicationHandler;
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::ActiveEventLoop;
use winit::keyboard::{Key, NamedKey};
use winit::window::{Window, WindowId};

pub struct Br3Config {
    /// the BR3 pack directory
    pub data_dir: PathBuf,
    pub data: Br3Data,
    /// `--p1 / --p2 / --stage`: the fighters' codes and the stage's id to start with
    pub p1: Option<String>,
    pub p2: Option<String>,
    pub stage: Option<String>,
    /// `--locked`: the original's progression (the secrets only as the save has them; `fight::br3::secrets`)
    pub locked: bool,
}

/// One side's choice.
#[derive(Clone, Copy, Debug, Default)]
struct Side {
    fighter: usize,
    costume: u8,
    beast: bool,
    /// index into the model's `body_clips`
    clip: usize,
    /// the clip's time (seconds)
    t: f32,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    View,
    /// the game's own front end, its program ported (`fight::br3`)
    Front,
}

/// The install's copy of the game's files (`game/image00/`, by the game's lower-case names).
struct Install(PathBuf);

impl GameFiles for Install {
    fn read(&self, name: &str) -> Option<Vec<u8>> {
        if !crate::games::bloody_roar::assets::br3::safe_path(name) {
            return None;
        }
        kumite_fs::read(&self.0.join("game/image00").join(name.to_ascii_uppercase())).ok()
    }
    fn movie(&self, name: &str) -> Option<Vec<u8>> {
        if !crate::games::bloody_roar::assets::br3::safe_path(name) {
            return None;
        }
        kumite_fs::read(&self.0.join("movies").join(format!("{}.PSS", name.to_ascii_uppercase()))).ok()
    }

    fn card(&self) -> Option<Box<dyn CardStore>> {
        #[cfg(target_arch = "wasm32")]
        return Some(Box::new(super::host::BrowserCard::load()));
        #[cfg(not(target_arch = "wasm32"))]
        Some(Box::new(CardDir::for_install(&self.0)))
    }
}

/// The game's memory card in slot 1 as a directory of the host (`fight::br3::memcard`): the card's directories and
/// files as the game names them (`BASLUS-20212file1/icon.sys`, ...). `OKB_BR3MEMCARD` names the directory, else it is
/// `memcard/` in the install's folder; made at the first write (no directory: an empty formatted card).
#[cfg(not(target_arch = "wasm32"))]
pub struct CardDir(PathBuf);

#[cfg(not(target_arch = "wasm32"))]
impl CardDir {
    /// The card of the install at `data_dir`.
    pub fn for_install(data_dir: &std::path::Path) -> CardDir {
        CardDir(std::env::var_os("OKB_BR3MEMCARD").map(PathBuf::from).unwrap_or_else(|| {
            if data_dir.ends_with("packs/br3") {
                crate::games::bloody_roar::platform::storage::dir().join("br3/memcard")
            } else {
                data_dir.join("memcard")
            }
        }))
    }

    fn at(&self, path: &str) -> Option<PathBuf> {
        crate::games::bloody_roar::assets::br3::safe_path(path).then(|| self.0.join(path))
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl CardStore for CardDir {
    fn list(&self, dir: &str) -> Option<Vec<CardEntry>> {
        let at = if dir.is_empty() { self.0.clone() } else { self.at(dir)? };
        let rd = match std::fs::read_dir(&at) {
            Ok(rd) => rd,
            // the card's root before anything was saved: an empty card
            Err(_) if dir.is_empty() && !at.exists() => return Some(Vec::new()),
            Err(_) => return None,
        };
        let mut v: Vec<CardEntry> = rd
            .flatten()
            .filter_map(|e| {
                let m = e.metadata().ok()?;
                Some(CardEntry { name: e.file_name().to_string_lossy().into_owned(), dir: m.is_dir(), size: if m.is_dir() { 0 } else { m.len() as u32 } })
            })
            .collect();
        v.sort_by(|a, b| a.name.cmp(&b.name));
        Some(v)
    }

    fn read(&self, path: &str) -> Option<Vec<u8>> {
        std::fs::read(self.at(path)?).ok()
    }

    fn write(&mut self, path: &str, bytes: &[u8]) -> bool {
        let Some(at) = self.at(path) else { return false };
        let ok = at.parent().is_some_and(|p| std::fs::create_dir_all(p).is_ok()) && std::fs::write(&at, bytes).is_ok();
        if !ok {
            log::warn!("br3: memory card file {} not written", at.display());
        }
        ok
    }

    fn make_dir(&mut self, path: &str) -> bool {
        self.at(path).is_some_and(|p| std::fs::create_dir_all(p).is_ok())
    }

    fn remove(&mut self, path: &str) -> bool {
        let Some(at) = self.at(path) else { return false };
        if at.is_dir() {
            std::fs::remove_dir(&at).is_ok()
        } else {
            std::fs::remove_file(&at).is_ok()
        }
    }
}

pub(super) struct Br3App {
    cfg: Br3Config,
    window: Option<Arc<Window>>,
    pub(super) renderer: Option<ConsolePass>,
    audio: Audio,
    /// the game's sound driver as the engine plays it (the front end's sound commands)
    snd: crate::games::bloody_roar::audio::br3::Br3Sound,
    scene: Br3Scene,
    mode: Mode,
    sides: [Side; 2],
    /// which side the keys change
    active: usize,
    stage: usize,
    stage_t: f32,
    paused: bool,
    music: bool,
    help: bool,
    cam: Camera,
    drag: Option<(f64, f64)>,
    cursor: (f64, f64),
    last: Option<web_time::Instant>,
    /// what failed to load (shown)
    error: Option<String>,
    /// the ported front end and its picture (Mode::Front)
    front: Option<(Machine, FrontView)>,
    clock: FrontClock,
    keys: FrontKeys,
    pads: super::gamepads::Pads,
    #[cfg(target_os = "android")]
    pub(super) mobile: super::host::Mobile,
    /// OKB_BR3PAD (`fight::br3::menu::pad_script`) and the front end's frame count
    pad_script: Vec<(u64, u16)>,
    front_frame: u64,
    /// the OKB_BR3SHOTS frames saved
    #[cfg(not(target_arch = "wasm32"))]
    shots_done: Vec<u64>,
    /// the app asked to quit (OKB_BR3SHOTS done)
    quit: bool,
}

/// OKB_BR3FIGHT is positional. A missing or invalid field keeps its
/// own default. Character zero names the common script, not a fighter.
fn fight_choice(input: &str) -> crate::games::bloody_roar::fight::br3::title::FightChoice {
    let mut fields = input.split(',');
    let mut field = |min, max, default| fields.next().and_then(|s| s.trim().parse::<u32>().ok()).filter(|n| (min..=max).contains(n)).unwrap_or(default);
    let (p1, p2, stage) = (field(1, 14, 12), field(1, 14, 1), field(1, 9, 1));
    crate::games::bloody_roar::fight::br3::title::FightChoice { fighters: [(p1, field(0, 2, 0) as u8), (p2, field(0, 2, 0) as u8)], stage }
}

/// Fractional ticks in billionths. Bound the backlog after a stall while keeping
/// the fractional part on ordinary slow frames (e.g. PAL on a 24 Hz display).
#[derive(Default)]
struct FrontClock(u64);

impl FrontClock {
    fn advance(&mut self, elapsed: std::time::Duration, hz: u32) -> u64 {
        let nanos = elapsed.as_nanos().min(100_000_000) as u64;
        self.0 += nanos * u64::from(hz);
        let ticks = self.0 / 1_000_000_000;
        self.0 %= 1_000_000_000;
        ticks.min(4)
    }
}

/// Save taps between two display fields. Arrows belong to player 2 in
/// versus and also drive player 1 when playing alone.
#[derive(Default)]
struct FrontKeys {
    held: [u16; 3],
    pressed: [u16; 3],
}

impl FrontKeys {
    fn update(&mut self, key: winit::keyboard::PhysicalKey, down: bool) {
        let (a, b, arrows) = pad_buttons(key);
        for (i, mask) in [a, b, arrows].into_iter().enumerate() {
            if down {
                self.pressed[i] |= mask & !self.held[i];
                self.held[i] |= mask;
            } else {
                self.held[i] &= !mask;
            }
        }
    }

    fn sample(&mut self, versus: bool) -> [u16; 2] {
        let [a, b, arrows] = std::array::from_fn(|i| self.held[i] | self.pressed[i]);
        self.pressed = [0; 3];
        [a | if versus { 0 } else { arrows }, b | arrows]
    }
}

/// A key's buttons on the game's pads 1 and 2 (the main game's keyboard layout, `devices`: player 1 W A S D, J K L I,
/// U O, Enter, Backspace, and 1 / 3 for L2 / R2; player 2 the arrows and the numpad); the arrows apart, as they
/// also move player 1 outside a versus game.
fn pad_buttons(key: winit::keyboard::PhysicalKey) -> (u16, u16, u16) {
    use crate::games::bloody_roar::fight::br3::menu::button as b;
    use winit::keyboard::{KeyCode, PhysicalKey};
    let PhysicalKey::Code(k) = key else { return (0, 0, 0) };
    let extra = match k {
        KeyCode::Digit1 => b::L2,
        KeyCode::Digit3 => b::R2,
        _ => 0,
    };
    let arrows = matches!(k, KeyCode::ArrowUp | KeyCode::ArrowDown | KeyCode::ArrowLeft | KeyCode::ArrowRight);
    let p2 = super::devices::key_bit2(k);
    (super::devices::key_bit(k) | extra, if arrows { 0 } else { p2 }, if arrows { p2 } else { 0 })
}

pub(super) fn create(cfg: Br3Config) -> Br3App {
    let find = |code: &Option<String>, fallback: usize| {
        code.as_ref().and_then(|c| cfg.data.fighters.iter().position(|f| f.code.eq_ignore_ascii_case(c))).unwrap_or(fallback.min(cfg.data.fighters.len().saturating_sub(1)))
    };
    let p1 = find(&cfg.p1, 0);
    let p2 = find(&cfg.p2, cfg.data.fighters.len().saturating_sub(1));
    let stage = cfg.stage.as_ref().and_then(|s| cfg.data.stages.iter().position(|x| x.id == *s)).unwrap_or(0);
    let music_dir = cfg.data_dir.join("audio/music");
    Br3App {
        cfg,
        window: None,
        renderer: None,
        audio: Audio::new(),
        snd: crate::games::bloody_roar::audio::br3::Br3Sound::new(music_dir),
        scene: Br3Scene::default(),
        mode: Mode::View,
        sides: [Side { fighter: p1, ..Side::default() }, Side { fighter: p2, ..Side::default() }],
        active: 0,
        stage,
        stage_t: 0.0,
        paused: false,
        music: crate::games::bloody_roar::base::env::var("MUTE").is_err(),
        help: true,
        cam: Camera::default(),
        drag: None,
        cursor: (0.0, 0.0),
        last: None,
        error: None,
        front: None,
        clock: FrontClock::default(),
        keys: FrontKeys::default(),
        pads: super::gamepads::Pads::new(),
        #[cfg(target_os = "android")]
        mobile: Default::default(),
        pad_script: crate::games::bloody_roar::base::env::var("BR3PAD").map(|t| crate::games::bloody_roar::fight::br3::menu::pad_script(&t)).unwrap_or_default(),
        front_frame: 0,
        #[cfg(not(target_arch = "wasm32"))]
        shots_done: Vec::new(),
        quit: false,
    }
}

impl Br3App {
    fn read(&self, rel: &str) -> Result<Vec<u8>, String> {
        if !crate::games::bloody_roar::assets::br3::safe_path(rel) {
            return Err("Invalid BR3 pack path".into());
        }
        kumite_fs::read(&self.cfg.data_dir.join(rel)).map_err(|e| format!("{rel}: {e}"))
    }

    fn fighter(&self, side: usize) -> &Fighter {
        &self.cfg.data.fighters[self.sides[side].fighter]
    }

    /// Loads side `side`'s model (its fighter, costume and form), starting it on its idle clip when `idle`.
    fn load_fighter(&mut self, side: usize, idle: bool) {
        let s = self.sides[side];
        let f = self.fighter(side).clone();
        let costumes = f.costumes();
        let costume = if costumes.contains(&s.costume) { s.costume } else { costumes.first().copied().unwrap_or(0) };
        self.sides[side].costume = costume;
        let Some(path) = f.model(costume, s.beast) else {
            self.error = Some(format!("{}: no model for costume {} ({})", f.code, costume + 1, if s.beast { "beast" } else { "human" }));
            return;
        };
        let t = web_time::Instant::now();
        let r = self.read(&path).and_then(|b| Shown::load(self.renderer.as_mut().ok_or("no renderer")?, &b));
        match r {
            Ok(shown) => {
                log::info!("br3: {path} loaded in {:.0} ms ({} clips)", t.elapsed().as_secs_f64() * 1000.0, shown.model.clips.len());
                let clips = shown.body_clips().len();
                if idle || s.clip >= clips {
                    self.sides[side].clip = shown.clip_with("stand").unwrap_or(0);
                    self.sides[side].t = 0.0;
                }
                self.scene.fighters[side] = Some(shown);
            }
            Err(e) => {
                log::error!("br3: {e}");
                self.error = Some(e);
                self.scene.fighters[side] = None;
            }
        }
    }

    fn load_stage(&mut self) {
        let st = self.cfg.data.stages[self.stage].clone();
        let t = web_time::Instant::now();
        let r = self.read(&st.file()).and_then(|b| Shown::load(self.renderer.as_mut().ok_or("no renderer")?, &b));
        match r {
            Ok(s) => {
                log::info!("br3: stage {} loaded in {:.0} ms", st.id, t.elapsed().as_secs_f64() * 1000.0);
                self.scene.stage = Some(s);
            }
            Err(e) => {
                log::error!("br3: {e}");
                self.error = Some(e);
                self.scene.stage = None;
            }
        }
        self.stage_t = 0.0;
        self.play_music();
    }

    fn play_music(&mut self) {
        self.audio.stop_music();
        if !self.music {
            return;
        }
        let st = &self.cfg.data.stages[self.stage];
        let Some(path) = st.music(&self.cfg.data.music) else { return };
        match self.read(&path).and_then(|b| crate::games::bloody_roar::formats::adp::decode(&b)) {
            Ok(m) => self.audio.play_music(Arc::new(m), true),
            Err(e) => log::warn!("br3: music {path}: {e}"),
        }
    }

    /// The game's front end (the install has its files, data format 2), else the viewer.
    pub(super) fn attach(&mut self, window: Arc<Window>, mut renderer: ConsolePass) {
        // The window can receive its first resize while WebGPU is still requesting a device.
        // Use its current physical size before presenting the first frame.
        let size = window.inner_size();
        if (size.width, size.height) != (renderer.size()[0], renderer.size()[1]) {
            renderer.resize(size.width, size.height);
        }
        self.window = Some(window);
        self.renderer = Some(renderer);
        #[cfg(not(target_arch = "wasm32"))]
        self.audio.start();
        self.start_game();
        self.set_title();
    }

    pub(super) fn resume_host(&mut self, window: Arc<Window>) -> Result<(), String> {
        self.last = None;
        if let Some(r) = self.renderer.as_mut() {
            let size = window.inner_size();
            r.resume_surface(window, size.width, size.height)?;
        }
        self.audio.start();
        Ok(())
    }

    pub(super) fn suspend_host(&mut self) {
        self.audio.suspend();
        self.keys = FrontKeys::default();
        #[cfg(target_os = "android")]
        {
            self.mobile = Default::default();
        }
        if let Some(r) = self.renderer.as_mut() {
            r.suspend();
        }
    }

    fn start_game(&mut self) {
        let dir = self.cfg.data_dir.clone();
        let program = kumite_fs::read(&dir.join(self.cfg.data.program));
        match program.map_err(|e| e.to_string()).and_then(|p| Machine::new(&p, Box::new(Install(dir)))) {
            Ok(mut m) if kumite_fs::exists(&self.cfg.data_dir.join("game/image00/ISSHIKI/TITLE/TITLE.SEQ")) => {
                // the CPU players unpredictable as against a person at a PS2 (`fight::br3::cpu`): a new seed every
                // session; OKB_BR3CPUVARIETY=0..4 (0: the game's own choices; default 2)
                if self.cfg.locked {
                    m.secrets_lock();
                }
                m.cpu_entropy = crate::games::bloody_roar::clock_seed() | 1;
                m.cpu_variety = std::env::var("OKB_BR3CPUVARIETY").ok().and_then(|v| v.parse().ok()).unwrap_or(2).min(4);
                // OKB_BR3START=select: the character select first (for comparing the screen)
                let first = match std::env::var("OKB_BR3START").as_deref() {
                    Ok("select") => m.select_start(),
                    // OKB_BR3START=fight (OKB_BR3FIGHT=p1,p2,stage as br3vm's): a fight straight away
                    Ok("fight") => {
                        let input = std::env::var("OKB_BR3FIGHT").unwrap_or_default();
                        m.fight_start(fight_choice(&input))
                    }
                    // OKB_BR3START=title: the title at once (no movies)
                    Ok("title") => m.title_start(),
                    // the game's start: the logos and the opening movie, then the title
                    _ => m.boot_start(),
                };
                if first == 0 {
                    log::warn!("br3: the title script did not start: the viewer instead");
                    return self.start_view();
                }
                self.audio.stop_music();
                self.snd = crate::games::bloody_roar::audio::br3::Br3Sound::new(self.cfg.data_dir.join("audio/music"));
                self.front = Some((m, FrontView::default()));
                self.mode = Mode::Front;
                self.clock = FrontClock::default();
                self.front_frame = 0;
                self.last = None;
                self.set_title();
            }
            Ok(_) => {
                log::info!("br3: the install has no game files (convert the disc again): the viewer");
                self.start_view();
            }
            Err(e) => {
                log::warn!("br3: the program: {e}: the viewer instead");
                self.start_view();
            }
        }
    }

    fn start_view(&mut self) {
        self.mode = Mode::View;
        self.load_stage();
        self.load_fighter(0, true);
        self.load_fighter(1, true);
        self.set_title();
    }

    fn set_title(&self) {
        let Some(w) = &self.window else { return };
        let t = match self.mode {
            Mode::Front => "OpenKumite · Bloody Roar 3".to_string(),
            Mode::View => format!("OpenKumite · Bloody Roar 3 - {} vs {} - {}", self.fighter(0).label(), self.fighter(1).label(), self.cfg.data.stages[self.stage].label()),
        };
        w.set_title(&t);
    }

    fn key(&mut self, key: &Key) {
        if let Key::Named(NamedKey::F1) = key {
            match self.mode {
                Mode::Front => {
                    self.front = None;
                    self.keys = FrontKeys::default();
                    self.start_view();
                }
                _ => {
                    self.audio.stop_music();
                    self.scene = Br3Scene::default();
                    self.start_game();
                }
            }
            return;
        }
        if self.mode == Mode::Front {
            return;
        }
        let n = self.cfg.data.fighters.len();
        let a = self.active;
        let step = |i: usize, n: usize, fwd: bool| if fwd { (i + 1) % n.max(1) } else { (i + n.max(1) - 1) % n.max(1) };
        match key {
            Key::Named(NamedKey::Tab) => self.active = 1 - a,
            Key::Named(NamedKey::ArrowLeft) | Key::Named(NamedKey::ArrowRight) => {
                self.sides[a].fighter = step(self.sides[a].fighter, n, matches!(key, Key::Named(NamedKey::ArrowRight)));
                self.load_fighter(a, true);
                self.set_title();
            }
            Key::Named(NamedKey::ArrowUp) | Key::Named(NamedKey::ArrowDown) => {
                let clips = self.scene.fighters[a].as_ref().map_or(0, |f| f.body_clips().len());
                if clips > 0 {
                    self.sides[a].clip = step(self.sides[a].clip, clips, matches!(key, Key::Named(NamedKey::ArrowDown)));
                    self.sides[a].t = 0.0;
                }
            }
            Key::Named(NamedKey::Space) => self.paused = !self.paused,
            Key::Character(c) => match c.to_ascii_lowercase().as_str() {
                "b" => {
                    self.sides[a].beast = !self.sides[a].beast;
                    // the same move in the other form: the beast clips are the human ones + 200
                    let name = self.scene.fighters[a].as_ref().and_then(|f| f.body_clips().get(self.sides[a].clip).map(|s| s.to_string()));
                    self.load_fighter(a, false);
                    if let (Some(name), Some(f)) = (name, &self.scene.fighters[a]) {
                        let other = counterpart(&name, self.sides[a].beast);
                        if let Some(k) = other.and_then(|o| f.body_clips().iter().position(|c| c.starts_with(&o))) {
                            self.sides[a].clip = k;
                        }
                    }
                }
                "c" => {
                    let cs = self.fighter(a).costumes();
                    if !cs.is_empty() {
                        let k = cs.iter().position(|&c| c == self.sides[a].costume).unwrap_or(0);
                        self.sides[a].costume = cs[(k + 1) % cs.len()];
                        self.load_fighter(a, false);
                    }
                }
                "q" | "e" => {
                    self.stage = step(self.stage, self.cfg.data.stages.len(), c.eq_ignore_ascii_case("e"));
                    self.load_stage();
                    self.set_title();
                }
                "m" => {
                    self.music = !self.music;
                    self.play_music();
                }
                "h" => self.help = !self.help,
                "r" => self.cam = Camera::default(),
                _ => {}
            },
            _ => {}
        }
    }

    fn redraw(&mut self) {
        let now = web_time::Instant::now();
        let elapsed = self.last.map_or(std::time::Duration::ZERO, |l| now - l);
        let dt = elapsed.as_secs_f32().min(0.1);
        self.last = Some(now);
        let Some(r) = self.renderer.as_mut() else { return };
        let (w, h) = (r.size()[0] as f32, r.size()[1] as f32);
        let px = (h / 360.0).round().clamp(1.0, 4.0);
        let mut rects = Vec::new();
        match self.mode {
            Mode::Front => {
                let Some((m, view)) = self.front.as_mut() else { return };
                for _ in 0..self.clock.advance(elapsed, m.frame_rate()) {
                    m.front_frame();
                    let scripted = crate::games::bloody_roar::fight::br3::menu::pad_script_at(&self.pad_script, self.front_frame);
                    let pads = self.pads.poll();
                    #[cfg(target_os = "android")]
                    let pads = self.mobile.merge(pads);
                    let versus = m.ram.r16(crate::games::bloody_roar::fight::br3::ram_map::GAME_MODE) == 3;
                    let keys = self.keys.sample(versus);
                    let p1 = keys[0] | pads[0] | scripted;
                    let p2 = keys[1] | pads[1];
                    // pads 3 and 4: the third and fourth gamepads (the 4-fighter modes' players), connected while
                    // a gamepad has that player
                    let port = |k: usize| {
                        let connected = self.pads.connected(k);
                        #[cfg(target_os = "android")]
                        let connected = connected || self.mobile.connected[k];
                        connected.then_some(pads[k])
                    };
                    m.pads_update([Some(p1), Some(p2), port(2), port(3)]);
                    self.front_frame += 1;
                    // the frame's sound commands to the driver (the music too unless it is off: M, OKB_MUTE)
                    let music = self.music;
                    let cmds = m.sound_cmds.drain(..).filter(|c| music || !matches!(c, crate::games::bloody_roar::fight::br3::sound::SoundCmd::Music { .. }));
                    self.snd.apply(&mut self.audio, cmds);
                }
                #[cfg(target_os = "android")]
                self.mobile.draw(&mut rects, w, h);
                // OKB_BR3SHOTS=n,m,...: those front frames (counted from the start) saved as okb_br3_<n>.png; the app quits
                // 5 frames after the last
                #[cfg(target_arch = "wasm32")]
                view.draw(r, m, &rects);
                #[cfg(not(target_arch = "wasm32"))]
                {
                    let shots: Vec<u64> = std::env::var("OKB_BR3SHOTS").ok().map(|v| v.split(',').filter_map(|x| x.parse().ok()).collect()).unwrap_or_default();
                    let shot = shots.iter().copied().find(|&n| n <= self.front_frame && !self.shots_done.contains(&n));
                    r.ps2_capture = shot.is_some();
                    view.draw(r, m, &rects);
                    if let (Some(n), Some((w, h, px))) = (shot, r.ps2_shot.take()) {
                        let path = format!("okb_br3_{n:05}.png");
                        let _ = image::save_buffer(&path, &px, w, h, image::ExtendedColorType::Rgba8);
                        log::info!("saved {path}");
                        self.shots_done.push(n);
                    }
                    if shots.iter().max().is_some_and(|&m| self.front_frame > m + 5) {
                        self.quit = true;
                    }
                }
            }
            Mode::View => {
                if !self.paused {
                    self.stage_t += dt;
                    for s in &mut self.sides {
                        s.t += dt;
                    }
                }
                let clips: Vec<Option<String>> = (0..2).map(|k| self.scene.fighters[k].as_ref().and_then(|f| f.body_clips().get(self.sides[k].clip).map(|s| s.to_string()))).collect();
                for k in 0..2 {
                    let f = &self.cfg.data.fighters[self.sides[k].fighter];
                    let form = if self.sides[k].beast { "BEAST" } else { "HUMAN" };
                    let line1 = format!("{}{} {}", if self.active == k { "> " } else { "  " }, if k == 0 { "P1" } else { "P2" }, f.label().to_uppercase());
                    let line2 = format!("   {form}  COSTUME {}", self.sides[k].costume + 1);
                    let line3 = format!("   {}", clips[k].as_deref().unwrap_or("-"));
                    let x = if k == 0 { 8.0 * px } else { w - 8.0 * px - br3_scene::text_width(&line1, px).max(br3_scene::text_width(&line3, px)).max(br3_scene::text_width(&line2, px)) };
                    for (i, l) in [line1, line2, line3].iter().enumerate() {
                        let c = if self.active == k { [1.0, 1.0, 1.0, 1.0] } else { [0.75, 0.75, 0.75, 1.0] };
                        br3_scene::text(&mut rects, l, x, 8.0 * px + i as f32 * 12.0 * px, px, c);
                    }
                }
                let st = self.cfg.data.stages[self.stage].label().to_uppercase();
                br3_scene::text(&mut rects, &st, (w - br3_scene::text_width(&st, px)) / 2.0, 8.0 * px, px, [1.0, 0.85, 0.5, 1.0]);
                if self.paused {
                    br3_scene::text(&mut rects, "PAUSED", (w - br3_scene::text_width("PAUSED", px * 2.0)) / 2.0, h * 0.4, px * 2.0, [1.0; 4]);
                }
                if self.help {
                    let lines = ["TAB SIDE  LEFT/RIGHT FIGHTER  UP/DOWN MOVE  B BEAST  C COSTUME", "Q/E STAGE  SPACE PAUSE  M MUSIC  MOUSE CAMERA  R RESET  H HELP  ESC BACK"];
                    for (i, l) in lines.iter().enumerate() {
                        br3_scene::text(&mut rects, l, 8.0 * px, h - (26.0 - i as f32 * 12.0) * px, px, [0.8, 0.8, 0.8, 0.9]);
                    }
                }
                if let Some(e) = &self.error {
                    br3_scene::text(&mut rects, e, 8.0 * px, h - 40.0 * px, px, [1.0, 0.5, 0.4, 1.0]);
                }
                let poses = [0, 1].map(|k| FighterPose { clip: clips[k].as_deref(), t: self.sides[k].t });
                self.scene.draw(r, &self.cam, self.stage_t, poses, &rects);
            }
        }
    }
}

/// The same move's clip in the other form: "motNNN" ↔ "mot(NNN ± 200)" (the converter's names; beast versions are
/// 200 above), as a name prefix.
fn counterpart(name: &str, beast: bool) -> Option<String> {
    let n: u32 = name.strip_prefix("mot")?.get(..3)?.parse().ok()?;
    let m = if beast { n + 200 } else { n.checked_sub(200)? };
    Some(format!("mot{m:03}"))
}

impl ApplicationHandler for Br3App {
    fn resumed(&mut self, _: &ActiveEventLoop) {} // The host restores the existing surface.

    fn window_event(&mut self, el: &ActiveEventLoop, _: WindowId, ev: WindowEvent) {
        match ev {
            WindowEvent::CloseRequested => el.exit(),
            WindowEvent::Touch(_) | WindowEvent::MouseInput { state: ElementState::Pressed, .. } if cfg!(target_arch = "wasm32") => self.audio.start(),
            WindowEvent::Resized(s) => {
                if let Some(r) = self.renderer.as_mut() {
                    r.resize(s.width.max(1), s.height.max(1));
                }
            }
            WindowEvent::Focused(false) => {
                self.keys = FrontKeys::default();
                self.drag = None;
            }
            WindowEvent::KeyboardInput { event, .. } => {
                self.audio.start();
                if !event.repeat {
                    let pressed = event.state == ElementState::Pressed;
                    if matches!(self.mode, Mode::Front) {
                        self.keys.update(event.physical_key, pressed);
                    }
                    if pressed {
                        self.key(&event.logical_key);
                    }
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.cursor = (position.x, position.y);
                if let Some((x, y)) = self.drag {
                    self.cam.yaw -= ((position.x - x) * 0.008) as f32;
                    self.cam.pitch = (self.cam.pitch + ((position.y - y) * 0.006) as f32).clamp(-0.3, 1.4);
                    self.drag = Some((position.x, position.y));
                }
            }
            WindowEvent::MouseInput { state, button: MouseButton::Left, .. } => {
                self.drag = (state == ElementState::Pressed).then_some(self.cursor);
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let d = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(p) => p.y as f32 / 40.0,
                };
                self.cam.dist = (self.cam.dist * (1.0 - d * 0.08)).clamp(1.2, 40.0);
            }
            WindowEvent::RedrawRequested => {
                self.redraw();
                if self.quit {
                    el.exit();
                }
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, _: &ActiveEventLoop) {
        if let Some(w) = &self.window {
            w.request_redraw();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn direct_fight_ids_are_bounded_and_never_shift_positions() {
        for args in ["", "0,0,0", "15,999,10,256,3"] {
            let c = super::fight_choice(args);
            assert_eq!((c.fighters, c.stage), ([(12, 0), (1, 0)], 1));
        }
        let c = super::fight_choice(",14, 9,2,1");
        assert_eq!((c.fighters, c.stage), ([(12, 2), (14, 1)], 9));
    }

    #[test]
    fn regional_clock_preserves_fractional_ticks() {
        use std::time::Duration;
        for hz in [50, 60] {
            for redraws in [24, 50, 60, 120, 144] {
                let mut clock = FrontClock::default();
                let at = |i| i * 1_000_000_000u64 / redraws;
                let ticks: u64 = (1..=redraws).map(|i| clock.advance(Duration::from_nanos(at(i) - at(i - 1)), hz)).sum();
                assert_eq!(ticks, u64::from(hz));
            }
        }
    }

    #[test]
    fn between_tick_taps_reach_each_pad_once() {
        use crate::games::bloody_roar::fight::br3::menu::button::{CROSS, LEFT, START};
        use winit::keyboard::{KeyCode, PhysicalKey::Code};
        let mut keys = FrontKeys::default();
        for key in [KeyCode::KeyK, KeyCode::NumpadEnter] {
            keys.update(Code(key), true);
            keys.update(Code(key), false);
        }
        keys.update(Code(KeyCode::ArrowLeft), true);
        assert_eq!(keys.sample(true), [CROSS, START | LEFT]);
        assert_eq!(keys.sample(true), [0, LEFT]);
        assert_eq!(keys.sample(false), [LEFT, LEFT]);
        keys.update(Code(KeyCode::ArrowLeft), false);
        assert_eq!(keys.sample(true), [0; 2]);
    }

    #[test]
    fn beast_counterparts() {
        assert_eq!(counterpart("mot000 stand", true).as_deref(), Some("mot200"));
        assert_eq!(counterpart("mot217 stand to crouch (beast)", false).as_deref(), Some("mot017"));
        assert_eq!(counterpart("mot017", false), None);
        assert_eq!(counterpart("ambient:0500:000", true), None);
    }
}
