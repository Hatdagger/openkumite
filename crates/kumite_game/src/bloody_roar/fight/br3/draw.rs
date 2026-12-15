//! What the PS2 game's ported drawing code draws in a frame (engine addition): its 2D primitives as the engine's own
//! draw list (no GS packets: the port computes what the game's draw routines put in them and keeps that).
//!
//! State: per frame (`Machine::draws`, cleared at the frame's start)
//!
//! Coordinates are the GS's primitive coordinates in pixels (the game's screen offset included, before the display's
//! offset is taken off: `present` maps them to the window), UVs in texels; a colour channel of 0x80 is 1.0 (the GS's
//! modulation). `halved`: the y coordinates were halved for a field (the game's field rendering).

/// A texture: a set's texture table and the image's index in it (`texsets`; the engine decodes the image from the
/// set's file, `Machine::ti_copies`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TexRef {
    pub table: u32,
    pub image: u32,
}

#[derive(Clone, Debug)]
pub struct Draw2d {
    /// corners: top left, top right, bottom left, bottom right (a strip's order)
    pub xy: [[f32; 2]; 4],
    pub uv: [[f32; 2]; 4],
    pub tex: Option<TexRef>,
    pub rgba: [u8; 4],
    /// the corners' own colours (a Gouraud primitive, the GS's IIP: in `xy`'s order), else `rgba` for all
    pub shade: Option<[[u8; 4]; 4]>,
    /// the texture's alpha used (TCC)
    pub tex_alpha: bool,
    /// depth (the GS's Z)
    pub z: u32,
    /// the game's primitive and alpha state: PRIM bits (0x40 = blended) and the ALPHA register
    pub prim: u32,
    pub alpha: u64,
    pub halved: bool,
}

/// A model the frame drew (`scene3d`): the game's model (its TTM in the RAM) and its set, the matrices it was drawn
/// with (one per part, or per bone then skin entry), the camera's view × projection, one part only when `part`, the
/// draw state the game set (op 10.09).
/// The lit colour's scale over the lights' sum (`Draw3d::light_at`): the VU1 code multiplies the primitive's colour
/// (GS byte units) by the sum as it is, then clamps at 255 (`LIGHT_MAX`).
pub const LIGHT_SCALE: f32 = 1.0;
/// The lit colour's clamp (the VU1 code's MINI with 255.0), in GS byte units.
pub const LIGHT_MAX: f32 = 255.0;

#[derive(Clone, Debug)]
pub struct Draw3d {
    pub model: u32,
    pub set: u32,
    pub matrices: Vec<[[f32; 4]; 4]>,
    pub view_projection: [[f32; 4]; 4],
    pub part: Option<u32>,
    pub prim: u32,
    /// the model's parts hidden this frame (their flags 2 / 4)
    pub hidden: Vec<bool>,
    /// the GS's blend equation when the model was sent (its ALPHA register; the models' PRIM has ABE on when
    /// `prim`'s top byte bit 0 is set, 10.09)
    pub alpha: u64,
    /// the lights the game's VU1 code lights the boned models with (its header packet's, 0x101150): the three
    /// directions towards the lights (the normal light matrix 0x1f4760 read back: -direction, normalised), then the
    /// three lights' colours and the ambient (the light colour matrix 0x1f47a0's rows, 1.0 = byte 255)
    pub lights: [[f32; 4]; 7],
}

impl Draw3d {
    /// A lit vertex's colour factor for the normal `n` turned by its bone's 3x3 (not renormalised, as the VU1 code:
    /// 0x2a3 / 0x281): the lights' intensities (max(0, towards . n)) times their colours plus the ambient, per
    /// channel. The colour sent is min(colour x factor, 255) (`LIGHT_MAX`).
    pub fn light_at(&self, n: [f32; 3]) -> [f32; 3] {
        let l = &self.lights;
        let mut c = [l[6][0], l[6][1], l[6][2]];
        for k in 0..3 {
            let i = (l[k][0] * n[0] + l[k][1] * n[1] + l[k][2] * n[2]).max(0.0);
            for (ch, v) in c.iter_mut().enumerate() {
                *v += i * l[3 + k][ch];
            }
        }
        c.map(|v| v * LIGHT_SCALE)
    }
    /// How the model goes over what is behind it: the GS's blend (A - B) x C + D (ALPHA's A, B, D: 0 Cs, 1 Cd, 2 zero;
    /// C: 0 As, 1 Ad, 2 FIX) in the forms the game uses, when blending is on (`GsBlend`).
    pub fn gs_blend(&self) -> GsBlend {
        gs_blend(self.prim >> 24 & 1 != 0, self.alpha)
    }

    /// Additive (`GsBlend::Add`, by As or FIX).
    pub fn additive(&self) -> bool {
        matches!(self.gs_blend(), GsBlend::Add(_))
    }

    /// The fixed alpha the model is blended with (the ALPHA form (Cs - Cd) x FIX + Cd: the fighters' shadows), 0x80 =
    /// 1.0; None for another form.
    pub fn fixed_alpha(&self) -> Option<u8> {
        match self.gs_blend() {
            GsBlend::Alpha(f) => f,
            _ => None,
        }
    }
}

/// The GS blends a model is drawn with; each with FIX (0x80 = 1.0) when the form's C is FIX, else None (the texel's
/// alpha As).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GsBlend {
    /// blending off, or (Cs - Cd) x As + Cd (the bodies' form: their texels opaque): drawn with the alpha tested
    Opaque,
    /// (Cs - Cd) x FIX + Cd
    Alpha(Option<u8>),
    /// Cs x C + Cd
    Add(Option<u8>),
    /// (0 - Cs) x C + Cd: the colour taken away (the effects' dark parts)
    Sub(Option<u8>),
}

/// `Draw3d::gs_blend` for the PRIM's ABE `abe` and the ALPHA register `alpha`.
pub fn gs_blend(abe: bool, alpha: u64) -> GsBlend {
    let (a, b, c, d) = (alpha & 3, (alpha >> 2) & 3, (alpha >> 4) & 3, (alpha >> 6) & 3);
    let fix = (c == 2).then_some((alpha >> 32) as u8);
    if !abe || d != 1 {
        return GsBlend::Opaque;
    }
    match (a, b) {
        (0, 1) if fix.is_some() => GsBlend::Alpha(fix),
        (0, 2) => GsBlend::Add(fix),
        (2, 0) => GsBlend::Sub(fix),
        _ => GsBlend::Opaque,
    }
}

#[cfg(test)]
mod blend_tests {
    use super::{gs_blend, GsBlend};

    #[test]
    fn the_games_alpha_forms() {
        // blending off: drawn as it is
        assert_eq!(gs_blend(false, 0x68 | 0x30 << 32), GsBlend::Opaque);
        // (Cs - Cd) x As + Cd: the bodies' form
        assert_eq!(gs_blend(true, 0x44), GsBlend::Opaque);
        // (Cs - Cd) x FIX + Cd: the shadows
        assert_eq!(gs_blend(true, 0x64 | 0x3c << 32), GsBlend::Alpha(Some(0x3c)));
        // Cs x As + Cd and Cs x FIX + Cd: the glows (a super's sphere fades in by FIX)
        assert_eq!(gs_blend(true, 0x48), GsBlend::Add(None));
        assert_eq!(gs_blend(true, 0x68 | 0x18 << 32), GsBlend::Add(Some(0x18)));
        // (0 - Cs) x FIX + Cd: the dark parts taken away
        assert_eq!(gs_blend(true, 0x62 | 0x78 << 32), GsBlend::Sub(Some(0x78)));
    }
}
