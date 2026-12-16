//! Shared local/online party flow. Only setup is local. Selection, menus,
//! exploration, encounters and results all consume the same confirmed pads.
use super::{
    menu::{
        adventure::{Adventure, Panel},
        Menu, Mode, Screen,
    },
    Key,
};
use anyhow::{ensure, Context, Result};
use kumite_game::tobal2::{
    fight::{
        group::{Group, Rule},
        Pick, PLAYABLE,
    },
    quest::{Progress, Quest, STAGES},
};
use kumite_net::{group::Session, NetInput};
use kumite_sim::input::Pad;
use std::path::Path;

#[path = "party_view.rs"]
mod view;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    Setup,
    Waiting,
    Select,
    Field,
    Battle,
    Result,
}
#[derive(serde::Serialize, serde::Deserialize)]
struct Setup {
    seed: u32,
    stage: usize,
    roster: Vec<usize>,
    progress: Vec<Progress>,
}
fn fingerprint(bytes: &[u8]) -> u32 {
    bytes.iter().fold(2166136261, |h, b| (h ^ u32::from(*b)).wrapping_mul(16777619))
}
fn change(i: usize, delta: isize, n: usize) -> usize {
    (i as isize + delta).rem_euclid(n as isize) as usize
}
fn edge(p: Pad, last: u16) -> u16 {
    NetInput::of(p).0 & !last
}
fn key(bits: u16) -> Option<Key> {
    [Key::Button(0), Key::Button(1), Key::Button(2), Key::Button(3), Key::Up, Key::Down, Key::Left, Key::Right, Key::Start].into_iter().enumerate().find(|(i, _)| bits & (1 << i) != 0).map(|(_, k)| k)
}
pub(super) struct Party {
    phase: Phase,
    row: usize,
    count: usize,
    rule: Rule,
    stage: usize,
    method: usize,
    resume: bool,
    code: [u8; 5],
    digit: usize,
    signal: String,
    session: Option<Session>,
    note: String,
    last: [u16; 4],
    picks: [Pick; 4],
    ready: [bool; 4],
    roster: Vec<usize>,
    seed: u32,
    heroes: Vec<Menu>,
    battle: Option<Group>,
    tick: u32,
    pub exit: bool,
    pub editing: bool,
}
impl Party {
    pub(super) fn drawing(&self) -> (Option<&Group>, &[Menu], usize, bool, u32) {
        (self.battle.as_ref(), &self.heroes, STAGES[self.stage], self.phase == Phase::Field, self.tick)
    }
    pub(super) fn selection(&self) -> &[Pick] {
        if self.phase == Phase::Select {
            &self.picks[..self.count]
        } else {
            &[]
        }
    }
    pub fn new(signal: &str) -> Self {
        Self {
            phase: Phase::Setup,
            row: 0,
            count: 4,
            rule: Rule::Free,
            stage: 0,
            method: 0,
            resume: true,
            code: [0; 5],
            digit: 0,
            signal: signal.into(),
            session: None,
            note: String::new(),
            last: [0x1ff; 4],
            picks: std::array::from_fn(Pick::first),
            ready: [false; 4],
            roster: Vec::new(),
            seed: 0,
            heroes: vec![],
            battle: None,
            tick: 0,
            exit: false,
            editing: false,
        }
    }
    pub fn text(&mut self, ch: char) {
        if ch == '\u{8}' {
            self.signal.pop();
        } else if ch.is_ascii_graphic() && self.signal.len() < 192 {
            self.signal.push(ch);
        }
    }
    pub fn back(&mut self) {
        if self.editing {
            self.editing = false;
            return;
        }
        if self.phase == Phase::Setup {
            self.exit = true;
            return;
        }
        self.close();
    }
    fn close(&mut self) {
        if let Some(mut session) = self.session.take() {
            session.leave();
        }
        self.battle = None;
        self.heroes.clear();
        self.phase = Phase::Setup;
        self.ready = [false; 4];
        self.last = [511; 4];
    }
    fn room(&self) -> String {
        self.code.iter().map(|n| char::from(b'0' + *n)).collect()
    }
    fn setup(&mut self, root: &Path, menu: &Menu, bits: u16, seed: u32) -> Result<()> {
        if self.editing {
            if bits & 256 != 0 {
                self.editing = false;
            }
            return Ok(());
        }
        let delta = isize::from(bits & 128 != 0) - isize::from(bits & 64 != 0);
        let confirm = bits & 257 != 0;
        if bits & 8 != 0 {
            self.exit = true;
            return Ok(());
        }
        let online = self.method != 0;
        let last = if online { 6 } else { 4 };
        if bits & 48 != 0 {
            self.row = change(self.row, if bits & 16 != 0 { -1 } else { 1 }, last + 1);
            self.note.clear();
        }
        if self.row == last && confirm {
            self.note.clear();
            let has_save = self.rule == Rule::Quest && self.resume && self.method != 2;
            let progress = if has_save { crate::save::party_progress(self.count, online).map(|s| serde_json::from_str(&s)).transpose()?.unwrap_or_default() } else { vec![] };
            let roster = if self.rule == Rule::Quest { (0..10).collect() } else { (0..menu.roster.len()).filter(|&s| menu.unlock_all || menu.progress.available(s)).collect() };
            let setup = Setup { seed, stage: self.stage, roster, progress };
            if online {
                let room = kumite_net::lockstep::webrtc::Room::new(&self.signal, &self.room()).map_err(anyhow::Error::msg)?;
                let mut link = kumite_net::online::room_link(&room.signal, &format!("tobal2-{}", room.code), "PLAYER", 1, self.method == 1);
                let bytes = kumite_fs::read(&root.join("manifest.json"))?;
                link.assets = format!("tobal2-{:?}-{}-{:x}", self.rule, self.count, fingerprint(&bytes));
                self.session = Some(Session::new(link, self.count, serde_json::to_string(&setup)?)?);
                self.phase = Phase::Waiting;
            } else {
                self.start(root, menu, setup)?;
            }
            self.last = [511; 4];
            return Ok(());
        }
        if self.row == 4 && online {
            self.digit = change(self.digit, delta, 5);
            if bits & 3 != 0 {
                self.code[self.digit] = change(self.code[self.digit] as usize, if bits & 1 != 0 { 1 } else { -1 }, 10) as u8;
            }
        } else if delta != 0 || confirm {
            let d = if delta == 0 { 1 } else { delta };
            match self.row {
                0 => {
                    let modes = [Rule::Free, Rule::Teams, Rule::Quest];
                    self.rule = modes[change(modes.iter().position(|&r| r == self.rule).unwrap_or(0), d, 3)];
                    if self.rule == Rule::Teams {
                        self.count = 4;
                    }
                }
                1 if self.rule != Rule::Teams => self.count = 2 + change(self.count - 2, d, 3),
                2 if self.rule == Rule::Quest => self.resume = !self.resume,
                2 => self.stage = change(self.stage, d, STAGES.len()),
                3 => self.method = change(self.method, d, 3),
                5 => self.editing = true,
                _ => {}
            }
        }
        Ok(())
    }
    fn start(&mut self, root: &Path, menu: &Menu, setup: Setup) -> Result<()> {
        ensure!(
            setup.stage < STAGES.len()
                && (10..=PLAYABLE).contains(&setup.roster.len())
                && setup.roster.starts_with(&(0..10).collect::<Vec<_>>())
                && setup.roster.windows(2).all(|p| p[0] < p[1])
                && setup.roster.iter().all(|&s| s < menu.roster.len()),
            "Invalid party selection"
        );
        self.seed = setup.seed;
        self.stage = setup.stage;
        self.roster = setup.roster;
        self.tick = 0;
        self.picks = std::array::from_fn(Pick::first);
        self.ready = [false; 4];
        self.phase = Phase::Select;
        if self.rule == Rule::Quest {
            ensure!(self.roster.len() == 10 && menu.adventure.available, "Reconvert the disc for Quest");
            if !setup.progress.is_empty() {
                self.resume(root, setup.progress)?;
            }
        }
        Ok(())
    }
    fn resume(&mut self, root: &Path, progress: Vec<Progress>) -> Result<()> {
        ensure!(progress.len() == self.count, "Party size changed");
        self.heroes.clear();
        for (i, mut p) in progress.into_iter().enumerate() {
            p.replay = None;
            p.sanitize();
            let q = p.quest.as_ref().context("Invalid hero")?;
            ensure!(q.pos.iter().all(|x| x.unsigned_abs() < 1_000_000), "Invalid hero location");
            if let Some(a) = self.heroes.first().and_then(|m| m.progress.quest.as_ref()) {
                ensure!((q.place, q.dungeon, q.floor, q.phase, q.seed, q.pending) == (a.place, a.dungeon, a.floor, a.phase, a.seed, a.pending), "Different Quest rooms");
            }
            self.picks[i] = Pick { slot: q.hero, alternate: q.alternate };
            let mut m = Menu::new(false);
            m.mode = Mode::Quest;
            m.progress = p;
            m.adventure = Adventure::open(root);
            m.explore();
            ensure!(m.screen == Screen::Explore || m.screen == Screen::Battle, "Quest room unavailable");
            self.heroes.push(m);
        }
        self.field(root)
    }
    fn select(&mut self, root: &Path, menu: &Menu, buttons: [u16; 4]) -> Result<()> {
        for (i, &bits) in buttons.iter().enumerate().take(self.count) {
            if bits & 8 != 0 {
                if self.ready[i] {
                    self.ready[i] = false;
                } else if i == 0 {
                    self.close();
                    return Ok(());
                }
            }
            if self.ready[i] {
                continue;
            }
            let p = &mut self.picks[i];
            let delta = match bits & 240 {
                16 => -10,
                32 => 10,
                64 => -1,
                128 => 1,
                _ => 0,
            };
            if delta != 0 {
                let index = self.roster.iter().position(|n| *n == p.slot).unwrap_or(0);
                *p = Pick::first(self.roster[change(index, delta, self.roster.len())]);
            }
            if bits & 2 != 0 && menu.roster[p.slot].models[0] != menu.roster[p.slot].models[1] {
                p.alternate = !p.alternate;
            }
            self.ready[i] = bits & 257 != 0;
        }
        if self.ready[..self.count].iter().all(|&r| r) {
            if self.rule == Rule::Quest {
                let heroes = self.picks[..self.count]
                    .iter()
                    .map(|p| {
                        let mut q = Quest::new(p.slot, self.seed);
                        q.alternate = p.alternate;
                        Progress { quest: Some(q), ..Default::default() }
                    })
                    .collect();
                self.resume(root, heroes)?;
            } else {
                self.battle = Some(Group::load(root, &self.picks[..self.count], self.rule)?);
                self.phase = Phase::Battle;
            }
        }
        Ok(())
    }
    fn field(&mut self, root: &Path) -> Result<()> {
        let mut picks = self.picks[..self.count].to_vec();
        let enemy = self.heroes[0].progress.quest.as_ref().context("Missing hero")?.enemy();
        if let Some(slot) = enemy {
            picks.push(Pick::first(slot));
        }
        let mut group = Group::load(root, &picks, if enemy.is_some() { Rule::Quest } else { Rule::Free })?;
        for (a, m) in group.players.iter_mut().zip(&self.heroes) {
            a.hp = i32::from(m.progress.quest.as_ref().context("Missing hero")?.hp);
        }
        self.phase = if enemy.is_some() { Phase::Battle } else { Phase::Field };
        self.battle = Some(group);
        self.persist()?;
        Ok(())
    }
    fn persist(&mut self) -> Result<()> {
        if self.heroes.is_empty() || self.session.as_ref().is_some_and(|s| !s.host()) {
            return Ok(());
        }
        let data = serde_json::to_string(&self.heroes.iter().map(|m| &m.progress).collect::<Vec<_>>())?;
        crate::save::save_party(self.count, self.session.is_some(), &data);
        for m in &mut self.heroes {
            m.dirty = false;
        }
        Ok(())
    }
    fn explore(&mut self, root: &Path, pads: [Pad; 4], buttons: [u16; 4]) -> Result<()> {
        for i in 0..self.count {
            let m = &mut self.heroes[i];
            let was = m.progress.quest.as_ref().context("Missing hero")?;
            let before = (was.place, was.floor, was.dungeon, was.seed, was.pending);
            if was.finished() {
                if buttons[i] != 0 {
                    self.close();
                }
                return Ok(());
            }
            if let Some(k) = key(buttons[i]) {
                if m.walking() && matches!(k, Key::Button(3)) {
                    if i == 0 {
                        self.persist()?;
                        self.close();
                        return Ok(());
                    }
                } else if !m.walking() || !matches!(k, Key::Up | Key::Down | Key::Left | Key::Right) {
                    m.field_key(k);
                }
            }
            if m.screen == Screen::Explore {
                m.field_tick(pads[i]);
            }
            let q = m.progress.quest.as_ref().context("Missing hero")?;
            let transition = (q.place, q.floor, q.dungeon, q.seed, q.pending) != before;
            let defeated = q.defeated;
            let (a, b) = self.heroes.split_at_mut(i);
            let (leader, rest) = b.split_first_mut().context("Missing seat")?;
            let source = leader.progress.quest.as_ref().context("Missing hero")?;
            for other in a.iter_mut().chain(rest) {
                let peer = other.progress.quest.as_mut().context("Missing hero")?;
                // Share world events only. Inventory, health and learned
                // techniques remain attached to the hero who earned them.
                peer.defeated = defeated;
                if transition {
                    peer.visit(source.place);
                    peer.floor = source.floor;
                    peer.dungeon = source.dungeon;
                    peer.seed = source.seed;
                    peer.phase = source.phase;
                    peer.key = source.key;
                    peer.cell = source.cell;
                    peer.pending = source.pending;
                    peer.pack.keys |= source.pack.keys;
                    other.explore();
                }
            }
            if transition {
                return self.field(root);
            }
        }
        if let Some(battle) = &mut self.battle {
            for (actor, m) in battle.players.iter_mut().zip(&self.heroes) {
                let q = m.progress.quest.as_ref().context("Missing hero")?;
                actor.explore(glam::Vec2::from_array(q.face.map(|v| v as f32)), q.moving, self.tick);
            }
        }
        if self.heroes.iter().any(|m| m.dirty) {
            self.persist()?;
        }
        Ok(())
    }
    fn finish_encounter(&mut self, root: &Path) -> Result<()> {
        let b = self.battle.as_ref().context("Missing battle")?;
        // Mine 1 uses the hero's own mirror as its boss. Each hero earns
        // credit for their mirror when the team beats the leader's.

        for (i, m) in self.heroes.iter_mut().enumerate() {
            let slot = m.progress.quest.as_ref().and_then(Quest::enemy).context("Missing encounter")?;
            if b.winning_team == Some(0) {
                let hp = b.players[i].hp.max(1);
                if !b.capture.is_some_and(|(seat, before)| seat == i && m.progress.capture(slot, before, hp)) {
                    m.progress.victory(slot, hp);
                }
            } else {
                m.progress.quest.as_mut().context("Missing hero")?.retry();
            }
            m.explore();
        }
        self.field(root)
    }
    fn checksum(&self) -> Result<u32> {
        let mut hash = self.tick ^ (self.phase as u32);
        if self.tick.is_multiple_of(60) {
            for m in &self.heroes {
                hash = hash.rotate_left(7) ^ fingerprint(&serde_json::to_vec(&m.progress)?);
            }
            for p in self.picks {
                hash = hash.rotate_left(7) ^ p.slot as u32 ^ u32::from(p.alternate) << 16;
            }
            if let Some(g) = &self.battle {
                for p in &g.players {
                    for x in [p.pos.x.round() as u32, p.pos.y.round() as u32, p.hp as u32, u32::from(p.id), p.frame as u32] {
                        hash = hash.rotate_left(7) ^ x;
                    }
                }
            }
        }
        Ok(hash)
    }
    fn step(&mut self, root: &Path, menu: &Menu, mut pads: [Pad; 4], seed: u32) -> Result<()> {
        if self.session.is_some() {
            let setup = self.session.as_mut().context("Missing session")?.poll()?;
            if self.phase == Phase::Waiting {
                if let Some(s) = setup {
                    let config = serde_json::from_str(s)?;
                    self.start(root, menu, config)?;
                }
                return Ok(());
            }
            let hash = self.checksum()?;
            let Some(frame) = self.session.as_mut().context("Missing session")?.advance(pads[0], hash)? else { return Ok(()) };
            pads = frame;
        }
        let bits = std::array::from_fn(|i| edge(pads[i], self.last[i]));
        self.last = pads.map(|p| NetInput::of(p).0);
        self.tick = self.tick.wrapping_add(1);
        match self.phase {
            Phase::Setup => self.setup(root, menu, bits[0], seed)?,
            Phase::Waiting => {}
            Phase::Select => self.select(root, menu, bits)?,
            Phase::Field => self.explore(root, pads, bits)?,
            Phase::Battle => {
                let mut heroes = self.heroes.iter_mut().map(|m| m.progress.quest.as_mut().context("Missing hero")).collect::<Result<Vec<_>>>()?;
                let group = self.battle.as_mut().context("Missing battle")?;
                group.step(pads, &mut heroes);
                if group.ended > 0 {
                    self.phase = Phase::Result;
                }
            }
            Phase::Result if bits[0] & 257 != 0 => {
                if self.rule == Rule::Quest {
                    self.finish_encounter(root)?;
                } else {
                    self.phase = Phase::Select;
                    self.ready = [false; 4];
                    self.battle = None;
                }
            }
            Phase::Result if bits[0] & 8 != 0 => {
                if self.rule == Rule::Quest {
                    self.finish_encounter(root)?;
                }
                self.close();
            }
            _ => {}
        }
        Ok(())
    }
    pub fn update(&mut self, root: &Path, menu: &Menu, pads: [Pad; 4], seed: u32) {
        if let Err(e) = self.step(root, menu, pads, seed) {
            self.note = e.to_string();
            self.close();
        }
    }
    pub fn sound(&self) -> Option<bool> {
        self.battle.as_ref().filter(|_| self.phase == Phase::Battle).and_then(|b| b.flash.filter(|f| f.2 == 10).map(|f| f.1))
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "party_tests.rs"]
mod tests;
