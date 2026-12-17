//! Positions for the fifteen starting fighters follow US character
//! select. OpenKumite fills the other nine spaces when Unlock All is on.
use crate::menu::Key;

pub(super) const GRID: [usize; 24] = [0, 23, 16, 2, 14, 15, 17, 13, 7, 8, 3, 1, 12, 10, 6, 5, 9, 11, 4, 18, 20, 21, 22, 19];
pub(in crate::games) fn available(fighter: usize, all: bool) -> bool {
    all || matches!(fighter, 0 | 2..=4 | 6..=8 | 10..=11 | 13..=17 | 23)
}

pub(super) fn navigate(fighter: usize, key: Key, allowed: impl Fn(usize) -> bool) -> usize {
    let mut cell = GRID.iter().position(|&id| id == fighter).unwrap_or(0);
    for _ in 0..GRID.len() {
        cell = match key {
            Key::Up => (cell + 20) % 24,
            Key::Down => (cell + 4) % 24,
            Key::Left => cell / 4 * 4 + (cell + 3) % 4,
            Key::Right => cell / 4 * 4 + (cell + 1) % 4,
            _ => return fighter,
        };
        if allowed(GRID[cell]) {
            return GRID[cell];
        }
    }
    fighter
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_visible_slot_is_reachable_and_only_starters_are_shown_by_default_on_disc() {
        for all in [false, true] {
            let mut found = vec![0];
            let mut i = 0;
            while i < found.len() {
                for key in [Key::Left, Key::Right, Key::Up, Key::Down] {
                    let next = navigate(found[i], key, |n| available(n, all));
                    assert!(available(next, all));
                    if !found.contains(&next) {
                        found.push(next);
                    }
                }
                i += 1;
            }
            assert_eq!(found.len(), if all { 24 } else { 15 });
        }
        assert_eq!(navigate(0, Key::Right, |n| available(n, false)), 23);
        assert_eq!(navigate(0, Key::Down, |n| available(n, false)), 14);
        assert_eq!(navigate(0, Key::Up, |n| available(n, false)), 7);
    }
}
