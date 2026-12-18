use crate::menu::Key;
use kumite_game::soulcalibur2::{
    practice::{pad_label, Entry, CATEGORIES},
    Fight,
};
use kumite_sim::input::Pad;
use std::collections::VecDeque;

pub(super) const ROWS: usize = 9;
const DUMMY: [&str; 5] = ["P2 / STAND", "GUARD HIGH", "GUARD LOW", "CPU", "GUARD AFTER HIT"];
#[derive(Default)]
pub(super) struct Training {
    pub tab: usize,
    pub cursor: usize,
    playback: VecDeque<Pad>,
    pub moves: Vec<Entry>,
    pub history: VecDeque<String>,
    previous: Pad,
    dummy: usize,
    pub hits: u32,
    guard: u8,
}
impl Training {
    pub fn new(f: &Fight) -> Self {
        let guide = &f.actors[0].style.guide;
        let tab = guide.iter().position(|moves| !moves.is_empty()).unwrap_or(CATEGORIES.len());
        Self { moves: f.actors[0].style.command_list(), tab, ..Self::default() }
    }
    pub fn name(&self) -> &'static str {
        DUMMY[self.dummy]
    }
    fn reset(&mut self, fight: &mut Fight) {
        fight.reset();
        self.history.clear();
        self.hits = 0;
        self.previous = Pad::default();
        self.guard = 0;
        self.playback.clear();
    }
    pub fn key(&mut self, key: Key, fight: &mut Fight) -> bool {
        let guide = &fight.actors[0].style.guide;
        let rows = guide.get(self.tab);
        let count = rows.map_or_else(|| self.moves.len().div_ceil(ROWS), Vec::len).max(1);
        match key {
            Key::Left | Key::Right => {
                let step = if key == Key::Left { guide.len() } else { 1 };
                loop {
                    self.tab = (self.tab + step) % (guide.len() + 1);
                    if guide.get(self.tab).is_none_or(|rows| !rows.is_empty()) {
                        break;
                    }
                }
                self.cursor = 0;
            }
            Key::Up => self.cursor = (self.cursor + count - 1) % count,
            Key::Down => self.cursor = (self.cursor + 1) % count,
            Key::Button(0) => self.reset(fight),
            Key::Button(1) => self.dummy = (self.dummy + 1) % DUMMY.len(),
            Key::Button(2) => {
                if let Some(entry) = rows.and_then(|list| list.get(self.cursor)).filter(|t| !t.inputs.is_empty()) {
                    let inputs = entry.inputs.clone();
                    self.reset(fight);
                    if fight.practice_distance(if self.tab == 3 { 0.8 } else { 1.16 }).is_ok() {
                        self.playback = inputs.into();
                        return true;
                    }
                }
            }
            _ => {}
        }
        false
    }
    pub fn inputs(&mut self, f: &mut Fight, pads: &mut [Pad; 2]) {
        if let Some(pad) = self.playback.pop_front() {
            pads[0] = pad;
        }
        if self.previous != pads[0] {
            self.previous = pads[0];
            let label = pad_label(pads[0], (f.actors[1].position.x - f.actors[0].position.x).signum());
            if !label.is_empty() {
                self.history.push_front(label);
                self.history.truncate(7);
            }
        }
        self.guard = self.guard.saturating_sub(1);
        pads[1] = match self.dummy {
            1 | 2 => Pad { buttons: 8, down: self.dummy == 2, ..Default::default() },
            3 => f.cpu(1),
            4 if self.guard > 0 => Pad { buttons: 8, ..Default::default() },
            _ => pads[1],
        };
    }
    pub fn after(&mut self, f: &Fight) {
        if let Some(hit) = &f.impacts[1]
            && hit.age == 0
            && !hit.guarded
            && !hit.deflected
        {
            self.hits = if f.combo_damage <= hit.damage { 1 } else { self.hits.saturating_add(1) };
            self.guard = 90;
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "requires a US export in OK_SC2"]
    fn disc_menu_navigation_and_playback() -> anyhow::Result<()> {
        let root = std::path::PathBuf::from(std::env::var_os("OK_SC2").unwrap());
        let mut fight = Fight::on_stage(&root, [0, 2], 20)?;
        fight.training = true;
        let mut training = Training::new(&fight);
        assert_eq!(training.tab, 0);
        training.key(Key::Left, &mut fight);
        assert_eq!(training.tab, CATEGORIES.len());
        assert!(!training.key(Key::Button(2), &mut fight));
        training.key(Key::Right, &mut fight);
        assert_eq!(training.cursor, 0);
        assert!(training.key(Key::Button(2), &mut fight));
        for _ in 0..52 {
            let mut pads = Default::default();
            training.inputs(&mut fight, &mut pads);
            fight.step(pads);
            training.after(&fight);
        }
        assert_eq!(training.hits, 2);
        assert!(training.playback.is_empty());
        assert!(training.key(Key::Button(2), &mut fight));
        training.key(Key::Button(0), &mut fight);
        assert!(training.playback.is_empty());
        assert_eq!(training.hits, 0);
        let mut bonus = Fight::on_stage(&root, [21, 2], 20)?;
        let mut training = Training::new(&bonus);
        training.key(Key::Right, &mut bonus);
        assert_eq!(training.tab, CATEGORIES.len());
        assert!(!training.moves.is_empty());
        Ok(())
    }
    #[test]
    #[ignore = "requires a US export in OK_SC2"]
    fn dummy_controls_and_input_display_do_not_change_the_clock() -> anyhow::Result<()> {
        let root = std::path::PathBuf::from(std::env::var_os("OK_SC2").unwrap());
        let mut f = Fight::on_stage(&root, [0, 2], 20)?;
        f.training = true;
        let mut t = Training::new(&f);
        assert!(t.moves.iter().any(|e| e.input == "A" && e.damage == 13));
        t.key(Key::Button(1), &mut f);
        let mut input = [Pad { buttons: 1, ..Default::default() }, Pad::default()];
        t.inputs(&mut f, &mut input);
        assert_eq!(input[1].buttons, 8);
        assert_eq!(t.history[0], "A");
        t.key(Key::Up, &mut f);
        assert!(t.cursor > 0);
        t.key(Key::Button(0), &mut f);
        assert_eq!(f.time, 0);
        assert!(t.history.is_empty());
        Ok(())
    }
}
