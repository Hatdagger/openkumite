//! The ported program's functions by their address (engine addition): what the game's function pointers
//! (tasks' updates, callbacks) reach. Generated from the functions' signatures (`prog`).
//!
//! State: none

use super::super::Machine;

impl Machine {
    /// The function at `addr` called with the argument registers `a` (a0..a3, t0..t3) and `f` (f12..f19): its
    /// result (v0, or f0's bits), None when the address is no ported function.
    pub(crate) fn prog_call(&mut self, addr: u32, a: [u32; 8], f: [f32; 8]) -> Option<u32> {
        let _ = (&a, &f);
        Some(match addr {
            0x100900 => {
                self.f_100900(a[0], a[1]);
                0
            }
            0x100ba4 => {
                self.f_100ba4(a[0]);
                0
            }
            0x100d70 => self.f_100d70(),
            0x100d78 => self.f_100d78(a[0]),
            0x100e10 => self.f_100e10(a[0]),
            0x101058 => {
                self.f_101058(a[0], a[1], a[2]);
                0
            }
            0x101150 => self.f_101150(a[0], a[1], a[2]),
            0x1011e8 => {
                self.f_1011e8(a[0], a[1]);
                0
            }
            0x10127c => self.f_10127c(a[0], a[1], a[2]),
            0x10136c => self.f_10136c(a[0], a[1], a[2]),
            0x101664 => self.f_101664(a[0], a[1], a[2]),
            0x1018d8 => self.f_1018d8(a[0], a[1], a[2]),
            0x101b78 => self.f_101b78(a[0], a[1], a[2]),
            0x101d20 => self.f_101d20(a[0], a[1], a[2]),
            0x101ec8 => self.f_101ec8(a[0], a[1], a[2]),
            0x102220 => self.f_102220(a[0], a[1], a[2]),
            0x1024a4 => self.f_1024a4(a[0], a[1], a[2]),
            0x102608 => self.f_102608(a[0], a[1], a[2]),
            0x1028a0 => self.f_1028a0(a[0], a[1], a[2]),
            0x102a44 => self.f_102a44(a[0], a[1], a[2]),
            0x102be4 => self.f_102be4(a[0], a[1], a[2]),
            0x102d1c => self.f_102d1c(a[0], a[1], a[2]),
            0x102eb4 => self.f_102eb4(a[0], a[1], a[2]),
            0x10304c => self.f_10304c(a[0], a[1], a[2]),
            0x1031e4 => self.f_1031e4(a[0], a[1], a[2]),
            0x10337c => self.f_10337c(a[0], a[1], a[2]),
            0x1034ac => self.f_1034ac(a[0], a[1], a[2]),
            0x1035dc => {
                self.f_1035dc(a[0], a[1], a[2]);
                0
            }
            0x1038c4 => {
                self.f_1038c4(a[0], a[1], a[2], a[3], a[4]);
                0
            }
            0x103978 => self.f_103978(a[0], a[1]),
            0x103bc4 => self.f_103bc4(a[0], a[1]),
            0x103ccc => self.f_103ccc(a[0], a[1], a[2]),
            0x103dec => {
                self.f_103dec(a[0]);
                0
            }
            0x103dfc => self.f_103dfc(a[0], a[1], a[2], a[3]),
            0x103ef0 => self.f_103ef0(a[0], a[1], a[2], a[3]),
            0x103fe8 => self.f_103fe8(a[0], a[1], a[2], a[3]),
            0x1040dc => self.f_1040dc(a[0], a[1], a[2], a[3]),
            0x1041c4 => self.f_1041c4(a[0], a[1], a[2], a[3]),
            0x1042ac => self.f_1042ac(a[0], a[1], a[2], a[3]),
            0x1043a8 => self.f_1043a8(a[0], a[1], a[2], a[3]),
            0x1044a0 => self.f_1044a0(a[0], a[1], a[2], a[3]),
            0x104580 => self.f_104580(a[0], a[1], a[2], a[3]),
            0x104674 => self.f_104674(a[0], a[1], a[2], a[3]),
            0x104744 => self.f_104744(a[0], a[1], a[2], a[3]),
            0x10480c => self.f_10480c(a[0], a[1], a[2], a[3]),
            0x1048d0 => self.f_1048d0(a[0], a[1], a[2], a[3]),
            0x1049a4 => self.f_1049a4(a[0], a[1], a[2], a[3]),
            0x104a6c => self.f_104a6c(a[0], a[1], a[2], a[3]),
            0x104b3c => self.f_104b3c(a[0], a[1], a[2], a[3]),
            0x104c04 => self.f_104c04(a[0], a[1], a[2], a[3]),
            0x104cc8 => self.f_104cc8(a[0], a[1], a[2], a[3]),
            0x104d88 => {
                self.f_104d88(a[0], a[1], a[2]);
                0
            }
            0x105014 => {
                self.f_105014(a[0], a[1]);
                0
            }
            0x105028 => {
                self.f_105028(a[0], a[1]);
                0
            }
            0x105054 => {
                self.f_105054(a[0], a[1]);
                0
            }
            0x1050f8 => self.f_1050f8(a[0], a[1]),
            0x105284 => self.f_105284(a[0], a[1]),
            0x105424 => {
                self.f_105424(a[0], a[1]);
                0
            }
            0x1054a8 => {
                self.f_1054a8(a[0], a[1], a[2]);
                0
            }
            0x105638 => {
                self.f_105638(a[0], a[1], a[2], a[3]);
                0
            }
            0x105774 => {
                self.f_105774(a[0], a[1], a[2], a[3]);
                0
            }
            0x105834 => {
                self.f_105834(a[0], a[1], a[2], a[3]);
                0
            }
            0x105900 => {
                self.f_105900(a[0], a[1], a[2]);
                0
            }
            0x1059ac => {
                self.f_1059ac(a[0], a[1], a[2]);
                0
            }
            0x1059f4 => {
                self.f_1059f4(a[0], a[1]);
                0
            }
            0x105a70 => {
                self.f_105a70(a[0], a[1]);
                0
            }
            0x105b8c => {
                self.f_105b8c();
                0
            }
            0x105bf4 => {
                self.f_105bf4(a[0]);
                0
            }
            0x105c54 => self.f_105c54(),
            0x105d38 => self.f_105d38(),
            0x105f58 => {
                self.f_105f58(a[0], a[1]);
                0
            }
            0x1062f0 => self.f_1062f0(),
            0x106340 => self.f_106340(),
            0x106388 => self.f_106388(),
            0x1063d8 => self.f_1063d8(),
            0x106840 => {
                self.f_106840();
                0
            }
            0x106c28 => {
                self.f_106c28();
                0
            }
            0x106ca4 => {
                self.f_106ca4(a[0]);
                0
            }
            0x106dc8 => {
                self.f_106dc8(a[0], a[1], a[2], a[3]);
                0
            }
            0x107008 => self.f_107008(a[0], a[1], a[2], a[3]),
            0x107058 => self.f_107058(a[0], a[1], a[2], a[3]),
            0x1071e4 => self.f_1071e4(a[0], a[1], a[2], a[3]),
            0x107370 => {
                self.f_107370(a[0], f[0], f[1]);
                0
            }
            0x107428 => {
                self.f_107428(a[0], f[0], f[1], f[2]);
                0
            }
            0x10743c => {
                self.f_10743c(a[0], a[1]);
                0
            }
            0x10745c => {
                self.f_10745c(a[0], f[0], f[1], f[2]);
                0
            }
            0x107510 => {
                self.f_107510(a[0], a[1]);
                0
            }
            0x107804 => {
                self.f_107804(a[0]);
                0
            }
            0x10792c => {
                self.f_10792c(a[0]);
                0
            }
            0x107c78 => {
                self.f_107c78(a[0], a[1]);
                0
            }
            0x1083f0 => {
                self.f_1083f0(a[0], a[1]);
                0
            }
            0x108694 => {
                self.f_108694(a[0]);
                0
            }
            0x10875c => {
                self.f_10875c(a[0]);
                0
            }
            0x108924 => {
                self.f_108924(a[0]);
                0
            }
            0x1089a8 => self.f_1089a8(a[0], a[1], a[2], a[3]),
            0x108bdc => self.f_108bdc(a[0], a[1], a[2], a[3]),
            0x108e14 => self.f_108e14(a[0], a[1], a[2], a[3]),
            0x1090e8 => self.f_1090e8(a[0], a[1], a[2], a[3]),
            0x109308 => self.f_109308(a[0], a[1], a[2], a[3]),
            0x109528 => self.f_109528(a[0], a[1], a[2], a[3]),
            0x1096c0 => self.f_1096c0(a[0], a[1], a[2], a[3]),
            0x1098ec => self.f_1098ec(a[0], a[1], a[2], a[3]),
            0x109bb8 => self.f_109bb8(a[0], a[1], a[2], a[3]),
            0x109dd4 => self.f_109dd4(a[0], a[1], a[2], a[3]),
            0x109f44 => self.f_109f44(a[0], a[1], a[2], a[3]),
            0x10a15c => self.f_10a15c(a[0], a[1], a[2], a[3]),
            0x10a2c4 => self.f_10a2c4(a[0], a[1], a[2], a[3]),
            0x10a4dc => self.f_10a4dc(a[0], a[1], a[2], a[3]),
            0x10a654 => {
                self.f_10a654(a[0], a[1], a[2]);
                0
            }
            0x10a9bc => self.f_10a9bc(a[0], a[1], a[2]),
            0x10ac28 => self.f_10ac28(a[0], a[1], a[2]),
            0x10ac48 => {
                self.f_10ac48(a[0]);
                0
            }
            0x10ac58 => self.f_10ac58(a[0], a[1], a[2], a[3]),
            0x10ad58 => self.f_10ad58(a[0], a[1], a[2], a[3]),
            0x10ae58 => self.f_10ae58(a[0], a[1], a[2], a[3]),
            0x10af4c => self.f_10af4c(a[0], a[1], a[2], a[3]),
            0x10b034 => self.f_10b034(a[0], a[1], a[2], a[3]),
            0x10b11c => self.f_10b11c(a[0], a[1], a[2], a[3]),
            0x10b200 => self.f_10b200(a[0], a[1], a[2], a[3]),
            0x10b300 => self.f_10b300(a[0], a[1], a[2], a[3]),
            0x10b3fc => self.f_10b3fc(a[0], a[1], a[2], a[3]),
            0x10b4cc => self.f_10b4cc(a[0], a[1], a[2], a[3]),
            0x10b590 => self.f_10b590(a[0], a[1], a[2], a[3]),
            0x10b664 => self.f_10b664(a[0], a[1], a[2], a[3]),
            0x10b730 => self.f_10b730(a[0], a[1], a[2], a[3]),
            0x10b804 => self.f_10b804(a[0], a[1], a[2], a[3]),
            0x10b8d0 => {
                self.f_10b8d0(a[0], a[1], a[2], a[3]);
                0
            }
            0x10bb34 => self.f_10bb34(a[0], a[1], a[2]),
            0x10bb94 => self.f_10bb94(a[0], a[1], a[2]),
            0x10bbf4 => self.f_10bbf4(a[0], a[1], a[2]),
            0x10bc2c => self.f_10bc2c(a[0], a[1], a[2]),
            0x10bc8c => self.f_10bc8c(a[0], a[1], a[2]),
            0x10bcec => self.f_10bcec(a[0], a[1], a[2]),
            0x10bd28 => self.f_10bd28(a[0], a[1], a[2]),
            0x10bd88 => self.f_10bd88(a[0], a[1], a[2]),
            0x10bdc4 => self.f_10bdc4(a[0], a[1], a[2]),
            0x10be20 => self.f_10be20(a[0], a[1], a[2]),
            0x10be58 => self.f_10be58(a[0], a[1], a[2]),
            0x10beb8 => self.f_10beb8(a[0], a[1], a[2]),
            0x10bef4 => self.f_10bef4(a[0], a[1], a[2]),
            0x10bf54 => self.f_10bf54(a[0], a[1], a[2]),
            0x10bf90 => {
                self.f_10bf90(a[0], a[1], a[2]);
                0
            }
            0x10c1b0 => self.f_10c1b0(a[0], a[1], a[2]),
            0x10c558 => self.f_10c558(a[0], a[1], a[2]),
            0x10c900 => self.f_10c900(a[0], a[1]),
            0x10c92c => self.f_10c92c(a[0], a[1]),
            0x10c960 => self.f_10c960(a[0], a[1]),
            0x10c994 => self.f_10c994(a[0], a[1]),
            0x10c9c4 => self.f_10c9c4(a[0], a[1], a[2]),
            0x10cd70 => self.f_10cd70(a[0], a[1]),
            0x10cda0 => {
                self.f_10cda0(a[0], a[1], a[2]);
                0
            }
            0x10cf30 => {
                self.f_10cf30(a[0], a[1]);
                0
            }
            0x10cfc8 => self.f_10cfc8(a[0], a[1]),
            0x10d384 => self.f_10d384(a[0], a[1], a[2], a[3], a[4], a[5]),
            0x10d574 => {
                self.f_10d574(a[0], a[1], a[2], a[3], a[4]);
                0
            }
            0x10d614 => {
                self.f_10d614(a[0], a[1], a[2]);
                0
            }
            0x10d6ac => self.f_10d6ac(a[0]),
            0x10d84c => {
                self.f_10d84c(a[0]);
                0
            }
            0x10dbe8 => {
                self.f_10dbe8(a[0]);
                0
            }
            0x10dfbc => {
                self.f_10dfbc(a[0], a[1]);
                0
            }
            0x10e378 => self.f_10e378(a[0], a[1]),
            0x10e840 => self.f_10e840(a[0]),
            0x10e8d4 => self.f_10e8d4(a[0]),
            0x10e968 => self.f_10e968(a[0], a[1], a[2]),
            0x10eabc => self.f_10eabc(a[0], a[1], a[2]),
            0x10eb50 => self.f_10eb50(a[0], a[1]),
            0x10eb80 => {
                self.f_10eb80(a[0], a[1]);
                0
            }
            0x10ec58 => self.f_10ec58(a[0], a[1], a[2]),
            0x10ed8c => {
                self.f_10ed8c(a[0], a[1], a[2]);
                0
            }
            0x10eee0 => self.f_10eee0(a[0], a[1]),
            0x10ef3c => self.f_10ef3c(a[0], a[1], a[2], a[3]),
            0x10f064 => self.f_10f064(a[0], a[1], a[2]),
            0x10f508 => {
                self.f_10f508(a[0], a[1] as u64, a[2], a[3], a[4], a[5], a[6], a[7]);
                0
            }
            0x10f558 => {
                self.f_10f558(a[0], a[1], a[2] as u64);
                0
            }
            0x10f584 => {
                self.f_10f584(a[0], a[1], a[2], a[3], a[4], a[5], a[6]);
                0
            }
            0x10f5d4 => {
                self.f_10f5d4(a[0], a[1] as u64, a[2] as u64, a[3] as u64);
                0
            }
            0x10f604 => {
                self.f_10f604(a[0], a[1] as u64, a[2] as u64, a[3] as u64);
                0
            }
            0x10f634 => {
                self.f_10f634(a[0], a[1] as u64, a[2] as u64);
                0
            }
            0x10f660 => {
                self.f_10f660(a[0], a[1] as u64);
                0
            }
            0x10f684 => {
                self.f_10f684(a[0], a[1], a[2], a[3], a[4]);
                0
            }
            0x10f988 => {
                self.f_10f988(a[0]);
                0
            }
            0x10f9d8 => {
                self.f_10f9d8(a[0], a[1], a[2], a[3]);
                0
            }
            0x10fc88 => {
                self.f_10fc88(a[0], a[1], a[2], a[3]);
                0
            }
            0x10fe3c => {
                self.f_10fe3c();
                0
            }
            0x10fe78 => {
                self.f_10fe78(a[0], a[1]);
                0
            }
            0x10feb0 => {
                self.f_10feb0(a[0]);
                0
            }
            0x110b68 => {
                self.f_110b68(a[0], f[0], f[1], f[2], f[3]);
                0
            }
            0x110c3c => {
                self.f_110c3c();
                0
            }
            0x110ee8 => self.f_110ee8(a[0]),
            0x110f78 => {
                self.f_110f78(a[0], a[1]);
                0
            }
            0x111078 => {
                self.f_111078();
                0
            }
            0x1110fc => {
                self.f_1110fc(a[0]);
                0
            }
            0x111108 => {
                self.f_111108(a[0]);
                0
            }
            0x111134 => {
                self.f_111134(a[0], a[1], a[2], a[3], a[4]);
                0
            }
            0x1112f0 => {
                self.f_1112f0(a[0]);
                0
            }
            0x111738 => {
                self.f_111738(a[0] as u64, a[1] as u64, a[2] as u64);
                0
            }
            0x11176c => {
                self.f_11176c(a[0] as u64, a[1]);
                0
            }
            0x111af0 => {
                self.f_111af0(a[0] as u64, a[1], a[2] as u64);
                0
            }
            0x111e68 => {
                self.f_111e68(a[0], a[1], a[2], a[3]);
                0
            }
            0x1121b4 => {
                self.f_1121b4();
                0
            }
            0x112454 => {
                self.f_112454(a[0]);
                0
            }
            0x112714 => {
                self.f_112714(a[0] as u64);
                0
            }
            0x1129bc => {
                self.f_1129bc(a[0] as u64);
                0
            }
            0x112c74 => {
                self.f_112c74(a[0], a[1] as u64);
                0
            }
            0x112f24 => {
                self.f_112f24(a[0] as u64);
                0
            }
            0x11320c => {
                self.f_11320c(a[0] as u64);
                0
            }
            0x1137d4 => {
                self.f_1137d4(a[0], a[1], a[2]);
                0
            }
            0x113a94 => {
                self.f_113a94(a[0], a[1], f[0], f[1]);
                0
            }
            0x113b3c => {
                self.f_113b3c(a[0], f[0], f[1]);
                0
            }
            0x113b98 => {
                self.f_113b98(a[0], a[1], f[0]);
                0
            }
            0x113cdc => {
                self.f_113cdc(a[0], f[0]);
                0
            }
            0x113dbc => {
                self.f_113dbc(a[0], a[1], a[2], a[3], f[0]);
                0
            }
            0x113e10 => {
                self.f_113e10(a[0], a[1], a[2], a[3]);
                0
            }
            0x113e20 => {
                self.f_113e20(a[0], a[1], a[2]);
                0
            }
            0x113e34 => {
                self.f_113e34(a[0], a[1]);
                0
            }
            0x113e48 => {
                self.f_113e48(a[0], a[1], a[2], a[3], a[4]);
                0
            }
            0x1143f8 => {
                self.f_1143f8(a[0] as u64, a[1] as u64, a[2], a[3]);
                0
            }
            0x114754 => {
                self.f_114754(a[0] as u64, a[1] as u64, a[2] as u64, a[3]);
                0
            }
            0x114ae8 => {
                self.f_114ae8(a[0] as u64, a[1] as u64, a[2] as u64, a[3] as u64);
                0
            }
            0x114eb8 => {
                self.f_114eb8(a[0] as u64, a[1] as u64, a[2] as u64, a[3]);
                0
            }
            0x115280 => {
                self.f_115280(a[0] as u64, a[1] as u64, a[2] as u64);
                0
            }
            0x1156c0 => {
                self.f_1156c0(a[0] as u64, a[1] as u64, a[2] as u64, a[3]);
                0
            }
            0x115ce8 => {
                self.f_115ce8(a[0] as u64, a[1] as u64, a[2] as u64, a[3]);
                0
            }
            0x11630c => {
                self.f_11630c(a[0] as u64, a[1] as u64, a[2] as u64, a[3] as u64);
                0
            }
            0x116c0c => {
                self.f_116c0c(a[0] as u64, a[1] as u64, a[2] as u64, a[3]);
                0
            }
            0x116fa0 => {
                self.f_116fa0(a[0] as u64, a[1], a[2] as u64, a[3] as u64);
                0
            }
            0x117290 => {
                self.f_117290(a[0], a[1], a[2], a[3]);
                0
            }
            0x11767c => {
                self.f_11767c(a[0], a[1], a[2], a[3]);
                0
            }
            0x117ac4 => {
                self.f_117ac4(a[0], a[1], a[2], a[3]);
                0
            }
            0x117edc => {
                self.f_117edc(a[0], a[1], f[0], f[1]);
                0
            }
            0x117efc => {
                self.f_117efc(a[0], a[1], f[0], f[1]);
                0
            }
            0x117f38 => {
                self.f_117f38(a[0] as u64, a[1], a[2], a[3]);
                0
            }
            0x118688 => {
                self.f_118688(a[0] as u64, a[1], a[2], a[3]);
                0
            }
            0x11900c => {
                self.f_11900c(a[0], a[1], f[0]);
                0
            }
            0x119148 => {
                self.f_119148(a[0], a[1], a[2], f[0]);
                0
            }
            0x119278 => {
                self.f_119278(a[0], a[1], a[2], a[3], a[4]);
                0
            }
            0x119510 => {
                self.f_119510(a[0], a[1], a[2], f[0]);
                0
            }
            0x11978c => {
                self.f_11978c(a[0], a[1], a[2], a[3]);
                0
            }
            0x119b48 => {
                self.f_119b48(a[0]);
                0
            }
            0x119be8 => self.f_119be8(),
            0x119bf0 => self.f_119bf0(a[0], a[1]),
            0x119c48 => self.f_119c48(a[0], a[1]),
            0x119db0 => self.f_119db0(a[0], a[1], a[2], a[3]),
            0x119eec => self.f_119eec(a[0], a[1], a[2]),
            0x11a09c => self.f_11a09c(a[0]),
            0x11a124 => self.f_11a124(a[0]),
            0x11a1ac => self.f_11a1ac(a[0]),
            0x11a304 => self.f_11a304(a[0], a[1]),
            0x11a3c0 => self.f_11a3c0(a[0]),
            0x11a448 => self.f_11a448(a[0]),
            0x11a4dc => self.f_11a4dc(a[0]),
            0x11a5c4 => self.f_11a5c4(a[0]),
            0x11a68c => self.f_11a68c(a[0]),
            0x11a71c => self.f_11a71c(a[0]),
            0x11a8dc => {
                self.f_11a8dc();
                0
            }
            0x11a968 => self.f_11a968(a[0]),
            0x11ae64 => self.f_11ae64(a[0]),
            0x11af3c => self.f_11af3c(a[0]),
            0x11af58 => self.f_11af58(a[0]),
            0x11af84 => self.f_11af84(a[0]),
            0x11b50c => {
                self.f_11b50c(a[0], a[1]);
                0
            }
            0x11b5c0 => self.f_11b5c0(a[0]),
            0x11b5d4 => {
                self.f_11b5d4(a[0]);
                0
            }
            0x11b620 => self.f_11b620(a[0], a[1], a[2]),
            0x11b76c => self.f_11b76c(a[0], a[1]),
            0x11b95c => self.f_11b95c(a[0], a[1]),
            0x11ba08 => self.f_11ba08(a[0]),
            0x11ba7c => self.f_11ba7c(a[0]),
            0x11bb90 => self.f_11bb90(a[0], a[1]),
            0x11c0fc => {
                self.f_11c0fc();
                0
            }
            0x11c2d8 => {
                self.f_11c2d8();
                0
            }
            0x11c4bc => {
                self.f_11c4bc(a[0]);
                0
            }
            0x11ca3c => {
                self.f_11ca3c();
                0
            }
            0x11ca8c => {
                self.f_11ca8c();
                0
            }
            0x11cc80 => {
                self.f_11cc80();
                0
            }
            0x11ccd4 => {
                self.f_11ccd4();
                0
            }
            0x11cf54 => {
                self.f_11cf54(a[0]);
                0
            }
            0x11cf80 => self.f_11cf80(a[0]),
            0x11cfe4 => {
                self.f_11cfe4(a[0]);
                0
            }
            0x11d07c => {
                self.f_11d07c();
                0
            }
            0x11d0b4 => self.f_11d0b4(a[0]),
            0x11dce4 => {
                self.f_11dce4(a[0], a[1]);
                0
            }
            0x11dfec => {
                self.f_11dfec(a[0], a[1], a[2], a[3]);
                0
            }
            0x11e1b8 => {
                self.f_11e1b8(a[0]);
                0
            }
            0x11e31c => {
                self.f_11e31c(a[0]);
                0
            }
            0x11e4c4 => {
                self.f_11e4c4(a[0], a[1], a[2], a[3], f[0]);
                0
            }
            0x11e788 => {
                self.f_11e788();
                0
            }
            0x11eb58 => {
                self.f_11eb58(a[0], a[1], a[2]);
                0
            }
            0x11f140 => self.f_11f140(),
            0x11f4ac => {
                self.f_11f4ac(a[0]);
                0
            }
            0x11f550 => {
                self.f_11f550(a[0], a[1], a[2], a[3], a[4]);
                0
            }
            0x11f58c => {
                self.f_11f58c(a[0], a[1], a[2], a[3], a[4]);
                0
            }
            0x11fac8 => {
                self.f_11fac8();
                0
            }
            0x11ffd8 => {
                self.f_11ffd8(a[0], a[1]);
                0
            }
            0x120950 => {
                self.f_120950();
                0
            }
            0x120c5c => self.f_120c5c(f[0], f[1]),
            0x120e1c => self.f_120e1c(a[0]).to_bits(),
            0x121064 => self.f_121064(a[0]),
            0x121170 => {
                self.f_121170(a[0], a[1], a[2], f[0]);
                0
            }
            0x1211fc => {
                self.f_1211fc(a[0], a[1], a[2], f[0]);
                0
            }
            0x121308 => {
                self.f_121308(a[0], a[1], f[0]);
                0
            }
            0x121410 => {
                self.f_121410(a[0], a[1], a[2]);
                0
            }
            0x1214cc => {
                self.f_1214cc(a[0], a[1], a[2]);
                0
            }
            0x1218e0 => {
                self.f_1218e0(a[0], a[1]);
                0
            }
            0x121910 => {
                self.f_121910(a[0], a[1]);
                0
            }
            0x121ac4 => {
                self.f_121ac4(a[0], a[1]);
                0
            }
            0x121b64 => {
                self.f_121b64(a[0], a[1]);
                0
            }
            0x123424 => {
                self.f_123424(a[0], a[1]);
                0
            }
            0x123544 => self.f_123544(a[0], a[1]),
            0x123618 => self.f_123618(a[0], a[1]),
            0x1236a4 => self.f_1236a4(a[0], a[1]),
            0x123788 => self.f_123788(a[0], a[1], a[2]),
            0x12381c => self.f_12381c(a[0]),
            0x123860 => {
                self.f_123860(a[0]);
                0
            }
            0x123b00 => self.f_123b00(a[0]),
            0x123d40 => self.f_123d40(a[0], a[1], a[2]),
            0x123d74 => self.f_123d74(a[0], a[1]),
            0x123dcc => self.f_123dcc(a[0], a[1], a[2]),
            0x123e38 => {
                self.f_123e38(a[0], a[1], a[2]);
                0
            }
            0x124138 => {
                self.f_124138(a[0], a[1], a[2], a[3], a[4]);
                0
            }
            0x12416c => {
                self.f_12416c(a[0]);
                0
            }
            0x1241e4 => {
                self.f_1241e4(a[0]);
                0
            }
            0x124284 => {
                self.f_124284(a[0]);
                0
            }
            0x1243d4 => {
                self.f_1243d4(a[0]);
                0
            }
            0x124400 => {
                self.f_124400(a[0]);
                0
            }
            0x124830 => self.f_124830(a[0], a[1], a[2]),
            0x1248ac => self.f_1248ac(a[0], a[1], a[2]),
            0x1249c8 => self.f_1249c8(a[0], a[1], a[2]),
            0x124c04 => {
                self.f_124c04();
                0
            }
            0x124cf4 => {
                self.f_124cf4(a[0]);
                0
            }
            0x124d1c => {
                self.f_124d1c();
                0
            }
            0x124d2c => {
                self.f_124d2c(a[0]);
                0
            }
            0x124d98 => {
                self.f_124d98(a[0], a[1]);
                0
            }
            0x124fa4 => {
                self.f_124fa4(a[0], a[1]);
                0
            }
            0x124fd4 => {
                self.f_124fd4(a[0], a[1]);
                0
            }
            0x1251f0 => self.f_1251f0(a[0]),
            0x1252a8 => self.f_1252a8(),
            0x1252c8 => self.f_1252c8(a[0]),
            0x12531c => self.f_12531c(a[0]),
            0x125338 => {
                self.f_125338();
                0
            }
            0x125358 => {
                self.f_125358(a[0]);
                0
            }
            0x1254ac => {
                self.f_1254ac(a[0]);
                0
            }
            0x125ba8 => self.f_125ba8(a[0], a[1]),
            0x125cdc => self.f_125cdc(a[0], a[1]),
            0x125e14 => {
                self.f_125e14(a[0], a[1]);
                0
            }
            0x125e60 => {
                self.f_125e60(a[0], a[1]);
                0
            }
            0x125f58 => {
                self.f_125f58(a[0], a[1]);
                0
            }
            0x1260b0 => {
                self.f_1260b0(a[0], a[1]);
                0
            }
            0x126100 => {
                self.f_126100(a[0], a[1]);
                0
            }
            0x126130 => {
                self.f_126130(a[0], a[1]);
                0
            }
            0x1264fc => {
                self.f_1264fc(a[0], a[1], a[2], a[3]);
                0
            }
            0x126900 => self.f_126900(a[0]).to_bits(),
            0x12698c => {
                self.f_12698c(a[0]);
                0
            }
            0x126a7c => {
                self.f_126a7c(a[0], a[1]);
                0
            }
            0x126b94 => self.f_126b94(a[0], a[1]).to_bits(),
            0x126d18 => self.f_126d18(a[0], a[1]),
            0x126fd8 => self.f_126fd8(a[0], a[1], a[2], a[3], a[4]),
            0x12711c => self.f_12711c(a[0], a[1], a[2], a[3]),
            0x1272b0 => self.f_1272b0(a[0], a[1], a[2]),
            0x127580 => self.f_127580(a[0], a[1], a[2]),
            0x1276cc => self.f_1276cc(a[0], a[1], a[2]),
            0x127fe0 => self.f_127fe0(a[0], a[1], a[2]),
            0x1283a4 => self.f_1283a4(a[0], a[1], a[2]),
            0x128b7c => self.f_128b7c(a[0], a[1], a[2]),
            0x1295b0 => self.f_1295b0(a[0], a[1], a[2]),
            0x12a0a0 => {
                self.f_12a0a0(a[0], a[1], a[2]);
                0
            }
            0x12a1d8 => {
                self.f_12a1d8(a[0], a[1], a[2]);
                0
            }
            0x12a218 => {
                self.f_12a218(a[0], a[1]);
                0
            }
            0x12a2b4 => {
                self.f_12a2b4(a[0]);
                0
            }
            0x12a2cc => {
                self.f_12a2cc();
                0
            }
            0x12a538 => {
                self.f_12a538();
                0
            }
            0x12a59c => {
                self.f_12a59c(a[0]);
                0
            }
            0x12a894 => {
                self.f_12a894(a[0], a[1]);
                0
            }
            0x12a8ac => {
                self.f_12a8ac(a[0], a[1]);
                0
            }
            0x12a95c => {
                self.f_12a95c(a[0], a[1]);
                0
            }
            0x12a9a8 => {
                self.f_12a9a8(a[0]);
                0
            }
            0x12aa48 => {
                self.f_12aa48(a[0], a[1]);
                0
            }
            0x12abd8 => {
                self.f_12abd8(a[0]);
                0
            }
            0x12ac2c => {
                self.f_12ac2c(a[0]);
                0
            }
            0x12ad84 => {
                self.f_12ad84(a[0], a[1]);
                0
            }
            0x12aedc => {
                self.f_12aedc(a[0]);
                0
            }
            0x12b168 => self.f_12b168(a[0]),
            0x12b41c => self.f_12b41c(a[0]),
            0x12b460 => {
                self.f_12b460();
                0
            }
            0x12b568 => self.f_12b568(),
            0x12b668 => {
                self.f_12b668();
                0
            }
            0x12b704 => {
                self.f_12b704(a[0]);
                0
            }
            0x12b764 => {
                self.f_12b764();
                0
            }
            0x12b7a8 => {
                self.f_12b7a8();
                0
            }
            0x12b7b8 => {
                self.f_12b7b8(a[0], a[1]);
                0
            }
            0x12b8ac => {
                self.f_12b8ac(a[0], a[1]);
                0
            }
            0x12b964 => {
                self.f_12b964(a[0]);
                0
            }
            0x12b9e4 => {
                self.f_12b9e4(a[0]);
                0
            }
            0x12ba5c => {
                self.f_12ba5c(a[0]);
                0
            }
            0x12bb34 => self.f_12bb34(a[0]),
            0x12bbf0 => {
                self.f_12bbf0();
                0
            }
            0x12bc8c => {
                self.f_12bc8c(a[0]);
                0
            }
            0x12bd3c => self.f_12bd3c(),
            0x12bd8c => self.f_12bd8c(a[0]),
            0x12bdbc => self.f_12bdbc(a[0]),
            0x12be24 => self.f_12be24(a[0]),
            0x12be94 => self.f_12be94(),
            0x12beec => self.f_12beec(),
            0x12bf58 => {
                self.f_12bf58();
                0
            }
            0x12c014 => self.f_12c014(),
            0x12c064 => self.f_12c064(),
            0x12c0c8 => self.f_12c0c8(a[0], a[1]),
            0x12c154 => {
                self.f_12c154(a[0]);
                0
            }
            0x12c1c8 => {
                self.f_12c1c8(a[0], a[1]);
                0
            }
            0x12c290 => self.f_12c290(a[0]),
            0x12c390 => {
                self.f_12c390(a[0]);
                0
            }
            0x12c3b4 => self.f_12c3b4(a[0], a[1]),
            0x12c568 => self.f_12c568(a[0], a[1]),
            0x12c6c8 => {
                self.f_12c6c8();
                0
            }
            0x12c8f0 => {
                self.f_12c8f0(a[0], a[1]);
                0
            }
            0x12c908 => self.f_12c908(),
            0x12c914 => self.f_12c914(),
            0x12c940 => {
                self.f_12c940();
                0
            }
            0x12ca78 => {
                self.f_12ca78();
                0
            }
            0x12cb04 => {
                self.f_12cb04();
                0
            }
            0x12ccfc => {
                self.f_12ccfc();
                0
            }
            0x12cd9c => self.f_12cd9c(),
            0x12cdcc => {
                self.f_12cdcc(a[0], a[1]);
                0
            }
            0x12cef8 => {
                self.f_12cef8(a[0], a[1]);
                0
            }
            0x12cfe0 => {
                self.f_12cfe0(a[0], a[1]);
                0
            }
            0x12d0e8 => {
                self.f_12d0e8(a[0]);
                0
            }
            0x12d124 => {
                self.f_12d124();
                0
            }
            0x12d194 => self.f_12d194(),
            0x12d1a0 => self.f_12d1a0(a[0]),
            0x12d1a8 => self.f_12d1a8(),
            0x12d304 => self.f_12d304(),
            0x12d30c => {
                self.f_12d30c();
                0
            }
            0x12d3e8 => {
                self.f_12d3e8(a[0]);
                0
            }
            0x12e00c => self.f_12e00c(a[0], a[1]),
            0x12e1c0 => {
                self.f_12e1c0(a[0], a[1], a[2], a[3]);
                0
            }
            0x12e7e8 => {
                self.f_12e7e8(a[0], a[1]);
                0
            }
            0x12e884 => {
                self.f_12e884(a[0]);
                0
            }
            0x12e8a8 => {
                self.f_12e8a8(a[0]);
                0
            }
            0x12e8b0 => {
                self.f_12e8b0(a[0]);
                0
            }
            0x12e8c8 => {
                self.f_12e8c8(a[0]);
                0
            }
            0x12e914 => {
                self.f_12e914(a[0]);
                0
            }
            0x12e9d4 => {
                self.f_12e9d4(a[0], a[1], a[2], a[3]);
                0
            }
            0x12ea08 => {
                self.f_12ea08(a[0], a[1], a[2], a[3]);
                0
            }
            0x12ead8 => {
                self.f_12ead8(a[0], a[1], a[2], a[3]);
                0
            }
            0x12ec2c => {
                self.f_12ec2c(a[0], a[1], a[2], a[3]);
                0
            }
            0x12ed78 => {
                self.f_12ed78(a[0], a[1], a[2], a[3]);
                0
            }
            0x12edf0 => {
                self.f_12edf0(a[0], a[1], a[2], a[3]);
                0
            }
            0x12ee24 => {
                self.f_12ee24(a[0], a[1], a[2], a[3]);
                0
            }
            0x12ee8c => {
                self.f_12ee8c(a[0], a[1], a[2]);
                0
            }
            0x12f1c4 => {
                self.f_12f1c4(a[0], a[1]);
                0
            }
            0x12f2cc => {
                self.f_12f2cc(a[0], a[1]);
                0
            }
            0x12f39c => {
                self.f_12f39c(a[0], a[1]);
                0
            }
            0x12f4b8 => {
                self.f_12f4b8(a[0], a[1]);
                0
            }
            0x12f548 => {
                self.f_12f548(a[0], a[1]);
                0
            }
            0x12f5f8 => {
                self.f_12f5f8(a[0]);
                0
            }
            0x12f9b0 => {
                self.f_12f9b0(a[0], a[1]);
                0
            }
            0x12fc28 => {
                self.f_12fc28(a[0], a[1]);
                0
            }
            0x12fc74 => {
                self.f_12fc74();
                0
            }
            0x12fcb4 => {
                self.f_12fcb4(a[0]);
                0
            }
            0x12fcd8 => {
                self.f_12fcd8(a[0]);
                0
            }
            0x12fd00 => self.f_12fd00(a[0]),
            0x12fd80 => {
                self.f_12fd80(a[0], a[1]);
                0
            }
            0x12fee8 => {
                self.f_12fee8(a[0]);
                0
            }
            0x130404 => self.f_130404(a[0], a[1]),
            0x130788 => {
                self.f_130788(a[0]);
                0
            }
            0x13086c => {
                self.f_13086c(a[0]);
                0
            }
            0x130944 => {
                self.f_130944(a[0]);
                0
            }
            0x130b50 => self.f_130b50(a[0]),
            0x130bd0 => {
                self.f_130bd0(a[0]);
                0
            }
            0x130c00 => {
                self.f_130c00(a[0], a[1], a[2], a[3], a[4]);
                0
            }
            0x130d70 => {
                self.f_130d70(a[0], a[1], a[2], a[3]);
                0
            }
            0x130e30 => self.f_130e30(a[0]),
            0x130fc0 => self.f_130fc0(a[0], a[1]),
            0x1310d8 => {
                self.f_1310d8(a[0]);
                0
            }
            0x1311b8 => {
                self.f_1311b8(a[0]);
                0
            }
            0x1312ec => {
                self.f_1312ec(a[0]);
                0
            }
            0x131450 => {
                self.f_131450(a[0]);
                0
            }
            0x1314f4 => {
                self.f_1314f4(a[0]);
                0
            }
            0x131594 => self.f_131594(a[0]),
            0x131714 => {
                self.f_131714(a[0], a[1], f[0], f[1]);
                0
            }
            0x131724 => {
                self.f_131724(a[0], a[1], f[0], f[1]);
                0
            }
            0x13176c => {
                self.f_13176c(a[0], a[1], f[0], f[1]);
                0
            }
            0x1317b8 => {
                self.f_1317b8(a[0], a[1], a[2]);
                0
            }
            0x131804 => self.f_131804(a[0]),
            0x131850 => {
                self.f_131850(a[0], a[1]);
                0
            }
            0x13185c => {
                self.f_13185c(a[0], a[1]);
                0
            }
            0x131878 => {
                self.f_131878(a[0], a[1]);
                0
            }
            0x13196c => {
                self.f_13196c(a[0], a[1]);
                0
            }
            0x1319b4 => {
                self.f_1319b4(a[0]);
                0
            }
            0x131d34 => {
                self.f_131d34(a[0], a[1], a[2], a[3]);
                0
            }
            0x131e88 => {
                self.f_131e88(a[0], a[1], a[2]);
                0
            }
            0x131eb8 => {
                self.f_131eb8(a[0], a[1], a[2], a[3]);
                0
            }
            0x131f90 => {
                self.f_131f90(a[0]);
                0
            }
            0x131fa8 => {
                self.f_131fa8(a[0], a[1], a[2]);
                0
            }
            0x1321a0 => {
                self.f_1321a0(a[0], a[1], a[2]);
                0
            }
            0x132340 => self.f_132340(a[0]),
            0x132370 => self.f_132370(a[0]),
            0x1323a0 => {
                self.f_1323a0(a[0]);
                0
            }
            0x132454 => self.f_132454(a[0], a[1]),
            0x132538 => {
                self.f_132538(a[0]);
                0
            }
            0x132570 => {
                self.f_132570(a[0]);
                0
            }
            0x1325f4 => {
                self.f_1325f4(a[0]);
                0
            }
            0x13266c => {
                self.f_13266c(a[0], a[1]);
                0
            }
            0x1328e4 => {
                self.f_1328e4(a[0]);
                0
            }
            0x133570 => {
                self.f_133570(a[0]);
                0
            }
            0x133704 => self.f_133704(a[0]),
            0x1337f0 => {
                self.f_1337f0(a[0], a[1]);
                0
            }
            0x1338f0 => {
                self.f_1338f0(a[0], a[1]);
                0
            }
            0x133ba0 => {
                self.f_133ba0(a[0], a[1], a[2]);
                0
            }
            0x133d4c => self.f_133d4c(a[0]),
            0x133df0 => self.f_133df0(a[0]),
            0x133f2c => {
                self.f_133f2c(a[0]);
                0
            }
            0x133fcc => self.f_133fcc(a[0]),
            0x1340fc => self.f_1340fc(a[0]),
            0x134320 => self.f_134320(a[0]),
            0x134944 => self.f_134944(a[0]),
            0x1349c4 => self.f_1349c4(a[0]),
            0x134da0 => self.f_134da0(a[0]),
            0x135290 => self.f_135290(a[0]),
            0x135454 => self.f_135454(a[0]),
            0x135500 => self.f_135500(a[0]),
            0x1355fc => self.f_1355fc(a[0]),
            0x1356f8 => self.f_1356f8(a[0]),
            0x135714 => self.f_135714(a[0]),
            0x135b38 => self.f_135b38(a[0]),
            0x1364fc => self.f_1364fc(a[0]),
            0x1369d0 => {
                self.f_1369d0(a[0], a[1], a[2]);
                0
            }
            0x136ad4 => self.f_136ad4(a[0], a[1]),
            0x136b78 => self.f_136b78(a[0], a[1], a[2], a[3], a[4], a[5], a[6]),
            0x136c78 => {
                self.f_136c78(a[0], a[1]);
                0
            }
            0x136e58 => {
                self.f_136e58(a[0]);
                0
            }
            0x136ee8 => {
                self.f_136ee8(a[0]);
                0
            }
            0x136f74 => {
                self.f_136f74(a[0]);
                0
            }
            0x136fe0 => {
                self.f_136fe0(a[0]);
                0
            }
            0x137020 => {
                self.f_137020(a[0]);
                0
            }
            0x1370f4 => {
                self.f_1370f4();
                0
            }
            0x1370fc => {
                self.f_1370fc(a[0]);
                0
            }
            0x1372e0 => {
                self.f_1372e0(a[0]);
                0
            }
            0x137438 => self.f_137438(a[0], a[1]),
            0x1374b0 => self.f_1374b0(a[0], a[1]),
            0x137534 => {
                self.f_137534(a[0], a[1]);
                0
            }
            0x137550 => self.f_137550(),
            0x137598 => {
                self.f_137598(a[0]);
                0
            }
            0x137600 => {
                self.f_137600(a[0]);
                0
            }
            0x137638 => self.f_137638(a[0]),
            0x137658 => self.f_137658(a[0]),
            0x1376b4 => {
                self.f_1376b4(a[0]);
                0
            }
            0x1376f8 => {
                self.f_1376f8(a[0]);
                0
            }
            0x13794c => {
                self.f_13794c(a[0]);
                0
            }
            0x137b7c => {
                self.f_137b7c(a[0]);
                0
            }
            0x137df4 => {
                self.f_137df4(a[0]);
                0
            }
            0x1380fc => {
                self.f_1380fc(a[0]);
                0
            }
            0x138254 => {
                self.f_138254(a[0]);
                0
            }
            0x1384e0 => {
                self.f_1384e0(a[0]);
                0
            }
            0x13861c => {
                self.f_13861c(a[0]);
                0
            }
            0x13875c => {
                self.f_13875c(a[0]);
                0
            }
            0x138928 => {
                self.f_138928(a[0]);
                0
            }
            0x138960 => {
                self.f_138960(a[0]);
                0
            }
            0x13898c => {
                self.f_13898c(a[0], a[1]);
                0
            }
            0x138994 => {
                self.f_138994(a[0]);
                0
            }
            0x138f20 => {
                self.f_138f20(a[0]);
                0
            }
            0x138ff8 => self.f_138ff8(a[0], a[1]),
            0x139438 => {
                self.f_139438(a[0]);
                0
            }
            0x1398b0 => {
                self.f_1398b0(a[0]);
                0
            }
            0x139964 => self.f_139964(a[0], a[1], a[2]),
            0x1399b4 => {
                self.f_1399b4(a[0], a[1], a[2]);
                0
            }
            0x1399bc => self.f_1399bc(a[0]),
            0x139a10 => self.f_139a10(a[0], a[1], a[2]),
            0x139a78 => {
                self.f_139a78(a[0], a[1]);
                0
            }
            0x139c28 => {
                self.f_139c28(a[0], a[1]);
                0
            }
            0x139d20 => {
                self.f_139d20(a[0], a[1]);
                0
            }
            0x139e98 => {
                self.f_139e98(a[0], a[1]);
                0
            }
            0x139fc0 => self.f_139fc0(a[0], a[1]),
            0x13a044 => self.f_13a044(a[0], a[1]),
            0x13a130 => self.f_13a130(a[0], a[1]),
            0x13a20c => self.f_13a20c(a[0], a[1], a[2], a[3]),
            0x13a3a0 => self.f_13a3a0(a[0], a[1], a[2], a[3], a[4], f[0]),
            0x13a5f4 => {
                self.f_13a5f4(a[0]);
                0
            }
            0x13a7ec => {
                self.f_13a7ec(a[0], a[1]);
                0
            }
            0x13a8a4 => self.f_13a8a4(a[0], a[1], a[2]),
            0x13aab4 => {
                self.f_13aab4(a[0], a[1], a[2], a[3], a[4]);
                0
            }
            0x13bb94 => {
                self.f_13bb94(a[0]);
                0
            }
            0x13bbb4 => {
                self.f_13bbb4(a[0]);
                0
            }
            0x13bc14 => {
                self.f_13bc14();
                0
            }
            0x13bc1c => {
                self.f_13bc1c(a[0]);
                0
            }
            0x13bf40 => {
                self.f_13bf40(a[0]);
                0
            }
            0x13bfd0 => self.f_13bfd0(a[0]).to_bits(),
            0x13c0c4 => {
                self.f_13c0c4(a[0]);
                0
            }
            0x13c43c => self.f_13c43c(a[0], a[1]),
            0x13c9f4 => {
                self.f_13c9f4(a[0]);
                0
            }
            0x13cde0 => {
                self.f_13cde0(a[0]);
                0
            }
            0x13d11c => {
                self.f_13d11c(a[0]);
                0
            }
            0x13d150 => {
                self.f_13d150(a[0]);
                0
            }
            0x13d558 => {
                self.f_13d558(a[0], a[1]);
                0
            }
            0x13d674 => {
                self.f_13d674(a[0], a[1]);
                0
            }
            0x13d6a0 => self.f_13d6a0(a[0]),
            0x13d6b0 => self.f_13d6b0(a[0]),
            0x13d6c0 => {
                self.f_13d6c0(a[0], a[1]);
                0
            }
            0x13d820 => {
                self.f_13d820(a[0], a[1]);
                0
            }
            0x13d86c => self.f_13d86c(a[0]),
            0x13dd9c => {
                self.f_13dd9c(a[0]);
                0
            }
            0x13de0c => {
                self.f_13de0c(a[0]);
                0
            }
            0x13df38 => self.f_13df38(a[0], a[1]),
            0x13e02c => {
                self.f_13e02c(a[0]);
                0
            }
            0x13e06c => {
                self.f_13e06c(a[0]);
                0
            }
            0x13e0a8 => {
                self.f_13e0a8(a[0]);
                0
            }
            0x13e0e0 => {
                self.f_13e0e0(a[0]);
                0
            }
            0x13e100 => {
                self.f_13e100(a[0]);
                0
            }
            0x13e170 => self.f_13e170(a[0]),
            0x13e1c4 => {
                self.f_13e1c4(a[0]);
                0
            }
            0x13e1e0 => self.f_13e1e0(a[0]),
            0x13e20c => {
                self.f_13e20c(a[0]);
                0
            }
            0x13e3b0 => {
                self.f_13e3b0(a[0]);
                0
            }
            0x13e51c => {
                self.f_13e51c(a[0], a[1]);
                0
            }
            0x13e710 => {
                self.f_13e710(a[0]);
                0
            }
            0x13e74c => {
                self.f_13e74c(a[0]);
                0
            }
            0x13ea20 => {
                self.f_13ea20(a[0]);
                0
            }
            0x13ea54 => {
                self.f_13ea54(a[0]);
                0
            }
            0x13ea7c => {
                self.f_13ea7c(a[0], a[1]);
                0
            }
            0x13ea94 => {
                self.f_13ea94(a[0], a[1]);
                0
            }
            0x13eaac => {
                self.f_13eaac(a[0], a[1]);
                0
            }
            0x13eab4 => {
                self.f_13eab4();
                0
            }
            0x13eabc => {
                self.f_13eabc(a[0]);
                0
            }
            0x13f064 => {
                self.f_13f064(a[0]);
                0
            }
            0x13f094 => {
                self.f_13f094(a[0]);
                0
            }
            0x13f0c4 => {
                self.f_13f0c4(a[0]);
                0
            }
            0x13f0f8 => {
                self.f_13f0f8(a[0], a[1]);
                0
            }
            0x13f2ec => {
                self.f_13f2ec();
                0
            }
            0x13f588 => self.f_13f588(a[0]),
            0x13f82c => self.f_13f82c(a[0], a[1]),
            0x13f8e4 => {
                self.f_13f8e4(a[0], a[1], a[2]);
                0
            }
            0x13f9f4 => {
                self.f_13f9f4(a[0], a[1], a[2], a[3]);
                0
            }
            0x13fbac => self.f_13fbac(a[0]),
            0x13feb4 => {
                self.f_13feb4(a[0], a[1], a[2], a[3]);
                0
            }
            0x140044 => self.f_140044(a[0]),
            0x14027c => {
                self.f_14027c();
                0
            }
            0x140618 => {
                self.f_140618();
                0
            }
            0x1406fc => self.f_1406fc(a[0], a[1]),
            0x14080c => {
                self.f_14080c();
                0
            }
            0x140870 => {
                self.f_140870();
                0
            }
            0x140880 => {
                self.f_140880();
                0
            }
            0x140890 => {
                self.f_140890();
                0
            }
            0x14089c => {
                self.f_14089c(a[0]);
                0
            }
            0x1409b4 => {
                self.f_1409b4(a[0]);
                0
            }
            0x140ab0 => {
                self.f_140ab0();
                0
            }
            0x140abc => {
                self.f_140abc();
                0
            }
            0x140af4 => self.f_140af4(a[0]),
            0x140b10 => {
                self.f_140b10(a[0]);
                0
            }
            0x140b2c => self.f_140b2c(),
            0x140b38 => {
                self.f_140b38();
                0
            }
            0x140b74 => self.f_140b74(),
            0x140bb8 => self.f_140bb8(a[0]),
            0x140c70 => {
                self.f_140c70();
                0
            }
            0x140c78 => {
                self.f_140c78(a[0]);
                0
            }
            0x140cf8 => {
                self.f_140cf8(a[0]);
                0
            }
            0x140d78 => {
                self.f_140d78();
                0
            }
            0x140d80 => {
                self.f_140d80(a[0], a[1], a[2], a[3], a[4], a[5], a[6]);
                0
            }
            0x141064 => {
                self.f_141064(a[0]);
                0
            }
            0x141a5c => {
                self.f_141a5c(a[0], a[1], a[2]);
                0
            }
            0x141c74 => self.f_141c74(a[0], a[1]),
            0x141e34 => {
                self.f_141e34(a[0]);
                0
            }
            0x1425fc => {
                self.f_1425fc(a[0]);
                0
            }
            0x1427f8 => {
                self.f_1427f8(a[0], a[1]);
                0
            }
            0x142830 => {
                self.f_142830(a[0], a[1]);
                0
            }
            0x1429bc => {
                self.f_1429bc(a[0], a[1]);
                0
            }
            0x142a9c => {
                self.f_142a9c(a[0]);
                0
            }
            0x142bbc => {
                self.f_142bbc(a[0], a[1]);
                0
            }
            0x142c78 => {
                self.f_142c78(a[0], a[1], a[2], a[3], a[4]);
                0
            }
            0x143260 => {
                self.f_143260(a[0], a[1], a[2]);
                0
            }
            0x143988 => self.f_143988(a[0], a[1]),
            0x143ef0 => {
                self.f_143ef0(a[0]);
                0
            }
            0x143fa8 => {
                self.f_143fa8(a[0], a[1], a[2]);
                0
            }
            0x144374 => self.f_144374(a[0], a[1]),
            0x1448e4 => {
                self.f_1448e4(a[0]);
                0
            }
            0x1448fc => {
                self.f_1448fc(a[0]);
                0
            }
            0x144a74 => {
                self.f_144a74(a[0], a[1], a[2], a[3], f[0]);
                0
            }
            0x144e9c => {
                self.f_144e9c(a[0], a[1], a[2], a[3], f[0]);
                0
            }
            0x145014 => {
                self.f_145014(a[0], a[1], a[2]);
                0
            }
            0x145298 => self.f_145298(a[0]),
            0x145394 => {
                self.f_145394(a[0]);
                0
            }
            0x145498 => {
                self.f_145498(a[0], a[1]);
                0
            }
            0x145634 => {
                self.f_145634(a[0]);
                0
            }
            0x145664 => {
                self.f_145664(a[0]);
                0
            }
            0x145694 => {
                self.f_145694(a[0], a[1], a[2], a[3]);
                0
            }
            0x145984 => self.f_145984().to_bits(),
            0x145998 => self.f_145998(a[0], a[1]),
            0x145ab0 => {
                self.f_145ab0(a[0], a[1], a[2]);
                0
            }
            0x145e50 => {
                self.f_145e50(a[0]);
                0
            }
            0x146278 => {
                self.f_146278(a[0], a[1]);
                0
            }
            0x1462d8 => self.f_1462d8(),
            0x146304 => {
                self.f_146304(a[0], a[1]);
                0
            }
            0x146808 => self.f_146808(a[0], a[1], a[2]),
            0x1468fc => {
                self.f_1468fc(a[0]);
                0
            }
            0x146930 => {
                self.f_146930(a[0]);
                0
            }
            0x146998 => {
                self.f_146998(a[0], a[1]);
                0
            }
            0x146ae8 => self.f_146ae8(a[0], a[1]),
            0x146e5c => {
                self.f_146e5c(a[0], a[1], a[2]);
                0
            }
            0x14715c => {
                self.f_14715c(a[0], a[1], a[2]);
                0
            }
            0x1475bc => {
                self.f_1475bc(a[0], a[1], f[0]);
                0
            }
            0x147678 => {
                self.f_147678();
                0
            }
            0x1476a8 => {
                self.f_1476a8(a[0]);
                0
            }
            0x1476e0 => {
                self.f_1476e0(a[0], a[1], a[2], a[3]);
                0
            }
            0x1477f4 => {
                self.f_1477f4(a[0], a[1], a[2], a[3], a[4]);
                0
            }
            0x147a24 => {
                self.f_147a24(a[0], a[1], a[2], a[3]);
                0
            }
            0x147b24 => {
                self.f_147b24(a[0], a[1]);
                0
            }
            0x147b80 => {
                self.f_147b80();
                0
            }
            0x147b90 => {
                self.f_147b90(a[0], a[1], a[2], a[3], a[4], a[5]);
                0
            }
            0x147e20 => {
                self.f_147e20(a[0], a[1]);
                0
            }
            0x147ed0 => {
                self.f_147ed0(a[0]);
                0
            }
            0x147f0c => self.f_147f0c(a[0], a[1]),
            0x148548 => self.f_148548(),
            0x14858c => self.f_14858c(a[0], a[1]),
            0x148914 => self.f_148914(a[0], a[1]),
            0x148ad0 => self.f_148ad0(),
            0x148b1c => {
                self.f_148b1c(a[0]);
                0
            }
            0x148b48 => self.f_148b48(a[0], a[1]),
            0x149bd8 => self.f_149bd8(a[0], a[1], a[2], a[3]),
            0x149ce0 => self.f_149ce0(a[0], a[1], a[2]),
            0x149e48 => {
                self.f_149e48(a[0], a[1], a[2], a[3]);
                0
            }
            0x149f80 => {
                self.f_149f80(a[0], a[1], a[2], a[3]);
                0
            }
            0x14a080 => {
                self.f_14a080(a[0], a[1]);
                0
            }
            0x14a100 => {
                self.f_14a100(a[0], a[1]);
                0
            }
            0x14a108 => {
                self.f_14a108(a[0], a[1]);
                0
            }
            0x14a218 => self.f_14a218(a[0], a[1], a[2], a[3]),
            0x154bdc => {
                self.f_154bdc(a[0], a[1], a[2], a[3], a[4], a[5], a[6], a[7]);
                0
            }
            0x154d50 => {
                self.f_154d50(a[0], a[1]);
                0
            }
            0x1584a0 => self.f_1584a0(a[0], a[1], a[2]),
            0x1585b0 => self.f_1585b0(a[0]),
            0x1585f8 => self.f_1585f8(a[0]),
            0x161df4 => {
                self.f_161df4(a[0], a[1]);
                0
            }
            0x161e6c => {
                self.f_161e6c(a[0], a[1]);
                0
            }
            0x161f00 => self.f_161f00(a[0], a[1]),
            0x162118 => {
                self.f_162118(a[0], a[1]);
                0
            }
            0x165b48 => {
                self.f_165b48(a[0], a[1], a[2]);
                0
            }
            0x166014 => {
                self.f_166014(a[0], a[1]);
                0
            }
            0x166034 => {
                self.f_166034(a[0], a[1]);
                0
            }
            0x16605c => self.f_16605c(a[0], a[1]),
            0x166078 => self.f_166078(a[0]),
            0x1660d0 => self.f_1660d0(a[0]),
            0x16610c => self.f_16610c(a[0]),
            0x16622c => self.f_16622c(),
            0x16639c => {
                self.f_16639c(a[0], a[1]);
                0
            }
            0x166410 => {
                self.f_166410();
                0
            }
            0x166548 => {
                self.f_166548(a[0]);
                0
            }
            0x16658c => self.f_16658c(),
            0x166944 => self.f_166944(a[0]),
            0x1669c0 => {
                self.f_1669c0(a[0], a[1]);
                0
            }
            0x166aec => {
                self.f_166aec(a[0], a[1], a[2]);
                0
            }
            0x166ea0 => {
                self.f_166ea0(a[0], a[1], a[2]);
                0
            }
            0x1675e0 => {
                self.f_1675e0(a[0], a[1], a[2]);
                0
            }
            0x16797c => {
                self.f_16797c(a[0], a[1], a[2]);
                0
            }
            0x167f60 => {
                self.f_167f60(a[0], a[1], a[2]);
                0
            }
            0x16839c => {
                self.f_16839c(a[0], a[1], a[2]);
                0
            }
            0x1687d4 => {
                self.f_1687d4(a[0], a[1], a[2]);
                0
            }
            0x168bf0 => {
                self.f_168bf0(a[0], a[1], a[2]);
                0
            }
            0x169008 => {
                self.f_169008(a[0], a[1], a[2]);
                0
            }
            0x1693e0 => {
                self.f_1693e0(a[0], a[1], a[2]);
                0
            }
            0x1696b4 => {
                self.f_1696b4(a[0], a[1], a[2]);
                0
            }
            0x1699d0 => {
                self.f_1699d0(a[0], a[1], a[2]);
                0
            }
            0x16d768 => {
                self.f_16d768(a[0]);
                0
            }
            0x16df58 => self.f_16df58(a[0], a[1]),
            0x16e1f0 => {
                self.f_16e1f0(a[0], a[1]);
                0
            }
            0x16e24c => {
                self.f_16e24c(a[0]);
                0
            }
            0x16e2a0 => {
                self.f_16e2a0(a[0], a[1], a[2]);
                0
            }
            0x16e40c => self.f_16e40c(a[0], a[1]),
            0x16e44c => self.f_16e44c(a[0], a[1]),
            0x16e510 => {
                self.f_16e510(a[0]);
                0
            }
            0x16e54c => {
                self.f_16e54c(a[0]);
                0
            }
            0x16e6fc => {
                self.f_16e6fc(a[0]);
                0
            }
            0x16e778 => {
                self.f_16e778(a[0], a[1], a[2]);
                0
            }
            0x16e7fc => {
                self.f_16e7fc(a[0], a[1], a[2]);
                0
            }
            0x16e888 => {
                self.f_16e888(a[0], a[1], a[2]);
                0
            }
            0x16e968 => {
                self.f_16e968(a[0], a[1], a[2]);
                0
            }
            0x16e9c4 => {
                self.f_16e9c4(a[0], a[1], a[2]);
                0
            }
            0x16ea48 => {
                self.f_16ea48(a[0], a[1]);
                0
            }
            0x16eb68 => {
                self.f_16eb68(a[0]);
                0
            }
            0x16f2c4 => {
                self.f_16f2c4(a[0], a[1], a[2]);
                0
            }
            0x16f314 => self.f_16f314(a[0], a[1]).to_bits(),
            0x16f33c => {
                self.f_16f33c(a[0], a[1], a[2], f[0]);
                0
            }
            0x16f4d8 => {
                self.f_16f4d8(a[0], a[1]);
                0
            }
            0x16f7f4 => {
                self.f_16f7f4(a[0]);
                0
            }
            0x16fc88 => {
                self.f_16fc88(a[0], a[1]);
                0
            }
            0x1701ac => {
                self.f_1701ac(a[0], a[1]);
                0
            }
            0x1702bc => {
                self.f_1702bc(a[0], a[1]);
                0
            }
            0x1703a0 => {
                self.f_1703a0(a[0], a[1]);
                0
            }
            0x170454 => {
                self.f_170454(a[0], a[1]);
                0
            }
            0x1704c4 => {
                self.f_1704c4(a[0], a[1]);
                0
            }
            0x1704f4 => self.f_1704f4(a[0]),
            0x170540 => {
                self.f_170540(a[0], a[1]);
                0
            }
            0x170594 => {
                self.f_170594();
                0
            }
            0x170688 => {
                self.f_170688(a[0]);
                0
            }
            0x170880 => {
                self.f_170880(a[0]);
                0
            }
            0x170924 => {
                self.f_170924(a[0]);
                0
            }
            0x170dc0 => {
                self.f_170dc0(a[0], a[1], a[2], a[3], f[0]);
                0
            }
            0x170fa0 => {
                self.f_170fa0(a[0], a[1], a[2], a[3], f[0]);
                0
            }
            0x171a48 => self.f_171a48(a[0], a[1], a[2], a[3], a[4]),
            0x171eb4 => self.f_171eb4(a[0], a[1], a[2], a[3]),
            0x17208c => {
                self.f_17208c(a[0], a[1], a[2], f[0]);
                0
            }
            0x172110 => self.f_172110(a[0], a[1], a[2], a[3], f[0]),
            0x1723b4 => self.f_1723b4(a[0], a[1]),
            0x172488 => self.f_172488(a[0]),
            0x172604 => self.f_172604(a[0], a[1]),
            0x17290c => self.f_17290c(a[0], a[1]),
            0x17298c => self.f_17298c(a[0], a[1]),
            0x172b44 => self.f_172b44(a[0], a[1]),
            0x172c08 => self.f_172c08(a[0], a[1], a[2]),
            0x172ce4 => {
                self.f_172ce4(a[0], a[1], a[2], a[3]);
                0
            }
            0x172d54 => {
                self.f_172d54(a[0], a[1], a[2], a[3]);
                0
            }
            0x172dc4 => {
                self.f_172dc4(a[0], a[1], a[2], a[3]);
                0
            }
            0x172e34 => {
                self.f_172e34(a[0], a[1], a[2], a[3]);
                0
            }
            0x172ea4 => {
                self.f_172ea4(a[0], a[1], a[2], a[3]);
                0
            }
            0x172f14 => self.f_172f14(a[0]),
            0x17304c => {
                self.f_17304c(a[0], a[1]);
                0
            }
            0x1730a0 => self.f_1730a0(a[0], a[1]),
            0x1730f4 => {
                self.f_1730f4();
                0
            }
            0x173270 => self.f_173270(a[0], a[1], a[2]),
            0x1738d0 => self.f_1738d0(a[0], a[1], a[2]),
            0x173fd0 => self.f_173fd0(a[0], a[1], a[2]),
            0x173ff0 => self.f_173ff0(a[0], a[1], a[2]),
            0x174010 => self.f_174010(a[0], a[1], a[2]),
            0x174030 => self.f_174030(a[0], a[1], a[2], a[3]),
            0x1743b4 => self.f_1743b4(a[0], a[1]).to_bits(),
            0x17446c => {
                self.f_17446c(a[0], a[1], a[2], a[3], a[4]);
                0
            }
            0x1745f4 => {
                self.f_1745f4(a[0], a[1], a[2], a[3], a[4]);
                0
            }
            0x17470c => {
                self.f_17470c(a[0], a[1], a[2], a[3], a[4]);
                0
            }
            0x1747c8 => {
                self.f_1747c8(a[0], a[1], a[2], a[3], a[4]);
                0
            }
            0x1775c8 => self.f_1775c8(a[0]),
            0x1775fc => self.f_1775fc(a[0], a[1], a[2], f[0]),
            0x177a34 => {
                self.f_177a34(a[0], a[1], a[2], a[3], a[4]);
                0
            }
            0x177abc => self.f_177abc(a[0], a[1]),
            0x177c1c => self.f_177c1c(a[0], a[1]),
            0x177c68 => self.f_177c68(a[0], a[1], a[2], f[0]),
            0x177d3c => self.f_177d3c(a[0]),
            0x1782f4 => {
                self.f_1782f4(a[0]);
                0
            }
            0x1786b0 => {
                self.f_1786b0(a[0], a[1]);
                0
            }
            0x1787c4 => self.f_1787c4(a[0], f[0]),
            0x17882c => self.f_17882c(a[0], a[1]).to_bits(),
            0x178868 => {
                self.f_178868(a[0]);
                0
            }
            0x179298 => {
                self.f_179298(a[0], a[1], a[2], f[0]);
                0
            }
            0x179320 => {
                self.f_179320(a[0], a[1], a[2], f[0]);
                0
            }
            0x1798a0 => {
                self.f_1798a0(a[0]);
                0
            }
            0x179a84 => self.f_179a84(a[0], a[1]),
            0x179b44 => self.f_179b44(a[0]),
            0x179fc4 => self.f_179fc4(f[0]),
            0x17a040 => {
                self.f_17a040(a[0], f[0], f[1]);
                0
            }
            0x17a508 => {
                self.f_17a508(a[0], a[1], a[2]);
                0
            }
            0x17a930 => {
                self.f_17a930(a[0] as u64, a[1] as u64, a[2], a[3], a[4], a[5]);
                0
            }
            0x17ac78 => self.f_17ac78(a[0], a[1], a[2], a[3], a[4], a[5], a[6], f[0], f[1]),
            0x17acdc => self.f_17acdc(a[0], a[1], a[2], a[3], a[4], a[5], a[6], f[0], f[1]),
            0x17b094 => {
                self.f_17b094(a[0], a[1], a[2]);
                0
            }
            0x17b0b8 => {
                self.f_17b0b8(a[0], a[1]);
                0
            }
            0x17b0d8 => {
                self.f_17b0d8(a[0], a[1], f[0], f[1]);
                0
            }
            0x17b0fc => {
                self.f_17b0fc(a[0], a[1], a[2]);
                0
            }
            0x17b110 => {
                self.f_17b110(a[0], a[1]);
                0
            }
            0x17b240 => self.f_17b240(a[0]).to_bits(),
            0x17b3e8 => {
                self.f_17b3e8(a[0], a[1]);
                0
            }
            0x17b534 => {
                self.f_17b534(a[0], a[1], a[2], a[3] as u64, f[0]);
                0
            }
            0x17b808 => self.f_17b808(a[0], a[1], a[2], a[3] as u64),
            0x17b8c0 => self.f_17b8c0(a[0], a[1], a[2], a[3] as u64),
            0x17bd20 => {
                self.f_17bd20(a[0], a[1]);
                0
            }
            0x17bd88 => self.f_17bd88(a[0], f[0], f[1]),
            0x17bdb0 => {
                self.f_17bdb0(a[0], a[1], f[0]);
                0
            }
            0x17be34 => {
                self.f_17be34(a[0], a[1], f[0]);
                0
            }
            0x17c89c => {
                self.f_17c89c(a[0]);
                0
            }
            0x17c8bc => {
                self.f_17c8bc(a[0], a[1], a[2], a[3]);
                0
            }
            0x17c930 => {
                self.f_17c930(a[0], a[1], a[2], a[3]);
                0
            }
            0x17c958 => self.f_17c958(a[0]),
            0x17c9c8 => self.f_17c9c8(a[0]),
            0x17ca38 => self.f_17ca38(a[0], a[1]),
            0x17cc20 => self.f_17cc20(a[0]),
            0x17cd70 => self.f_17cd70(a[0], a[1]),
            0x17cdd0 => self.f_17cdd0(a[0]),
            0x17cfa4 => self.f_17cfa4(a[0], a[1], a[2]),
            0x17eff0 => {
                self.f_17eff0(a[0] as u64, a[1], a[2], a[3]);
                0
            }
            0x17f27c => {
                self.f_17f27c(a[0] as u64, a[1], a[2], a[3], a[4], a[5]);
                0
            }
            0x17f78c => {
                self.f_17f78c(a[0], a[1], a[2], f[0], f[1]);
                0
            }
            0x17f864 => {
                self.f_17f864(a[0], a[1], a[2], f[0], f[1]);
                0
            }
            0x17f93c => {
                self.f_17f93c(a[0], a[1], a[2] as u64, a[3], f[0]);
                0
            }
            0x184630 => {
                self.f_184630(a[0], a[1], a[2], a[3]);
                0
            }
            0x18a124 => {
                self.f_18a124(a[0], a[1], a[2], a[3]);
                0
            }
            0x18a214 => {
                self.f_18a214(a[0], a[1], a[2], f[0]);
                0
            }
            0x18a2a4 => {
                self.f_18a2a4(a[0], a[1], a[2], a[3]);
                0
            }
            0x18a384 => self.f_18a384(a[0]).to_bits(),
            0x18a3c0 => {
                self.f_18a3c0(a[0], f[0]);
                0
            }
            0x18a420 => {
                self.f_18a420(a[0], a[1], a[2], a[3]);
                0
            }
            0x18a5ac => {
                self.f_18a5ac(a[0], a[1], a[2], f[0], f[1], f[2]);
                0
            }
            0x18a5d0 => {
                self.f_18a5d0(a[0], a[1], a[2], f[0], f[1], f[2]);
                0
            }
            0x18a5d8 => {
                self.f_18a5d8(a[0]);
                0
            }
            0x18a5e8 => {
                self.f_18a5e8(a[0]);
                0
            }
            0x18a5fc => {
                self.f_18a5fc(a[0], a[1], a[2]);
                0
            }
            0x18a634 => {
                self.f_18a634(a[0], a[1], a[2]);
                0
            }
            0x18a670 => {
                self.f_18a670(a[0], a[1], a[2]);
                0
            }
            0x18a6a8 => {
                self.f_18a6a8(a[0], a[1], a[2]);
                0
            }
            0x18a6e4 => {
                self.f_18a6e4(f[0], f[1], f[2]);
                0
            }
            0x18a784 => {
                self.f_18a784(a[0]);
                0
            }
            0x18a7d4 => {
                self.f_18a7d4(a[0], a[1]);
                0
            }
            0x18a8d0 => {
                self.f_18a8d0(a[0], a[1], a[2], a[3]);
                0
            }
            0x18aa58 => {
                self.f_18aa58(a[0], a[1], a[2], a[3]);
                0
            }
            0x18adac => {
                self.f_18adac(a[0]);
                0
            }
            0x18b030 => {
                self.f_18b030(a[0], a[1], a[2], a[3]);
                0
            }
            0x18d0f8 => {
                self.f_18d0f8(a[0], a[1], a[2], a[3]);
                0
            }
            0x18d59c => {
                self.f_18d59c(a[0], a[1], a[2], a[3]);
                0
            }
            0x18d9d4 => {
                self.f_18d9d4(a[0], a[1], a[2], a[3]);
                0
            }
            0x18e13c => {
                self.f_18e13c(a[0], a[1]);
                0
            }
            0x18e504 => {
                self.f_18e504(a[0]);
                0
            }
            0x18e568 => {
                self.f_18e568(a[0]);
                0
            }
            0x18e5cc => {
                self.f_18e5cc(a[0]);
                0
            }
            0x18f510 => {
                self.f_18f510(a[0] as u64, a[1], a[2], a[3], a[4], a[5]);
                0
            }
            0x18fea0 => self.f_18fea0(a[0], a[1], a[2], a[3]),
            0x1901b8 => self.f_1901b8(a[0], a[1], a[2], a[3]),
            0x1902b0 => self.f_1902b0(a[0], a[1], a[2], a[3]),
            0x1904bc => {
                self.f_1904bc(a[0], a[1]);
                0
            }
            0x19068c => self.f_19068c(a[0], a[1], a[2]),
            0x190aa8 => self.f_190aa8(a[0], a[1]),
            0x190eec => {
                self.f_190eec(a[0]);
                0
            }
            0x191f2c => self.f_191f2c(a[0]),
            0x192e6c => self.f_192e6c(a[0]),
            0x192fdc => self.f_192fdc(a[0]),
            0x1939c0 => self.f_1939c0(a[0]),
            0x193a54 => self.f_193a54(a[0]),
            0x193cec => self.f_193cec(a[0]),
            0x1940d0 => self.f_1940d0(a[0]),
            0x1944e0 => self.f_1944e0(a[0]),
            0x196dc8 => self.f_196dc8(a[0]),
            0x1990a8 => self.f_1990a8(a[0]),
            0x19b078 => self.f_19b078(a[0]),
            0x19e258 => self.f_19e258(a[0]),
            0x1a16b8 => self.f_1a16b8(a[0]),
            0x1a17bc => self.f_1a17bc(a[0]),
            0x1a1f88 => self.f_1a1f88(a[0]),
            0x1a3358 => self.f_1a3358(a[0]),
            0x1a5ca0 => self.f_1a5ca0(a[0], a[1]),
            0x1a5fc0 => {
                self.f_1a5fc0(a[0]);
                0
            }
            0x1a6104 => {
                self.f_1a6104(a[0] as u64, a[1]);
                0
            }
            0x1a6a88 => {
                self.f_1a6a88(a[0] as u64, a[1]);
                0
            }
            0x1a7204 => {
                self.f_1a7204(a[0] as u64, a[1]);
                0
            }
            0x1a7824 => {
                self.f_1a7824(a[0] as u64, a[1]);
                0
            }
            0x1a7dfc => self.f_1a7dfc(a[0]),
            0x1a7f74 => {
                self.f_1a7f74(a[0]);
                0
            }
            0x1a891c => self.f_1a891c(a[0]),
            0x1a8c3c => {
                self.f_1a8c3c(a[0]);
                0
            }
            0x1a97a0 => self.f_1a97a0(a[0], a[1]),
            0x1a9978 => self.f_1a9978(a[0], a[1]),
            0x1aab90 => {
                self.f_1aab90(a[0], a[1], a[2], a[3]);
                0
            }
            0x1aaea8 => {
                self.f_1aaea8(a[0], a[1], a[2], a[3], a[4]);
                0
            }
            0x1ac640 => self.f_1ac640(a[0], a[1]),
            0x1ac708 => {
                self.f_1ac708(a[0]);
                0
            }
            0x1acc78 => {
                self.f_1acc78(a[0], a[1]);
                0
            }
            0x1ae69c => self.f_1ae69c(a[0], a[1], a[2], a[3], a[4], a[5], a[6]),
            0x1ae7f0 => {
                self.f_1ae7f0();
                0
            }
            0x1ae8e0 => {
                self.f_1ae8e0(a[0], a[1], a[2], a[3], a[4], f[0], f[1]);
                0
            }
            0x1aea04 => self.f_1aea04(a[0], a[1], a[2], a[3], a[4], a[5], f[0], f[1]),
            0x1aeb30 => self.f_1aeb30(a[0], a[1]).to_bits(),
            0x1af48c => self.f_1af48c(a[0]),
            0x1af4e4 => self.f_1af4e4(a[0]),
            0x1af570 => self.f_1af570(a[0], a[1]),
            0x1af68c => self.f_1af68c(a[0], a[1]),
            0x1afd44 => self.f_1afd44(a[0], a[1], a[2]),
            0x1afe78 => self.f_1afe78(a[0], a[1], a[2]),
            0x1aff88 => self.f_1aff88(a[0], a[1], a[2]),
            0x1b0098 => {
                self.f_1b0098();
                0
            }
            0x1b0338 => self.f_1b0338(a[0], a[1]),
            0x1b0410 => self.f_1b0410(a[0], a[1]),
            0x1b1ab0 => {
                self.f_1b1ab0(a[0]);
                0
            }
            0x1b2f7c => {
                self.f_1b2f7c(a[0], a[1]);
                0
            }
            0x1b3310 => {
                self.f_1b3310(a[0]);
                0
            }
            0x1b34d4 => {
                self.f_1b34d4(a[0]);
                0
            }
            0x1b3794 => {
                self.f_1b3794(a[0]);
                0
            }
            0x1b39c0 => {
                self.f_1b39c0(a[0]);
                0
            }
            0x1b3a38 => {
                self.f_1b3a38(a[0]);
                0
            }
            0x1b3ad0 => {
                self.f_1b3ad0(a[0]);
                0
            }
            0x1b3b68 => {
                self.f_1b3b68(a[0]);
                0
            }
            0x1b3bd0 => {
                self.f_1b3bd0(a[0]);
                0
            }
            0x1b3c38 => self.f_1b3c38(a[0], a[1]),
            0x1b3e10 => self.f_1b3e10(a[0], a[1]),
            0x1b3fec => self.f_1b3fec(a[0], a[1]),
            0x1b4068 => {
                self.f_1b4068(a[0]);
                0
            }
            0x1b51e4 => {
                self.f_1b51e4(a[0]);
                0
            }
            0x1b5430 => {
                self.f_1b5430();
                0
            }
            0x1b7f60 => self.f_1b7f60(a[0], a[1]),
            0x1b8084 => self.f_1b8084(a[0], a[1]),
            0x1b87e0 => self.f_1b87e0(a[0]),
            0x1bb208 => {
                self.f_1bb208(a[0]);
                0
            }
            0x1bb310 => {
                self.f_1bb310(a[0]);
                0
            }
            0x1bbb2c => self.f_1bbb2c(),
            0x1bbb70 => self.f_1bbb70(a[0], a[1]),
            0x1bc058 => self.f_1bc058(a[0]),
            0x1bd234 => self.f_1bd234(a[0]),
            0x1be5ec => self.f_1be5ec(a[0]),
            0x1beb60 => self.f_1beb60(a[0]),
            0x1bf22c => self.f_1bf22c(a[0]),
            0x1bfed4 => self.f_1bfed4(a[0]),
            0x1c0b78 => {
                self.f_1c0b78(a[0], a[1], a[2], a[3], a[4], a[5]);
                0
            }
            0x1c0d0c => {
                self.f_1c0d0c();
                0
            }
            0x1c131c => {
                self.f_1c131c(a[0], a[1], a[2]);
                0
            }
            0x1c4044 => {
                self.f_1c4044();
                0
            }
            0x1c4078 => self.f_1c4078(a[0], a[1], a[2], a[3]),
            0x1c467c => {
                self.f_1c467c(a[0], a[1]);
                0
            }
            0x1c4754 => {
                self.f_1c4754(a[0]);
                0
            }
            0x1c47bc => {
                self.f_1c47bc(a[0]);
                0
            }
            0x1c4808 => {
                self.f_1c4808(a[0]);
                0
            }
            0x1c4830 => {
                self.f_1c4830();
                0
            }
            0x1c484c => {
                self.f_1c484c();
                0
            }
            0x1c4878 => self.f_1c4878(a[0], a[1], a[2], a[3]),
            0x1c4924 => {
                self.f_1c4924(a[0]);
                0
            }
            0x1c49d4 => {
                self.f_1c49d4(a[0], a[1]);
                0
            }
            0x1c4cd4 => self.f_1c4cd4(a[0], a[1]),
            0x1c4e30 => {
                self.f_1c4e30(a[0]);
                0
            }
            0x1c4e64 => {
                self.f_1c4e64();
                0
            }
            0x1c4ea8 => {
                self.f_1c4ea8();
                0
            }
            0x1c4edc => {
                self.f_1c4edc();
                0
            }
            0x1c4ef8 => {
                self.f_1c4ef8();
                0
            }
            0x1c4f14 => {
                self.f_1c4f14();
                0
            }
            0x1c4f30 => self.f_1c4f30(a[0], a[1]),
            0x1c4fd4 => self.f_1c4fd4(a[0], a[1]),
            0x1c50d0 => {
                self.f_1c50d0(a[0]);
                0
            }
            0x1c50e0 => {
                self.f_1c50e0(a[0]);
                0
            }
            0x1c50f4 => self.f_1c50f4(a[0]),
            0x1c5218 => {
                self.f_1c5218();
                0
            }
            0x1c5250 => {
                self.f_1c5250();
                0
            }
            0x1c5360 => {
                self.f_1c5360();
                0
            }
            0x1c5368 => {
                self.f_1c5368();
                0
            }
            0x1c5370 => self.f_1c5370(a[0]),
            0x1c53f4 => self.f_1c53f4(a[0]),
            0x1c5440 => self.f_1c5440(a[0], a[1], a[2]),
            0x1c5464 => self.f_1c5464(),
            0x1c54b4 => self.f_1c54b4(),
            0x1c54f0 => self.f_1c54f0(a[0], a[1]),
            0x1c5578 => self.f_1c5578(a[0]),
            0x1c5628 => self.f_1c5628(a[0]),
            0x1c56b8 => self.f_1c56b8(a[0], a[1], a[2]),
            0x1c574c => self.f_1c574c(a[0], a[1], a[2], a[3]),
            0x1c5864 => self.f_1c5864(a[0], a[1], a[2]),
            0x1c5930 => self.f_1c5930(a[0], a[1], a[2]),
            0x1c5a18 => self.f_1c5a18(a[0]),
            0x1c5a5c => self.f_1c5a5c(a[0]),
            0x1c5bb0 => {
                self.f_1c5bb0(a[0], a[1]);
                0
            }
            0x1c5c08 => {
                self.f_1c5c08();
                0
            }
            0x1c5c2c => {
                self.f_1c5c2c();
                0
            }
            0x1c5cbc => {
                self.f_1c5cbc();
                0
            }
            0x1c5d10 => {
                self.f_1c5d10(a[0], a[1]);
                0
            }
            0x1c5f44 => {
                self.f_1c5f44(a[0]);
                0
            }
            0x1c639c => {
                self.f_1c639c(a[0], a[1]);
                0
            }
            0x1c6408 => self.f_1c6408(a[0], a[1]),
            0x1c6770 => {
                self.f_1c6770(a[0], a[1]);
                0
            }
            0x1c67d8 => self.f_1c67d8(a[0], a[1]),
            0x1c69ec => {
                self.f_1c69ec(a[0], a[1]);
                0
            }
            0x1c6a58 => self.f_1c6a58(a[0], a[1]),
            0x1c6df4 => {
                self.f_1c6df4(a[0], a[1]);
                0
            }
            0x1c6e5c => self.f_1c6e5c(a[0], a[1]),
            0x1c70d4 => {
                self.f_1c70d4(a[0], a[1]);
                0
            }
            0x1c7140 => self.f_1c7140(a[0], a[1]),
            0x1c7268 => {
                self.f_1c7268(a[0], a[1]);
                0
            }
            0x1c72d4 => self.f_1c72d4(a[0], a[1]),
            0x1c74ec => {
                self.f_1c74ec(a[0], a[1]);
                0
            }
            0x1c7558 => self.f_1c7558(a[0], a[1]),
            0x1c7770 => {
                self.f_1c7770();
                0
            }
            0x1c7780 => self.f_1c7780(a[0], a[1]),
            0x1c77ec => self.f_1c77ec(a[0], a[1]),
            0x1c801c => {
                self.f_1c801c();
                0
            }
            0x1c8060 => {
                self.f_1c8060(a[0], a[1], a[2], a[3]);
                0
            }
            0x1c80dc => self.f_1c80dc(a[0], a[1]),
            0x1c8938 => self.f_1c8938(a[0], a[1], a[2]),
            0x1c8b8c => self.f_1c8b8c(a[0], a[1], a[2]),
            0x1c8d44 => {
                self.f_1c8d44(a[0], a[1]);
                0
            }
            0x1c8dc4 => self.f_1c8dc4(),
            0x1c8df0 => self.f_1c8df0(a[0], a[1]),
            0x1c8e44 => {
                self.f_1c8e44(a[0], a[1], a[2]);
                0
            }
            0x1c8ed4 => {
                self.f_1c8ed4();
                0
            }
            0x1c8f00 => {
                self.f_1c8f00();
                0
            }
            0x1c8f30 => {
                self.f_1c8f30();
                0
            }
            0x1c8f60 => {
                self.f_1c8f60(a[0]);
                0
            }
            0x1c9040 => {
                self.f_1c9040(a[0], a[1], a[2], a[3] as u64, a[4] as u64, a[5] as u64, a[6] as u64, a[7] as u64, f[0], f[1], f[2], f[3], f[4], f[5], f[6])
            }
            0x1c9720 => self.f_1c9720(a[0], a[1]),
            0x1c9bcc => {
                self.f_1c9bcc();
                0
            }
            0x1c9cdc => {
                self.f_1c9cdc();
                0
            }
            0x1c9d8c => self.f_1c9d8c(a[0], a[1], a[2]),
            0x1c9e64 => self.f_1c9e64(a[0]),
            0x1c9ecc => self.f_1c9ecc(a[0], a[1], a[2]),
            0x1ca370 => {
                self.f_1ca370();
                0
            }
            0x1ca38c => self.f_1ca38c(),
            0x1ca3bc => {
                self.f_1ca3bc(a[0]);
                0
            }
            0x1ca5cc => {
                self.f_1ca5cc();
                0
            }
            0x1ca6ac => self.f_1ca6ac(),
            0x1caa08 => {
                self.f_1caa08(a[0]);
                0
            }
            0x1caa20 => {
                self.f_1caa20(a[0]);
                0
            }
            0x1caa28 => self.f_1caa28(a[0], a[1]),
            0x1caa58 => {
                self.f_1caa58(a[0], a[1]);
                0
            }
            0x1caa9c => self.f_1caa9c(a[0], a[1]),
            0x1caae8 => {
                self.f_1caae8(a[0], a[1]);
                0
            }
            0x1cab10 => self.f_1cab10(a[0], a[1], a[2], a[3]),
            0x1caba0 => {
                self.f_1caba0(a[0]);
                0
            }
            0x1cabf8 => self.f_1cabf8(a[0]),
            0x1cadcc => self.f_1cadcc(a[0]),
            0x1cade0 => self.f_1cade0(a[0]),
            0x1cae40 => self.f_1cae40(a[0]),
            0x1caffc => {
                self.f_1caffc(a[0], a[1], a[2], a[3], a[4], a[5]);
                0
            }
            0x1cb0a4 => self.f_1cb0a4(a[0], a[1], a[2], a[3], a[4], a[5], a[6], a[7]),
            0x1cb1ec => self.f_1cb1ec(a[0], a[1], a[2]),
            0x1cb25c => self.f_1cb25c(a[0]),
            0x1cb298 => self.f_1cb298(a[0]),
            0x1cb384 => {
                self.f_1cb384(a[0]);
                0
            }
            0x1cb3f4 => {
                self.f_1cb3f4(a[0], a[1], a[2], a[3]);
                0
            }
            0x1cb418 => self.f_1cb418(a[0], a[1], a[2], a[3], a[4], a[5]),
            0x1cb490 => self.f_1cb490(a[0]),
            0x1cb5f4 => {
                self.f_1cb5f4(a[0], a[1], a[2], a[3], a[4]);
                0
            }
            0x1cb6e8 => {
                self.f_1cb6e8(a[0], a[1]);
                0
            }
            0x1cbd70 => self.f_1cbd70(a[0]),
            0x1cbe08 => self.f_1cbe08(a[0]),
            0x1cbe54 => {
                self.f_1cbe54(a[0]);
                0
            }
            0x1cc2c0 => self.f_1cc2c0(a[0], a[1], a[2], a[3], a[4], a[5], a[6], a[7]),
            0x1cc3dc => self.f_1cc3dc(a[0], a[1], a[2], a[3], a[4]),
            0x1cc3fc => {
                self.f_1cc3fc(a[0], a[1], a[2], a[3], a[4]);
                0
            }
            0x1cc418 => {
                self.f_1cc418(a[0], a[1]);
                0
            }
            0x1cc434 => {
                self.f_1cc434(a[0]);
                0
            }
            0x1cc43c => self.f_1cc43c(a[0]),
            0x1cc470 => {
                self.f_1cc470(a[0]);
                0
            }
            0x1cc47c => self.f_1cc47c(a[0]),
            0x1cc4cc => self.f_1cc4cc(a[0]),
            0x1cc51c => self.f_1cc51c(a[0]),
            0x1cc5f4 => self.f_1cc5f4(a[0]),
            0x1cc998 => self.f_1cc998(a[0], a[1], a[2], a[3], a[4], a[5], a[6], a[7]),
            0x1ccac8 => {
                self.f_1ccac8(a[0], a[1], a[2], a[3]);
                0
            }
            0x1ccb14 => {
                self.f_1ccb14(a[0]);
                0
            }
            0x1ccb2c => self.f_1ccb2c(a[0]),
            0x1ccc90 => {
                self.f_1ccc90(a[0], a[1], a[2]);
                0
            }
            0x1ccecc => {
                self.f_1ccecc();
                0
            }
            0x1cd448 => {
                self.f_1cd448(a[0], a[1]);
                0
            }
            0x1cd604 => self.f_1cd604(a[0], a[1], a[2]),
            0x1cd708 => self.f_1cd708(a[0], a[1] as u64, a[2], a[3], a[4], a[5], a[6], a[7]),
            0x1cd75c => self.f_1cd75c(a[0], a[1], a[2] as u64),
            0x1cd8b4 => self.f_1cd8b4(a[0], a[1], a[2], a[3], a[4], a[5], a[6], a[7]),
            0x1cd968 => self.f_1cd968(a[0], a[1], a[2], a[3], a[4], a[5]),
            0x1cd9b8 => self.f_1cd9b8(a[0], a[1], a[2], a[3]),
            0x1cd9f0 => self.f_1cd9f0(a[0], a[1], a[2], a[3], a[4]),
            0x1cda34 => self.f_1cda34(a[0], a[1], a[2], a[3], a[4], a[5], a[6], a[7]),
            0x1cdaac => self.f_1cdaac(a[0], a[1], a[2], a[3], a[4]),
            0x1cdaec => self.f_1cdaec(a[0], a[1], a[2]),
            0x1cdb18 => self.f_1cdb18(a[0], a[1]),
            0x1cdbb4 => self.f_1cdbb4(a[0], a[1], a[2], a[3], a[4], a[5], a[6]),
            0x1cde60 => {
                self.f_1cde60(a[0]);
                0
            }
            0x1cde9c => {
                self.f_1cde9c();
                0
            }
            0x1cdea8 => self.f_1cdea8(a[0], a[1]),
            0x1ce1ac => self.f_1ce1ac(a[0]),
            0x1ce1fc => self.f_1ce1fc(a[0], a[1], a[2]),
            0x1ce300 => {
                self.f_1ce300(a[0], a[1], a[2], a[3]);
                0
            }
            0x1ce410 => self.f_1ce410(),
            0x1ce420 => {
                self.f_1ce420();
                0
            }
            0x1ce488 => {
                self.f_1ce488(a[0], a[1], a[2], a[3], a[4], a[5]);
                0
            }
            0x1ce6f8 => {
                self.f_1ce6f8(a[0]);
                0
            }
            0x1ce7b8 => self.f_1ce7b8(),
            0x1ce850 => self.f_1ce850(a[0]),
            0x1cecd8 => self.f_1cecd8(a[0], a[1], a[2], a[3], a[4], a[5], a[6], a[7]),
            0x1cf980 => {
                self.f_1cf980(a[0], a[1], a[2], a[3], a[4], a[5], a[6]);
                0
            }
            0x1cfcc8 => self.f_1cfcc8(a[0], a[1], a[2]),
            0x1cfd90 => self.f_1cfd90(a[0], a[1], a[2], a[3], a[4], a[5]),
            0x1d0168 => self.f_1d0168(a[0], a[1], a[2], a[3], a[4], a[5]),
            0x1d1e20 => {
                self.f_1d1e20(a[0], a[1], a[2]);
                0
            }
            0x1d1ec0 => self.f_1d1ec0(a[0], a[1], a[2]),
            0x1d1ee0 => {
                self.f_1d1ee0(a[0], a[1]);
                0
            }
            0x1d1ef0 => self.f_1d1ef0(a[0], a[1], a[2]),
            0x1d1f10 => self.f_1d1f10(a[0], a[1]),
            0x1d1f20 => {
                self.f_1d1f20(a[0]);
                0
            }
            0x1d1f30 => {
                self.f_1d1f30(a[0]);
                0
            }
            0x1d1f40 => self.f_1d1f40(a[0]),
            0x1d1f50 => self.f_1d1f50(a[0]),
            0x1d1f60 => self.f_1d1f60(a[0], a[1], a[2]),
            0x1d1f70 => self.f_1d1f70(a[0]),
            0x1d1f80 => self.f_1d1f80(a[0]),
            0x1d1f90 => self.f_1d1f90(a[0]),
            0x1d1fe0 => self.f_1d1fe0(a[0]),
            0x1d1ff0 => {
                self.f_1d1ff0(a[0]);
                0
            }
            0x1d2000 => self.f_1d2000(a[0], a[1]),
            0x1d2020 => {
                self.f_1d2020();
                0
            }
            0x1d2030 => {
                self.f_1d2030(a[0]);
                0
            }
            0x1d2070 => self.f_1d2070(a[0], a[1]),
            0x1d2090 => {
                self.f_1d2090(a[0]);
                0
            }
            0x1d20d0 => self.f_1d20d0(),
            0x1d20e0 => self.f_1d20e0(a[0], a[1]),
            0x1d2120 => self.f_1d2120(a[0]),
            0x1d21e0 => self.f_1d21e0(a[0]),
            0x1d21f0 => self.f_1d21f0(a[0]),
            0x1d2200 => self.f_1d2200(a[0]),
            0x1d2210 => self.f_1d2210(a[0]),
            0x1d2220 => self.f_1d2220(a[0]),
            0x1d2230 => self.f_1d2230(a[0]),
            0x1d2460 => {
                self.f_1d2460();
                0
            }
            0x1d2550 => {
                self.f_1d2550();
                0
            }
            0x1d2580 => self.f_1d2580(a[0]),
            0x1d25a0 => self.f_1d25a0(a[0], a[1]),
            0x1d25b0 => self.f_1d25b0(a[0], a[1]),
            0x1d25c0 => {
                self.f_1d25c0();
                0
            }
            0x1d25d0 => {
                self.f_1d25d0();
                0
            }
            0x1d25e0 => self.f_1d25e0(a[0], a[1]),
            0x1d25f0 => self.f_1d25f0(a[0]),
            0x1d2660 => {
                self.f_1d2660();
                0
            }
            0x1d26a0 => self.f_1d26a0(),
            0x1d29f8 => {
                self.f_1d29f8(a[0]);
                0
            }
            0x1d2a60 => {
                self.f_1d2a60(a[0]);
                0
            }
            0x1d2ac8 => self.f_1d2ac8(a[0]),
            0x1d2b30 => self.f_1d2b30(a[0]),
            0x1d2b98 => self.f_1d2b98(a[0], a[1], a[2]),
            0x1d3c90 => {
                self.f_1d3c90(a[0], a[1]);
                0
            }
            0x1d3cb0 => {
                self.f_1d3cb0(a[0], a[1]);
                0
            }
            0x1d3cc0 => self.f_1d3cc0(a[0]),
            0x1d3d08 => {
                self.f_1d3d08();
                0
            }
            0x1d3fa8 => {
                self.f_1d3fa8();
                0
            }
            0x1d4010 => {
                self.f_1d4010(a[0], a[1], a[2]);
                0
            }
            0x1d4068 => self.f_1d4068(a[0], a[1], a[2], a[3], a[4], a[5], a[6]),
            0x1d41a0 => self.f_1d41a0(a[0], a[1], a[2], a[3], a[4], a[5]),
            0x1d41e0 => self.f_1d41e0(a[0], a[1], a[2], a[3], a[4], a[5]),
            0x1d4220 => self.f_1d4220(),
            0x1d4340 => {
                self.f_1d4340(a[0], a[1]);
                0
            }
            0x1d43f0 => {
                self.f_1d43f0();
                0
            }
            0x1d45d8 => self.f_1d45d8(a[0]),
            0x1d4680 => {
                self.f_1d4680(a[0]);
                0
            }
            0x1d46a0 => self.f_1d46a0(a[0]),
            0x1d4710 => {
                self.f_1d4710(a[0]);
                0
            }
            0x1d47c8 => self.f_1d47c8(a[0], a[1]),
            0x1d4980 => self.f_1d4980(a[0], a[1]),
            0x1d49d0 => self.f_1d49d0(a[0], a[1]),
            0x1d4a80 => self.f_1d4a80(a[0], a[1], a[2]),
            0x1d4bc0 => {
                self.f_1d4bc0(a[0]);
                0
            }
            0x1d4c50 => self.f_1d4c50(a[0], a[1], a[2], a[3], a[4], a[5], a[6], a[7]),
            0x1d4e40 => self.f_1d4e40(a[0]),
            0x1d5318 => self.f_1d5318(),
            0x1d5388 => self.f_1d5388(a[0]),
            0x1d53c0 => self.f_1d53c0(),
            0x1d53c8 => {
                self.f_1d53c8();
                0
            }
            0x1d53d0 => {
                self.f_1d53d0(a[0]);
                0
            }
            0x1d53d8 => self.f_1d53d8(),
            0x1d5520 => self.f_1d5520(),
            0x1d55c0 => self.f_1d55c0(a[0], a[1], a[2] as u64, a[3] as u64, a[4] as u64, a[5] as u64, a[6] as u64, a[7] as u64),
            0x1d5780 => self.f_1d5780(a[0]),
            0x1d5878 => self.f_1d5878(a[0], a[1], a[2]),
            0x1d59c8 => {
                self.f_1d59c8(a[0]);
                0
            }
            0x1d5a60 => self.f_1d5a60(a[0], a[1], a[2]),
            0x1d5c08 => self.f_1d5c08(a[0], a[1], a[2]),
            0x1d60b8 => self.f_1d60b8(a[0]),
            0x1d6128 => self.f_1d6128(a[0]),
            0x1d6290 => self.f_1d6290(),
            0x1d6390 => self.f_1d6390(),
            0x1d6620 => self.f_1d6620(a[0], a[1], a[2], a[3]),
            0x1d6820 => self.f_1d6820(a[0], a[1], a[2]),
            0x1d6fb0 => self.f_1d6fb0(a[0]),
            0x1d7340 => {
                self.f_1d7340(a[0], a[1], a[2]);
                0
            }
            0x1d7370 => {
                self.f_1d7370(a[0], a[1], a[2], f[0]);
                0
            }
            0x1d7400 => {
                self.f_1d7400(a[0], a[1], a[2], f[0]);
                0
            }
            0x1d7438 => {
                self.f_1d7438(a[0], a[1], a[2], f[0]);
                0
            }
            0x1d7558 => {
                self.f_1d7558(a[0], a[1], a[2]);
                0
            }
            0x1d7570 => {
                self.f_1d7570(a[0], a[1], a[2]);
                0
            }
            0x1d75a0 => {
                self.f_1d75a0(a[0], a[1], a[2], f[0]);
                0
            }
            0x1d75b8 => {
                self.f_1d75b8(a[0], a[1], a[2]);
                0
            }
            0x1d75e8 => {
                self.f_1d75e8(a[0], a[1], f[0]);
                0
            }
            0x1d7660 => {
                self.f_1d7660(a[0], a[1], a[2], a[3], f[0]);
                0
            }
            0x1d7700 => {
                self.f_1d7700(a[0], a[1], f[0]);
                0
            }
            0x1d77a8 => {
                self.f_1d77a8(a[0], a[1], f[0]);
                0
            }
            0x1d7850 => {
                self.f_1d7850(a[0], a[1], f[0]);
                0
            }
            0x1d7a20 => {
                self.f_1d7a20(a[0], a[1], a[2], a[3]);
                0
            }
            0x1d7ae0 => {
                self.f_1d7ae0(a[0], a[1], a[2], a[3], a[4]);
                0
            }
            0x1d7c50 => {
                self.f_1d7c50(a[0], a[1], a[2], a[3], a[4], f[0], f[1], f[2]);
                0
            }
            0x1d7e80 => {
                self.f_1d7e80(a[0], a[1]);
                0
            }
            0x1d8080 => self.f_1d8080(a[0], a[1], a[2]),
            0x1d8088 => {
                self.f_1d8088(a[0]);
                0
            }
            0x1d8130 => {
                self.f_1d8130(a[0]);
                0
            }
            0x1d8380 => {
                self.f_1d8380(a[0]);
                0
            }
            0x1d8420 => {
                self.f_1d8420();
                0
            }
            0x1d84b8 => {
                self.f_1d84b8();
                0
            }
            0x1d8648 => self.f_1d8648(),
            0x1d8790 => self.f_1d8790(a[0], a[1]),
            0x1d8a80 => self.f_1d8a80(a[0]),
            0x1d8bf0 => self.f_1d8bf0(),
            0x1d8fa0 => self.f_1d8fa0(a[0], a[1], a[2], a[3]),
            0x1d9608 => self.f_1d9608(),
            0x1d9818 => self.f_1d9818(a[0]),
            0x1d98b8 => self.f_1d98b8(a[0]),
            0x1d9928 => self.f_1d9928(a[0]),
            0x1d9a98 => self.f_1d9a98(a[0]),
            0x1d9d80 => self.f_1d9d80(a[0]),
            0x1da0c8 => self.f_1da0c8(),
            0x1da180 => self.f_1da180(),
            0x1da3d8 => self.f_1da3d8(a[0]),
            0x1da938 => self.f_1da938(a[0], a[1], a[2]),
            0x1da968 => self.f_1da968(a[0], a[1]),
            0x1daa00 => self.f_1daa00(),
            0x1daa38 => self.f_1daa38(a[0], a[1], a[2], a[3]),
            0x1daba8 => self.f_1daba8(),
            0x1dac98 => self.f_1dac98(a[0], a[1], a[2], a[3], a[4]),
            0x1dadf8 => {
                self.f_1dadf8(a[0], a[1]);
                0
            }
            0x1db428 => self.f_1db428(a[0], a[1]),
            0x1db4d8 => self.f_1db4d8(a[0], a[1], a[2]),
            0x1db558 => self.f_1db558(a[0], a[1]),
            0x1db608 => self.f_1db608(a[0], a[1], a[2]),
            0x1db670 => self.f_1db670(a[0], a[1]),
            0x1db6f8 => self.f_1db6f8(a[0], a[1], a[2], a[3]),
            0x1db938 => self.f_1db938(a[0], a[1], a[2], a[3]),
            0x1dbb28 => self.f_1dbb28(a[0], a[1], a[2]),
            0x1dbbe0 => self.f_1dbbe0(a[0], a[1], a[2]),
            0x1dbcb8 => self.f_1dbcb8(a[0], a[1]),
            0x1dbd70 => self.f_1dbd70(a[0], a[1], a[2]),
            0x1dbe80 => self.f_1dbe80(a[0], a[1]),
            0x1dc1a0 => self.f_1dc1a0(a[0], a[1] as u64) as u32,
            0x1dc428 => self.f_1dc428(a[0], a[1], a[2], a[3], a[4]),
            0x1dc738 => self.f_1dc738(a[0], a[1], a[2], a[3], a[4]),
            0x1dc830 => self.f_1dc830(a[0], a[1]),
            0x1dc980 => self.f_1dc980(a[0]),
            0x1dc9f0 => self.f_1dc9f0(a[0], a[1]),
            0x1dcf78 => {
                self.f_1dcf78();
                0
            }
            0x1dd020 => self.f_1dd020(a[0], a[1], a[2]),
            0x1dd260 => self.f_1dd260(a[0], a[1], a[2]),
            0x1dd380 => {
                self.f_1dd380(a[0], a[1], a[2], a[3]);
                0
            }
            0x1dd3c8 => self.f_1dd3c8(a[0]),
            0x1dd3d8 => {
                self.f_1dd3d8(a[0]);
                0
            }
            0x1dd418 => self.f_1dd418(a[0], a[1], a[2], a[3]),
            0x1dd480 => self.f_1dd480(a[0], a[1], a[2], a[3]),
            0x1dd4a8 => self.f_1dd4a8(a[0], a[1]),
            0x1dd5c8 => {
                self.f_1dd5c8(a[0], a[1], a[2]);
                0
            }
            0x1dd5e0 => self.f_1dd5e0(a[0]),
            0x1dd600 => self.f_1dd600(a[0], a[1], a[2]),
            0x1ddb38 => {
                self.f_1ddb38();
                0
            }
            0x1ddbd0 => {
                self.f_1ddbd0();
                0
            }
            0x1ddc20 => {
                self.f_1ddc20();
                0
            }
            0x1ddcf0 => {
                self.f_1ddcf0(a[0]);
                0
            }
            0x1ddd30 => {
                self.f_1ddd30(a[0]);
                0
            }
            0x1de710 => {
                self.f_1de710(a[0]);
                0
            }
            0x1de720 => {
                self.f_1de720(a[0]);
                0
            }
            0x1e0498 => {
                self.f_1e0498(a[0]);
                0
            }
            0x1e3958 => {
                self.f_1e3958(a[0], a[1], a[2], a[3]);
                0
            }
            0x1e3990 => self.f_1e3990(a[0], a[1] as u64),
            0x1e39b0 => {
                self.f_1e39b0(a[0], a[1] as u64);
                0
            }
            0x1e3a48 => self.f_1e3a48(a[0], a[1]),
            0x1e3a98 => self.f_1e3a98(a[0]),
            0x1e3ae0 => {
                self.f_1e3ae0(a[0], a[1]);
                0
            }
            0x1e3b38 => self.f_1e3b38(a[0], a[1]),
            0x1e3b68 => {
                self.f_1e3b68(a[0]);
                0
            }
            0x1e3ce8 => {
                self.f_1e3ce8(a[0]);
                0
            }
            0x1e3eb8 => self.f_1e3eb8(a[0]),
            0x1e3f20 => {
                self.f_1e3f20();
                0
            }
            0x1e4240 => self.f_1e4240(),
            0x1e44d8 => self.f_1e44d8(a[0], a[1], a[2], a[3]),
            0x1e45c0 => self.f_1e45c0(a[0], a[1], a[2]),
            0x1e45f8 => self.f_1e45f8(a[0]),
            0x1e47a8 => self.f_1e47a8(a[0], a[1], a[2]),
            0x1e4880 => self.f_1e4880(a[0], a[1], a[2]),
            0x1e49c0 => self.f_1e49c0(a[0], a[1], a[2]),
            0x1e4b00 => self.f_1e4b00(a[0], a[1], a[2], a[3], a[4]),
            0x1e4c38 => self.f_1e4c38(a[0], a[1], a[2], a[3], a[4], a[5]),
            0x1e4da8 => self.f_1e4da8(a[0], a[1], a[2], a[3]),
            0x1e4e90 => self.f_1e4e90(a[0], a[1]),
            0x1e4f20 => self.f_1e4f20(a[0], a[1], a[2]),
            0x1e4ff8 => self.f_1e4ff8(a[0]),
            0x1e5428 => self.f_1e5428(f[0]).to_bits(),
            0x1e57b8 => self.f_1e57b8(f[0]).to_bits(),
            0x1e57d8 => self.f_1e57d8(f[0]).to_bits(),
            0x1e58c8 => self.f_1e58c8(f[0]).to_bits(),
            0x1e59c8 => self.f_1e59c8(f[0]).to_bits(),
            0x1e5ae0 => self.f_1e5ae0(f[0]).to_bits(),
            0x1e5f10 => self.f_1e5f10(a[0], f[0]),
            0x1e62f0 => self.f_1e62f0(f[0], f[1]).to_bits(),
            0x1e6428 => self.f_1e6428(a[0], a[1], a[2], f[0], f[1]).to_bits(),
            0x1e6580 => self.f_1e6580(a[0], a[1], a[2], a[3], a[4], a[5]),
            0x1e6ed0 => self.f_1e6ed0(a[0], f[0], f[1]).to_bits(),
            0x1e6fd8 => self.f_1e6fd8(a[0]),
            0x1e7000 => self.f_1e7000(f[0]).to_bits(),
            0x1e70e8 => self.f_1e70e8(f[0]),
            0x1e7110 => self.f_1e7110(a[0], f[0]).to_bits(),
            0x1e7270 => self.f_1e7270(f[0], f[1]).to_bits(),
            0x1e73c8 => self.f_1e73c8(a[0], a[1], a[2], a[3]),
            0x1e7c38 => self.f_1e7c38(f[0]) as u32,
            0x1e7d30 => self.f_1e7d30(a[0] as u64) as u32,
            0x1e7dc8 => self.f_1e7dc8(a[0]).to_bits(),
            0x1e8510 => self.f_1e8510(a[0], a[1]),
            0x1e9080 => self.f_1e9080(a[0]) as u32,
            0x1e91b0 => {
                self.f_1e91b0(a[0], a[1], a[2]);
                0
            }
            0x1e9490 => self.f_1e9490(a[0] as u64, a[1] as u64) as u32,
            0x1e94e8 => self.f_1e94e8(a[0] as u64, a[1] as u64) as u32,
            0x1e9550 => self.f_1e9550(a[0] as u64, a[1] as u64) as u32,
            0x1e97f8 => self.f_1e97f8(a[0] as u64, a[1] as u64) as u32,
            0x1e9a78 => self.f_1e9a78(a[0] as u64, a[1] as u64),
            0x1e9ac8 => self.f_1e9ac8(a[0]) as u32,
            0x1e9b80 => self.f_1e9b80(a[0] as u64),
            0x1e9c18 => self.f_1e9c18(a[0] as u64),
            0x1e9cf0 => {
                self.f_1e9cf0(a[0], a[1], a[2], a[3]);
                0
            }
            0x1e9d20 => self.f_1e9d20(a[0] as u64).to_bits(),
            0x1e9d78 => self.f_1e9d78(a[0]).to_bits(),
            0x1e9e88 => {
                self.f_1e9e88(a[0], a[1]);
                0
            }
            0x1ea818 => self.f_1ea818(f[0]),
            0x1ea918 => self.f_1ea918(f[0]) as u32,
            0x1ea958 => self.f_1ea958(a[0], a[1], a[2], a[3]),
            0x1eac58 => self.f_1eac58(a[0], a[1]),
            0x1eb880 => self.f_1eb880(a[0], a[1], a[2]),
            0x1eb914 => self.f_1eb914(a[0], a[1], a[2]),
            0x1eb9c4 => self.f_1eb9c4(a[0], a[1], a[2]),
            0x1ebac8 => {
                self.f_1ebac8(a[0], a[1], a[2]);
                0
            }
            0x1ebbd8 => {
                self.f_1ebbd8(a[0]);
                0
            }
            0x1ebc38 => self.f_1ebc38(),
            0x1ebf10 => self.f_1ebf10(a[0], a[1]),
            0x1ebfc4 => {
                self.f_1ebfc4(a[0], a[1]);
                0
            }
            0x1ec0f0 => self.f_1ec0f0(a[0], a[1]),
            0x1ec280 => self.f_1ec280(a[0] as u64, a[1]),
            0x1ec3c4 => {
                self.f_1ec3c4(a[0], a[1]);
                0
            }
            0x1ec4d8 => self.f_1ec4d8(a[0]),
            0x1ec610 => self.f_1ec610(a[0] as u64, a[1], a[2]),
            0x1ec7d0 => self.f_1ec7d0(a[0]),
            0x1f16b8 => {
                self.f_1f16b8(a[0], a[1]);
                0
            }
            _ => return None,
        })
    }
}
