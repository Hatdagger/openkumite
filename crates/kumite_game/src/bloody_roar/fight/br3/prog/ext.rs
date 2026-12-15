//! The program's helpers the fight's code calls that the port already has, or that are the C library's (engine
//! addition): each by its address, as `prog`'s conventions name them.
//!
//! State: none (the game's memory)

use super::super::{heap, ops::game_atan2, ram_map, task, Machine};

/// A double's bits (the EE has no double unit: the program's soft-float helpers pass doubles in 64-bit registers).
fn d(x: u64) -> f64 {
    f64::from_bits(x)
}

impl Machine {
    // ---- the C library's soft-float helpers (GCC's), on the doubles' bits

    /// __extendsfdf2
    pub(crate) fn f_1ea918(&mut self, f12: f32) -> u64 {
        (f12 as f64).to_bits()
    }
    /// __truncdfsf2
    pub(crate) fn f_1e9d20(&mut self, a0: u64) -> f32 {
        d(a0) as f32
    }
    /// __adddf3
    pub(crate) fn f_1e9490(&mut self, a0: u64, a1: u64) -> u64 {
        (d(a0) + d(a1)).to_bits()
    }
    /// __subdf3
    pub(crate) fn f_1e94e8(&mut self, a0: u64, a1: u64) -> u64 {
        (d(a0) - d(a1)).to_bits()
    }
    /// __muldf3
    pub(crate) fn f_1e9550(&mut self, a0: u64, a1: u64) -> u64 {
        (d(a0) * d(a1)).to_bits()
    }
    /// __divdf3
    pub(crate) fn f_1e97f8(&mut self, a0: u64, a1: u64) -> u64 {
        (d(a0) / d(a1)).to_bits()
    }
    /// The doubles' comparison (__cmpdf2 and its kin): -1, 0, 1
    pub(crate) fn f_1e9a78(&mut self, a0: u64, a1: u64) -> u32 {
        let (x, y) = (d(a0), d(a1));
        (if x < y {
            -1
        } else if x > y {
            1
        } else {
            0
        }) as u32
    }
    /// __floatsidf
    pub(crate) fn f_1e9ac8(&mut self, a0: u32) -> u64 {
        (a0 as i32 as f64).to_bits()
    }
    /// __fixdfsi
    pub(crate) fn f_1e9b80(&mut self, a0: u64) -> u32 {
        d(a0) as i32 as u32
    }
    /// sqrtf
    pub(crate) fn f_1e59c8(&mut self, f12: f32) -> f32 {
        f12.sqrt()
    }
    /// rand
    pub(crate) fn f_1ebc38(&mut self) -> u32 {
        self.rand()
    }
    /// memset
    pub(crate) fn f_1ebac8(&mut self, a0: u32, a1: u32, a2: u32) {
        self.ram.fill(a0, a1 as u8, a2 as usize);
    }
    /// printf (the program's debug output): nothing
    pub(crate) fn f_1ebbd8(&mut self, a0: u32) {
        log::trace!("br3 printf: {}", self.ram.cstr(a0));
    }
    /// The debug menu's print: nothing
    pub(crate) fn f_10feb0(&mut self, a0: u32) {
        let _ = a0;
    }
    /// sprintf with the integer and string conversions the program uses (%d %i %u %x %X %s %c %%, widths and the
    /// 0 flag): the length written
    pub(crate) fn f_1ebd30(&mut self, a0: u32, a1: u32, args: [u32; 6]) -> u32 {
        let fmt = self.ram.cstr(a1);
        let mut out = String::new();
        let mut k = 0;
        let mut it = fmt.chars().peekable();
        while let Some(c) = it.next() {
            if c != '%' {
                out.push(c);
                continue;
            }
            let mut zero = false;
            let mut left = false;
            let mut width = 0usize;
            while let Some(&f) = it.peek() {
                match f {
                    '0' if width == 0 => zero = true,
                    '-' => left = true,
                    '0'..='9' => width = width * 10 + f.to_digit(10).unwrap_or(0) as usize,
                    _ => break,
                }
                it.next();
            }
            while matches!(it.peek(), Some('l') | Some('h')) {
                it.next();
            }
            let conv = it.next().unwrap_or('%');
            let arg = args.get(k).copied().unwrap_or(0);
            let s = match conv {
                'd' | 'i' => {
                    k += 1;
                    (arg as i32).to_string()
                }
                'u' => {
                    k += 1;
                    arg.to_string()
                }
                'x' => {
                    k += 1;
                    format!("{arg:x}")
                }
                'X' => {
                    k += 1;
                    format!("{arg:X}")
                }
                's' => {
                    k += 1;
                    self.ram.cstr(arg)
                }
                'c' => {
                    k += 1;
                    ((arg & 0xff) as u8 as char).to_string()
                }
                _ => "%".into(),
            };
            let pad = width.saturating_sub(s.len());
            if left {
                out.push_str(&s);
                out.extend(std::iter::repeat_n(' ', pad));
            } else if zero && conv != 's' {
                let (sign, digits) = if let Some(r) = s.strip_prefix('-') { ("-", r.to_string()) } else { ("", s.clone()) };
                out.push_str(sign);
                out.extend(std::iter::repeat_n('0', pad));
                out.push_str(&digits);
            } else {
                out.extend(std::iter::repeat_n(' ', pad));
                out.push_str(&s);
            }
        }
        let mut bytes = out.into_bytes();
        let n = bytes.len() as u32;
        bytes.push(0);
        self.ram.write(a0, &bytes);
        n
    }

    // ---- what the port already has

    /// The model object's pose.
    pub(crate) fn f_16eb68(&mut self, a0: u32) {
        if a0 != 0 {
            self.pose(a0);
        }
    }
    /// The motion slot's matrix index (-1 none).
    pub(crate) fn f_16e40c(&mut self, a0: u32, a1: u32) -> u32 {
        self.model_slot_index(a0, a1) as u32
    }
    /// The motion slot's part (-1 none).
    pub(crate) fn f_16e44c(&mut self, a0: u32, a1: u32) -> u32 {
        self.model_slot_part(a0, a1) as u32
    }
    /// A model object for set a0 (a1: with its bones' records).
    pub(crate) fn f_16df58(&mut self, a0: u32, a1: u32) -> u32 {
        self.model_object(a0, a1 != 0, false)
    }
    /// A model object given back.
    pub(crate) fn f_16e24c(&mut self, a0: u32) {
        if a0 != 0 {
            self.model_object_free(a0);
        }
    }
    /// The script named by the string at a0 started at priority a1 with the word a2: its task's data.
    pub(crate) fn f_149ce0(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        let name = self.ram.cstr(a0);
        self.run_script(&name, a1 as i32, a2)
    }
    /// A task at priority a0 with the update a1 and a2 bytes of data: the data's address.
    pub(crate) fn f_1248ac(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        task::create(&mut self.ram, a0 as i32, a1, a2)
    }
    /// The task with the data a0 removed.
    pub(crate) fn f_1254ac(&mut self, a0: u32) {
        task::remove(&mut self.ram, a0);
    }

    /// The pool's (a0, the game's one) block for a1 bytes: its data, 0 when none.
    pub(crate) fn f_123544(&mut self, a0: u32, a1: u32) -> u32 {
        if a0 != ram_map::POOL {
            log::warn!("br3: allocation from the pool at {a0:#x}");
        }
        heap::alloc(&mut self.ram, a1)
    }
    /// The block a1 given back to the pool a0.
    pub(crate) fn f_123424(&mut self, a0: u32, a1: u32) {
        let _ = a0;
        heap::free(&mut self.ram, a1);
    }
    /// The pool's block for a1 bytes from the top of its largest free block.
    pub(crate) fn f_1236a4(&mut self, a0: u32, a1: u32) -> u32 {
        let _ = a0;
        heap::alloc_top(&mut self.ram, a1)
    }
    /// The block a1's data size (0 for none).
    pub(crate) fn f_123d74(&mut self, a0: u32, a1: u32) -> u32 {
        let _ = a0;
        if a1 == 0 {
            return 0;
        }
        self.ram.r32((a1 & 0x0fff_ffff) - 8).wrapping_sub(0x10)
    }
    /// Message a0 to every task.
    pub(crate) fn f_124d2c(&mut self, a0: u32) {
        self.tasks_message(a0);
    }
    /// Message a0 to the tasks until a1 took it.
    pub(crate) fn f_124d98(&mut self, a0: u32, a1: u32) {
        self.tasks_message_until(a0, a1 as i32);
    }
    /// The direction (an int angle, 0x10000 a turn) of (y f12, x f13) by the program's table.
    pub(crate) fn f_120c5c(&mut self, f12: f32, f13: f32) -> u32 {
        game_atan2(f12, f13) as u32
    }
    /// The direction of the vector at a0 seen from above (its z over its x).
    pub(crate) fn f_121064(&mut self, a0: u32) -> u32 {
        game_atan2(self.ram.rf32(a0 + 8), self.ram.rf32(a0)) as u32
    }
    /// A pad's (a0) actuator a1's vibration level a2 and time a3, when vibration is on (0x20c474 bit 0).
    pub(crate) fn f_11f550(&mut self, a0: u32, a1: u32, a2: u32, a3: u32, a4: u32) {
        let _ = a4;
        if self.ram.r32(0x0020_c474) & 1 != 0 {
            self.ram.w16(a1 * 2 + a0 * 0x40 + 0x001f_4c64, a2 as u16);
            self.ram.w8(a1 + a0 * 0x40 + 0x001f_4c4c, a3 as u8);
        }
    }
    /// A pad's (a0) two actuators' levels (a1, a3) and times (a2, a4), when vibration is on.
    pub(crate) fn f_11f58c(&mut self, a0: u32, a1: u32, a2: u32, a3: u32, a4: u32) {
        if self.ram.r32(0x0020_c474) & 1 != 0 {
            let p = a0 * 0x40;
            self.ram.w16(p + 0x001f_4c64, a1 as u16);
            self.ram.w8(p + 0x001f_4c4c, a2 as u8);
            self.ram.w16(p + 0x001f_4c66, a3 as u16);
            self.ram.w8(p + 0x001f_4c4d, a4 as u8);
        }
    }
    /// A vector's debug print: nothing.
    pub(crate) fn f_11ffd8(&mut self, a0: u32, a1: u32) {
        let _ = (a0, a1);
    }

    /// 0x1bb310: the debug and display settings at a0 (the main loop's start: 0x1f4b70) made their defaults: the
    /// display flags +4 0x3d5 (models drawn by their scripts' 10.04, ...), +2 9, the rest 0 but +0x14 / +0x16 1.
    pub(crate) fn f_1bb310(&mut self, a0: u32) {
        self.ram.w16(a0, 0);
        self.ram.w8(a0 + 2, 9);
        self.ram.w8(a0 + 3, 0);
        self.ram.w32(a0 + 4, 0x3d5);
        self.ram.w16(a0 + 8, 0);
        self.ram.w16(a0 + 0xa, 10);
        for k in [0xcu32, 0xe, 0x10, 0x12] {
            self.ram.w16(a0 + k, 0);
        }
        self.ram.w16(a0 + 0x14, 1);
        self.ram.w16(a0 + 0x16, 1);
    }
}
