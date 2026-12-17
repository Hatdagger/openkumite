//! Soulcalibur II joins the same native shell as Tobal 2.
mod cinema;
mod correctives;
mod effects;
mod hair;
mod hud;
mod light;
mod performance;
mod portrait;
mod roster;
mod scenery;
use performance::{Cut, Shot};
mod view;
mod voices;
use super::native::{Host, Runtime};
use crate::menu::Key;
use anyhow::{Context, Result};
use kumite_game::soulcalibur2::{
    data,
    series::{arcade_opponent, Mode, Pick, Series},
    Fight, STAGES,
};
use kumite_render::{Camera, Renderer};
use ok_soulcalibur2_converter::audio;
use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};
use winit::{event::KeyEvent, keyboard::KeyCode};

pub(crate) type Play = Host<Game>;
#[derive(Clone, Copy, PartialEq)]
enum Screen {
    Title,
    Mode,
    TeamSize,
    Roster,
    Arena,
    Fight,
}

pub(crate) struct Game {
    graphics: Option<(kumite_render::RenderSettings, bool)>,
    polished: bool,
    root: PathBuf,
    names: Vec<String>,
    screen: Screen,
    mode: Mode,
    cpu_level: usize,
    picks: [usize; 2],
    unlock_all: bool,
    skip_intro: bool,
    outfits: [usize; 2],
    ready: [bool; 2],
    stage: usize,
    fight: Option<Fight>,
    scene: Option<view::Scene>,
    cut: Option<Cut>,
    preview: Option<view::Preview>,
    art: hud::Art,
    paused: bool,
    tick: usize,
    series: Series,
    team_size: usize,
    new_record: bool,
    records: crate::save::Records,
    sounds: [Option<Arc<[f32]>>; 3],
    voices: [voices::Bank; 2],
    name: Option<Arc<[f32]>>,
    cue: Option<usize>,
    cinema: Option<Box<cinema::Player>>,
    reel: usize,
    track: Option<usize>,
}
// The first eight slots are full-detail costumes. The next eight contain
// their low-detail counterparts, which do not belong in the picker.
fn costume_count(root: &Path, fighter: usize) -> usize {
    let base = ok_soulcalibur2_converter::fighter_slot(fighter);
    (1..8).find(|i| !kumite_fs::exists(&root.join(format!("olk/4-{}.bin", base + i)))).unwrap_or(8)
}

impl Game {
    fn new(root: &Path, args: &[String]) -> Result<Self> {
        let names = data::roster(root)?;
        let opt = |key: &str| args.windows(2).find(|p| p[0] == key).map(|p| p[1].as_str());
        let mut picks = [0, 2];
        for (i, key) in ["--p1", "--p2"].into_iter().enumerate() {
            if let Some(name) = opt(key) {
                picks[i] = names.iter().position(|s| s.eq_ignore_ascii_case(name)).context("unknown Soulcalibur II fighter")?;
            }
        }
        let mut outfits = [0; 2];
        for (seat, flag) in ["--p1-costume", "--p2-costume"].iter().enumerate() {
            let count = costume_count(root, picks[seat]);
            let selected = opt(flag).map(str::parse::<usize>).transpose()?.unwrap_or((seat + 1).min(count));
            anyhow::ensure!((1..=count).contains(&selected), "expected costume 1 to {count} for {}", names[picks[seat]]);
            outfits[seat] = selected - 1;
        }
        let stage = if let Some(v) = opt("--arena") {
            let id = v.parse::<usize>()?;
            STAGES.iter().position(|s| *s == id).context("unknown stage record")?
        } else {
            0
        };
        let flag = |k: &str| args.iter().any(|s| s == k);
        let unlock_all = crate::save::unlock_all_characters();
        let screen = if flag("--modes") {
            Screen::Mode
        } else if flag("--select") {
            Screen::Roster
        } else if flag("--stages") {
            Screen::Arena
        } else if flag("--fight") {
            Screen::Fight
        } else {
            Screen::Title
        };
        let mode = if flag("--vs-team") {
            Mode::VersusTeam
        } else if flag("--team-battle") {
            Mode::Team
        } else if flag("--time-attack") {
            Mode::TimeAttack
        } else if flag("--survival") {
            Mode::Survival
        } else if flag("--vs") {
            Mode::Versus
        } else if flag("--practice") {
            Mode::Practice
        } else if flag("--watch") {
            Mode::Watch
        } else {
            Mode::Arcade
        };
        let cpu_level = opt("--cpu-level").map(str::parse::<usize>).transpose()?;
        anyhow::ensure!(cpu_level.is_none_or(|level| (1..=10).contains(&level)), "--cpu-level expects 1 to 10");
        let team_size = opt("--team-size").map(str::parse::<usize>).transpose()?.unwrap_or(3);
        anyhow::ensure!((2..=mode.max_team()).contains(&team_size), "invalid team size");
        let graphics = crate::graphics::Graphics::default().with_args(|k| opt(k).map(str::to_owned), flag)?.render();
        let automatic = opt("--aa").is_none() && opt("--look").is_none();
        let mut game = Self {
            root: root.to_owned(),
            graphics: Some((graphics, automatic)),
            polished: opt("--look") != Some("original"),
            records: crate::save::Records::sc2_records(names.len()),
            names,
            screen,
            mode,
            cpu_level: cpu_level.unwrap_or_default(),
            picks,
            unlock_all,
            skip_intro: flag("--no-intro"),
            outfits,
            ready: [false; 2],
            stage,
            fight: None,
            scene: None,
            cut: None,
            preview: None,
            art: hud::Art::default(),
            paused: false,
            tick: 0,
            team_size,
            series: Series::default(),
            new_record: false,
            sounds: Default::default(),
            voices: Default::default(),
            name: None,
            cue: None,
            cinema: None,
            reel: 0,
            track: None,
        };
        if let Some(item) = opt("--movie").map(|v| v.parse::<usize>()).transpose()?.map(cinema::Item::Movie).or_else(|| flag("--ending").then_some(cinema::Item::Story(picks[0]))) {
            game.screen = Screen::Title;
            game.cinema = Some(cinema::Player::new(root, item)?);
        }
        if game.screen == Screen::Roster {
            game.roster();
        }
        Ok(game)
    }
    fn stage_model(&mut self, r: &Renderer) -> Result<()> {
        let id = STAGES[self.stage];
        if self.preview.as_ref().is_none_or(|p| p.id != id) {
            self.preview = Some(view::Preview::load(&self.root, r, id, self.polished)?);
        }
        Ok(())
    }
    fn start_bout(&mut self) -> Result<Fight> {
        if self.series.teams[0].is_empty() || self.screen != Screen::Fight {
            let picks = std::array::from_fn(|i| Pick { fighter: self.picks[i], outfit: self.outfits[i] });
            self.series.begin(self.mode, picks, self.names.len(), self.team_size);
            self.new_record = false;
        }
        for (seat, pick) in self.series.entrants().context("missing team member")?.into_iter().enumerate() {
            self.picks[seat] = pick.fighter;
            self.outfits[seat] = pick.outfit;
        }
        let mut fight = Fight::on_stage(&self.root, self.picks, STAGES[self.stage])?;
        fight.training = self.mode == Mode::Practice;
        fight.cpu_profile(self.cpu_level.checked_sub(1).unwrap_or(4 + self.series.cleared.min(5) as usize));
        if self.mode.one_round() {
            fight.target_wins = 1;
        }
        for (actor, life) in fight.actors.iter_mut().zip(self.series.life) {
            actor.life = life;
        }
        Ok(fight)
    }
    fn start(&mut self, r: &Renderer) -> Result<()> {
        let fight = self.start_bout()?;
        self.stage_model(r)?;
        let scene = view::Scene::load(&self.root, r, self.preview.take().context("missing stage")?, &fight, self.outfits)?;
        // Play the full entrance for fresh lineups, keeping rapid
        // replacement bouts and Survival streaks moving.
        self.cut = if self.skip_intro || self.series.current != [0, 0] || (self.mode == Mode::Survival && self.series.cleared > 0) { None } else { Cut::opening(self.mode, self.tick) };
        self.voices = self.picks.map(|slot| voices::Bank::read(&self.root, slot));
        self.fight = Some(fight);
        self.scene = Some(scene);
        self.screen = Screen::Fight;
        self.paused = false;
        Ok(())
    }
    fn leave(&mut self) {
        self.scene = None;
        self.cut = None;
        self.fight = None;
        self.voices = Default::default();
        self.paused = false;
        self.ready = [false; 2];
        self.roster();
        self.series = Series::default();
        self.new_record = false;
    }
    fn roster(&mut self) {
        for (i, default) in [0, 2].into_iter().enumerate() {
            if !roster::available(self.picks[i], self.unlock_all) {
                self.pick(i, default);
            }
        }
        self.screen = Screen::Roster;
    }
    fn pick(&mut self, seat: usize, fighter: usize) {
        if self.picks[seat] != fighter {
            self.picks[seat] = fighter;
            self.outfits[seat] = seat.min(costume_count(&self.root, fighter) - 1);
        }
    }
    fn choose_member(&mut self, seat: usize) {
        let pick = Pick { fighter: self.picks[seat], outfit: self.outfits[seat] };
        if !self.series.push(seat, pick, self.team_size) {
            return;
        }
        self.ready[seat] = self.series.teams[seat].len() == self.team_size;
        if !self.ready[seat] {
            let cursor = roster::GRID.iter().position(|&id| id == pick.fighter).unwrap_or(0);
            let next = roster::GRID
                .iter()
                .cycle()
                .skip(cursor + 1)
                .take(roster::GRID.len())
                .copied()
                .find(|&id| roster::available(id, self.unlock_all) && self.series.teams[seat].iter().all(|p| p.fighter != id));
            if let Some(id) = next {
                self.pick(seat, id);
            }
        }
    }
    fn update_record(&mut self) {
        let Some(fight) = &self.fight else {
            return;
        };
        if !self.mode.timed() || !fight.match_over() || fight.finished != 0 {
            return;
        }
        let wins = self.series.cleared.saturating_add(1);
        if fight.result != Some(0) || (self.mode == Mode::TimeAttack && wins != 8) {
            return;
        }
        let records = &mut self.records;
        let improved = if self.mode == Mode::TimeAttack {
            records.time_attack(self.picks[0], self.series.elapsed)
        } else {
            if records.survival.first().is_some_and(|v| v.1 >= wins) {
                return;
            }
            // Keep one entry for this run when it beats its previous high.
            if self.new_record && !records.survival.is_empty() {
                records.survival.remove(0);
                records.survival.push((0, 0, String::new()));
            }
            records.survival(self.picks[0], wins)
        };
        if improved {
            records.save_sc2();
            self.new_record = true;
        }
    }
    fn next_bout(&mut self) -> bool {
        let Some(fight) = &self.fight else {
            return false;
        };
        let Some(winner) = fight.result.filter(|&i| i < 2) else {
            return false;
        };
        let cleared = self.series.cleared;
        if !self.series.advance(winner, fight.actors[winner].life) {
            let finale = self.mode == Mode::Arcade && self.series.cleared == 8 && winner == 0;
            let hero = self.picks[0];
            self.leave();
            if finale {
                self.cinema = cinema::Player::finale(&self.root, hero).ok();
            }
            return false;
        }
        if self.series.cleared > cleared {
            self.stage = match (self.mode, self.series.cleared) {
                (Mode::Arcade, 6) => STAGES.iter().position(|&s| s == 62).unwrap_or_default(),
                (Mode::Arcade, 7) => STAGES.iter().position(|&s| s == 160).unwrap_or_default(),
                _ => (self.stage + 1) % STAGES.len(),
            };
        }
        true
    }
    fn end_cinema(&mut self, all: bool) {
        let ended = self.cinema.take();
        if !all {
            self.cinema = ended.and_then(|player| player.next(&self.root))
        }
        self.track = None;
        self.cue = None;
    }
    fn choose(&mut self, side: usize, key: Key) -> bool {
        if let Some(player) = self.cinema.as_mut() {
            if player.input(key) {
                self.end_cinema(key == Key::Back)
            }
            return false;
        }

        let confirm = matches!(key, Key::Start | Key::Button(0..=2));
        let back = matches!(key, Key::Back | Key::Button(3));
        let advance = |i: usize, n: usize, vertical: usize| match key {
            Key::Left => (i + n - 1) % n,
            Key::Right => (i + 1) % n,
            Key::Up => (i + n - vertical) % n,
            Key::Down => (i + vertical) % n,
            _ => i,
        };
        let s = side.min(1);
        match self.screen {
            Screen::Title => {
                if matches!(key, Key::Left | Key::Right) {
                    self.reel = 1 - self.reel;
                }
                if key == Key::Button(3) {
                    self.cinema = cinema::Player::new(&self.root, cinema::Item::Movie(self.reel)).ok();
                }
                if confirm {
                    self.screen = Screen::Mode
                }
            }
            Screen::Mode => {
                if matches!(key, Key::Left | Key::Right) && !matches!(self.mode, Mode::Practice | Mode::Versus | Mode::VersusTeam) {
                    self.cpu_level = advance(self.cpu_level, 11, 1);
                } else {
                    self.mode = Mode::ALL[advance(self.mode as usize, Mode::ALL.len(), 1)];
                }
                if confirm {
                    self.ready = [false; 2];
                    self.series = Series::default();
                    self.team_size = self.team_size.min(self.mode.max_team());
                    if self.mode.team() {
                        self.screen = Screen::TeamSize;
                    } else {
                        self.roster();
                    }
                }
                if back {
                    self.screen = Screen::Title;
                }
            }
            Screen::TeamSize => {
                self.team_size = 2 + advance(self.team_size - 2, self.mode.max_team() - 1, 1);
                if confirm {
                    self.roster();
                }
                if back {
                    self.screen = Screen::Mode;
                }
            }
            Screen::Roster => {
                let seat = if self.mode.versus() { s } else { usize::from(self.ready[0]) };
                if back {
                    if self.mode.team() {
                        if let Some(last) = self.series.teams[seat].pop() {
                            self.picks[seat] = last.fighter;
                            self.outfits[seat] = last.outfit;
                            self.ready[seat] = false;
                        } else if self.series.teams[1 - seat].is_empty() {
                            self.screen = Screen::TeamSize;
                        }
                    } else if self.ready[seat] {
                        self.ready[seat] = false
                    } else if self.ready[0] && !self.mode.versus() {
                        self.ready[0] = false
                    } else {
                        self.screen = Screen::Mode;
                        self.ready = [false; 2]
                    }
                } else if !self.ready[seat] {
                    if key == Key::Button(0) {
                        self.outfits[seat] = (self.outfits[seat] + 1) % costume_count(&self.root, self.picks[seat]);
                        return false;
                    }
                    self.pick(seat, roster::navigate(self.picks[seat], key, self.unlock_all));
                    if confirm {
                        let chosen = self.picks[seat];
                        if self.mode.team() {
                            let len = self.series.teams[seat].len();
                            self.choose_member(seat);
                            if self.series.teams[seat].len() == len {
                                return false;
                            }
                        } else {
                            self.ready[seat] = true;
                        }
                        self.name = voices::name(&self.root, chosen, seat);
                        if self.mode.single() && self.ready[0] {
                            let mut opponent = (self.picks[0] + 2) % self.names.len();
                            if self.mode == Mode::Arcade {
                                opponent = arcade_opponent(self.picks[0], 0).unwrap_or(opponent);
                            }
                            self.pick(1, opponent);
                            self.ready[1] = true;
                        }
                        if self.ready == [true; 2] {
                            for (i, team) in self.series.teams.iter().enumerate() {
                                if let Some(lead) = team.first() {
                                    self.picks[i] = lead.fighter;
                                    self.outfits[i] = lead.outfit;
                                }
                            }
                            self.screen = Screen::Arena
                        }
                    }
                }
            }
            Screen::Arena => {
                self.stage = advance(self.stage, STAGES.len(), 1);
                if back {
                    self.series = Series::default();
                    self.ready = [false; 2];
                    self.roster()
                }
                if confirm {
                    return true;
                }
            }
            Screen::Fight => {
                if key == Key::Back {
                    self.leave()
                } else if self.paused && key == Key::Start {
                    self.paused = false;
                } else if let (Some(cut), Some(fight)) = (self.cut, &self.fight) {
                    if cut.holding(fight) {
                        if confirm {
                            return self.next_bout();
                        }
                    } else if key == Key::Start {
                        self.cut = match cut.shot {
                            Shot::Victory(_) => Some(Cut { tick: cut.duration(fight) - 1, ..cut }),
                            _ => None,
                        };
                    }
                } else if let Some(fight) = &self.fight
                    && fight.match_over()
                {
                    if confirm && fight.finished > 20 {
                        return self.next_bout();
                    }
                } else if key == Key::Start && !self.mode.timed() {
                    self.paused = true
                }
            }
        }
        false
    }
    fn draw(&mut self, r: &mut Renderer, layer: &mut crate::debug::EguiLayer, win: Option<&winit::window::Window>, _pads: &crate::gamepad::Gamepads) -> Result<()> {
        if let Some((mut graphics, automatic)) = self.graphics.take() {
            if automatic {
                let [w, h] = r.size();
                let gpu = crate::graphics::Gpu::of(r.device_type());
                graphics.msaa = if !cfg!(any(target_os = "android", target_arch = "wasm32")) && w.saturating_mul(h) <= 1920 * 1080 && gpu != crate::graphics::Gpu::Software {
                    4
                } else {
                    gpu.enhanced().msaa.max(1)
                };
            }
            r.set_settings(graphics);
        }
        if self.screen == Screen::Fight && self.fight.is_none() {
            self.start(r)?
        }
        if self.screen == Screen::Arena {
            self.stage_model(r)?;
        } else {
            self.preview = None;
        }
        let size = r.size();
        let mut painted = Ok(());
        let camera = if let (Some(fight), Some(scene)) = (&self.fight, &mut self.scene) { Some(scene.prepare(r, fight, self.cut)?) } else { None };
        let mut overlay = layer.run(win, size, |ctx| {
            painted = hud::paint(self, ctx);
            #[cfg(target_os = "android")]
            super::mobile::draw(_pads, ctx, size);
        });
        painted?;
        if let (Some(camera), Some(scene)) = (camera, &self.scene) {
            scene.draw(r, &camera, &mut overlay)
        } else if let Some(arena) = &self.preview {
            arena.draw(r, self.tick, &mut overlay)
        } else {
            r.render_with(&Camera::new(glam::Vec3::Z, glam::Vec3::ZERO, 0.66), &[], &[], &[], None, &[], Some(&mut overlay))?;
            Ok(())
        }
    }
}
// The stage records and S BGM banks are arranged in families. The music
// selection within a family is provisional until the event tables are mapped.
fn battle_music(stage: usize) -> usize {
    match stage {
        20..=146 => 27 + (stage - 20) / 14,
        160 => 37,
        174 | 181 => 41,
        194 | 201 => 42,
        214..=235 => 43,
        246..=316 => 44 + ((stage - 246) / 7) % 6,
        328..=398 => 50 + ((stage - 328) / 7) % 5,
        _ => 55,
    }
}
fn music(root: &Path, id: usize, player: &mut kumite_audio::Audio) -> Result<()> {
    let path = root.join(format!("bgm/{id}.adx"));
    let data = kumite_fs::read(&path)?;
    let mut pcm = audio::adx(&data)?;
    let mut track = kumite_assets::sound::Track::plain(&path, true);
    track.gain = 0.65;
    // CRI ADX version 3 stores the loop as sample frames, before encoder padding.
    if let Some(header) = data.get(..40)
        && header[18] == 3
        && header[24..28] == [0, 0, 0, 1]
    {
        let begin = u32::from_be_bytes(header[28..32].try_into()?) as usize;
        let end = u32::from_be_bytes(header[36..40].try_into()?) as usize;
        if begin < end && end <= pcm.samples.len() / 2 {
            track.loop_at = begin as f64 / pcm.rate as f64;
            pcm.samples.truncate(end * 2);
        }
    }
    player.music_pcm(&track, pcm.rate, pcm.samples.into_iter().map(|v| v as f32 / 32768.).collect());
    Ok(())
}
impl Play {
    pub fn new(root: &Path, args: &[String]) -> Result<Self> {
        let mut game = Game::new(root, args)?;
        game.sounds = voices::effects(root);
        Ok(Host::create(game, crate::save::Records::load(&[], &[]).controls))
    }
}
impl Runtime for Play {
    const TITLE: &'static str = "OpenKumite · Soulcalibur II";
    fn prepare(&mut self) {}
    fn blur(&mut self) {
        if self.game.screen == Screen::Fight {
            self.game.paused = true
        }
    }
    fn pressed(&mut self, c: KeyCode, _event: KeyEvent) {
        if let Some((side, key)) = self.controls.menu_key(c)
            && (self.game.screen != Screen::Fight || matches!(key, Key::Start | Key::Back) || self.game.fight.as_ref().is_some_and(|f| f.match_over()))
        {
            self.command(side, key);
            return;
        }
        self.held.insert(c);
        self.tapped.insert(c);
    }
    fn command(&mut self, side: usize, key: Key) {
        if side > 1 {
            return;
        }
        if self.game.cinema.is_none() && self.game.screen == Screen::Title && key == Key::Back {
            self.game_data = true;
            return;
        }
        if self.game.cinema.is_none() && self.game.screen != Screen::Fight {
            self.game.cue = Some(0);
        }
        if self.game.screen == Screen::Fight
            && matches!(key, Key::Start | Key::Back)
            && let Some(a) = &mut self.audio
        {
            a.voices_off(false);
        }
        if self.game.choose(side, key) {
            self.held.clear();
            self.tapped.clear();
            if let Some(r) = &self.renderer
                && let Err(e) = self.game.start(r)
            {
                self.game_data = true;
                self.message = Some(format!("Soulcalibur II could not start. {e:#}"));
            }
        }
    }
    fn redraw(&mut self) -> Result<()> {
        if let Some(movie) = &mut self.game.cinema {
            match movie.load(true) {
                Ok(true) => self.clock = web_time::Instant::now(),
                Ok(false) => {}
                Err(e) => {
                    log::warn!("Soulcalibur II cinematic: {e:#}");
                    self.game.end_cinema(false);
                }
            }
        }
        if let Some(player) = &mut self.audio
            && player.ready_for_music()
        {
            if let Some(movie) = self.game.cinema.as_mut().filter(|m| matches!(m.item, cinema::Item::Movie(_))) {
                if self.game.track.take().is_some() {
                    player.music(None);
                }
                movie.play_sound(player);
            } else {
                let id = if self.game.cinema.is_some() {
                    75
                } else {
                    match self.game.screen {
                        Screen::Title | Screen::Mode => 1,
                        Screen::TeamSize | Screen::Roster | Screen::Arena => 2,
                        Screen::Fight => battle_music(STAGES[self.game.stage]),
                    }
                };
                if self.game.track != Some(id) {
                    self.game.track = Some(id);
                    player.music(None);
                    if let Err(e) = music(&self.game.root, id, player) {
                        log::warn!("Soulcalibur II music {id} unavailable: {e:#}");
                    }
                    self.clock = web_time::Instant::now();
                }
            }
            player.duck(self.game.paused);
        }

        let now = web_time::Instant::now();
        let dt = Duration::from_secs_f64(1. / 60.);
        self.elapsed += (now - self.clock).min(dt * 6);
        self.clock = now;
        while self.elapsed >= dt {
            self.elapsed -= dt;
            if let Some(movie) = &mut self.game.cinema {
                if movie.step().unwrap_or_else(|e| {
                    log::warn!("Soulcalibur II cinematic: {e:#}");
                    true
                }) {
                    self.game.end_cinema(false);
                }
                self.tapped.clear();
                continue;
            }
            self.game.tick = self.game.tick.wrapping_add(1);
            if let (Some(cut), Some(fight)) = (self.game.cut, &self.game.fight)
                && !self.game.paused
            {
                if let Some(a) = &mut self.audio {
                    voices::Bank::cut(&self.game.voices, cut, fight, a);
                }
                self.game.cut = cut.step(fight);
            } else if let Some(fight) = &mut self.game.fight
                && !self.game.paused
            {
                let keys = self.controls.keyboard_pads(self.game.mode.versus(), |k| self.held.contains(&k) || self.tapped.contains(&k));
                let pads = self.pads.frame_pads(&self.controls);
                let mut input = std::array::from_fn(|i| pads[i].map_or(keys[i], |p| crate::controls::merge(p, keys[i])));
                if self.game.mode == Mode::Watch {
                    input[0] = fight.cpu(0)
                }
                if self.game.mode.single() || self.game.mode == Mode::Watch {
                    input[1] = fight.cpu(1)
                }
                if fight.result.is_none() {
                    self.game.series.elapsed = self.game.series.elapsed.saturating_add(1);
                }
                let before = fight.actors.each_ref().map(|p| (p.action, p.frame));
                fight.step(input);
                if let Some(a) = &mut self.audio {
                    for (i, prev) in before.into_iter().enumerate() {
                        self.game.voices[i].battle(i, fight, prev, a);
                    }
                }
                // One sound per contact tick. A trade must not replay on every
                // frame of the round-end hold.
                if let Some(cue) = fight.impacts.iter().flatten().filter(|hit| hit.age == 0).map(|hit| if hit.guarded { 2 } else { 1 }).min() {
                    self.game.cue = Some(cue);
                }
                if fight.finished == 58
                    && fight.match_over()
                    && let Some(winner) = fight.result.filter(|&i| i < 2)
                    && (!self.game.mode.team() || self.game.series.remaining(1 - winner) == 1)
                    && (self.game.mode != Mode::Survival || winner != 0)
                {
                    self.game.cut = Some(Cut::winner(winner, self.game.tick));
                }
                self.game.update_record();
            }
            self.tapped.clear();
            if let Some(name) = self.game.name.take()
                && let Some(a) = &mut self.audio
            {
                a.pcm_voice(&name, Some(4))
            }
            if let Some(i) = self.game.cue.take()
                && let Some(sound) = self.game.sounds.get(i).and_then(Option::as_ref)
                && let Some(audio) = &mut self.audio
            {
                audio.pcm(sound);
            }
        }
        if let (Some(r), Some(layer)) = (&mut self.renderer, &mut self.layer) {
            self.game.draw(r, layer, self.window.as_deref(), &self.pads)?;
        }
        Ok(())
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn headless(root: &Path, args: &[String]) -> Result<()> {
    let arg = |key: &str| args.windows(2).find(|p| p[0] == key).map(|p| p[1].as_str());
    let n = arg("--frames").unwrap_or("0").parse::<usize>()?;
    anyhow::ensure!(n <= 3_600_000, "frame limit");
    let mut game = Game::new(root, args)?;
    if let Some(player) = &mut game.cinema {
        player.load(false)?;
        anyhow::ensure!(!player.seek(n)?, "past end of cinematic");
    } else if !args.iter().any(|s| matches!(s.as_str(), "--modes" | "--select" | "--title" | "--stages")) {
        let mut f = game.start_bout()?;
        if let Some(distance) = arg("--distance") {
            f.practice_distance(distance.parse()?)?;
        }
        let guard = f.training && args.iter().any(|s| s == "--guard");
        if let Some(attack) = arg("--attack") {
            let i = attack.parse::<usize>()?;
            anyhow::ensure!(i < f.actors[0].style.strikes.len(), "unknown move");
            f.actors[0].action = kumite_game::soulcalibur2::Action::Strike(i);
        }
        let throw = match arg("--throw") {
            Some("a") if f.training => 9,
            Some("b") if f.training => 10,
            None => 0,
            Some(_) => anyhow::bail!("--throw expects a or b in Practice"),
        };
        let take = arg("--take").map(str::parse::<usize>).transpose()?.unwrap_or(0);
        if args.iter().any(|s| s == "--intro") {
            game.cut = Cut::opening(game.mode, take);
        } else if let Some(side) = arg("--victory") {
            let seat = side.parse::<usize>()?;
            anyhow::ensure!((1..=2).contains(&seat), "--victory expects 1 or 2");
            game.cut = Some(Cut::winner(seat - 1, take));
        }
        if game.cut.is_some() {
            game.voices = game.picks.map(|slot| voices::Bank::read(root, slot));
        }
        for frame in 0..n {
            if let Some(cut) = game.cut {
                if cut.holding(&f) {
                    break;
                }
                game.cut = cut.step(&f);
                continue;
            }
            let mut input = if game.mode == Mode::Watch { [f.cpu(0), f.cpu(1)] } else { Default::default() };
            if frame == 0 && throw != 0 {
                input[0].buttons = throw;
            }
            if guard {
                input[1].buttons = 8;
            }
            if game.mode.timed() || game.mode.team() {
                if args.iter().any(|s| s == "--cpu-demo") {
                    input = [f.cpu(0), f.cpu(1)];
                } else if game.mode.single() {
                    input[1] = f.cpu(1);
                }
            }
            if f.result.is_none() {
                game.series.elapsed = game.series.elapsed.saturating_add(1);
            }
            f.step(input);
        }
        eprintln!("Soulcalibur II · {n} frames · HP {} / {} · wins {:?}", f.actors[0].life, f.actors[1].life, f.wins);
        game.screen = Screen::Fight;
        game.fight = Some(f)
    }
    if let Some(path) = arg("--shot") {
        let mut r = Renderer::headless(1280, 720)?;
        if let Some(f) = &game.fight {
            game.scene = Some(view::Scene::load(root, &r, view::Preview::load(root, &r, STAGES[game.stage], game.polished)?, f, game.outfits)?);
        }
        let mut layer = crate::debug::EguiLayer::new(r.device(), r.overlay_format(), None);
        game.draw(&mut r, &mut layer, None, &crate::gamepad::Gamepads::new())?;
        crate::write_png(Path::new(path), &r.capture()?)?;
    }
    Ok(())
}
#[cfg(test)]
mod mode_tests {
    use super::*;
    use kumite_game::soulcalibur2::LIFE;

    #[test]
    #[ignore = "uses a US pack in OK_SC2"]
    fn controller_and_cli_select_cpu_level() -> Result<()> {
        let root = PathBuf::from(std::env::var_os("OK_SC2").context("set OK_SC2")?);
        for value in ["0", "11", "-1", "high"] {
            assert!(Game::new(&root, &["--cpu-level".into(), value.into()]).is_err());
        }
        let mut g = Game::new(&root, &["--cpu-level".into(), "10".into()])?;
        g.choose(0, Key::Start);
        assert_eq!(g.cpu_level, 10);
        g.choose(0, Key::Right);
        assert_eq!(g.cpu_level, 0);
        g.choose(0, Key::Left);
        assert_eq!(g.cpu_level, 10);
        assert_eq!(g.mode, Mode::Arcade);
        Ok(())
    }
    fn game(mode: Mode) -> Result<Game> {
        let root = PathBuf::from(std::env::var_os("OK_SC2").context("set OK_SC2")?);
        let mut g = Game::new(&root, &[])?;
        g.mode = mode;
        g.unlock_all = true;
        g.choose(0, Key::Start);
        assert!(g.screen == Screen::Mode);
        g.choose(0, Key::Start);
        Ok(g)
    }

    fn load(g: &mut Game) -> Result<()> {
        g.fight = Some(g.start_bout()?);
        g.screen = Screen::Fight;
        Ok(())
    }

    fn result(g: &mut Game, winner: usize, life: i32) {
        let f = g.fight.as_mut().unwrap();
        f.result = Some(winner);
        f.wins[winner] = f.target_wins;
        f.actors[winner].life = life;
        f.actors[1 - winner].life = 0;
        f.finished = 28;
    }

    #[test]
    #[ignore = "requires OK_SC2"]
    fn two_controllers_can_draft_and_replace_team_members() -> Result<()> {
        let mut g = game(Mode::VersusTeam)?;
        assert!(g.screen == Screen::TeamSize);
        g.choose(0, Key::Left);
        assert_eq!(g.team_size, 2);
        g.choose(0, Key::Start);
        g.choose(0, Key::Button(0));
        g.choose(0, Key::Start);
        g.choose(1, Key::Start);
        g.choose(0, Key::Left);
        g.choose(0, Key::Start);
        assert_eq!(g.series.teams[0].len(), 1);
        g.choose(1, Key::Back);
        assert!(g.series.teams[1].is_empty());
        g.choose(1, Key::Start);
        g.choose(0, Key::Right);
        g.choose(0, Key::Start);
        assert!(g.ready[0] && !g.ready[1]);
        g.choose(1, Key::Start);
        assert!(g.screen == Screen::Arena && g.choose(0, Key::Start));
        assert_eq!(g.picks, [0, 2]);
        assert_eq!(g.outfits, [1, 1]);
        load(&mut g)?;
        assert_eq!(g.picks, [0, 2]);
        assert_eq!(g.outfits, [1, 1]);
        assert_eq!(g.fight.as_ref().unwrap().target_wins, 1);
        result(&mut g, 0, 88);
        assert!(g.choose(0, Key::Start));
        load(&mut g)?;
        assert_eq!(g.picks, [0, 14]);
        assert_eq!(g.fight.as_ref().unwrap().actors[0].life, 88);
        result(&mut g, 0, 7);
        assert!(!g.choose(0, Key::Start));
        assert!(g.screen == Screen::Roster && g.fight.is_none());
        Ok(())
    }

    #[test]
    #[ignore = "requires OK_SC2"]
    fn locked_roster_skips_hidden_team_members_after_a_cpu_fight() -> Result<()> {
        let mut g = game(Mode::VersusTeam)?;
        g.unlock_all = false;
        g.team_size = 8;
        g.picks = [19, 18];
        g.choose(0, Key::Start);
        assert_eq!(g.picks, [0, 2]);
        for i in 0..8 {
            for seat in 0..2 {
                g.choose(seat, Key::Start);
                assert!(roster::available(g.series.teams[seat][i].fighter, false));
            }
        }
        assert!(g.screen == Screen::Arena);
        Ok(())
    }

    #[test]
    #[ignore = "requires OK_SC2"]
    fn skipping_an_entrance_or_victory_does_not_pause_or_restart() -> Result<()> {
        assert!(Cut::opening(Mode::Practice, 0).is_none());
        let mut g = game(Mode::TimeAttack)?;
        g.choose(0, Key::Start);
        load(&mut g)?;
        let fight = g.fight.as_ref().unwrap();
        let mut cut = Cut::opening(g.mode, 0);
        let mut stages = Vec::new();
        while let Some(frame) = cut {
            if frame.tick == 0 {
                stages.push(frame.shot);
            }
            cut = frame.step(fight);
        }
        assert_eq!(stages, [Shot::Arena, Shot::Entrance(0), Shot::Entrance(1)]);
        g.cut = Cut::opening(g.mode, 0);
        assert!(!g.choose(0, Key::Start));
        assert!(g.cut.is_none() && !g.paused);
        assert_eq!(g.fight.as_ref().unwrap().time, 0);
        assert_eq!(g.series.elapsed, 0);
        result(&mut g, 1, 20);
        g.cut = Some(Cut::winner(1, 0));
        assert!(!g.choose(0, Key::Start));
        assert!(g.screen == Screen::Fight && g.fight.as_ref().unwrap().match_over());
        assert!(g.cut.unwrap().holding(g.fight.as_ref().unwrap()) && !g.paused);
        assert!(!g.choose(0, Key::Start));
        assert!(g.screen == Screen::Roster && g.cut.is_none());
        Ok(())
    }

    #[test]
    #[ignore = "requires OK_SC2"]
    fn arcade_ends_with_the_rival_then_inferno() -> Result<()> {
        let mut g = game(Mode::Arcade)?;
        g.choose(0, Key::Start);
        for n in 0..8 {
            load(&mut g)?;
            if n == 6 {
                assert_eq!((g.names[g.picks[1]].as_str(), STAGES[g.stage]), ("TAKI", 62));
            }
            if n == 7 {
                assert_eq!((g.names[g.picks[1]].as_str(), STAGES[g.stage]), ("INFERNO", 160));
            }
            result(&mut g, 0, 10);
            assert_eq!(g.choose(0, Key::Start), n < 7);
        }
        assert!(g.screen == Screen::Roster);
        assert_eq!(g.cinema.as_ref().unwrap().item, cinema::Item::Movie(2));
        g.choose(0, Key::Start);
        assert_eq!(g.cinema.as_ref().unwrap().item, cinema::Item::Story(0));
        g.choose(0, Key::Back);
        assert!(g.cinema.is_none() && g.screen == Screen::Roster);
        Ok(())
    }
    #[test]
    #[ignore = "requires OK_SC2 and an empty test save directory"]
    fn time_attack_and_survival_records_persist_separately() -> Result<()> {
        let _lock = crate::save::GAME_LOCK.lock().unwrap();
        let dir = PathBuf::from(std::env::var_os("OPENKUMITE_SAVE_DIR").context("set a disposable save directory")?);
        anyhow::ensure!(!dir.join("openkumite_save_sc2.json").exists(), "use an empty test folder");
        let mut g = game(Mode::TimeAttack)?;
        g.choose(0, Key::Start);
        load(&mut g)?;
        for stage in 0..8 {
            assert_eq!(g.series.cleared, stage);
            g.series.elapsed += 77;
            result(&mut g, 0, 100);
            g.fight.as_mut().unwrap().finished = 0;
            g.update_record();
            assert_eq!(g.new_record, stage == 7);
            g.fight.as_mut().unwrap().finished = 31;
            if stage < 7 {
                assert!(g.choose(0, Key::Start));
                load(&mut g)?;
            }
        }
        let mut g = game(Mode::Survival)?;
        g.choose(0, Key::Start);
        load(&mut g)?;
        for n in 1..=4 {
            result(&mut g, 0, 33);
            g.fight.as_mut().unwrap().finished = 0;
            g.update_record();
            assert_eq!(g.records.survival[0].1, n);
            g.fight.as_mut().unwrap().finished = 31;
            assert!(g.choose(0, Key::Start));
            load(&mut g)?;
            assert_eq!(g.fight.as_ref().unwrap().actors[0].life, 33 + LIFE / 4);
        }
        result(&mut g, 1, LIFE);
        assert!(!g.choose(0, Key::Start));
        let records = crate::save::Records::sc2_records(24);
        assert_eq!(records.time_attack[0].0, 616);
        assert_eq!(records.survival[0].1, 4);
        assert_eq!(records.survival[1].1, 0);
        Ok(())
    }
}
