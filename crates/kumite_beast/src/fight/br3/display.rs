//! The PS2 game's screen as its program sees it (engine addition): the display size and the frame buffers its
//! graphics setup leaves in memory (the texture memory's base follows them), and the clear colour.
//!
//! State: in the RAM

use super::Machine;

/// The display's size (u16 width, u16 height) as the game's setup stores it.
const DISPLAY_SIZE: u32 = 0x001f_41b0;
/// The frame buffers' and the Z buffer's places (in 32-word units), then the first block past them (`texsets`).
const BUFFERS: u32 = 0x001f_4258;
/// The clear colour: s16 red, green, blue, alpha, then f32 Q.
const CLEAR: u32 = 0x001f_4310;
/// The y scale of a turned sprite's corners, and the PRIM bits of the 2D primitives.
use super::ram_map::TURN_Y_SCALE;
const PRIM_BITS: u32 = 0x001f_4e10;
/// The GS's coordinate offsets: s16 x, y of the field's origin, then of the screen's top left.
const SCREEN: u32 = 0x001f_41b4;

impl Machine {
    /// The game's display: 640 × 224 a field, two frame buffers and a Z buffer below the textures.
    pub fn display_init(&mut self) {
        let (w, h) = (640u32, 224u32);
        self.ram.w32(DISPLAY_SIZE, h << 16 | w);
        let (front, back, z) = (0x8c0u32, 0u32, 0x1180u32);
        self.ram.w32(BUFFERS, front);
        self.ram.w32(BUFFERS + 4, back);
        self.ram.w32(BUFFERS + 8, z);
        // the Z buffer's pages (64 × 32 pixels each, 32 blocks a page) after its start
        let pages = ((w + 0x3f) >> 6) * ((h + 0x1f) >> 5);
        self.ram.w32(BUFFERS + 0xc, pages * 0x20 + z);
        // the GS's coordinates of the drawing area: its origin's offset (2048, 2048) and the screen's top left
        // (2048 - 320, 2048 - 224)
        self.ram.w16(SCREEN, 0x800);
        self.ram.w16(SCREEN + 2, 0x800);
        self.ram.w16(SCREEN + 4, 0x800 - w as u16 / 2);
        self.ram.w16(SCREEN + 6, 0x800 - h as u16);
        // the y scale of a turned sprite's corners (224 / 480: the field's lines of the 4:3 picture) and the PRIM bits
        // every 2D primitive takes (alpha blending on)
        self.ram.w32(TURN_Y_SCALE, 0x3eeeeeee);
        self.ram.w32(PRIM_BITS, 0x40);
        self.set_clear_colour(0, 0, 0);
        self.projection_init();
    }

    /// The colour the screen is cleared to.
    pub fn set_clear_colour(&mut self, r: u8, g: u8, b: u8) {
        self.ram.w16(CLEAR, r as u16);
        self.ram.w16(CLEAR + 2, g as u16);
        self.ram.w16(CLEAR + 4, b as u16);
    }

    pub fn clear_colour(&self) -> [u8; 3] {
        [self.ram.r16(CLEAR) as u8, self.ram.r16(CLEAR + 2) as u8, self.ram.r16(CLEAR + 4) as u8]
    }
}
