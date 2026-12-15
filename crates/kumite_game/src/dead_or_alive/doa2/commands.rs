//! The command matcher 0x210268 (SLUS_200.71): it reads a command list (the pack's `gameplay/<fighter>.json`
//! "commands" or common.json's, one set) against a player's input ring and queues the action of the first entry
//! that matches. An entry is bytecode (in the executable read backwards from its pointer; in the pack in reading
//! order): ops 0..0x32 by the jump table 0x6128C0, each walking the ring back in time within a frame budget, or
//! testing the fight's state; op 0x1F ends it with the action.

use crate::dead_or_alive::doa2;

/// One entry of the input ring (0x3B8478 + 0x82 p: 16 x 8 bytes): a distinct input state and how long it lasted.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Input {
    /// frames the state lasted (999 at most)
    pub frames: u16,
    /// game buttons held: F 1, P 2, K 4, down 0x10, up 0x20, right 0x40, left 0x80, L 0x200
    pub held: u16,
    /// buttons newly pressed (with the direction nibble when it changed)
    pub new: u16,
    /// three nibbles ops 0x2C-0x32 compare (bits 0-3, 4-7, 8-11)
    pub mash: u16,
}

/// A player's input ring: 16 entries, `newest` the index of the latest (+0x80).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Ring {
    pub at: [Input; 16],
    pub newest: u8,
}

impl Ring {
    /// One frame of a player's game buttons (0x201D34): `held` now, `pressed` this frame, `before` held a frame ago,
    /// `mash` (0x201490: the pressure nibbles, 0 on a digital pad). A change of the held buttons opens an entry
    /// (a direction change counts as a press) and blanks the one after it; else the newest lasts a frame longer.
    pub fn push(&mut self, held: u16, pressed: u16, before: u16, mash: u16) {
        if self.at[usize::from(self.newest & 15)].held != held {
            self.newest = (self.newest + 1) & 15;
            let dir = if held & 0xF0 != before & 0xF0 { held & 0xF0 } else { 0 };
            self.at[usize::from(self.newest)] = Input { frames: 0, held, new: pressed | dir, mash };
            self.at[usize::from((self.newest + 1) & 15)] = Input { frames: 999, ..Input::default() };
        }
        let e = &mut self.at[usize::from(self.newest & 15)];
        if e.frames < 999 {
            e.frames += 1;
        }
    }
    /// 0x20FD70: the entry `n` frames back from the newest, and how many frames into it.
    pub fn walk(&self, n: i16) -> (usize, i16) {
        let (mut n, mut i) = (n, usize::from(self.newest & 15));
        for _ in 0..WALK {
            let f = self.at[i].frames;
            if i32::from(n) < i32::from(f) {
                break;
            }
            n = (n as u16).wrapping_sub(f) as i16;
            i = i.wrapping_sub(1) & 15;
        }
        (i, n)
    }
    /// 0x20FE90 the buttons held `n` frames ago.
    pub fn held_ago(&self, n: i16) -> u16 {
        self.at[self.walk(n).0].held
    }
    /// 0x20FEC0 the buttons pressed exactly `n` frames ago.
    pub fn press_ago(&self, n: i16) -> u16 {
        let (i, k) = self.walk(n);
        let e = self.at[i];
        if i32::from(k) == i32::from(e.frames) - 1 {
            e.new
        } else {
            0
        }
    }
    /// 0x20FF08 as press_ago, merged with the next entry's press when the entry lasted one frame.
    pub fn merged_ago(&self, n: i16) -> u16 {
        let (i, k) = self.walk(n);
        let e = self.at[i];
        if i32::from(e.frames) - i32::from(k) != 1 {
            0
        } else if e.frames != 1 {
            e.new
        } else {
            e.new | self.at[(i + 1) & 15].new
        }
    }
}

/// One side of the fight as the input code sees it: the player struct (0x48C310 + 0x68 p: fields `bNN` at +0xNN), the
/// fight's per-side globals (`gNNN` at 0x64DNNN + side x size) and the input ring (addresses in SLUS_200.71; names
/// where the meaning is known).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Side {
    /// [64DCA8 + side] == 1: forward is left (the ops swap 0x40 / 0x80)
    pub facing: u8,
    /// +0x2E the current action
    pub action: u16,
    /// +0x30 the next action (0xFFFF none)
    pub next: u16,
    /// +0x33 the state (0xC down, 0xE ...)
    pub state: u8,
    /// +0x32 (non-zero: thrown, the opponent's tables are used)
    pub b32: u8,
    pub b34: u8,
    pub b3b: u8,
    pub b4a: u8,
    /// +0x20
    pub health: u16,
    /// +0x26 (0x202BF8: the down timer after states 9..11)
    pub b26: u16,
    /// [64DD40 + 2 side] the action before (the down timers' key)
    pub gd40: u16,
    /// [64FB90 + side] (1: a down lasts 60 frames longer)
    pub fb90: u8,
    /// +1 the character (char_index: 5 Kasumi, 6 Gen Fu, ...), +2
    pub chr: u8,
    pub b2: u8,
    /// [64E248 + player +0x61]
    pub e248: u8,
    /// [64DC48 + 2 side] (u16; ops 0x12, 0x14, 0x1B, 0x24, 0x2B compare it with the matcher's window)
    pub g48: u16,
    pub g50: u16,
    pub g78: u16,
    /// [64DC80 + 2 side] the previous action
    pub g80: u16,
    pub g90: i16,
    pub g98: i16,
    pub ga0: u8,
    pub gd48: u16,
    pub gd78: u8,
    pub gbd0: u32,
    pub gbe0: u32,
    /// the action queue 0x3B8278 + 8 side and its count [64DCD8 + side]
    pub queue: [u16; 4],
    pub count: i8,
    pub b35: u8,
    pub b37: u8,
    pub b39: u8,
    pub b3a: i8,
    /// +0x3E a hit landed this frame, +0x47 where it was taken (0 slot 1, 2 slots 3/7/9/0xD, else 1), [64E448 +
    /// side] the attacker's hit slot, [64E450 + side] the taker's slot (0x278870)
    pub b3e: u8,
    pub b47: u8,
    pub e448: u8,
    pub e450: u8,
    /// +0x41 the guard this frame (1 standing, 2 crouching; 0x20FBA8)
    pub b41: u8,
    pub b42: u8,
    pub b44: u8,
    pub b48: u8,
    pub b4b: u8,
    pub b50: u16,
    pub b5a: u8,
    pub b5b: u8,
    /// +0x62 (0xFF: the human neutral chooser 0x20DCC8; else the CPU's 0x20E528)
    pub b62: u8,
    /// +0x10 (mode 8 writes the mash speed [64DDD0] here)
    pub f10: f32,
    /// [64DBD8] the free step's held direction
    pub gd8: u16,
    pub gf8: i32,
    pub gc00: i32,
    pub gc10: i32,
    pub gc38: u8,
    pub gc40: u8,
    /// [64DC58] the input mode (the chooser's switch), [64DC60] the one before, [64DC68] the one before that
    pub gc58: u8,
    pub gc60: u8,
    pub gc68: u8,
    pub gcb8: i16,
    pub gcc0: i16,
    pub gcc8: u8,
    /// [64DDD8 + 4 side] 1: story's first fights at EASY / NORMAL (0x202830 at the fight's start)
    pub gdd8: u32,
    pub gcd0: u8,
    /// [64DD30] +0x33 the frame before
    pub gd30: u8,
    pub gd70: u8,
    pub gd80: i16,
    pub gd98: i16,
    pub gda0: u8,
    pub gdd0: f32,
    /// [64E3A8 + (side & 1)], [652E78 + side], [64FC00 + side], [48F9A2 + side] (the set remap's switch)
    pub e3a8: u8,
    pub x2e78: u8,
    pub fc00: u8,
    pub f9a2: u8,
    pub ring: Ring,
    /// +0 (1: a human plays this side), +3 the rounds won, +0x59
    pub b0: u8,
    pub b3: u8,
    pub b59: u8,
    /// the input step's per-side globals (0x2016F0..): [64DDC8] the action before [64DD40], [64DDB0] the camera yaw
    /// when a sidestep began, [64DD00/08/10] the action's frames (bin [20]) and [64DD18] the one counting down,
    /// [64DD38/50/58/60/68] +0x39 / health / +0x48 / +0x3B / +0x34 the frame before, [64DB98] (u32), [64DC70] the
    /// action the chooser picked, [64FAC0] (u16, 1: the action counts as new), [64DCB0], [64DCF8]
    pub gdc8: u16,
    pub gdb0: u16,
    pub gd00: u16,
    pub gd08: u16,
    pub gd10: u16,
    pub gd18: u16,
    pub gd38: u8,
    pub gd50: u16,
    pub gd58: u8,
    pub gd60: u8,
    pub gd68: u8,
    pub gb98: u32,
    pub g70: u16,
    pub fac0: u16,
    pub gcb0: u8,
    pub gcf8: u16,
    /// the game buttons [64E410] held, [64E418] held a frame before, [64E400] pressed, [64E420] mash
    pub held: u16,
    pub before: u16,
    pub pressed: u16,
    pub mash: u16,
    /// the action state machines' (crate::dead_or_alive::doa2::action): +0x14 / +0x1C yaws (u16 in a u32), +0x22 the damage to take, +0x2C
    /// the move, +0x3C 1: a move starts this frame, +0x61 the bin slot, bytes / u16 by offset
    pub b14: u32,
    pub b18: u32,
    pub b1c: u32,
    pub b22: u16,
    pub b2c: u16,
    pub b38: u8,
    pub b3c: u8,
    pub b3f: u8,
    pub b43: u8,
    pub b45: u8,
    pub b46: u8,
    pub b4e: u16,
    pub b52: u8,
    pub b54: u8,
    pub b58: u8,
    pub b60: u8,
    pub b61: u8,
    /// the script interpreter's (crate::dead_or_alive::doa2::script): bytes by offset and the script state
    pub b36: u8,
    pub b49: u8,
    pub b55: u8,
    pub b56: u8,
    pub b63: u8,
    pub b65: u8,
    pub sc: doa2::script::Script,
    pub mp: doa2::mot::Play,
    /// the skeleton (crate::dead_or_alive::doa2::skeleton)
    pub sk: doa2::skeleton::Body,
    /// their per-side globals at 0x64FA80.. (`fNNN`, u16 at 0x64FNNN + 2 side, bytes at + side) and 0x652E70.. (`xNNNN`),
    /// [64E310 + side]
    pub fa80: u16,
    pub faa8: u16,
    pub fac8: u16,
    pub fae0: u8,
    pub fae8: u8,
    pub fb08: u8,
    pub fb18: u8,
    pub fb28: i8,
    pub fb30: u16,
    pub fb38: u16,
    pub fb40: u16,
    pub fb48: u8,
    pub fb58: u8,
    pub fb68: u8,
    pub fb78: u8,
    pub fba0: u8,
    pub fba8: u8,
    pub fbb0: u8,
    pub fbb8: u8,
    pub fbf0: u8,
    pub fbf8: u8,
    pub fc10: u8,
    pub fc98: u8,
    pub fca0: u8,
    pub fcf0: u8,
    /// [64FCF8]: the win pose's index picked last (crate::dead_or_alive::doa2::action::win_pose)
    pub fcf8: u8,
    pub fd00: u16,
    pub x2e70: u8,
    pub x2e80: u8,
    pub x2ea0: u8,
    pub x2eb8: u8,
    pub e310: u8,
    /// the move start's (crate::dead_or_alive::doa2::action::move_start): +4..+0xC the position, [64FA90 + 4 side] (u32), [64FBD0 + 2 side],
    /// u16 [64E350 + 4 side + ((+0x61 & 0xFE) ^ 2)], s16 [4912D0 + 10 side + ((+0x61 & 0xFE) ^ 2)], 0x5AE770 + 16 side
    /// (a position kept), the hit record 0x4FADC8 + 0x30 side (`hNN` by offset)
    pub pos: [f32; 3],
    pub fa90: u32,
    pub fad0: u8,
    pub fb70: u8,
    pub fbd0: u8,
    pub fbe0: u8,
    pub fc40: u8,
    pub fc50: u8,
    pub fc58: u8,
    pub fc90: u8,
    pub x2e88: u8,
    pub x2e90: u8,
    pub x2e98: u8,
    pub e350: u16,
    pub x12d0: i16,
    pub x770: [f32; 3],
    pub h00: u8,
    pub h16: u16,
    /// +0x24 the farthest a throw went (0x2CEFF0), +0x2A 1: not throwable this frame (0x2CEDD0)
    pub h24: f32,
    pub h2a: u8,
    pub h28: u8,
    /// +0x29: the foe's side (0x2BEC68)
    pub h29: u8,
    pub h2c: u8,
    /// the fight frame's (crate::dead_or_alive::doa2::action::fight): +0x3D, +0x5F, +0x64, [652EC0 + side], [64FA98 + 2 side] / [64FAA0 + 2
    /// side] the action / +0x3C at the frame's end, [64FCC8 + side], [64FC60 + side] (0x2C0E98) and its count [64FC68
    /// + 2 side], [64FB60 / 61 + 2 side], +0x40, +0x5D, [652EA8 + side], [64FAF0 + side], [64FCD8 + 2 side] / [64FCE0 + 2 side]
    pub b3d: u8,
    pub b5f: u8,
    pub b64: u8,
    pub x2ec0: u8,
    pub fa98: u16,
    pub faa0: u16,
    pub fcc8: u8,
    pub fc60: u8,
    pub fc68: u16,
    pub fb60: u8,
    pub fb61: u8,
    pub b40: u8,
    pub b5d: u8,
    pub x2ea8: u8,
    pub faf0: u8,
    pub fcd8: u16,
    pub fce0: u16,
    /// [64FCE8 + 2 side]: the damage of a blow into a wall of +0x40 4 (0x2B654C), taken with the next hit's (0x2CD8C0)
    pub fce8: u16,
    /// the hits' (crate::dead_or_alive::doa2::action::hits): [64FC08 + side] (a guard / hit ended into a move this frame), [64FB00 + side],
    /// [64FB98 + side], [652EC8 + side] / [652ED0 + side] the side a throw
    /// takes this one from (0x2C0DE0, 0x2BEF20), u16 [652ED8 + 2 side] / [652EE0 + 2 side] the throw's kind and action
    /// (0x2CF490), the place 0x531B80 + 0x20 side (x, bone 2's y, z) and the one before (0x2B52A0)
    pub fc08: u8,
    pub fb00: u8,
    pub fb98: u8,
    pub x2ec8: u8,
    pub x2ed0: u8,
    pub x2ed8: u16,
    pub x2ee0: u16,
    pub place: [[f32; 3]; 2],
    /// +0x4C, +0x5E, [64FBD8 + side], f32 [64F490 + 4 side] (the floor 0x2A0328 takes instead of the ground's),
    /// [64FAB0 + side] / u16 [64FAB8 + 2 side] (the attacker's [64E440] / yaw at its hit), f32 [64FAF8 + 4 side],
    /// [652EB0 + side], the reaction a hit sets up (0x5AE670 + 0x68 side)
    pub b4c: u8,
    pub b5e: u8,
    pub fbd8: u8,
    pub f490: f32,
    pub fab0: u8,
    pub fab8: u16,
    pub faf8: f32,
    pub x2eb0: u8,
    pub hit: Hit,
    /// the player struct a frame before (0x5AE4D0 + 0x68 side, copied by 0x2BFBDC) and the copy after it (0x5AE5A0)
    pub was: Was,
    pub was2: Was,
    /// the push's (crate::dead_or_alive::doa2::action::push): +0x53 (0 on either side: no push), the position kept before it (0x531C30 +
    /// 16p), what it and the move moved x / z (0x531C20 + 8p), [64F468 + 4p]
    pub b53: u8,
    pub kept: [f32; 3],
    pub moved: [f32; 2],
    pub f468: u32,
    /// the walls' (crate::dead_or_alive::doa2::action::walls): [64F0E8 + 4p] the wall's kind, [64F0F0 + 4p] its way - 0x4000, [64FBC8 + p],
    /// [64FC88 + 4p] the stage object near (-1 none), [64FC28 + p]; 0x2B5358's [64FB80 + p] / [64FB88 + p] (a wall
    /// may hold / stop `p`), [64FC18 + 4p] a wall's way and 0x5AE750 + 16p the place it was met (not written yet)
    pub f0e8: u32,
    pub f0f0: u32,
    pub fbc8: u8,
    pub fc88: i32,
    pub fc28: u8,
    pub fb80: u8,
    pub fb88: u8,
    pub fc18: u32,
    /// [64FC20 + 4p] the wall's distance, [64FC38 + 4p] the stage object's (-1: a wall) (crate::dead_or_alive::doa2::action::hits); a wall
    /// throw's (0x2B98E0 / 0x2BEF30): [64FC30 + 4p] the way the pair turns to, [64FC48 + 4p] its record's address (0
    /// none)
    pub fc20: f32,
    pub fc38: i32,
    pub fc30: u32,
    pub fc48: u32,
    pub x750: [f32; 3],
    /// 0x531C00 + 16p: where a side tumbling off a danger zone's edge lands (0x29F818; the replay keeps it)
    pub x1c00: [f32; 3],
    /// the throw landing's (0x2CF568 / 0x2BF4B0 / 0x2BF3A8): [64FBE8 + p], [64FC78 + p], [64FCD0 + p]
    pub fbe8: u8,
    pub fc78: u8,
    pub fcd0: u8,
    /// the hit applied's (0x2CB3B8 / 0x2CD198): [64FB20 + p] [64FB18] when a combo began, [64FB50 + 4p] (0x2C08C0),
    /// [64FCA8 + p], [64FCC0 + p] (0x2CDBD0)
    pub fb20: u8,
    pub fb50: u32,
    pub fca8: u8,
    pub fcc0: u8,
    /// the slide a hit pushes `p` back with (0x29D740): its way [64F4D8 + 4p], speed f32 [64F4E0 + 4p], frames at the
    /// start [64F4E8 + 4p], record (its address in 0x532640) [64F4F0 + 4p]
    pub f4d8: u32,
    pub f4e0: f32,
    pub f4e8: u32,
    pub f4f0: u32,
    /// [64F4F8 + p] 1: the foe far (the walks' far speeds; 0x2A0A90)
    pub f4f8: u8,
    /// the voice task's (crate::dead_or_alive::doa2::face): the request 0x23B090 pending (0x667DE8 + 12p: +6 1, its kind +4), the kind
    /// last taken (0x667C80 + 0x78p +0x20; 7 taken as 0), the idle voice's frames left [652D88 + 4p]
    pub voice: Option<u16>,
    /// the request's +8: the voice task's frames it waited (0x23B700)
    pub voice_age: u32,
    /// in the air (0x29DC38): the speed [64F440 / 448 / 450 + 4p], the way flown since the launch (0x531C50 + 16p),
    /// the frames held at the top [64F4A0 + 4p], the frames in the air [652E28 + 4p], the fall [64F4B0 + 4p] / past the
    /// top [64F4B8 + 4p], the slowing [64F4C0 + 4p] and the x / z taken off each frame [64F4C8 / 4D0 + 4p]
    pub vel: [f32; 3],
    pub flown: [f32; 3],
    pub f4a0: u32,
    pub x2e28: u32,
    pub f4b0: f32,
    pub f4b8: f32,
    pub f4c0: f32,
    pub f4c8: f32,
    pub f4d0: f32,
    pub face: u32,
    pub idle: i32,
    /// the face record's (0x667C80 + 0x78p): +0xC the player's +0x53 at the voice task's end, +0xE the phase
    /// [64E4E1] then, +0x1A 0x2C76E8 (the win pose held) the frame before
    pub face_c: u8,
    pub face_e: i16,
    pub face_1a: bool,
    /// the round task's (crate::dead_or_alive::doa2::round): +0x24 health to gain, +0x28 / +0x2A the damage shown / gained, [64FD68 + p],
    /// the combo damage [64FD78 + 4p] / the damage taken before [64FD80 + 4p] (shown on `p`'s side), the combo's hits
    /// [64FD88 + 4p], +0x5D a frame before [64FD90 + 4p], the full health [64E4E8 + 2p], [64E5B0 + p] (0: no damage)
    pub b24: u16,
    pub b28: u16,
    pub b2a: u16,
    pub fd68: u8,
    pub fd78: u32,
    pub fd80: u32,
    pub fd88: u32,
    pub fd90: u32,
    pub e4e8: u16,
    pub e5b0: u8,
    /// [64E5B3 + p]: the index of the health time over calls even (5: none)
    pub e5b3: u8,
    /// the K.O.'s: [64FD58 + 2p], [64FD60 + p] (a perfect's)
    pub fd58: u16,
    pub fd60: u8,
    /// Tengu's gust (crate::dead_or_alive::doa2::face): 0x668FC0 + 0x3C p +0x36 / +0x38 / +0x39, [652DB0 + 2p], [652DB8 + p]
    pub tg36: u16,
    pub tg38: u8,
    pub tg39: u8,
    pub tg_move: u16,
    pub tg_e4e1: u8,
    /// the wings' record (crate::dead_or_alive::doa2::skeleton::wings; 0x448FF0 + 0x10.. for Tengu's side 0)
    pub wing: doa2::skeleton::Wing,
}

/// The reaction a hit or a throw sets up for a player (0x5AE670 + 0x68 side, laid out as the player struct; 0x2CE480):
/// its yaw +0x14, action +0x2E, next +0x30, +0x32 (1: the action is the foe's), state +0x33, +0x36, +0x3A, +0x3C (1: set
/// up), +0x45 its kind (0x2CCB20: the attack record's reaction index), +0x46, +0x4B.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Hit {
    pub b14: u32,
    pub action: u16,
    pub next: u16,
    pub b32: u8,
    pub state: u8,
    pub b36: u8,
    pub b3a: i8,
    pub b3c: u8,
    pub b45: u8,
    pub b46: u8,
    pub b4b: u8,
}

/// The fields of a player struct's older copies the state machines read.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Was {
    pub b34: u8,
    pub b3b: u8,
    pub b46: u8,
    pub b4b: u8,
    pub state: u8,
    pub action: u16,
    pub b14: u32,
    pub b1c: u32,
    pub b2c: u16,
    pub b64: u8,
}

/// The fight the input code sees: both sides, the mode [64E54D] and globals [64DNNN] (`cNNN`, `dNNN`, `eNNN`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Fight {
    pub sides: [Side; 2],
    /// the CPU players' records 0x3B8288 + 0xF8 side (crate::dead_or_alive::doa2::cpu) and globals: [64DCE8] the parameters' address,
    /// [64DBB0] / [64DB88] (by the mode's stage count), [64DCF4], [64DDCD], [64E520] the CPU difficulty
    pub cpu: [doa2::cpu::Cpu; 2],
    pub dce8: u32,
    pub dbb0: u8,
    pub db88: u8,
    pub dcf4: u8,
    /// [64DDCC] the ring index 0x20BDF8 counters
    pub ddcc: u8,
    pub ddcd: u8,
    pub e520: u8,
    /// [64E340 + side] (1: the CPU's foe ring is emptied at its next reset), [64DBB8 + side]
    pub e340: [u8; 2],
    pub dbb8: [u8; 2],
    /// the camera task's main camera (crate::dead_or_alive::doa2::camera) and stage 9's clocks [6530E8] / [653102] (crate::dead_or_alive::doa2::camera::stage_task)
    pub cam: doa2::camera::Camera,
    pub x30e8: i32,
    pub x3102: u16,
    /// [653100] the intro's side [64E308] the stage's task saw last, [653101] its changes (0x325578)
    pub x3100: [u8; 2],
    /// stage 9's 20 lamps (0x67FA18 + 0x28 i): +0x24 the state (1 hit, 2 breaking, 3 sparking, 4 out), +0x20 its timer
    pub lamps: [(u8, u16); 20],
    /// [6530F2]: the frames of a lamp's flash left
    pub lamp_flash: u16,
    /// stage 38's task's state (crate::dead_or_alive::doa2::camera::Storm); [65081D] the phase [64E4E1] the stage's task saw last (0x309420)
    pub s38: doa2::camera::Storm,
    pub x081d: u8,
    /// [652DA8] a Tengu's gust was started this round, [65081E] 1 then each frame (0x24373C; the K.O. skips the replay)
    pub x2da8: u8,
    pub x081e: u8,
    /// stage 20's u16 [65329C] (+0x400 a frame unless paused, 0x33B9E8; 0 from the stage's load 0x33B5B4)
    pub x329c: u16,
    /// stage 20's blast (0x33C4FC / 0x33C7B0): its state (0x688064: 1 set off, 2 its fuse, 3 burning, 4 done), its
    /// frames (0x688062) and [65327C] (0x32 from its start, counted down)
    pub s20: [u16; 3],
    /// stage 5's [650874] (+1 a frame unless paused) and [65307C] (0x31DB68: when [650874] reaches ([65307C] + 0x78) x 2
    /// both start again, [65307C] a random 0..180)
    pub s5: [u32; 2],
    /// stage 24's 16 drifting bits 0x68D050 (crate::dead_or_alive::doa2::camera::Drift)
    pub s24: [doa2::camera::Drift; 16],
    /// stage 31's gusts (crate::dead_or_alive::doa2::camera::stage_task): [6533C0] the frames since the last, [6533D4] the wind's square the
    /// frame before, the 20 leaves 0x68F690's frames left (+0x28, 0x30 apart)
    pub s31: (i32, f32, [i32; 20]),
    /// stage 0's puffs (crate::dead_or_alive::doa2::camera::Puffs)
    pub s0: doa2::camera::Puffs,
    /// stage 37's fire 0x692520.. (crate::dead_or_alive::doa2::camera::Fire)
    pub s37: doa2::camera::Fire,
    /// stage 19's fences (crate::dead_or_alive::doa2::camera::Fences)
    pub s19: doa2::camera::Fences,
    /// the stages' sway 0x5E1890 and its wind (crate::dead_or_alive::doa2::camera::Sway)
    pub sway: doa2::camera::Sway,
    pub c84: u8,
    pub mode: u8,
    pub c8a: u8,
    /// [64DD91] frames back the matcher starts from when [64DD92] is 1
    pub d91: u8,
    pub d92: u8,
    pub e45a: u8,
    pub e452: u8,
    pub e4e1: u8,
    /// [64E4E0], [64FD05] its copy at the fight frame's end, [652EB3], [64FBBA] (2 or more: no hits), [64EFB6],
    /// [64E4F1]
    pub e4e0: u8,
    pub e4f1: u8,
    /// the effects by side slot (+0x61; 0x487EC0 + 0x30 slot; crate::dead_or_alive::doa2::face::effects)
    pub effects: [Effect; 2],
    /// the round task's (crate::dead_or_alive::doa2::round): the timer's frames [64FD50] of [64E456] a second, the seconds left [64E453],
    /// the hundredths shown [64E454], [64FD63] 1 time over, [64FDAB], [64FD70] / [64E4EC], [64FD62] / [64E4DC], [64E4ED],
    /// [64FD53] (0: the round over), [64E5A6]
    pub fd50: u8,
    pub e456: u8,
    pub e453: u8,
    pub e454: u8,
    pub fd63: u8,
    pub fdab: u8,
    pub fd70: u32,
    pub e4ec: u8,
    pub fd62: u8,
    pub e4ed: u8,
    pub fd53: u8,
    pub e5a6: u8,
    /// the K.O.'s: [64E4DB] 1 the round over, [64E4F3] its kind (5 K.O., 0xC double, 0xE / 0xF perfect), [64E4E5] the
    /// rounds to win, [64E4EF]
    pub e4db: u8,
    pub e4f3: u8,
    pub e4e5: u8,
    pub e4ef: u8,
    /// the scene (crate::dead_or_alive::doa2::round::scene): [64ED14] (1 the fight, 2 after a K.O., 3 ..), [64E4CD], [64E4D6], [64ED78] a
    /// scene's frames left, [64ED84] the frames counted, the K.O.'s winner [64ED5C] and [64ED5D] ([64E4CD] + 1), its
    /// winner and loser [64ED54] / [64ED58] (0x48C310 + 0x68p), [64ED64] the fighters' distance at its end
    pub ed14: u32,
    pub ed78: i32,
    pub ed84: u16,
    pub ed5c: u8,
    pub ed5d: u8,
    pub ed54: u32,
    pub ed58: u32,
    pub ed64: f32,
    pub e4cd: u8,
    pub e4d6: u8,
    /// the match's end (crate::dead_or_alive::doa2::round): [64E4D7] the champion's wins, [64E36B] its wins kept, [64E524] the wins that
    /// end the VS (0: none), [64E522], [64E4E3]
    pub e4d7: u8,
    pub e36b: u8,
    pub e524: u8,
    pub e522: u8,
    pub e4e3: u8,
    /// [64ECC8]: the frames of the menu's opening after the match (crate::dead_or_alive::doa2::round)
    pub ecc8: i32,
    pub fd05: u8,
    pub x2eb3: u8,
    pub fbba: u8,
    pub efb6: u8,
    /// [64FCA2] (0x2CAEC0: both attacks hit at once), u32 [64FC80]
    pub fca2: u8,
    pub fc80: u32,
    /// [64DBE8] the set last matched, [64DBEC] whose list (0 own, 2 the foe's), [64DBF0] 1: the common list
    pub dbe8: i32,
    pub dbec: i32,
    pub dbf0: i32,
    pub dbf4: i32,
    /// [64DC28] the action the chooser picked (NONE)
    pub action: u16,
    pub x5b1a10: u8,
    /// [64EF60], [64DB90]: when either is set the wake-ups ignore the side switch (0x2032E8)
    pub ef60: u8,
    pub db90: u32,
    /// the input step's: [64DD7C] frames of a hold / throw struggle, [64E460] the camera yaw (u16), [64E510..] the
    /// frames of the action last looked up (bin [20]), the fight phase [64E4DC] and [64DD54] the frame before, [64DD4C]
    /// [64E4E1] the frame before, [64E4E4] the side that may act when [64E4E1] is 2, [64E2E2] the mode's CPU level
    /// switch, [64E34D] / [64E358] / [64ED7D] side resets, [64DDA2] / [64DDA4] the hold window, [64DD7A] / [64DD7B]
    /// countdowns of the fight start, [64EE28]
    pub dd7c: u16,
    pub e460: u16,
    pub e51: [u16; 6],
    pub e4dc: u8,
    pub dd54: u8,
    pub dd4c: u8,
    pub e4e4: u8,
    pub e2e2: u8,
    /// [64E4CC], [64FD04] (0xFF: [64FD05] taken at the win's first frame), [64FD06] (a win pose by the buttons)
    pub e4cc: u8,
    /// the win scene's (crate::dead_or_alive::doa2::round): [64E336] (the winner holds its pose), [652B40], [64E543], its thread's (where
    /// it waits: 0 not started, 1 after its first frame, 2 its loop, 3 its end; its countdown)
    pub e336: u8,
    /// [64E4CE]: the round (+1 at a win scene's end); [64E455] ([64E453] at a round's start); scene 0's thread (in
    /// its wait, the frames left)
    pub e4ce: u8,
    pub e455: u8,
    pub start: (u8, u32),
    pub x2b40: u8,
    pub e543: u8,
    pub win: (u8, u32),
    pub fd04: u8,
    pub fd06: u8,
    pub e34d: u8,
    pub e358: u8,
    pub ed7d: u8,
    pub dda2: i16,
    pub dda4: u16,
    pub dd7a: i8,
    pub dd7b: i8,
    pub ee28: i32,
    /// [64DB8C] the frames a CPU script runs (0x2016F0: when none runs any more [64EE28] = -1)
    pub db8c: u32,
    /// the action state machines': [64FA70] (u16), [652EB2] 1 stops the side loop, [64E4D5], [64E5A9], [64EF5C], the
    /// random number 0x2B45F0 keeps [64F9E8], the fighters' distance [64E45C], [64FD08]
    pub fa70: u16,
    pub x2eb2: u8,
    pub e4d5: u8,
    pub e5a9: u8,
    pub ef5c: u32,
    pub rng: u32,
    pub e45c: f32,
    pub fd08: f32,
    /// the move start's: [64E2E0 + [64E34E]] (the round rule), [64E32D]
    pub e2e0: u8,
    pub e32d: u8,
    /// the script interpreter's: [491158] (non-zero: the other voice language, ops 0x58 / 0x69xx), [64F314] (1 while
    /// 0x28FBB8 catches up with waits), the 0x52FE60 records, [64E258 + slot] / [64E260 + slot] (op 0x53)
    pub lang: u8,
    pub f314: u8,
    pub trails: [doa2::script::Trail; 2],
    pub e258: [u8; 4],
    pub e260: [u8; 4],
    /// [64F35A] / [64F35B] (the motion task clears them; 0x28D820 sets them: the slow-motion counts of the move start)
    pub f35a: u8,
    pub f35b: u8,
    /// the motion set's (crate::dead_or_alive::doa2::motion): [64F0D2] (set: no slow frames), [64E3C8] (a motion header 0x1E may turn the
    /// player), [64E4E2]
    pub f0d2: u8,
    pub e3c8: u8,
    /// f32 [64E3CC] the game speed (1.0)
    pub e3cc: f32,
    pub e4e2: u8,
    /// the skeleton task's (crate::dead_or_alive::doa2::skeleton): [64E4DF] (1 / 2: hit shape 15 is put), [64E312], f32 [64E570] /
    /// [64E574] (added to a position jump's start)
    pub e4df: u8,
    pub e312: u8,
    pub e570: f32,
    pub e574: f32,
    /// the head's (crate::dead_or_alive::doa2::skeleton): [64EF62], [64E35B], [64E308] (the intro), s8 [64F0D1] (the look from 4), [64EE3B]
    /// (bit p: player p's eyes on 0x4F1B90 + 12p)
    pub ef62: u8,
    pub e35b: u8,
    pub e308: u8,
    /// [64E35A] (the round start's first action: 0xA6 only without it, 0x2C8638)
    pub e35a: u8,
    /// [64E309] (a round's start keeps the fight camera: 0x218C18)
    pub e309: u8,
    /// [64E3D0] (the round's opening view's +0x790, 0x218D78)
    pub e3d0: u8,
    /// [64E2F0] (0x308E64: the stage's own task and sway 0x30C260 run; the match's intro 0x26FAD8 sets it)
    pub e2f0: u8,
    /// [64F0D0] (1 after a fight frame's motion prep: the next round's start resets the motions, 0x29A7F0), [64F4A8]
    /// the phase [64E4E1] the physics task ran in last (0x29D428)
    pub f0d0: u8,
    pub f4a8: u8,
    pub f0d1: i8,
    /// [64F3F4] 1 once the K.O. phase kept the winner's effect (0x29A8E0)
    pub f3f4: u8,
    pub ee3b: u8,
    pub x4f1b90: [[f32; 3]; 2],
    /// the push's: f32 [64E314] the push shapes' scale, [64F508] the one the next frame starts with, [64F500 + 4p]
    /// the push apart growing while they touch
    pub e314: f32,
    pub f508: f32,
    pub f500: [f32; 2],
    /// the walls': s8 [64F0E2] (both players' [64F0E0] when they are pushed together)
    pub f0e2: i8,
    /// 0x2BF4B0's for Gen Fu's 0x12D: [64FBCA], [64FBEA] (the third slots of [64FBC8] / [64FBE8])
    pub fbca: i8,
    pub fbea: i8,
    /// 0x2BBFC0's: the place the first side to fall into a danger zone falls from (0x5AE740)
    pub x740: [f32; 3],
    /// the stage slot [64E34E], [64E313] (the ground), [64E343] (the replay keeps them per record)
    pub e34e: u8,
    pub e313: u8,
    pub e343: u8,
    /// the replay (crate::dead_or_alive::doa2::replay)
    pub replay: doa2::replay::Replay,
    /// the HUD's small texts the fight sets (0x669C08..)
    pub msgs: doa2::hud::Msgs,
    /// per player its face channels' players (crate::dead_or_alive::doa2::face): channel 0's (the brows and eyes), channel 2's (the mouth)
    pub faces: [[doa2::face::Morph; 2]; 2],
    /// per player its hands' players (crate::dead_or_alive::doa2::face::Hand) and their asks (0x667E10 + 0x18p: the pose and frames)
    pub hands: [[doa2::face::Hand; 2]; 2],
    pub hand_asks: [[Option<(i16, i32)>; 2]; 2],
    /// per player in the round's fight the frame before (0x667C80 + 0x78p, +0xD) and all its hands to draw (+0x28)
    pub hands_fight: [bool; 2],
    pub hands_force: [bool; 2],
    /// per player its chest's spring (crate::dead_or_alive::doa2::face::Chest)
    pub chests: [doa2::face::Chest; 2],
    /// the water's rings and splashes as drawn (crate::dead_or_alive::doa2::camera::Water)
    pub water: doa2::camera::Water,
    /// Stage 38/44's cloud phases and machinery offsets as drawn.
    pub rig: doa2::camera::RigMotion,
    /// Stage 36's door angle and latch at [653474] / [653478], retained until the stage reloads.
    pub cage: Option<doa2::stage::Cage>,
    /// Mode 6 (+0x78C), bearing in view 6 or elapsed frames in view 2.
    pub fall_yaw: i32,
    /// [64E342] while a stage blast interrupts the KO.
    pub skip_replay: bool,
    /// Stage 5, lower level's 14 effect clocks at 0x67B7D0, stride 0x54.
    pub turbines: [u16; 14],
    /// Stage 5's pause on a danger-zone hit [653078].
    pub spray_pause: u16,
}

/// An effect slot (0x487EC0 + 0x30 slot): +0 1 / 2 on (2: just started), +0x28 its frames (kind 3), +0x2C the kind,
/// +0x2D 1 starting / 2 running, +4 its 16 particles (0x50 bytes each: +0 state, +1 / +2 timers, +3 step; their
/// places are not kept).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Effect {
    pub on: u8,
    pub frames: u16,
    pub kind: u8,
    pub start: u8,
    pub parts: [[u8; 4]; 16],
}

impl Side {
    /// 0x23B090: a voice request of kind `k` (a kind 0 does not replace one pending since this frame).
    pub fn voice(&mut self, k: u16) {
        if self.voice.is_none() || self.voice_age != 0 || k != 0 {
            (self.voice, self.voice_age) = (Some(k), 0);
        }
    }
}

impl Fight {
    /// 0x2B45F0: the game's random number ([64F9E8] * 0x41C64E6D + 0x3039; bits 16..30).
    pub fn rand(&mut self) -> u16 {
        self.rng = self.rng.wrapping_mul(0x41C6_4E6D).wrapping_add(0x3039);
        (self.rng >> 16) as u16 & 0x7FFF
    }

    /// 0x2B4618: a float in 0..1 from the same numbers (the 23 bits below bit 9 as the fraction of 1.x, less 1).
    pub fn rng_f(&mut self) -> f32 {
        self.rng = self.rng.wrapping_mul(0x41C6_4E6D).wrapping_add(0x3039);
        f32::from_bits(self.rng >> 9 | 0x3F80_0000) - 1.0
    }

    /// 0x218708: the fighters' distance [64E45C] on the ground and the way from player 0 to 1 [64E460].
    pub fn between(&mut self) {
        let [a, b] = [self.sides[0].pos, self.sides[1].pos];
        let (dz, dx) = (b[2] - a[2], b[0] - a[0]);
        self.e460 = doa2::vmath::atan2(-dz, dx);
        self.e45c = (dx * dx + dz * dz).sqrt();
    }
}

/// No action ([64DC28] when nothing matched).
pub const NONE: u16 = 0xFFFF;

/// The matcher's context on the stack (0x210268's frame): the cursor into the entry, the ring position.
struct Cx<'a> {
    ring: &'a Ring,
    code: &'a [u8],
    at: usize,
    fail: bool,
    matched: bool,
    kinds: u8,
    cur: u8,
    prev: u8,
    budget: i16,
    elapsed: i16,
    pos: i16,
    action: u16,
}

// The ring walks loop until a length stops them; the original spins forever on a ring of zero lengths.
pub(super) const WALK: usize = 4096;

impl Cx<'_> {
    fn at(&self, i: u8) -> Input {
        self.ring.at[usize::from(i & 15)]
    }
    /// The next byte of the entry (a cursor past its end reads op 0x15's always-fail: an entry without an ACT).
    fn byte(&mut self) -> u8 {
        let b = self.code.get(self.at).copied();
        self.at += 1;
        b.unwrap_or_else(|| {
            self.fail = true;
            0
        })
    }
    fn word(&mut self) -> u16 {
        let hi = self.byte();
        u16::from(hi) << 8 | u16::from(self.byte())
    }
    /// 0x20FDE0 frames left in entry `cur` behind `pos`.
    fn remain(&self) -> i16 {
        self.at(self.cur).frames.wrapping_sub(self.pos as u16) as i16
    }
    /// 0x210AA0 (0x2109D8 without the budget): `n` frames back, across entries.
    fn advance(&mut self, n: i16) {
        self.elapsed = self.elapsed.wrapping_add(n);
        self.pos = self.pos.wrapping_add(n);
        for _ in 0..WALK {
            let f = self.at(self.cur).frames;
            if i32::from(self.pos) < i32::from(f) {
                break;
            }
            self.pos = (self.pos as u16).wrapping_sub(f) as i16;
            self.cur = self.prev;
            self.prev = self.prev.wrapping_sub(1) & 15;
        }
    }
    /// 0x2109D8 wait(n): spend `n` frames of the budget.
    fn wait(&mut self, n: i16) {
        self.budget = self.budget.wrapping_sub(n);
        if self.budget < 0 {
            self.fail = true;
            return;
        }
        self.advance(n);
    }
    /// 0x210968: to the previous entry, paying the rest of this one.
    fn step_back(&mut self) {
        let r = self.remain();
        self.budget = self.budget.wrapping_sub(r);
        if self.budget < 0 {
            self.fail = true;
            return;
        }
        self.elapsed = self.elapsed.wrapping_add(r);
        self.pos = 0;
        self.cur = self.prev;
        self.prev = self.prev.wrapping_sub(1) & 15;
    }
    /// 0x210B48: to the entry's oldest frame (where its press happened).
    fn skip_rest(&mut self) {
        let r = self.remain();
        if r == 1 {
            return;
        }
        self.budget = self.budget.wrapping_add(1).wrapping_sub(r);
        if self.budget < 0 {
            self.fail = true;
            return;
        }
        self.elapsed = self.elapsed.wrapping_add(r).wrapping_sub(1);
        self.pos = self.at(self.cur).frames.wrapping_sub(1) as i16;
    }
    /// 0x210878
    fn press_at(&mut self) -> u8 {
        self.skip_rest();
        self.at(self.cur).new as u8
    }
    /// 0x210860
    fn held_at(&self) -> u8 {
        self.at(self.cur).held as u8
    }
    /// 0x2108B0: a press, merged with a one-frame neighbour's (two buttons a frame apart count as together).
    fn press_merged(&mut self) -> u8 {
        self.skip_rest();
        let (c, p) = (self.at(self.cur), self.at(self.prev));
        if c.frames == 1 {
            (c.new | self.at(self.cur.wrapping_add(1)).new) as u8
        } else if p.frames == 1 {
            (p.new | c.new) as u8
        } else {
            (c.held & (c.held ^ p.held)) as u8
        }
    }
    /// 0x20FE90 the buttons held `n` frames ago.
    fn held_ago(&self, n: i16) -> u16 {
        let (mut n, mut i) = (n, self.ring.newest);
        for _ in 0..WALK {
            let f = self.at(i).frames;
            if i32::from(n) < i32::from(f) {
                break;
            }
            n = (n as u16).wrapping_sub(f) as i16;
            i = i.wrapping_sub(1) & 15;
        }
        self.at(i).held
    }
    /// 0x20FE08 how long direction `code` has been held back from `pos`.
    fn held_for(&self, code: u8) -> i16 {
        let mut n = self.remain();
        let mut i = self.cur.wrapping_sub(1) & 15;
        // (the original spins forever when all 16 entries hold it)
        for _ in 0..16 {
            if self.at(i).held & 0xF0 != u16::from(code) {
                break;
            }
            n = n.wrapping_add(self.at(i).frames as i16);
            i = i.wrapping_sub(1) & 15;
        }
        n
    }
    /// 0x210800: a button after a button (or a direction after a direction) is a frame later at least.
    fn prep(&mut self, code: u8) {
        let kind = if code & 0xF != 0 { 2 } else { 1 };
        if self.kinds & kind != 0 {
            self.wait(1);
            self.kinds = 0;
        }
        self.kinds |= kind;
    }
    /// elapsed <= v <= elapsed + budget (the window ops 0x10, 0x12, 0x14, 0x24, 0x2B test)
    fn within(&self, v: i32) -> bool {
        let e = i32::from(self.elapsed);
        e + i32::from(self.budget) >= v && v >= e
    }
}

/// 0x2107B8: forward / back by the side's facing.
fn remap(f: &Fight, side: usize, code: u8) -> u8 {
    if f.sides[side].facing == 1 {
        code & 0x3F | (code & 0x80) >> 1 | (code & 0x40) << 1
    } else {
        code
    }
}

fn nibble(code: u8) -> u8 {
    if code & 0xF != 0 {
        0xF
    } else {
        0xF0
    }
}

/// 0x2C3790 (ops 0x26, 0x28, 0x2A) and op 0x29's test: modes 9, 11, 13, 15 are the tag battles.
fn tag(mode: u8) -> bool {
    matches!(mode, 9 | 11 | 13 | 15)
}

/// 0x210268: the first entry of `list` (each in reading order, up to its op 0x1F) that matches side `side`'s
/// `ring`, read from `from` frames back (the callers pass 1, or [64DD91] when [64DD92] is 1), sets `action` (the
/// caller's [64DC28]) and is queued on the side, unless the fight's state refuses it.
pub fn run(list: &[Vec<u8>], ring: &Ring, fight: &mut Fight, side: usize, from: u8, action: &mut u16) {
    let side = side & 1;
    let foe = side ^ 1;
    let mut cx = Cx { ring, code: &[], at: 0, fail: false, matched: false, kinds: 0, cur: ring.newest & 15, prev: ring.newest.wrapping_sub(1) & 15, budget: 0, elapsed: 0, pos: 0, action: *action };
    cx.advance(i16::from(from));
    let start = (cx.elapsed, cx.pos, cx.cur, cx.prev);
    let mut entries = list.iter();
    let Some(first) = entries.next() else { return };
    cx.code = first;
    loop {
        let op = cx.byte();
        if !cx.fail {
            step(&mut cx, fight, side, foe, op);
        }
        if cx.fail {
            let Some(next) = entries.next() else { break };
            (cx.elapsed, cx.pos, cx.cur, cx.prev) = start;
            (cx.code, cx.at, cx.fail, cx.budget, cx.kinds) = (next, 0, false, 0, 0);
            continue;
        }
        if !cx.matched {
            continue;
        }
        let s = &mut fight.sides[side];
        if fight.c84 != 0 && i32::from(s.g50) < i32::from(cx.elapsed) && s.gd78.wrapping_sub(7) < 3 {
            cx.matched = false;
            cx.action = NONE;
            let Some(next) = entries.next() else { break };
            (cx.elapsed, cx.pos, cx.cur, cx.prev) = start;
            (cx.code, cx.at, cx.fail, cx.budget, cx.kinds) = (next, 0, false, 0, 0);
            continue;
        }
        if (0xBD..=0xBE).contains(&cx.action) {
            cx.action = NONE;
        }
        if s.gbd0 == 1 && ((0x30..=0x38).contains(&cx.action) || (0x10..=0x11).contains(&cx.action)) {
            cx.action = NONE;
        }
        if s.count < 4 && cx.action != NONE {
            if let Some(q) = s.queue.get_mut(s.count as u8 as usize) {
                *q = cx.action;
            }
            s.count += 1;
        }
        break;
    }
    *action = cx.action;
}

/// One op (the jump table 0x6128C0's handlers).
fn step(cx: &mut Cx, f: &Fight, side: usize, foe: usize, op: u8) {
    let (me, them) = (f.sides[side], f.sides[foe]);
    match op {
        // within(n): the frame budget
        0x00 => cx.budget = i16::from(cx.byte()),
        0x01 => {
            let n = cx.byte();
            cx.wait(i16::from(n));
        }
        // press= / press& / held= / held& (searched back within the budget)
        0x02..=0x05 => {
            let c = remap(f, side, cx.byte());
            cx.prep(c);
            let mask = nibble(c);
            while !cx.fail {
                let ok = match op {
                    2 => cx.press_at() & mask == c,
                    3 => cx.press_at() & c != 0,
                    4 => cx.held_at() & mask == c,
                    _ => cx.held_at() & c != 0,
                };
                if ok {
                    break;
                }
                cx.step_back();
            }
        }
        // a press merged with its one-frame neighbour; | 8: and no direction held a frame ago
        0x06 | 0x0F => {
            let mut c = remap(f, side, cx.byte());
            let mask = if c & 8 == 0 {
                nibble(c)
            } else if op == 0x0F {
                c &= 0xF7;
                0
            } else if cx.held_ago(1) & 0xF0 != 0 {
                cx.fail = true;
                return;
            } else {
                c &= 7;
                0xF
            };
            cx.prep(c);
            if op == 0x06 {
                while !cx.fail && cx.press_merged() & mask != c {
                    cx.step_back();
                }
            } else {
                let mut v = cx.press_merged();
                while !cx.fail {
                    v &= mask;
                    if v == c {
                        return;
                    }
                    if v != 0 {
                        cx.fail = true;
                        return;
                    }
                    cx.step_back();
                    v = cx.press_merged();
                }
            }
        }
        // held(c) for n frames at least (7: exactly the nibble, 8: all bits of c), then n frames back
        0x07 | 0x08 => {
            let c = remap(f, side, cx.byte());
            let n = cx.byte();
            cx.prep(c);
            let mask = nibble(c);
            while !cx.fail {
                let h = cx.held_at();
                if if op == 7 { h & mask == c } else { h & c == c } {
                    break;
                }
                cx.step_back();
            }
            if cx.fail {
                return;
            }
            if i32::from(cx.held_for(c)) < i32::from(n) {
                cx.fail = true;
            } else {
                cx.advance(i16::from(n));
            }
        }
        // the last non-empty press (9, 0xA) / held state (0xB, 0xC) is c (0xA, 0xC: has all of c)
        0x09..=0x0C => {
            let c = remap(f, side, cx.byte());
            cx.prep(c);
            let mask = if op == 0x0C { 0xFF } else { nibble(c) };
            let read = |cx: &mut Cx| if op == 9 || op == 0xA { cx.press_at() } else { cx.held_at() };
            let mut v = read(cx);
            while !cx.fail {
                let m = v & mask;
                if if op == 9 || op == 0xB { m == c } else { m & c == c } {
                    return;
                }
                if m != 0 {
                    cx.fail = true;
                    return;
                }
                cx.step_back();
                v = read(cx);
            }
        }
        // a direction press a, with no b before it (0xD: b exactly, 0xE: all bits of b)
        0x0D | 0x0E => {
            let a = remap(f, side, cx.byte()) & 0xF0;
            let b = remap(f, side, cx.byte()) & 0xF0;
            cx.prep(a);
            let mut v = cx.press_at();
            while !cx.fail {
                v &= 0xF0;
                if v == a {
                    return;
                }
                if if op == 0x0D { v == b } else { v & b == b } {
                    cx.fail = true;
                    return;
                }
                cx.step_back();
                v = cx.press_at();
            }
        }
        // the previous action was A (0x10: within the window [64DC98]); in the states 7..9 A 0x30 / 0x31 / 0x38
        0x10 | 0x11 => {
            let a = cx.word();
            if me.g80 == a && (op == 0x11 || cx.within(i32::from(me.g98))) {
                return;
            }
            if me.gbd0 != 1 || !(7..=9).contains(&me.gbe0) || (op == 0x10 && cx.budget != 0) {
                cx.fail = true;
                return;
            }
            let held = match a {
                0x31 => 8,
                0x30 => 9,
                0x38 => 7,
                _ => return,
            };
            if me.gbe0 == held {
                cx.fail = true;
            }
        }
        // the action A runs (0x12 mine, 0x14 the foe's) with nothing queued, its frame within the window
        0x12 | 0x14 => {
            let a = cx.word();
            let s = if op == 0x12 { me } else { them };
            cx.fail = !(s.g78 == a && s.action == a && me.next == NONE && cx.within(i32::from(s.g48)));
        }
        0x13 => cx.fail = me.action != cx.word(),
        0x15 => {
            cx.at += 2;
            cx.fail = true;
        }
        0x16 => cx.fail = me.ga0 == 0,
        // the foe is down
        0x17 => cx.fail = !(them.b4a != 0 || (them.health == 0 && them.state == 0xC)),
        0x18 => cx.fail = me.b34 != 0 && i32::from(cx.elapsed) + i32::from(cx.budget) < i32::from(me.g90),
        0x19 => cx.fail = me.b34 != 1 && i32::from(cx.elapsed) + i32::from(cx.budget) < i32::from(me.g90),
        0x1A => cx.fail = !(me.b3b == 2 && me.next == NONE),
        0x1B => {
            let (a, b) = (u16::from(cx.byte()), u16::from(cx.byte()));
            cx.fail = me.g48 < a || b < me.g48;
        }
        // ACT hi lo
        0x1F => {
            cx.matched = true;
            cx.action = cx.word();
        }
        0x20 => cx.fail = me.ga0 == 1 || matches!(me.action, 0xC8 | 0xC9),
        0x21 => cx.fail = me.gbd0 == 0,
        0x22 => {
            let busy = |a: u16| (0x1D..=0x24).contains(&a);
            if cx.held_ago(1) & 0x200 == 0 && (me.gbd0 != 0 || busy(me.next) || busy(me.action)) {
                cx.fail = true;
                return;
            }
            let n = usize::try_from(me.count).unwrap_or(0);
            cx.fail = me.queue.iter().take(n).any(|&a| busy(a));
        }
        0x23 => {
            let a = cx.word();
            cx.fail = !(me.g78 != a && me.action != a && me.gd48 != a && me.next == NONE);
        }
        0x24 => {
            let n = cx.byte();
            cx.fail = !(them.state == n && cx.within(i32::from(them.g48)));
        }
        0x27 => cx.fail = me.state != 0xE,
        0x29 => cx.fail = !(me.chr == 6 && me.b2 == 1 && me.e248 == 0 && !tag(f.mode)),
        // the foe is character n doing A
        0x2B => {
            let n = cx.byte();
            let a = cx.word();
            // shortcut: a thrown foe (+0x32) is matched through the tag tables 0x4912D0 / [64FBF8]; fails here, port with tag battles
            cx.fail = !(them.b32 == 0 && them.chr == n && them.g78 == a && them.action == a && me.next == NONE && cx.within(i32::from(them.g48)));
        }
        // the three nibbles of the current entry's mash count reach n
        0x2C..=0x32 => {
            let n = cx.byte();
            let m = cx.at(cx.cur).mash;
            let (lo, mid, hi) = (m & 0xF, (m & 0xF0) >> 4, m >> 8);
            let n = u16::from(n);
            let below = |v: u16| v < n;
            cx.fail = match op {
                0x2C => below((m & 0xFF) >> 4),
                0x2D => below(lo),
                0x2E => below(hi),
                0x2F => below(lo) && below(mid),
                0x30 => below(hi) && below(mid),
                0x31 => below(hi) && below(lo),
                _ => below(hi) && below(mid) && below(lo),
            };
        }
        // shortcut: 0x1D (free-step side by the camera, writes +0x57), 0x25 (height over the foe), 0x26/0x28/0x2A
        // (tag throws) fail: no list of the disc uses 0x1D / 0x25, the others need a tag battle; port with those
        0x1D | 0x25 | 0x26 | 0x28 | 0x2A => cx.fail = true,
        // 0x1C, 0x1E and ops past the table do nothing
        _ => {}
    }
}

/// A command set's lists from the pack's "commands" (per set, per entry, `[op, args..]` per op) as each entry's
/// bytes in reading order; None when it is not that shape.
pub fn lists(commands: &serde_json::Value) -> Option<Vec<Vec<Vec<u8>>>> {
    let entry = |e: &serde_json::Value| {
        let mut bytes = Vec::new();
        for op in e.as_array()? {
            for b in op.as_array()? {
                bytes.push(u8::try_from(b.as_u64()?).ok()?);
            }
        }
        Some(bytes)
    };
    commands.as_array()?.iter().map(|set| set.as_array()?.iter().map(entry).collect()).collect()
}
