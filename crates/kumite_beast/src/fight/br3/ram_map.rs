//! The address map of the PS2 game's memory (engine addition): where its program keeps the state the port shares
//! with the game's own data (the executable's data sections are loaded at their addresses, `Ram::load_program`). The
//! only place the port names those addresses.
//!
//! State: none

/// The executable's sections the port loads (data, read-only data, small data; the BSS is zero).
pub const DATA_SECTIONS: [(u32, u32); 4] = [(0x001f_3980, 0x6d58), (0x001f_a700, 0x1_1798), (0x0020_bf00, 0x4b0), (0x0020_c400, 0x1aa1)];
// SLES-50203 uses the same data layout with an earlier base, an extra small-data string
// and one fewer float. The port's constants refer to SLUS-20212 throughout.
pub const PAL_CRC32: u32 = 0xe075_16f4;
pub const PAL_DELTA: u32 = 0x80;
pub const LIT4: u32 = 0x20bf00;
pub const PAL_FLOAT_TAIL: std::ops::Range<usize> = 0x20c368..0x20c3ac;
pub const PAL_STRING_BLOCK: std::ops::Range<usize> = 0x20c4c0..0x20ccd8;

// Slots containing addresses in the four initialized sections, in the port's address space.
// These are explicit tables: many packed halfwords and character strings also look like pointers.
// Each entry is (first slot, number of pointers, byte stride).
pub const PAL_DATA_POINTERS: &[(u32, u32, u32)] = &[
    // system, character and status strings
    (0x1f4e70, 2, 4),
    (0x1f5520, 15, 4),
    (0x1f5560, 6, 4),
    (0x1f5e80, 192, 4),
    (0x1f63b0, 16, 4),
    (0x1f6430, 3, 4),
    (0x1f6440, 15, 4),
    (0x1f6480, 8, 4),
    // commands and pad labels
    (0x1f6db0, 32, 4),
    (0x1f7394, 25, 8),
    (0x1f7630, 8, 4),
    (0x1f7660, 14, 4),
    // file paths, character codes, card names and icons
    (0x1f8dc8, 5, 4),
    (0x1f8de0, 27, 4),
    (0x1f8e50, 8, 4),
    (0x1f8f80, 3, 4),
    (0x1f8f90, 3, 4),
    // sound and library data
    (0x1f931c, 1, 4),
    (0x1f9328, 1, 4),
    (0x1f93e8, 11, 4),
    (0x1f94dc, 1, 4),
    (0x1f9500, 9, 4),
    (0x1f9f74, 1, 4),
    (0x1f9f7c, 3, 4),
    (0x1f9fac, 1, 4),
    (0x1fa264, 1, 4),
    (0x1fa270, 256, 4),
    // read-only and small-data pointer arrays
    (0x1fe158, 22, 4),
    (0x208cf8, 3, 4),
    (0x20bd28, 10, 4),
    (0x20c558, 1, 4),
    (0x20cd10, 2, 4),
    (0x20de24, 1, 4),
];

/// The RAM's size (32 MiB).
pub const RAM_SIZE: usize = 32 << 20;

/// The memory pool's header (`heap`): cursor, the sentinel block (next, prev, size 0, in use 1), the pool's size.
pub const POOL: u32 = 0x001f_4e78;
/// The heap the pool hands out: from the end of the BSS (rounded), its size.
pub const HEAP_BASE: u32 = 0x0021_a800;
pub const HEAP_SIZE: u32 = 0x01cc_0000;

/// The task ring's head (`task`): a task is [next, prev, update, owner, data…]; the 32 priority buckets' heads follow,
/// 16 bytes apart.
pub const TASK_HEAD: u32 = 0x001f_4e90;
pub const TASK_BUCKETS: u32 = 0x001f_4e94;

/// How many tasks took the last broadcast message (the program's small data, gp − 0x5fc8).
pub const MESSAGE_TAKEN: u32 = 0x0020_df28;

/// The code of the scripts' flow event (message 2): 3 on to the fight, 4 back to the title, 5 the players' flags.
pub const FLOW_EVENT: u32 = 0x001f_528c;

/// The game mode word (2 arcade, 3 versus, 4 practice, 5 survival, 9 options).
pub const GAME_MODE: u32 = 0x001f_5294;

/// The C library's state block pointer (its random seed at +0x58).
pub const LIBC_STATE_PTR: u32 = 0x001f_a264;

/// The scripts' system variables (operand 0x30.., `vm::system_operand`), in operand order 0x30..0x3d.
pub const SYSTEM_VARIABLES: [u32; 14] = [
    0x001f_4300, // 0x30 frame timing
    0x001f_4070, // 0x31
    0x001f_4c30, // 0x32 the pads (4 × 0x40)
    0x001f_4d30, // 0x33 the pads' merged masks
    0x001f_4450, // 0x34
    0x001f_4500, // 0x35
    0x001f_4650, // 0x36
    0x001f_4820, // 0x37
    0x001d_2570, // 0x38 (a table in the program's text)
    0x001f_4bb0, // 0x39
    0x001f_4b70, // 0x3a
    0x001f_4058, // 0x3b
    0x001f_5288, // 0x3c
    0x001f_4058, // 0x3d
];

/// The update functions the port knows by the address the game stores (`task::Update`).
pub const UPDATE_SCRIPT: u32 = 0x0014_eecc;

/// The boot's two system tasks (0x12a9a8, `prog::w4a`), (update, priority): the battle manager's frame and the
/// players' overlays with the screen fade. They run for the whole game, across the screens.
pub const SYSTEM_TASKS: [(u32, i32); 2] = [(0x0012_c3b4, 2), (0x0012_c568, 0x1e)];

/// The screen's state byte of the main loop's screens (0x1f421a): 0 its setup, 1 shown, 0xf0.. its end.
pub const SCREEN_STATE: u32 = 0x001f_421a;

/// The pads' block (`SYSTEM_VARIABLES[2]`): 4 ports × 0x40 bytes.
pub const PADS: u32 = 0x001f_4c30;

/// The y scale of a turned sprite's corners (`display`, `sprite`).
pub const TURN_Y_SCALE: u32 = 0x001f_4458;
