//! The fighters' lights (SLUS_200.71; drawing only: nothing here is fought with). Each frame the stage task 0x308E84
//! copies the stage's 3 lights from its table 0x5CA3C0 into the records 0x5C52F0 (0x30A668) and sets the light table
//! 0x532EA0 from them (0x2D3050); after the stage's draw 0x2D3308 turns lights 0 and 1 for the fighters: in a side's
//! intro and the winner's pose a light from the camera ([64E46C] - 0x1000) in light 1's colour, light 1 dimmed by how
//! far it is from the camera's way, faded out over 150 frames after the intro and in over 60 at the win. The light
//! task 0x2D0218 (before the stage task) counts the fade [64FD48] and decides whether 0x2D3308 runs ([64E2FC]).

use super::commands::Fight;
use super::vmath::{cos16, sin16};
use crate::dead_or_alive::doa2;
use serde_json::Value;

/// A light record (0x5C52F0 + 0x40 i, as the table's 0x30-byte ones): 0 off / 1 directional / 2 point, the ambient
/// (light 0's is the stage's), the colour, the pitch and yaw (0x10000 a turn) and the point.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Record {
    pub kind: u16,
    pub ambient: [f32; 3],
    pub colour: [f32; 3],
    pub pitch: u32,
    pub yaw: u32,
    pub point: [f32; 3],
}

/// common.json "light": per stage its 3 lights (0x5CA3C0 + 0x90 stage), per character whether its intro and win
/// pose keep the camera's light (0x5B1E30).
#[derive(Clone, Debug, Default)]
pub struct Tables {
    pub stages: Vec<[Record; 3]>,
    pub chr: Vec<u8>,
    /// Per stage its fog (0x5C9EB8, 0x30A4D0): two depths, the GS's F at the second and at the first, the colour rgb
    /// (0..255); none in packs before it.
    pub fog: Vec<[f32; 7]>,
    /// Stage 38's / 44's flash curve by the flash's frames (0x5F7490, 90; none in packs before it).
    pub flash: Vec<f32>,
}

impl Tables {
    pub fn from_json(v: &Value) -> Option<Tables> {
        let f3 = |v: &Value| Some([v[0].as_f64()? as f32, v[1].as_f64()? as f32, v[2].as_f64()? as f32]);
        let u = |v: &Value| u32::try_from(v.as_u64()?).ok();
        let record = |r: &Value| {
            Some(Record { kind: u16::try_from(r["type"].as_u64()?).ok()?, ambient: f3(&r["ambient"])?, colour: f3(&r["colour"])?, pitch: u(&r["pitch"])?, yaw: u(&r["yaw"])?, point: f3(&r["point"])? })
        };
        let stage = |s: &Value| -> Option<[Record; 3]> {
            let a = s.as_array()?;
            Some([record(a.first()?)?, record(a.get(1)?)?, record(a.get(2)?)?])
        };
        let fog = |s: &Value| Some(std::array::from_fn(|i| s[i].as_f64().unwrap_or(0.0) as f32));
        Some(Tables {
            stages: v["stages"].as_array()?.iter().map(stage).collect::<Option<_>>()?,
            chr: v["chr"].as_array()?.iter().map(|c| u8::try_from(c.as_u64()?).ok()).collect::<Option<_>>()?,
            fog: v["fog"].as_array().into_iter().flatten().filter_map(fog).collect(),
            flash: v["flash"].as_array().into_iter().flatten().filter_map(|x| Some(x.as_f64()? as f32)).collect(),
        })
    }

    /// The fog of `f`'s stage as the VU program makes the GS's F (0x2A5268, 0x2A5328): A + B / depth, clamped between
    /// 255 less the F at the second depth and 255 less the F at the first; with its colour (0..1). None without a fog
    /// (depths alike). The table's (0x30A4D0 at the stage's start) but stage 9's (0x327F20 each frame).
    /// shortcut: 0x315B2C, which moves another stage's each frame, is not ported; upgrade: port it.
    pub fn fog(&self, f: &doa2::commands::Fight) -> Option<([f32; 3], [f32; 3], f32)> {
        let v = *self.fog.get(usize::from(f.e2e0))?;
        let [z1, z0, f0, f1, r, g, b] = if f.e2e0 == 9 { nine_fog(v, f) } else { v };
        if z1 == z0 {
            return None;
        }
        let a = ((f1 - f0) * (z1 + z0) / (z1 - z0) + (f1 + f0)) * 0.5;
        let k = z1 * z0 * (f0 - f1) / (z1 - z0);
        Some(([r / 255.0, g / 255.0, b / 255.0], [a, k, 255.0 - f0], 255.0 - f1))
    }
}

/// 0x327F20: stage 9's fog by its clock [6530E8]: the table's `a` till 0x3BF, toward 0x5E7118's (black, nearer) by
/// 0x437, then 0x5E7118's with its first depth 20 + 5 |sin| of the camera's yaw [64E46C]. A lamp's flash ([6530F2] c
/// frames left) eases it over 30 frames toward black from (k + 3, k + 2) on, k = (|target - eye| - 3.7) x 0.2 (x c / 30
/// while c < 31).
fn nine_fog(a: [f32; 7], f: &doa2::commands::Fight) -> [f32; 7] {
    const B: [f32; 7] = [20.0, 10.0, 255.0, 40.0, 0.0, 0.0, 0.0];
    let t = f.x30e8;
    let mut v = match t {
        ..0x3BF => a,
        0x3BF..0x437 => {
            let s = (t - 0x3BF) as f32 / 120.0;
            std::array::from_fn(|i| a[i] + s * (B[i] - a[i]))
        }
        _ => {
            let mut b = B;
            b[0] = B[0] + doa2::vmath::sin16(f.cam.e46c).abs() * 5.0;
            b
        }
    };
    let c = f.lamp_flash;
    if c != 0 {
        let d: [f32; 3] = std::array::from_fn(|i| f.cam.e490[i] - f.cam.e480[i]);
        let mut k = ((d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt() - 3.7) * 0.2;
        if c < 0x1F {
            k *= f32::from(c) / 30.0;
        }
        let to = [k + 3.0, k + 2.0, 255.0, 0.0, 0.0, 0.0, 0.0];
        v = if c < 0x1F { std::array::from_fn(|i| to[i] + (v[i] - to[i]) * ((i32::from(c) - 30) as f32 / -30.0)) } else { to };
    }
    v
}

/// The lights the fighters are drawn with (0x532EA0 / 0x533020 at their draw): the ambient and per light its way
/// (+0x30, from the light) and colour (+0x70; 0 when off).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Lights {
    pub ambient: [f32; 3],
    pub lights: [([f32; 3], [f32; 3]); 3],
}

/// The light task's state: [64E2FC] (1: 0x2D3308 runs), the fade [64FD48], 0x2D3308's kind [64FD34] (1 intro, 2 win)
/// and [64FD38], the camera's light 0x66CA30, and [652EED] / [652EEE] ([64E308] / [64E4E1] the frame before).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Director {
    pub e2fc: u8,
    pub timer: u16,
    pub state: u32,
    pub fd38: u32,
    pub saved: Record,
    pub was_e308: u8,
    pub was_e4e1: u8,
}

impl Director {
    /// One frame's lights for the fighters of `f` (after its fight frame) on its stage. shortcut: [64ED73]'s light
    /// (0x2D0264, x582: a pause's?), the demo's 0x2D05B8.. ([64EF60]), 0x2D4A50 (scene 0) and the grey lights
    /// ([64E344]) are not ported; a stage's draw code's own lights other than stage 9's (stage 10's ambient 0x2A5FC8,
    /// restored; stage 11's light 2 0x32E2F0) are not either.
    pub fn frame(&mut self, t: &Tables, f: &Fight) -> Lights {
        self.task(t, f);
        let mut rec = records(t, f);
        let mut out = stage(t, f);
        if self.turns(f, &mut rec) {
            set(&mut out, 0, &rec[0]);
            set(&mut out, 1, &rec[1]);
        }
        out
    }

    /// 0x2D0218's part for the fighters' lights: [64E2FC] by the round's start (0x2D0F18), the intro's end and each
    /// side's intro / win pose (0x2D45D0), then the fade's count (0x2D0470).
    fn task(&mut self, t: &Tables, f: &Fight) {
        let lit = |p: usize| t.chr.get(usize::from(f.sides[p & 1].chr)).is_some_and(|&c| c != 0);
        if self.was_e4e1 != 0 && f.e4e1 == 0 {
            self.e2fc = 0;
        }
        if f.e308 == 0 && self.was_e308 != 0 && f.e2e2 != 9 && lit(usize::from(f.e4d6)) {
            self.e2fc = 1;
        }
        if f.e2e2 != 9 {
            // 0x2D47B8 (the side of [64E308] in its intro) / 0x2D4660 (the winner [64E4E4] in a win pose's actions)
            let pose = |d: &mut Director, p: usize, win: bool| {
                let s = &f.sides[p & 1];
                if !lit(p) {
                    d.e2fc = 0;
                } else if f.e452 == 0 && s.state == 0xD && (!win || matches!(s.action, 0xA7..=0xAB | 0xD2..=0xD8)) {
                    d.e2fc = 1;
                }
            };
            match f.e308 {
                1 => pose(self, 0, false),
                2 => pose(self, 1, false),
                _ => {}
            }
            if f.e4e1 == 4 && f.e4e4 != 2 {
                if f.e336 != 0 {
                    pose(self, usize::from(f.e4e4), true);
                } else if f.e4e0 == 2 && f.e4e2 != 0 {
                    self.e2fc = 0;
                }
            }
        }
        if f.e452 == 0 && self.timer != 0 {
            self.timer -= 1;
        }
        (self.was_e308, self.was_e4e1) = (f.e308, f.e4e1);
    }

    /// 0x2D3308 on the records `rec` the stage task set: false when it leaves the lights as they are.
    fn turns(&mut self, f: &Fight, rec: &mut [Record; 3]) -> bool {
        if f.e4df == 0 || self.e2fc != 1 {
            return false;
        }
        let mut kind = 0;
        if f.ef60 != 0 {
            self.timer = 0;
        }
        if f.e308 != 0 {
            (kind, self.timer) = (1, 0xB4);
        }
        if f.e4e1 == 4 && f.e4e4 != 2 && f.e336 != 0 {
            if self.state == 0 {
                self.timer = 0x3C;
            }
            kind = 2;
            if f.e2e2 == 5 {
                self.fd38 = u32::from(self.e2fc);
            }
        }
        if f.e2e2 == 5 {
            if f.e4df == 4 {
                (kind, self.fd38) = (3, 0);
            } else if self.fd38 != 0 {
                kind = 3;
            }
        }
        if kind == 0 {
            self.state = 0;
            if self.timer == 0 {
                return false;
            }
        } else {
            if self.state != kind {
                self.state = 0;
            }
            if self.state == 0 {
                // light 1 kept for the camera's light: its colour over its largest channel (at least 1), from above
                let (r0, r1) = (rec[0], rec[1]);
                let m = r1.colour.iter().fold(1.0f32, |m, &c| if c < m { m } else { c });
                self.saved = Record { ambient: r0.ambient, colour: r1.colour.map(|c| c * (1.0 / m)), pitch: 0xF800, ..r1 };
                self.state = kind;
            }
        }
        let yaw = (f.cam.e46c.wrapping_sub(0x1000) & 0xFFFF) as u32;
        let d = rec[1].yaw.wrapping_sub(yaw) & 0xFFFF;
        // (how far light 1 is from the camera's way, 0..1)
        let away = (if 0x7FFF < d { 0x10000 - d } else { d }) as f32 * (1.0 / 32768.0);
        rec[0] = Record { yaw, ..self.saved };
        let t = f32::from(self.timer);
        let (c0, c1) = if kind == 0 && self.timer < 150 {
            let k = t / 150.0;
            (k, 1.0 - (1.0 - away) * k)
        } else if self.timer < 61 {
            let k = 1.0 - t / 60.0;
            (k, 1.0 - (1.0 - away) * k)
        } else {
            (1.0, away)
        };
        rec[0].colour = self.saved.colour.map(|c| c * c0);
        rec[1].colour = rec[1].colour.map(|c| c * c1);
        true
    }
}

/// The stage task's records for the frame of `f`: its stage's 3 lights, stage 9's light 0 by its clock.
pub fn records(t: &Tables, f: &Fight) -> [Record; 3] {
    let mut rec = t.stages.get(usize::from(f.e2e0)).copied().unwrap_or_default();
    // (stage 9's task 0x325578: its light 0 by the clock, 0x32A4F8; not in a demo [64EF60])
    if f.e2e0 == 9 && f.ef60 == 0 {
        dawn(&mut rec[0], f.x30e8);
    }
    // (stage 38's / 44's task 0x360790, also while [64E452] holds it)
    if matches!(f.e2e0, 38 | 44) {
        flash(&mut rec[0], t, f);
    }
    rec
}

/// 0x361910: light 0 the flash of a bolt (crate::dead_or_alive::doa2::camera::Storm's flash): on while it is lit, from the bolt's yaw, its
/// colour (min(3 c, 1.5), min(c, 0.5), 0) of the curve's c by its frames, times the flicker x [64D4F0] 0.3 + [64D4F4] 0.7.
fn flash(r: &mut Record, t: &Tables, f: &Fight) {
    let (on, frames, yaw, _) = f.s38.flash;
    let c = usize::try_from(frames).ok().and_then(|i| t.flash.get(i)).copied().unwrap_or(0.0);
    let k = f.s38.flicker * f32::from_bits(0x3E99_999A) + f32::from_bits(0x3F33_3333);
    *r = Record { kind: u16::from(on != 0), colour: [(c * 3.0).min(1.5) * k, c.min(0.5) * k, 0.0], pitch: 0, yaw, point: [0.0; 3], ..*r };
}

/// The lights the stage is drawn with on the frame of `f`: the light table as the stage task sets it, before 0x2D3308
/// turns lights 0 and 1 for the fighters (`Director::frame`).
pub fn stage(t: &Tables, f: &Fight) -> Lights {
    let mut out = Lights::default();
    for (i, r) in records(t, f).iter().enumerate() {
        set(&mut out, i, r);
    }
    out
}

/// 0x32A4F8: stage 9's light 0 by its clock `t` ([6530E8]): off until 0x21B, then red ([64C114] 0.6) climbing (pitch
/// t * 0x400 + 0x8000), dimmed over 60 frames from 0x5DB, then blue rising over 240 from 0x617 (pitch t * 0x200 - 0x1000).
fn dawn(r: &mut Record, t: i32) {
    if t < 0x21B {
        r.kind = 0;
        return;
    }
    r.kind = 1;
    r.yaw = 0;
    if t < 0x617 {
        r.pitch = (t << 10).wrapping_add(0x8000) as u32;
        // [64C118] 0.6
        r.colour = [if t < 0x5DB { 0.6 } else { (0x617 - t) as f32 * 0.6 / 60.0 }, 0.0, 0.0];
    } else {
        r.pitch = (t << 9).wrapping_sub(0x1000) as u32;
        let x = (t.min(0x707) - 0x617) as f32;
        r.colour = [0.0, x * 0.5 / 240.0, x * 1.5 / 240.0];
    }
}

/// 0x2D3050: light `i` from its record: the ambient (light 0's), the colour, the way from the pitch and yaw.
fn set(out: &mut Lights, i: usize, r: &Record) {
    if i == 0 {
        out.ambient = r.ambient;
    }
    let (p, y) = (r.pitch as i32, r.yaw.wrapping_sub(0x8000) as i32);
    let way = [sin16(y) * cos16(p), -sin16(p), cos16(y) * cos16(p)];
    out.lights[i] = (way, if r.kind == 0 { [0.0; 3] } else { r.colour });
}
