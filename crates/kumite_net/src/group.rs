//! Reliable, ordered input for two to four independent peers. A fixed lead
//! covers transit time. An incomplete frame stalls the whole simulation.
use crate::{link::Link, valid_roster, LobbyMsg as Msg, Member, NetInput};
use anyhow::{bail, ensure, Result};
use kumite_sim::input::Pad;
use std::collections::BTreeMap;
use web_time::Instant;
const LEAD: u32 = 5;
#[derive(Default)]
struct Pending {
    inputs: [u16; 4],
    seen: u8,
    checksum: Option<u32>,
}
impl Pending {
    fn insert(&mut self, i: usize, input: u16, hash: u32) -> Result<()> {
        if self.seen & (1 << i) == 0 {
            ensure!(self.checksum.is_none_or(|h| h == hash), "Players have different simulation states");
            self.inputs[i] = input & 0x1ff;
            self.seen |= 1 << i;
            self.checksum = Some(hash);
        }
        Ok(())
    }
}
pub struct Session {
    link: Link,
    seats: Vec<Member>,
    count: usize,
    setup: String,
    started: bool,
    frame: u32,
    submitted: bool,
    queue: BTreeMap<u32, Pending>,
    last: Instant,
    poll: u32,
}
impl Session {
    pub fn new(link: Link, count: usize, setup: String) -> Result<Self> {
        ensure!((2..=4).contains(&count) && link.locals == 1 && setup.len() <= 32000, "Invalid group setup");
        let mut seats = Vec::new();
        if link.host {
            seats.push(Member { token: link.token, name: link.name.clone(), locals: 1 });
        }
        Ok(Self { link, seats, count, setup, started: false, frame: 0, submitted: false, queue: Default::default(), last: Instant::now(), poll: 0 })
    }
    pub fn connected(&self) -> usize {
        self.seats.len()
    }
    pub fn seat(&self) -> Option<usize> {
        self.seats.iter().position(|m| m.token == self.link.token)
    }
    pub fn host(&self) -> bool {
        self.link.host
    }
    pub fn leave(&mut self) {
        self.link.send(None, Msg::Bye);
        self.link.pump();
    }
    pub fn poll(&mut self) -> Result<Option<&str>> {
        if self.poll.is_multiple_of(30) && !self.link.host && self.link.host_token().is_none() {
            #[cfg(not(target_arch = "wasm32"))]
            self.link.ask_host();
        }
        self.poll = self.poll.wrapping_add(1);
        for (from, msg) in self.link.take() {
            let host = !self.link.host && Some(from) == self.link.host_token();
            let seat = self.seats.iter().position(|m| m.token == from);
            match msg {
                Msg::Hello { host: false, name, locals: 1, .. } if self.host() && seat.is_none() => {
                    if self.seats.len() >= self.count {
                        self.link.refuse_peer(from, "Room full");
                        continue;
                    }
                    self.seats.push(Member { token: from, name, locals: 1 });
                    for m in &self.seats[1..] {
                        self.link.send(Some(m.token), Msg::Room { members: self.seats.clone(), seed: 0, next: 0 });
                    }
                    if self.seats.len() == self.count {
                        self.link.send(None, Msg::Start { setup: self.setup.clone(), seed: 0, session: 1 });
                        self.started = true;
                        self.last = Instant::now();
                    }
                }
                Msg::Room { members, .. } if host && !self.started => {
                    ensure!(
                        valid_roster(&members, self.count) && members[0].token == from && members.iter().all(|m| m.locals == 1) && members.iter().any(|m| m.token == self.link.token),
                        "Invalid seats"
                    );
                    self.seats = members;
                }
                Msg::Start { setup, .. } if host && !self.started => {
                    ensure!(self.seats.len() == self.count && setup.len() <= 32000, "Invalid game start");
                    self.setup = setup;
                    self.started = true;
                    self.last = Instant::now();
                }
                Msg::Refused(reason) if from == 0 || host => bail!("Room refused. {reason}"),
                Msg::Bye if seat.is_some() => bail!("A player left the room"),
                Msg::Pads { frame, inputs, checksum } if self.started && frame >= self.frame && frame - self.frame <= 2 * LEAD + 2 => {
                    if self.host()
                        && let Some(i) = seat
                    {
                        self.queue.entry(frame).or_default().insert(i, inputs[0], checksum)?;
                    } else if host {
                        let f = self.queue.entry(frame).or_default();
                        for (i, &v) in inputs.iter().enumerate().take(self.count) {
                            f.insert(i, v, checksum)?;
                        }
                    }
                }
                _ => {}
            }
        }
        for peer in self.link.take_gone() {
            ensure!(!self.seats.iter().any(|m| m.token == peer), "Player disconnected");
        }
        ensure!(self.last.elapsed().as_secs() < if self.started { 20 } else { 180 }, "Room timed out");
        Ok(self.started.then_some(&self.setup))
    }
    /// Call after poll. The checksum belongs to the current step, before
    /// advancing. The first LEAD ticks contain only neutral pads.
    pub fn advance(&mut self, local: Pad, checksum: u32) -> Result<Option<[Pad; 4]>> {
        ensure!(self.started, "Waiting for room");
        if !self.submitted {
            let frame = self.frame + LEAD;
            let input = NetInput::of(local).0 & 0x1ff;
            if self.host() {
                self.queue.entry(frame).or_default().insert(0, input, checksum)?;
            } else {
                self.link.send(self.link.host_token(), Msg::Pads { frame, inputs: [input, 0, 0, 0], checksum });
            }
            self.submitted = true;
        }
        let mut pads = [Pad::default(); 4];
        if self.frame >= LEAD {
            if self.queue.get(&self.frame).is_none_or(|p| p.seen != (1 << self.count) - 1) {
                return Ok(None);
            }
            let Some(f) = self.queue.remove(&self.frame) else { return Ok(None) };
            if self.host() {
                self.link.send(None, Msg::Pads { frame: self.frame, inputs: f.inputs, checksum: f.checksum.unwrap_or_default() });
            }
            pads = f.inputs.map(|n| NetInput(n).pad());
        }
        self.frame += 1;
        self.last = Instant::now();
        self.submitted = false;
        Ok(Some(pads))
    }
}
#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    #[test]
    fn four_udp_peers_receive_the_same_ordered_frames() -> Result<()> {
        use std::net::UdpSocket;
        let sockets = (0..4).map(|_| UdpSocket::bind("127.0.0.1:0")).collect::<std::io::Result<Vec<_>>>()?;
        let addr = sockets[0].local_addr()?;
        let mut peers = Vec::new();
        for (i, s) in sockets.into_iter().enumerate() {
            s.set_nonblocking(true)?;
            let link = Link::udp(s, (i != 0).then_some(addr), crate::PROTOCOL, "test", 1);
            peers.push(Session::new(link, 4, if i == 0 { "seed".into() } else { String::new() })?);
        }
        let now = Instant::now();
        while peers.iter().any(|p| p.frame < 120) {
            ensure!(now.elapsed().as_secs() < 8, "Stall at {:?}", peers.iter().map(|p| p.frame).collect::<Vec<_>>());
            for p in &mut peers {
                if p.poll()? != Some("seed") || p.frame >= 120 {
                    continue;
                }
                let n = p.frame;
                let pad = Pad { buttons: 1 << p.seat().unwrap(), right: n % 2 == 1, ..Default::default() };
                if let Some(frame) = p.advance(pad, n)?
                    && n >= LEAD
                {
                    assert_eq!(frame.map(|p| p.buttons), [1, 2, 4, 8]);
                    assert!(frame.iter().all(|pad| pad.right == ((n - LEAD) % 2 == 1)));
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        Ok(())
    }
    #[test]
    fn checksum_disagreement_stops_before_commit() {
        let mut f = Pending::default();
        f.insert(0, 3, 55).unwrap();
        assert!(f.insert(1, 1, 56).is_err());
        assert_eq!(f.seen, 1);
    }
}
