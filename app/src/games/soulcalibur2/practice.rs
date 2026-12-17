use crate::menu::Key;
use kumite_game::soulcalibur2::{
    practice::{pad_label, Entry},
    Fight,
};
use kumite_sim::input::Pad;
use std::collections::VecDeque;

pub(super) const ROWS: usize = 9;
const DUMMY: [&str; 5] = ["P2 / STAND", "GUARD HIGH", "GUARD LOW", "CPU", "GUARD AFTER HIT"];
#[derive(Default)]
pub(super) struct Training {
    pub page: usize,
    pub moves: Vec<Entry>,
    pub history: VecDeque<String>,
    previous: Pad,
    dummy: usize,
    pub hits: u32,
    guard: u8,
}
impl Training {
    pub fn new(f: &Fight) -> Self {
        Self { moves: f.actors[0].style.command_list(), ..Self::default() }
    }
    pub fn name(&self) -> &'static str {
        DUMMY[self.dummy]
    }
    pub fn key(&mut self, key: Key, fight: &mut Fight) {
        let pages = self.moves.len().div_ceil(ROWS).max(1);
        match key {
            Key::Left => self.dummy = (self.dummy + DUMMY.len() - 1) % DUMMY.len(),
            Key::Right => self.dummy = (self.dummy + 1) % DUMMY.len(),
            Key::Up => self.page = (self.page + pages - 1) % pages,
            Key::Down => self.page = (self.page + 1) % pages,
            Key::Button(0) => {
                fight.reset();
                self.history.clear();
                self.hits = 0;
                self.previous = Pad::default();
                self.guard = 0;
            }
            _ => {}
        }
    }
    pub fn inputs(&mut self, f: &mut Fight, pads: &mut [Pad; 2]) {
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
    fn dummy_controls_and_input_display_do_not_change_the_clock() -> anyhow::Result<()> {
        let root = std::path::PathBuf::from(std::env::var_os("OK_SC2").unwrap());
        let mut f = Fight::on_stage(&root, [0, 2], 20)?;
        f.training = true;
        let mut t = Training::new(&f);
        assert!(t.moves.iter().any(|e| e.input == "A" && e.damage == 13));
        t.key(Key::Right, &mut f);
        let mut input = [Pad { buttons: 1, ..Default::default() }, Pad::default()];
        t.inputs(&mut f, &mut input);
        assert_eq!(input[1].buttons, 8);
        assert_eq!(t.history[0], "A");
        t.key(Key::Up, &mut f);
        assert!(t.page > 0);
        t.key(Key::Button(0), &mut f);
        assert_eq!(f.time, 0);
        assert!(t.history.is_empty());
        Ok(())
    }
}
