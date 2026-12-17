//! Binding the US version's action, motion and impact tables to the playable subset.
use anyhow::{ensure, Context, Result};
use glam::{Mat4, Quat, Vec3};
use ok_soulcalibur2_converter::{
    archive::sections,
    fighter_slot,
    motion::{Bank, Clip, Pose},
    FIGHTER_IDS,
};
use std::{f32::consts::TAU, path::Path};

pub fn record(root: &Path, group: usize, slot: usize) -> Result<Vec<u8>> {
    let path = root.join(format!("olk/{group}-{slot}.bin"));
    kumite_fs::read(&path).with_context(|| format!("Missing Soulcalibur II record {group}/{slot}"))
}
pub fn roster(root: &Path) -> Result<Vec<String>> {
    let manifest: serde_json::Value = serde_json::from_slice(&kumite_fs::read(&root.join("sc2.json"))?)?;
    ensure!(manifest["version"] == 1 && manifest["serial"] == ok_soulcalibur2_converter::SERIAL, "Expected a Soulcalibur II US pack");
    FIGHTER_IDS
        .iter()
        .enumerate()
        .map(|(i, &id)| {
            let f = &manifest["fighters"][i];
            ensure!(f["id"] == id && f["slot"] == fighter_slot(i), "invalid fighter index");
            Ok(f["name"].as_str().context("missing name")?.to_owned())
        })
        .collect()
}

#[derive(Clone)]
pub struct Frame {
    pub pose: Pose,
    pub weapons: [Option<(Vec3, Quat)>; 2],
}
impl Frame {
    fn new(raw: &[i16], clip: &Clip<'_>) -> Result<Self> {
        let pose = clip.pose(raw)?;
        let mask = clip.mask;
        let mut weapons = [None; 2];
        let mut p = 4 + (2..25).filter(|i| mask & (1 << i) != 0).map(|i| if matches!(i, 8 | 12 | 16 | 20) { 1 } else { 3 }).sum::<usize>();
        for (id, weapon) in weapons.iter_mut().enumerate() {
            if mask & (3 << (25 + 2 * id)) != (3 << (25 + 2 * id)) {
                continue;
            }
            let Some(v) = raw.get(p..p + 6) else { break };
            let t = Vec3::new(v[0] as f32, v[1] as f32, v[2] as f32) * clip.translation_scale;
            let angles = Vec3::new(v[3] as f32, v[4] as f32, v[5] as f32) * (TAU / 65536.);
            let (s, c) = angles.y.sin_cos();
            let (y, r) = angles.z.sin_cos();
            *weapon = Some((t, Quat::from_axis_angle(Vec3::new(c * r, y, -s * r), angles.x)));
            p += 6;
        }
        Ok(Self { pose, weapons })
    }
    pub fn blend(&self, other: &Self, t: f32) -> Self {
        let mut out = self.clone();
        out.pose.root = self.pose.root.lerp(other.pose.root, t);
        out.pose.yaw += ((other.pose.yaw - self.pose.yaw + TAU * 1.5) % TAU - TAU * 0.5) * t;
        for (i, x) in out.pose.joints.iter_mut().enumerate() {
            if let (Some(a), Some(b)) = (*x, other.pose.joints[i]) {
                *x = Some(a.slerp(b, t))
            }
        }
        for (i, x) in out.weapons.iter_mut().enumerate() {
            if let (Some((p, q)), Some((s, r))) = (*x, other.weapons[i]) {
                *x = Some((p.lerp(s, t), q.slerp(r, t)))
            }
        }
        out
    }
    pub fn matrices(&self, model: &ok_soulcalibur2_converter::model::Model, world: Mat4) -> Result<Vec<Mat4>> {
        let mut out = Vec::with_capacity(model.joints.len());
        for (i, b) in model.joints.iter().enumerate() {
            let mut local = if let Some(Some(q)) = self.pose.joints.get(i) { Mat4::from_rotation_translation(*q, b.translation) } else { b.local() };
            if let Some(parent) = b.parent {
                local = *out.get(parent).context("invalid parent")? * local
            } else {
                local = world * Mat4::from_translation(Vec3::Y * self.pose.root.y) * Mat4::from_rotation_y(self.pose.yaw) * local;
            }
            out.push(local);
        }
        Ok(out)
    }
}

pub struct Animation {
    pub frames: Vec<Frame>,
    pub ticks: usize,
    pub step: usize,
}
impl Animation {
    fn load(bank: &Bank<'_>, id: usize) -> Result<Self> {
        let clip = bank.clip(id)?;
        let frames = clip.samples()?.iter().map(|s| Frame::new(s, &clip)).collect::<Result<_>>()?;
        Ok(Self { frames, ticks: clip.frames, step: clip.step })
    }
    pub fn sample(&self, tick: usize) -> Frame {
        let i = tick.min(self.ticks - 1);
        let a = i / self.step;
        let b = (a + 1).min(self.frames.len() - 1);
        self.frames[a].blend(&self.frames[b], (i % self.step) as f32 / self.step as f32)
    }
    pub fn displacement(&self, tick: usize) -> Vec3 {
        if tick == 0 {
            return Vec3::ZERO;
        }
        self.sample(tick).pose.root - self.sample(tick - 1).pose.root
    }
}

pub struct Attack {
    pub row: usize,
    pub clip: Animation,
    pub start: usize,
    pub end: usize,
    pub damage: i32,
    pub duration: usize,
    pub limb: u16,
}
pub struct Style {
    pub owner: usize,
    pub idle: Animation,
    pub guard: Animation,
    pub crouch: Animation,
    pub forward: Animation,
    pub back: Animation,
    pub impact: Animation,
    pub strikes: Vec<Attack>,
}
fn half(b: &[u8], a: usize) -> Result<usize> {
    Ok(u16::from_le_bytes(b.get(a..a + 2).context("truncated move table")?.try_into()?) as usize)
}
fn word(b: &[u8], a: usize) -> Result<usize> {
    Ok(u32::from_le_bytes(b.get(a..a + 4).context("truncated offset")?.try_into()?) as usize)
}

impl Style {
    pub fn load(root: &Path, index: usize) -> Result<Self> {
        ensure!(index < FIGHTER_IDS.len() && !matches!(index, 18 | 19), "missing discipline");
        let bytes = record(root, 4, fighter_slot(index) + 28)?;
        let parts = sections(&bytes);
        let commands = parts.first().context("no action table")?;
        let bank = Bank::read(parts.get(1).context("no motion bank")?)?;
        let moves = commands.get(word(commands, 48)?..word(commands, 52)?).context("invalid actions")?;
        let hits = commands.get(word(commands, 56)?..word(commands, 60)?).context("invalid impacts")?;
        ensure!(moves.len() % 96 == 0 && hits.len() % 96 == 0, "bad record sizes");
        let clip = |i: usize| Animation::load(&bank, half(moves, i * 96)?);
        let mut strikes = Vec::new();
        // The basic sequence starts at different rows across the PS2 roster.
        let first = [191, 181, 183, 176, 192, 181, 198, 193, 178, 187, 282, 204, 181, 191, 199, 182, 185, 191, 191, 191, 177, 176, 189, 182][index];
        for row in first..moves.len() / 96 {
            let action = &moves[row * 96..][..96];
            let track = half(action, 0)?;
            let hit = half(action, 88)?;
            let duration = half(action, 52)?;
            if track >= bank.count() || hit >= hits.len() / 96 || duration > 180 {
                continue;
            }
            let r = &hits[hit * 96..][..96];
            let start = half(r, 54)?;
            let end = half(r, 56)?;
            let damage = half(r, 58)? as i32;
            if start == 0 || start > end || end > duration || !(1..=120).contains(&damage) {
                continue;
            }
            strikes.push(Attack { row, clip: Animation::load(&bank, track)?, start, end, damage, duration, limb: half(r, 2)? as u16 });
            if strikes.len() >= 12 {
                break;
            }
        }
        ensure!(strikes.len() >= 6, "missing attack clips");
        Ok(Self { owner: index, idle: clip(0)?, guard: clip(5)?, crouch: clip(6)?, forward: clip(42)?, back: clip(43)?, impact: clip(11)?, strikes })
    }
}
