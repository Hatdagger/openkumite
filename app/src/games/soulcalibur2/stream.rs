//! Versus recording options and the rollback confirmation boundary.
use super::{network, Fight, Game};
use anyhow::{ensure, Context, Result};
use kumite_net::recording::{Reader, Sender};
use kumite_sim::input::Pad;
const MAGIC: &[u8; 8] = b"OKSC2R01";
const HEADER: usize = 16;
pub(super) enum Stream {
    Send(Sender),
    Watch(Reader),
}
impl Stream {
    pub fn open(args: &[String], game: &Game) -> Result<Option<Self>> {
        let get = |key: &str| -> Result<Option<&str>> {
            let Some(i) = args.iter().position(|k| k == key) else { return Ok(None) };
            Ok(Some(args.get(i + 1).filter(|v| !v.starts_with("--")).context("missing replay path or spectator address")?))
        };
        let (save, serve, play, watch) = (get("--save-replay")?, get("--spectator-bind")?, get("--play-replay")?, get("--spectate")?);
        if save.or(serve).or(play).or(watch).is_none() {
            return Ok(None);
        }
        let mut header = [0; HEADER];
        header[..8].copy_from_slice(MAGIC);
        header[8..].copy_from_slice(&network::fingerprint(game)?.to_le_bytes());
        if play.or(watch).is_some() {
            ensure!(game.net.is_none() && save.or(serve).is_none() && !(play.is_some() && watch.is_some()), "a spectator cannot also participate or record");
            return Ok(Some(Self::Watch(Reader::open(header, play, watch)?)));
        }
        Ok(Some(Self::Send(Sender::open(header, save, serve)?)))
    }
    pub fn step(&mut self, net: &mut Option<network::Versus>, fight: &mut Fight, pads: [Pad; 2]) -> Result<bool> {
        match self {
            Self::Watch(r) => {
                if let Some(p) = r.read_pads()? {
                    fight.step(p);
                    Ok(true)
                } else {
                    Ok(false)
                }
            }
            Self::Send(s) => {
                let (fresh, stop) = if let Some(net) = net {
                    let advanced = net.step_recorded(fight, pads, |frame, p| s.write(frame as usize, p))?;
                    (advanced, net.committed() as usize)
                } else {
                    s.write(s.frames(), pads);
                    fight.step(pads);
                    (true, s.frames())
                };
                if fresh {
                    s.publish(stop)?;
                }
                Ok(fresh)
            }
        }
    }
}
