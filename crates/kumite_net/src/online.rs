//! Meeting in a room: every computer joins the room's code on a signalling server (matchbox), WebRTC connects each
//! to each, and they say hello (the version, nickname, how many play there, a token) on the reliable channel. The
//! one that created the room hosts it (`room.rs`): it seats the others as they come (up to four players in all),
//! chooses the mode and starts the matches.
//!
//! `--online ROOM [--signal ws://HOST:PORT] [--name NICK] [--locals 1|2] [--host-room]`

use crate::link::Link;

/// The signalling server when none is given (a local one: `matchbox_server`, port 3536).
pub const DEFAULT_SIGNAL: &str = "ws://127.0.0.1:3536";
/// Bumped when what the computers exchange (or the fight) changes: players of different versions are told so.
pub const VERSION: u32 = crate::PROTOCOL;

/// The room `room` on `signal`: the link from now on (the peers are met as they come).
pub fn room_link(signal: &str, room: &str, name: &str, locals: u8, host: bool) -> Link {
    let url = format!("{}/{}", signal.trim_end_matches('/'), room);
    let (socket, _) = crate::transport::connect(url.clone(), None, true);
    log::info!("online: room {room} at {url}{}", if host { " (hosting)" } else { "" });
    Link::rtc(socket, VERSION, name, locals, host)
}
