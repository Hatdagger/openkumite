//! Native replay files and non-blocking spectator transport for two-player matches.
//! Each game provides its own format tag and lineup fingerprint in a 16-byte header.
//! Clients receive only confirmed pad inputs, never game state or assets.
use crate::NetInput;
use anyhow::{ensure, Context, Result};
use kumite_sim::input::Pad;
use std::{
    fs::File,
    io::{ErrorKind, Read, Write},
    net::{SocketAddr, TcpListener, TcpStream},
    time::Duration,
};

const HEADER: usize = 16;
const LIMIT: usize = 60 * 60 * 2;
const SIZE: usize = 4;

pub struct Sender {
    bytes: Vec<u8>,
    committed: usize,
    file: Option<File>,
    listener: Option<TcpListener>,
    clients: Vec<(TcpStream, usize)>,
}
pub struct Reader {
    input: Box<dyn Read>,
    header: [u8; HEADER],
    first: bool,
    data: [u8; HEADER],
    used: usize,
    ended: bool,
}
impl Sender {
    /// Save confirmed pad pairs to a new file, a live spectator feed or both.
    pub fn open(header: [u8; HEADER], save: Option<&str>, serve: Option<&str>) -> Result<Self> {
        ensure!(save.is_some() || serve.is_some(), "missing replay destination");
        let listener = if let Some(addr) = serve {
            let s = TcpListener::bind(addr.parse::<SocketAddr>()?)?;
            s.set_nonblocking(true)?;
            Some(s)
        } else {
            None
        };
        let mut file = save.map(File::create_new).transpose()?;
        if let Some(f) = &mut file {
            f.write_all(&header)?;
        }
        Ok(Self { bytes: header.to_vec(), committed: HEADER, file, listener, clients: Vec::new() })
    }

    /// The next input position in a local match without rollback.
    pub fn frames(&self) -> usize {
        (self.bytes.len() - HEADER) / SIZE
    }

    /// Re-simulation can replace the speculative suffix, never a committed frame.
    pub fn write(&mut self, frame: usize, pads: [Pad; 2]) {
        if frame >= LIMIT {
            return;
        }
        let i = HEADER + frame * SIZE;
        // GGRS may replay already committed inputs while checking a local session.
        if i < self.committed {
            return;
        }
        self.bytes.truncate(i);
        for p in pads {
            self.bytes.extend(NetInput::of(p).0.to_le_bytes());
        }
    }
    /// Send only the prefix confirmed by both players. New readers start at frame zero.
    pub fn publish(&mut self, frames: usize) -> Result<()> {
        let end = (HEADER + frames.min(self.frames()) * SIZE).max(self.committed);
        if let Some(f) = &mut self.file {
            f.write_all(&self.bytes[self.committed..end])?;
        }
        self.committed = end;
        if let Some(l) = &self.listener
            && self.clients.len() < 8
            && let Ok((socket, _)) = l.accept()
            && socket.set_nonblocking(true).is_ok()
        {
            self.clients.push((socket, 0));
        }
        self.clients.retain_mut(|(s, pos)| {
            if *pos == end {
                return true;
            }
            match s.write(&self.bytes[*pos..end]) {
                Ok(0) => false,
                Ok(n) => {
                    *pos += n;
                    true
                }
                Err(e) => matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::Interrupted),
            }
        });
        Ok(())
    }
}
impl Reader {
    pub fn open(header: [u8; HEADER], play: Option<&str>, watch: Option<&str>) -> Result<Self> {
        ensure!(play.is_some() != watch.is_some(), "choose a recording or a spectator address");
        let input: Box<dyn Read> = if let Some(path) = play {
            Box::new(File::open(path)?)
        } else {
            let address = watch.context("missing spectator address")?.parse::<SocketAddr>()?;
            let socket = TcpStream::connect_timeout(&address, Duration::from_secs(5))?;
            socket.set_nonblocking(true)?;
            Box::new(socket)
        };
        Ok(Self { input, header, first: true, data: [0; HEADER], used: 0, ended: false })
    }
    pub fn ended(&self) -> bool {
        self.ended
    }
    pub fn read_pads(&mut self) -> Result<Option<[Pad; 2]>> {
        while !self.ended {
            let n = if self.first { HEADER } else { SIZE };
            match self.input.read(&mut self.data[self.used..n]) {
                Ok(0) => {
                    ensure!(!self.first && self.used == 0, "truncated Versus recording");
                    self.ended = true;
                    break;
                }
                Ok(bytes) => self.used += bytes,
                Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                Err(e) => return Err(e.into()),
            }
            if self.used != n {
                continue;
            }
            self.used = 0;
            if self.first {
                ensure!(self.data == self.header, "replay version, lineup, stage or packs do not match");
                self.first = false;
            } else {
                let pair = [0, 2].map(|i| NetInput(u16::from_le_bytes([self.data[i], self.data[i + 1]])));
                ensure!(pair.iter().all(|x| x.0 < 2048), "invalid controller word");
                return Ok(Some(pair.map(NetInput::pad)));
            }
        }
        Ok(None)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn source(data: Vec<u8>) -> Reader {
        Reader { input: Box::new(std::io::Cursor::new(data)), header: [0; HEADER], first: true, data: [0; HEADER], used: 0, ended: false }
    }
    #[test]
    fn late_viewer_reads_only_confirmed_inputs() -> Result<()> {
        let header = [42; HEADER];
        let mut send = Sender::open(header, None, Some("127.0.0.1:0"))?;
        let address = send.listener.as_ref().unwrap().local_addr()?;
        send.write(0, Default::default());
        send.write(1, Default::default());
        send.publish(1)?;
        let mut viewer = Reader::open(header, None, Some(&address.to_string()))?;
        send.publish(1)?;
        let changed = Pad { buttons: 3, ..Pad::default() };
        send.write(1, [changed, changed]);
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        let mut seen = Vec::new();
        while seen.len() < 2 {
            ensure!(std::time::Instant::now() < deadline, "spectator timed out");
            send.publish(2)?;
            if let Some(p) = viewer.read_pads()? {
                seen.push(p[0].buttons);
            }
            std::thread::yield_now();
        }
        assert_eq!(seen, [0, 3]);
        Ok(())
    }

    #[test]
    fn corrected_inputs_once_and_early_eof() -> Result<()> {
        let mut send = Sender { bytes: vec![0; HEADER], committed: HEADER, file: None, listener: None, clients: Vec::new() };
        send.write(0, Default::default());
        send.write(1, Default::default());
        send.publish(1)?;
        let a = Pad { left: true, buttons: 5, ..Pad::default() };
        send.write(1, [a, a]);
        let mut reader = source(send.bytes);
        assert_eq!(reader.read_pads()?.unwrap()[0].buttons, 0);
        let p = reader.read_pads()?.unwrap()[0];
        assert!(p.left && p.buttons == 5);
        assert!(reader.read_pads()?.is_none() && reader.ended);
        assert!(source(vec![1; HEADER]).read_pads().is_err());
        assert!(source(vec![0; HEADER + 3]).read_pads().is_err());
        Ok(())
    }
}
