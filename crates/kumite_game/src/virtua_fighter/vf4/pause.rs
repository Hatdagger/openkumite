//! Arcade/VS pause flow, checked against SLUS-20616's pause_ctrl and live input.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Destination {
    MainMenu,
    CharacterSelect,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Pause {
    #[default]
    Closed,
    Menu {
        versus: bool,
        selected: usize,
    },
    Confirm {
        versus: bool,
        destination: Destination,
        yes: bool,
    },
}

#[derive(Clone, Copy, Debug)]
pub enum Input {
    Start,
    Back,
    Confirm,
    Vertical(i32),
}

impl Pause {
    pub fn open(&mut self, versus: bool) {
        *self = Self::Menu { versus, selected: 0 };
    }

    /// Start and Triangle resume from either window. Confirming NO restores
    /// the first pause row, even after selecting VS's second row.
    pub fn input(&mut self, input: Input) -> Option<Destination> {
        *self = match (*self, input) {
            (Self::Closed, _) => Self::Closed,
            (_, Input::Start | Input::Back) => Self::Closed,
            (Self::Menu { versus: true, selected }, Input::Vertical(delta)) => Self::Menu { versus: true, selected: (selected as i32 + delta).clamp(0, 1) as usize },
            (Self::Menu { versus, selected }, Input::Confirm) => {
                Self::Confirm { versus, destination: if versus && selected == 0 { Destination::CharacterSelect } else { Destination::MainMenu }, yes: false }
            }
            (Self::Confirm { versus, destination, yes }, Input::Vertical(delta)) => Self::Confirm { versus, destination, yes: (i32::from(!yes) + delta).clamp(0, 1) == 0 },
            (Self::Confirm { versus, yes: false, .. }, Input::Confirm) => Self::Menu { versus, selected: 0 },
            (Self::Confirm { destination, yes: true, .. }, Input::Confirm) => {
                *self = Self::Closed;
                return Some(destination);
            }
            (state, _) => state,
        };
        None
    }

    pub fn active(self) -> bool {
        self != Self::Closed
    }
}

#[cfg(test)]
mod tests {
    use super::{Destination, Input::*, Pause};

    #[test]
    fn original_cancel_and_confirmation_flow() {
        // Live PCSX2 slots 7/8, 2026-12-06. Start/Triangle resume from either
        // window; Circle, Circle (default NO) stays frozen in the first menu.
        for versus in [false, true] {
            for resume in [Start, Back] {
                let mut p = Pause::default();
                p.open(versus);
                assert!(p.active());
                assert_eq!(p.input(resume), None);
                assert!(!p.active());
                p.open(versus);
                p.input(Confirm);
                assert!(matches!(p, Pause::Confirm { yes: false, .. }));
                assert_eq!(p.input(resume), None);
                assert!(!p.active());
            }
            let mut p = Pause::default();
            p.open(versus);
            p.input(Confirm);
            assert_eq!(p.input(Confirm), None);
            assert_eq!(p, Pause::Menu { versus, selected: 0 });
            p.input(Confirm);
            p.input(Vertical(-1));
            assert_eq!(p.input(Confirm), Some(if versus { Destination::CharacterSelect } else { Destination::MainMenu }));
            assert!(!p.active());
        }
    }

    #[test]
    fn vs_exit_no_resets_to_character_select_row() {
        let mut p = Pause::default();
        p.open(true);
        p.input(Vertical(1));
        p.input(Confirm);
        assert_eq!(p, Pause::Confirm { versus: true, destination: Destination::MainMenu, yes: false });
        assert_eq!(p.input(Confirm), None);
        assert_eq!(p, Pause::Menu { versus: true, selected: 0 });
        p.input(Vertical(1));
        p.input(Confirm);
        p.input(Vertical(-1));
        assert_eq!(p.input(Confirm), Some(Destination::MainMenu));
    }
}
