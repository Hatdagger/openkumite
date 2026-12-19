//! One announcer per set, from the fighters' own games. The player leading
//! the set picks it before the first round and it stays for the whole
//! match. Every call goes on one audio key, so a new call cuts off the last
//! and two announcers never talk over each other.
use super::*;
use crate::games::dead_or_alive::doa2play;
use kumite_game::tekken::bout::Announcement;
use std::sync::Arc;

/// The audio key all announcer calls share.
const KEY: u8 = 0xA0;

/// What the announcer says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Call {
    /// A round is about to start (`round` from 1, `last` the deciding round).
    Ready {
        round: u32,
        last: bool,
    },
    Fight,
    /// The round's end as the shared rules read it.
    End(Announcement),
    RingOut,
    Draw,
}

impl Call {
    /// Pre-round calls and result calls can be locked separately.
    fn pre_round(self) -> bool {
        matches!(self, Self::Ready { .. } | Self::Fight)
    }
}

enum Voice {
    /// Tekken 3's or Tag's table.
    Tekken(Box<tekken::sound::SoundData>),
    Doa(doa2play::Sounds),
    Soul(sc2::voices::Announcer),
    /// Soulcalibur's (Dreamcast) bank, each sample at 48 kHz stereo.
    Soul1(Vec<Arc<[f32]>>),
}

enum Line {
    Sound(tekken::sound::Sound),
    Pcm(Arc<[f32]>),
}

impl Voice {
    fn line(&self, call: Call) -> Option<Line> {
        match self {
            // Tekken calls only FIGHT before a Cross-fight round.
            Self::Tekken(t) => {
                let a = match call {
                    Call::Ready { .. } | Call::RingOut => return None,
                    Call::Fight => Announcement::Fight,
                    Call::End(a) => a,
                    Call::Draw => Announcement::Draw,
                };
                t.announce(a, [true; 2]).map(Line::Sound)
            }
            // DOA2's streams (0x2B2410): GET READY at the round's start, the
            // K.O. kinds at its end.
            Self::Doa(d) => {
                let file = match call {
                    Call::Ready { .. } => 0x50B,
                    Call::Fight | Call::RingOut | Call::Draw => return None,
                    Call::End(Announcement::DoubleKo) => 0x500,
                    Call::End(Announcement::Perfect) => 0x505,
                    Call::End(Announcement::TimeUp) => 0x508,
                    Call::End(_) => 0x507,
                };
                d.file(file).map(Line::Sound)
            }
            // Soulcalibur II's common bank, as its own announcer reads it.
            Self::Soul(s) => {
                let ids = match call {
                    Call::Ready { last: true, .. } => vec![12],
                    Call::Ready { round, .. } => vec![0, 1 + (round as usize).clamp(1, 10)],
                    Call::Fight => vec![14],
                    Call::End(Announcement::DoubleKo) => vec![17],
                    Call::End(Announcement::TimeUp) => vec![18],
                    Call::End(_) => vec![15],
                    Call::RingOut => vec![19],
                    Call::Draw => vec![26],
                };
                s.line(&ids).map(Line::Pcm)
            }
            // Soulcalibur's (Dreamcast) bank: ROUND then the number, or FINAL ROUND.
            Self::Soul1(s) => {
                use kumite_game::soulcalibur1::common::line;
                let ids = match call {
                    Call::Ready { last: true, .. } => vec![line::FINAL_ROUND],
                    Call::Ready { round, .. } => vec![line::ROUND, (round as usize).clamp(1, 10)],
                    Call::Fight => vec![line::FIGHT],
                    Call::End(Announcement::DoubleKo) => vec![line::DOUBLE_KO],
                    Call::End(Announcement::TimeUp) => vec![line::TIME_UP],
                    Call::End(Announcement::Perfect) => vec![line::PERFECT],
                    Call::End(_) => vec![line::KO],
                    Call::RingOut => vec![line::RING_OUT],
                    Call::Draw => vec![line::DRAW],
                };
                let mut out = Vec::new();
                for id in ids {
                    out.extend_from_slice(s.get(id)?);
                }
                Some(Line::Pcm(out.into()))
            }
        }
    }
}

/// The set so far, as the picker hands it to the match.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Set {
    /// Each side's consecutive wins.
    pub streak: [u32; 2],
    /// The side that won the last match.
    pub last: Option<usize>,
}

impl Set {
    /// `--streak a,b` and `--last-winner 1|2`.
    pub fn from_args(args: &[String]) -> Self {
        let streak = arg(args, "--streak").map(|s| s.split(',').map(|n| n.trim().parse().unwrap_or(0)).collect::<Vec<u32>>()).unwrap_or_default();
        let last = arg(args, "--last-winner").and_then(|s| s.parse::<usize>().ok()).filter(|n| (1..=2).contains(n)).map(|n| n - 1);
        Self { streak: [streak.first().copied().unwrap_or(0), streak.get(1).copied().unwrap_or(0)], last }
    }

    /// The side whose game announces the set: the higher streak, on a tie
    /// the last winner, else player one.
    pub fn leader(self) -> usize {
        match self.streak[0].cmp(&self.streak[1]) {
            std::cmp::Ordering::Greater => 0,
            std::cmp::Ordering::Less => 1,
            std::cmp::Ordering::Equal => self.last.unwrap_or(0),
        }
    }
}

/// The games tried for one kind of call, best first.
pub(super) fn order(fighters: [Title; 2], set: Set, lock: Option<Title>, arena: Title) -> Vec<Title> {
    let lead = set.leader();
    let mut out = Vec::new();
    for t in lock.into_iter().chain([fighters[lead], fighters[1 - lead], arena, Title::T3, Title::Ttt]) {
        if !out.contains(&t) {
            out.push(t);
        }
    }
    out
}

pub(super) struct Announcers {
    /// The voice for pre-round calls and for result calls.
    pre: Option<Voice>,
    post: Option<Voice>,
    pub pre_title: Option<Title>,
    pub post_title: Option<Title>,
}

fn load(root: &Path, title: Title) -> Option<Voice> {
    let tekken = |dir: PathBuf| tekken::sound::SoundData::load(&kumite_assets::Assets { root: dir }).ok().map(|t| Voice::Tekken(Box::new(t)));
    match title {
        // Tag packs can carry Tekken 3's announcer beside their own.
        Title::T3 => tekken(load::assets(root, Title::T3)).or_else(|| tekken(root.join("packs/ttt/assets/t3"))),
        Title::Ttt => tekken(load::assets(root, Title::Ttt)),
        Title::Doa2 => doa2play::Sounds::load(&load::assets(root, Title::Doa2)).map(Voice::Doa),
        Title::Sc2 => {
            let a = sc2::voices::Announcer::load(&load::assets(root, Title::Sc2));
            a.line(&[14]).is_some().then_some(Voice::Soul(a))
        }
        Title::Sc1 => soul1(&load::assets(root, Title::Sc1)).map(Voice::Soul1),
        _ => None,
    }
}

/// Soulcalibur's (Dreamcast) announcer samples as 48 kHz stereo, None without the pack.
fn soul1(dir: &Path) -> Option<Vec<Arc<[f32]>>> {
    use kumite_game::soulcalibur1::common;
    let bank = common::announcer(&common::cinit(dir).ok()?).map_err(|e| log::warn!("Soulcalibur announcer: {e:#}")).ok()?;
    (bank.len() > common::line::ROUND).then(|| bank.iter().map(|s| stereo48(&s.pcm, s.rate)).collect())
}

/// 16-bit mono at `rate` Hz to 48 kHz interleaved stereo (linear), at the level the other announcers play.
fn stereo48(pcm: &[i16], rate: u32) -> Arc<[f32]> {
    let rate = u64::from(rate.max(1));
    let n = pcm.len() as u64 * 48000 / rate;
    (0..n)
        .flat_map(|j| {
            let pos = j * rate;
            let i = (pos / 48000) as usize;
            let a = f32::from(pcm[i]);
            let b = f32::from(*pcm.get(i + 1).unwrap_or(&pcm[i]));
            [(a + (b - a) * (pos % 48000) as f32 / 48000.) / 48000.; 2]
        })
        .collect()
}

/// `--announcer-calls GAME` and `--announcer-results GAME` lock one game's
/// announcer for the pre-round or the result calls (`auto` follows the set).
fn lock(args: &[String], key: &str) -> Result<Option<Title>> {
    match arg(args, key).as_deref() {
        None | Some("auto") => Ok(None),
        Some(s) => Ok(Some(kumite_catalog::Part::from_kind(s).and_then(Title::from_part).with_context(|| format!("{key}: unknown game {s:?}"))?)),
    }
}

impl Announcers {
    pub fn load(root: &Path, args: &[String], fighters: [Title; 2], arena: Title) -> Result<Self> {
        let set = Set::from_args(args);
        let pick = |lock: Option<Title>| order(fighters, set, lock, arena).into_iter().find_map(|t| load(root, t).map(|v| (t, v)));
        let pre = pick(lock(args, "--announcer-calls")?);
        let post = pick(lock(args, "--announcer-results")?);
        log::info!("crossover announcer: calls {:?}, results {:?}", pre.as_ref().map(|p| p.0), post.as_ref().map(|p| p.0));
        Ok(Self { pre_title: pre.as_ref().map(|p| p.0), post_title: post.as_ref().map(|p| p.0), pre: pre.map(|p| p.1), post: post.map(|p| p.1) })
    }

    /// Say `call`, cutting off any call still playing. True when it spoke.
    pub fn say(&self, audio: &mut audio::Audio, call: Call) -> bool {
        let voice = if call.pre_round() { &self.pre } else { &self.post };
        match voice.as_ref().and_then(|v| v.line(call)) {
            Some(Line::Sound(s)) => {
                audio.sound(&tekken::sound::Sound { voice: Some(KEY), ..s });
                true
            }
            Some(Line::Pcm(pcm)) => {
                audio.pcm_voice(&pcm, Some(KEY));
                true
            }
            None => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_set_leader_picks_the_announcer() {
        assert_eq!(Set::default().leader(), 0);
        assert_eq!(Set { streak: [0, 0], last: Some(1) }.leader(), 1);
        assert_eq!(Set { streak: [3, 1], last: Some(1) }.leader(), 0);
        assert_eq!(Set { streak: [0, 2], last: Some(0) }.leader(), 1);
        assert_eq!(Set { streak: [2, 2], last: None }.leader(), 0);
    }

    #[test]
    fn args_read_streaks_and_last_winner() {
        let args = ["--streak", "1,4", "--last-winner", "1"].map(String::from);
        assert_eq!(Set::from_args(&args), Set { streak: [1, 4], last: Some(0) });
        assert_eq!(Set::from_args(&[]), Set::default());
    }

    #[test]
    fn order_tries_the_lock_then_the_leader() {
        let set = Set { streak: [0, 1], last: None };
        assert_eq!(order([Title::Doa2, Title::Sc2], set, None, Title::T4), [Title::Sc2, Title::Doa2, Title::T4, Title::T3, Title::Ttt]);
        assert_eq!(order([Title::Doa2, Title::Sc2], set, Some(Title::T3), Title::T3)[..3], [Title::T3, Title::Sc2, Title::Doa2]);
    }

    #[test]
    fn soulcalibur_calls_join_round_and_number() {
        let bank: Vec<Arc<[f32]>> = (0..30).map(|i| Arc::from(vec![i as f32; 2])).collect();
        let v = Voice::Soul1(bank);
        let Some(Line::Pcm(p)) = v.line(Call::Ready { round: 2, last: false }) else { panic!() };
        assert_eq!(&p[..], &[25., 25., 2., 2.]);
        let Some(Line::Pcm(p)) = v.line(Call::RingOut) else { panic!() };
        assert_eq!(&p[..], &[19., 19.]);
        assert_eq!(stereo48(&[0, 100], 24000).len(), 8);
    }

    #[test]
    fn calls_split_into_pre_round_and_results() {
        assert!(Call::Fight.pre_round() && Call::Ready { round: 1, last: false }.pre_round());
        assert!(!Call::Draw.pre_round() && !Call::End(Announcement::Ko).pre_round());
    }
}
