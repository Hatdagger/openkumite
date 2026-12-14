//! The PS2 SPU2's reverb (engine addition): a core's effect unit as the hardware runs it, for the PS2 game's sound
//! driver (`br3`). Off unless that driver turns it on, so the other games' output is untouched.
//!
//! State: presentation (the mixer's)
//!
//! Each SPU2 core has the PS1 SPU's reverb (psx-spx, "SPU Reverb Formula"): the voices whose VMIXEL / VMIXER bits
//! are on are summed (clamped to 16 bits), scaled by IN_COEF (vLIN / vRIN), and run through two same-side and two
//! cross-side IIR "wall" reflections, four comb taps and two all-pass filters kept in a ring buffer of the sound
//! RAM (the effect area, ESA..EEA); the result is scaled by the core's effect depth EVOL (EVOLL / EVOLR) and added
//! to the core's dry output. The SPU2 runs it at half its 48 kHz rate, the left and the right channel on alternate
//! samples, with a 39-tap half-band FIR down-sampling its input and up-sampling its output.
//!
//! Sources. The formula, its 16-bit arithmetic (products / 0x8000, memory writes saturated, addresses relative to
//! the buffer's position and wrapped in the area) and the 39 resampling taps: psx-spx, "SPU Reverb Formula" and
//! "Reverb Buffer Resampling" (psx-spx.consoledev.net, soundprocessingunitspu). The SPU2's scheduling, as the
//! open-source PS2 emulators model it: one channel per 48 kHz sample (left on even samples, right on odd), the
//! buffer position advanced every second sample, the down-sampler over the 39 inputs before the current one,
//! the up-sampler fed the computed channel and a 0 for the other with the taps doubled (clamped to 16 bits), the
//! wet input and the output clamped to 16 bits. The presets (`PRESETS`, the registers dAPF1 .. vRIN in
//! the PS1 SPU's register order) and the effect area sizes (`SIZES`) are libsd's `sceSdSetEffectAttr` tables:
//! ps2sdk `iop/sound/libsd/src/effect.c` (`EffectParams`, `EffectSizes`), checked word for word against the game's
//! own LIBSD.IRX (MODULES, its table at file offset 0x3fe4, 0x44 bytes per mode). The echo and delay modes take
//! the delay and the feedback as libsd's `sceSdSetEffectAttr` sets them (ps2sdk, the same file).
//!
//! The engine's mixer may run at another rate than the SPU2's 48 kHz: the reverb is stepped on its own 48 kHz
//! clock, its input and output held between steps (at 48 kHz, one step per output frame).

/// The modes' registers (libsd's `EffectParams`, as u16: low half first): dAPF1, dAPF2, vIIR, vCOMB1..4, vWALL,
/// vAPF1, vAPF2, mLSAME, mRSAME, mLCOMB1, mRCOMB1, mLCOMB2, mRCOMB2, dLSAME, dRSAME, mLDIFF, mRDIFF, mLCOMB3,
/// mRCOMB3, mLCOMB4, mRCOMB4, dLDIFF, dRDIFF, mLAPF1, mRAPF1, mLAPF2, mRAPF2, vLIN, vRIN. Modes: 0 off, 1 room,
/// 2 studio A, 3 studio B, 4 studio C, 5 hall, 6 space, 7 echo, 8 delay, 9 pipe.
const PRESETS: [[u32; 16]; 10] = [
    [0, 0, 0, 0, 0, 0x0001_0001, 0, 0, 0, 0x0001_0001, 0, 0, 0, 0, 0, 0],
    [
        0x005B_007D,
        0x54B8_6D80,
        0x0000_BED0,
        0xBA80_0000,
        0x5300_5800,
        0x0333_04D6,
        0x0227_03F0,
        0x01EF_0374,
        0x01B7_0336,
        0x01B6_0335,
        0x01B5_0334,
        0x01B5_0334,
        0x01B5_0334,
        0x0136_01B4,
        0x005C_00B8,
        0x8000_8000,
    ],
    [
        0x0025_0033,
        0x4FA8_70F0,
        0x4410_BCE0,
        0x9C00_C0F0,
        0x4EC0_5280,
        0x031B_03E4,
        0x02AF_03A4,
        0x0266_0372,
        0x025D_031C,
        0x018E_025C,
        0x0135_022F,
        0x00B7_01D2,
        0x00B5_018F,
        0x0080_00B4,
        0x0026_004C,
        0x8000_8000,
    ],
    [
        0x007F_00B1,
        0x4FA8_70F0,
        0x4510_BCE0,
        0xB4C0_BEF0,
        0x4EC0_5280,
        0x076B_0904,
        0x065F_0824,
        0x0616_07A2,
        0x05ED_076C,
        0x042E_05EC,
        0x0305_050F,
        0x02B7_0462,
        0x0265_042F,
        0x01B2_0264,
        0x0080_0100,
        0x8000_8000,
    ],
    [
        0x00A9_00E3,
        0x4FA8_6F60,
        0x4510_BCE0,
        0xA680_BEF0,
        0x52C0_5680,
        0x0B58_0DFB,
        0x0A3C_0D09,
        0x0973_0BD9,
        0x08DA_0B59,
        0x05E9_08D9,
        0x04B0_07EC,
        0x03D2_06EF,
        0x031D_05EA,
        0x0238_031C,
        0x00AA_0154,
        0x8000_8000,
    ],
    [
        0x0139_01A5,
        0x5000_6000,
        0xB800_4C00,
        0xC000_BC00,
        0x5C00_6000,
        0x11BB_15BA,
        0x10BD_14C2,
        0x0DC1_11BC,
        0x0DC3_11C0,
        0x09C1_0DC0,
        0x07C1_0BC4,
        0x06CD_0A00,
        0x05C1_09C2,
        0x041A_05C0,
        0x013A_0274,
        0x8000_8000,
    ],
    [
        0x0231_033D,
        0x5000_7E00,
        0xB000_B400,
        0xB000_4C00,
        0x5400_6000,
        0x1A31_1ED6,
        0x183B_1D14,
        0x16B2_1BC2,
        0x15EF_1A32,
        0x1055_15EE,
        0x0F2D_1334,
        0x0C5D_11F6,
        0x0AE1_1056,
        0x07A2_0AE0,
        0x0232_0464,
        0x8000_8000,
    ],
    [
        0x0003_0003,
        0x7FFF_7FFF,
        0x0000_0000,
        0x8100_0000,
        0x0000_0000,
        0x0FFD_1FFD,
        0x0009_1009,
        0x0000_0000,
        0x0009_1009,
        0x1FFF_1FFF,
        0x1FFE_1FFE,
        0x1FFE_1FFE,
        0x1FFE_1FFE,
        0x1004_1008,
        0x0004_0008,
        0x8000_8000,
    ],
    [
        0x0003_0003,
        0x7FFF_7FFF,
        0x0000_0000,
        0x0000_0000,
        0x0000_0000,
        0x0FFD_1FFD,
        0x0009_1009,
        0x0000_0000,
        0x0009_1009,
        0x1FFF_1FFF,
        0x1FFE_1FFE,
        0x1FFE_1FFE,
        0x1FFE_1FFE,
        0x1004_1008,
        0x0004_0008,
        0x8000_8000,
    ],
    [
        0x0013_0017,
        0x4FA8_70F0,
        0x4510_BCE0,
        0x8500_BEF0,
        0x54C0_5F80,
        0x02AF_0371,
        0x01DF_02E5,
        0x01D7_02B0,
        0x026A_0358,
        0x011E_01D6,
        0x00B1_012D,
        0x0059_011F,
        0x00E3_01A0,
        0x0040_0058,
        0x0014_0028,
        0x8000_8000,
    ],
];

/// The modes' effect area sizes (libsd's `EffectSizes`): the area is size << 4 bytes, size x 8 sound RAM words.
const SIZES: [u32; 10] = [0x1, 0x26C, 0x1F4, 0x484, 0x6FE, 0xADE, 0xF6C, 0x1804, 0x1804, 0x3C0];

/// The resampling filters' taps (psx-spx, "Reverb Buffer Resampling": -0001h, 0000h, 0002h, .. 2806h, 4000h, ..).
const TAPS: usize = 39;
const DOWN: [i32; TAPS] = [
    -1, 0, 2, 0, -10, 0, 35, 0, -103, 0, 266, 0, -616, 0, 1332, 0, -2960, 0, 10246, 16384, 10246, 0, -2960, 0, 1332, 0, -616, 0, 266, 0, -103, 0, 35, 0, -10,
    0, 2, 0, -1,
];

/// The SPU2's rate, the reverb's clock (two of its steps per stereo sample of the reverb).
const SPU_HZ: f64 = 48000.0;

fn clamp16(x: i32) -> i32 {
    x.clamp(-0x8000, 0x7fff)
}

/// A register product (>> 15; in 64 bits: a sum of three samples times a volume does not fit 32).
fn mul(a: i32, b: i32) -> i32 {
    ((a as i64 * b as i64) >> 15) as i32
}

/// A mode's 32 register halfwords (`EffectParams` is u32 words, the low half first).
fn data(mode: usize) -> [u16; 32] {
    let mut d = [0u16; 32];
    for (i, w) in PRESETS[mode].iter().enumerate() {
        d[2 * i] = *w as u16;
        d[2 * i + 1] = (*w >> 16) as u16;
    }
    d
}

/// The reverb's registers (the addresses in sound RAM words from the ring's position).
#[derive(Clone, Copy, Default)]
struct Regs {
    apf1_size: i32,
    apf2_size: i32,
    iir_vol: i32,
    comb_vol: [i32; 4],
    wall_vol: i32,
    apf1_vol: i32,
    apf2_vol: i32,
    /// [left, right]
    same_dst: [i32; 2],
    comb_src: [[i32; 2]; 4],
    same_src: [i32; 2],
    diff_dst: [i32; 2],
    diff_src: [i32; 2],
    apf1_dst: [i32; 2],
    apf2_dst: [i32; 2],
    in_coef: [i32; 2],
}

impl Regs {
    /// libsd's `SetEffectData`: the 32 halfwords into the registers (an address register takes its value x 4,
    /// `SetEffectRegister`'s `val << 2` in the SPU2's word addresses).
    fn from(d: &[u16; 32]) -> Self {
        let a = |i: usize| d[i] as i32 * 4;
        let v = |i: usize| d[i] as i16 as i32;
        Self {
            apf1_size: a(0),
            apf2_size: a(1),
            iir_vol: v(2),
            comb_vol: [v(3), v(4), v(5), v(6)],
            wall_vol: v(7),
            apf1_vol: v(8),
            apf2_vol: v(9),
            same_dst: [a(10), a(11)],
            comb_src: [[a(12), a(13)], [a(14), a(15)], [a(20), a(21)], [a(22), a(23)]],
            same_src: [a(16), a(17)],
            diff_dst: [a(18), a(19)],
            // dLDIFF, dRDIFF
            diff_src: [a(24), a(25)],
            apf1_dst: [a(26), a(27)],
            apf2_dst: [a(28), a(29)],
            in_coef: [v(30), v(31)],
        }
    }
}

/// A core's effect unit.
pub(super) struct Reverb {
    /// the core's effect enable (CORE_ATTR's bit 7): the unit runs and adds its output
    pub(super) on: bool,
    /// EVOLL / EVOLR
    evol: [i32; 2],
    regs: Regs,
    /// the effect area (sound RAM words)
    buf: Vec<i16>,
    /// the SPU2's sample counter (the ring's position is half of it; its parity the channel processed)
    cycles: u32,
    down: [[i32; 64]; 2],
    up: [[i32; 64]; 2],
    pos: usize,
    /// the 48 kHz clock against the mixer's rate, the input and output held between its steps
    clock: f64,
    held: [i32; 2],
    /// engine sample units per SPU2 16-bit unit (the mixer's voices are scaled by the output's master volume)
    pub(super) scale: f32,
}

impl Default for Reverb {
    fn default() -> Self {
        Self {
            on: false,
            evol: [0; 2],
            regs: Regs::default(),
            buf: vec![0; 8],
            cycles: 0,
            down: [[0; 64]; 2],
            up: [[0; 64]; 2],
            pos: 0,
            clock: 0.0,
            held: [0; 2],
            scale: 1.0 / 16384.0,
        }
    }
}

impl Reverb {
    /// `sceSdSetEffectAttr(core, mode, delay, feedback)` then `sceSdClearEffectWorkArea`: the mode's preset (the echo
    /// and delay modes with their delay and feedback, 0..0x7f) and its effect area, cleared. A mode above 9 is
    /// refused (nothing changes), as libsd does.
    pub(super) fn set_mode(&mut self, mode: u32, delay: u32, feedback: u32) {
        if mode as usize >= PRESETS.len() {
            return;
        }
        let mut d = data(mode as usize);
        if mode == 7 || mode == 8 {
            // ps2sdk effect.c: delay = (delay + 1) << 5, feedback = ((feedback << 7) + feedback) << 1
            let delay = ((delay + 1) << 5) as u16;
            let feedback = (((feedback << 7) + feedback) << 1) as u16;
            d[7] = feedback;
            d[10] = (delay << 1).wrapping_sub(d[0]);
            d[11] = delay.wrapping_sub(d[1]);
            d[16] = d[17].wrapping_add(delay);
            d[12] = d[13].wrapping_add(delay);
            d[27] = d[29].wrapping_add(delay);
            d[26] = d[28].wrapping_add(delay);
        }
        self.regs = Regs::from(&d);
        self.buf = vec![0; SIZES[mode as usize] as usize * 8];
        self.down = [[0; 64]; 2];
        self.up = [[0; 64]; 2];
        self.held = [0; 2];
    }

    /// The core's effect enabled (with EVOLL / EVOLR) or disabled.
    pub(super) fn enable(&mut self, on: bool, evol: [i16; 2]) {
        self.on = on;
        self.evol = [evol[0] as i32, evol[1] as i32];
    }

    /// The effect area's word at `offset` from the ring's position, wrapped in the area.
    fn at(&self, offset: i32) -> usize {
        ((self.cycles >> 1) as i64 + offset as i64).rem_euclid(self.buf.len() as i64) as usize
    }

    /// One SPU2 sample (psx-spx's formula for one channel): the wet input (16-bit units) in, the effect's output (before EVOL) out.
    fn step(&mut self, input: [i32; 2]) -> [i32; 2] {
        let pos = self.pos;
        self.down[0][pos] = clamp16(input[0]);
        self.down[1][pos] = clamp16(input[1]);
        let r = (self.cycles & 1) as usize;
        let g = self.regs;
        let same_src = self.at(g.same_src[r]);
        let same_dst = self.at(g.same_dst[r]);
        let same_prv = self.at(g.same_dst[r] - 1);
        // the cross reflections: the left one from the right source and the other way
        let diff_src = self.at(g.diff_src[1 - r]);
        let diff_dst = self.at(g.diff_dst[r]);
        let diff_prv = self.at(g.diff_dst[r] - 1);
        let comb = [self.at(g.comb_src[0][r]), self.at(g.comb_src[1][r]), self.at(g.comb_src[2][r]), self.at(g.comb_src[3][r])];
        let apf1_src = self.at(g.apf1_dst[r] - g.apf1_size);
        let apf1_dst = self.at(g.apf1_dst[r]);
        let apf2_src = self.at(g.apf2_dst[r] - g.apf2_size);
        let apf2_dst = self.at(g.apf2_dst[r]);
        // the down-sampling filter over the 39 samples before this one
        let start = pos.wrapping_sub(TAPS) & 63;
        let mut acc = 0;
        for (i, c) in DOWN.iter().enumerate() {
            acc += self.down[r][(start + i) & 63] * c;
        }
        let m = |a: usize| self.buf[a] as i32;
        let input = mul(g.in_coef[r], clamp16(acc >> 15));
        let same = mul(g.iir_vol, input + mul(g.wall_vol, m(same_src)) - m(same_prv)) + m(same_prv);
        let diff = mul(g.iir_vol, input + mul(g.wall_vol, m(diff_src)) - m(diff_prv)) + m(diff_prv);
        let mut out = 0;
        for k in 0..4 {
            out += mul(g.comb_vol[k], m(comb[k]));
        }
        let apf1 = out - mul(g.apf1_vol, m(apf1_src));
        out = m(apf1_src) + mul(g.apf1_vol, apf1);
        let apf2 = out - mul(g.apf2_vol, m(apf2_src));
        out = m(apf2_src) + mul(g.apf2_vol, apf2);
        self.buf[same_dst] = clamp16(same) as i16;
        self.buf[diff_dst] = clamp16(diff) as i16;
        self.buf[apf1_dst] = clamp16(apf1) as i16;
        self.buf[apf2_dst] = clamp16(apf2) as i16;
        // the other channel's output this sample is 0: the up-sampler (twice the taps) fills it in
        self.up[r][pos] = clamp16(out);
        self.up[1 - r][pos] = 0;
        self.pos = (pos + 1) & 63;
        self.cycles = self.cycles.wrapping_add(1);
        let start = self.pos.wrapping_sub(TAPS) & 63;
        let (mut l, mut rr) = (0, 0);
        for (i, c) in DOWN.iter().enumerate() {
            let c = (c * 2).min(0x7fff);
            l += self.up[0][(start + i) & 63] * c;
            rr += self.up[1][(start + i) & 63] * c;
        }
        [clamp16(l >> 15), clamp16(rr >> 15)]
    }

    /// The wet voices' sum `wet` (interleaved stereo frames, the mixer's units) through the unit, its output (x
    /// EVOL) added to `out` (`channels` per frame) at the mixer's `rate`.
    pub(super) fn render(&mut self, wet: &[f32], out: &mut [f32], channels: usize, rate: f64) {
        let inv = 1.0 / self.scale;
        for (w, frame) in wet.chunks(2).zip(out.chunks_mut(channels)) {
            self.clock += SPU_HZ / rate;
            while self.clock >= 1.0 {
                self.clock -= 1.0;
                let input = [(w[0] * inv).round() as i32, (w[1] * inv).round() as i32];
                let o = self.step([clamp16(input[0]), clamp16(input[1])]);
                self.held = [(o[0] * self.evol[0]) >> 15, (o[1] * self.evol[1]) >> 15];
            }
            frame[0] += self.held[0] as f32 * self.scale;
            if channels > 1 {
                frame[1] += self.held[1] as f32 * self.scale;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_as_the_ps1_tables() {
        // psx-spx's "Reverb Room" preset: dAPF1 007D, dAPF2 005B, vIIR 6D80, vCOMB1 54B8, vWALL BA80, mLSAME 04D6
        let mut r = Reverb::default();
        r.set_mode(1, 0, 0);
        assert_eq!((r.regs.apf1_size, r.regs.apf2_size), (0x7d * 4, 0x5b * 4));
        assert_eq!((r.regs.iir_vol, r.regs.comb_vol[0], r.regs.wall_vol), (0x6d80, 0x54b8, 0xba80u16 as i16 as i32));
        assert_eq!(r.regs.same_dst, [0x4d6 * 4, 0x333 * 4]);
        assert_eq!(r.regs.in_coef, [-0x8000, -0x8000]);
        assert_eq!(r.buf.len(), 0x26c * 8);
        // the echo's preset is libsd's echo with delay 0x7f, feedback 0x80
        let mut e = Reverb::default();
        e.set_mode(7, 0x7f, 0x80);
        let p = Regs::from(&data(7));
        assert_eq!((e.regs.wall_vol, e.regs.same_dst, e.regs.same_src, e.regs.comb_src[0]), (p.wall_vol, p.same_dst, p.same_src, p.comb_src[0]));
        assert_eq!((e.regs.apf1_dst, e.regs.apf2_dst), (p.apf1_dst, p.apf2_dst));
        // an unknown mode leaves the preset
        e.set_mode(12, 0, 0);
        assert_eq!(e.buf.len(), 0x1804 * 8);
    }

    #[test]
    fn a_burst_leaves_a_tail() {
        let mut r = Reverb::default();
        r.set_mode(4, 0, 0);
        r.enable(true, [0x3264, 0x3264]);
        r.scale = 1.0 / 16384.0;
        let n = 48000;
        let mut wet = vec![0.0f32; 2 * n];
        // a 10 ms burst (a 1 kHz square at half the full scale)
        for i in 0..480 {
            let s = if (i / 24) % 2 == 0 { 0.5 } else { -0.5 };
            wet[2 * i] = s;
            wet[2 * i + 1] = s;
        }
        let mut out = vec![0.0f32; 2 * n];
        r.render(&wet, &mut out, 2, 48000.0);
        // nothing before the first reflection; the reflections build up for a tenth of a second or two, then the
        // tail decays steadily, by about 30 dB over the second
        let energy = |a: usize, b: usize| out[2 * a..2 * b].iter().map(|s| s * s).sum::<f32>();
        assert!(energy(0, 40) == 0.0);
        let e: Vec<f32> = (0..10).map(|k| energy(4800 * k, 4800 * (k + 1))).collect();
        assert!(e[0] > 0.0 && e[1] > e[0]);
        assert!(e[2..].windows(2).all(|w| w[1] < w[0]), "{e:?}");
        assert!(e[9] < e[1] * 2e-2, "{e:?}");
        // at another mixer rate the unit keeps its 48 kHz clock: about the same tail, the input and output held
        let mut r2 = Reverb::default();
        r2.set_mode(4, 0, 0);
        r2.enable(true, [0x3264, 0x3264]);
        r2.scale = 1.0 / 16384.0;
        let m = 44100;
        let mut wet = vec![0.0f32; 2 * m];
        wet[..2 * 441].fill(0.5);
        let mut out2 = vec![0.0f32; 2 * m];
        r2.render(&wet, &mut out2, 2, 44100.0);
        let e2 = |a: usize, b: usize| out2[2 * a..2 * b].iter().map(|s| s * s).sum::<f32>();
        assert!(e2(4410, 8820) > 0.0 && e2(39690, 44100) < e2(4410, 8820) * 2e-2);
        assert!((r2.cycles as i64 - 48000).abs() <= 1);
    }
}
