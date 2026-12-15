//! Translate menu actions to the engine room protocol.
pub use kumite_net::{
    link::{Link, LinkSocket},
    LobbyMsg, Member, Token,
};
/// The menu keys as one byte.
pub fn key_code(k: crate::menu::Key) -> u8 {
    use crate::menu::Key::*;
    match k {
        Up => 1,
        Down => 2,
        Left => 3,
        Right => 4,
        Start => 5,
        Back => 6,
        Button(b) => 16 + b.min(3) as u8,
    }
}

pub fn key_of(c: u8) -> Option<crate::menu::Key> {
    use crate::menu::Key::*;
    Some(match c {
        1 => Up,
        2 => Down,
        3 => Left,
        4 => Right,
        5 => Start,
        6 => Back,
        16..=19 => Button((c - 16) as usize),
        _ => return None,
    })
}
