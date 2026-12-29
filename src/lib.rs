#![deny(unsafe_code)]
#![deny(warnings)]
#![no_std]

#[cfg(feature = "builtin-font")]
mod chars;

mod pcd8544_gpio;
mod pcd8544_spi;

use embedded_hal::{delay::DelayNs, digital::OutputPin};
pub use pcd8544_gpio::Pcd8544Gpio;
pub use pcd8544_spi::Pcd8544Spi;

pub const DISPLAY_ROW_COUNT: u8 = 6;
pub const DISPLAY_COL_COUNT: u8 = 84;
pub(crate) const DISPLAY_BYTES: usize = 504;

mod consts {
    pub(crate) const X_ADDR: u8 = 0x80;
    pub(crate) const Y_ADDR: u8 = 0x40;
    pub(crate) const FUNCTION_SET: u8 = 0x20;
    // pub(crate) const FUNCTION_SET_H_ADDRESSING: u8 = 0b00;
    // pub(crate) const FUNCTION_SET_V_ADDRESSING: u8 = 0b10;
    // pub(crate) const EXTENDED_INSTRUCTION_SET: u8 = 0x01;
    pub(crate) const VOP: u8 = 0x80;
    pub(crate) const TEMP_COEFF: u8 = 0b100;
    pub(crate) const BIAS: u8 = 0x10;
    pub(crate) const DISPLAY_CONTROL: u8 = 0x08;
    // pub(crate) const DISPLAY_CONF_NORMAL: u8 = 0b100;
}

struct DisplayBuffer {
    data: [u8; DISPLAY_BYTES],
}

impl DisplayBuffer {
    pub const fn new() -> Self {
        Self {
            data: [0; DISPLAY_BYTES],
        }
    }

    #[inline(always)]
    pub const fn offset_for(&self, row: u8, col: u8) -> usize {
        row as usize * DISPLAY_COL_COUNT as usize + col as usize
    }

    #[inline(always)]
    pub const fn glyph_at(&mut self, row: u8, col: u8) -> Option<&mut [u8; 5]> {
        let offset = self.offset_for(row, col);

        let Some((_left, right)) = self.data.split_at_mut_checked(offset) else {
            return None;
        };

        let Some((left, _right)) = right.split_first_chunk_mut() else {
            return None;
        };

        Some(left)
    }
}

impl Default for DisplayBuffer {
    fn default() -> Self {
        Self::new()
    }
}

pub struct Pcd8544Driver<B: Pcd8544Backend> {
    backend: B,
    buffer: DisplayBuffer,
    xpos: u8,
    ypos: u8,
    rotate_180: bool,
}

pub trait Pcd8544Backend {
    fn command(&mut self, command: Instruction);
    fn data(&mut self, data: &[u8]);
    fn data_iter<I>(&mut self, data: I)
    where
        I: IntoIterator<Item = u8>;
}

impl<B: Pcd8544Backend> Pcd8544Driver<B> {
    pub fn from_backend(backend: B) -> Self {
        Self {
            backend,
            buffer: DisplayBuffer::default(),
            xpos: 0,
            ypos: 0,
            rotate_180: false,
        }
    }

    pub fn from_backend_and_init(backend: B) -> Self {
        let mut out = Self::from_backend(backend);
        out.init();
        out
    }

    /// Rotates the display 180 degrees, also calls `clear()`.
    pub fn set_rotated(&mut self, rotate_180: bool) {
        self.rotate_180 = rotate_180;
        self.clear();
    }

    pub fn init(&mut self) {
        // self.backend.command(Instruction::Nop);

        // chip active (PD=0); horizontal addressing mode (V = 0); use extended instruction set (H = 1)
        self.backend.command(Instruction::function_set(
            Addressing::Horizontal,
            InstructionSet::Extended,
        ));
        // try 0xB1 (for 3.3V red SparkFun), 0xB8 (for 3.3V blue SparkFun), 0xBF if your display is too dark, or 0x80 to 0xFF if experimenting
        self.backend.command(Instruction::Vop(0b00111000));
        // temp coefficient (0)
        self.backend.command(Instruction::Tcx(TempCoefficient::_0));
        // LCD bias mode 1:48
        self.backend.command(Instruction::Bias(Bias::_4));

        // we must send 0x20 before modifying the display control mode
        self.backend.command(Instruction::function_set(
            Addressing::Horizontal,
            InstructionSet::Basic,
        ));
        // set display control to normal mode (pixels are on when data is 1), inverse mode=0x0D
        self.backend
            .command(Instruction::DisplayMode(DisplayMode::Normal));

        self.clear();
    }

    pub fn reset<R: OutputPin, D: DelayNs>(&mut self, rst: &mut R, delay: &mut D) {
        _ = rst.set_low();
        delay.delay_ns(100);
        _ = rst.set_high();
        self.init();
    }

    #[cfg(feature = "builtin-font")]
    pub fn print(&mut self, s: &str) {
        for byte in s.chars() {
            match byte {
                ' '..='~' => self.print_char(byte),
                '\n' => self.new_line(),
                _ => self.print_char('?'),
            }
        }
    }

    #[cfg(feature = "builtin-font")]
    pub fn print_char(&mut self, c: char) {
        let index = (c as usize).saturating_sub(b' ' as usize);
        let Some(glyph) = chars::CHAR_AS_PIXEL_ARRAY.get(index) else {
            return;
        };

        self.print_glyph(*glyph);
    }

    pub fn print_glyph(&mut self, arr: [u8; 5]) {
        // Write the 5 glyph bytes
        let Some(glyph) = self.buffer.glyph_at(self.ypos, self.xpos) else {
            return;
        };
        glyph.copy_from_slice(&arr);
        self.send_iter(arr);
        for _ in arr {
            self.inc_cursor();
        }

        self.send(0x00);
        self.buffer.data[self.offset()] = 0x00;
        self.inc_cursor();
    }

    pub fn clear(&mut self) {
        self.reset_cursor();

        self.buffer.data.fill(0);
        self.backend.data(&self.buffer.data);

        self.reset_cursor();
    }

    pub fn draw_buffer(&mut self, buffer: &[u8; DISPLAY_BYTES]) {
        self.backend.command(Instruction::function_set(
            Addressing::Vertical,
            InstructionSet::Basic,
        ));
        self.reset_cursor();
        if self.rotate_180 {
            // send the whole buffer backwards
            self.send_iter(buffer.iter().rev().copied());
        } else {
            self.backend.data(buffer);
        }
        self.backend.command(Instruction::function_set(
            Addressing::Horizontal,
            InstructionSet::Basic,
        ));
        for i in 0..DISPLAY_BYTES {
            self.buffer.data[i] = buffer[i];
        }
        self.reset_cursor();
    }

    pub fn set_cursor(&mut self, x: u8, y: u8) {
        if x >= DISPLAY_COL_COUNT || y >= DISPLAY_ROW_COUNT {
            return;
        }

        let (col, row) = if self.rotate_180 {
            (DISPLAY_COL_COUNT - 1 - x, DISPLAY_ROW_COUNT - 1 - y)
        } else {
            (x, y)
        };
        self.backend.command(Instruction::CursorX(col));
        self.backend.command(Instruction::CursorY(row));
        self.xpos = x;
        self.ypos = y;
    }

    #[cfg(feature = "builtin-font")]
    pub fn header(&mut self, row: u8, s: &str) {
        if row >= DISPLAY_ROW_COUNT {
            return;
        }

        let width = DISPLAY_COL_COUNT as usize;
        let text = &s.as_bytes()[..s.len().min(width / 6)];
        let start = (width + 1 - text.len() * 6) / 2;

        for x in 0..width {
            let mut b = 0u8;
            if x >= start && (x - start) % 6 < 5 {
                if let Some(&c) = text.get((x - start) / 6) {
                    let c = if (0x20..=0x7e).contains(&c) { c } else { b'?' };
                    b = chars::CHAR_AS_PIXEL_ARRAY[c as usize - 0x20][(x - start) % 6];
                }
            }
            self.set_cursor(x as u8, row);
            self.send(!b);
            self.buffer.data[self.offset()] = !b;
        }

        self.set_cursor(0, (row + 1) % DISPLAY_ROW_COUNT);
    }

    #[cfg(feature = "scroll")]
    pub fn scroll(&mut self) {
        let (prevx, prevy) = (self.xpos, self.ypos);

        // we want to reset the screen without resetting the buffer
        self.reset_cursor();
        self.backend.data_iter(core::iter::repeat(0));
        self.reset_cursor();

        // Create the modified buffer
        self.buffer
            .data
            .copy_within(DISPLAY_COL_COUNT as usize..DISPLAY_BYTES, 0);
        for byte in self
            .buffer
            .data
            .iter_mut()
            .skip(DISPLAY_COL_COUNT as usize * 5)
        {
            *byte = 0;
        }

        // Send the new buffer to the controller, since the last row was cleared,
        // we only need to send the first 5 lines
        for row in 0..DISPLAY_ROW_COUNT - 1 {
            for x in 0..DISPLAY_COL_COUNT as usize {
                self.set_cursor(x as u8, row);
                self.send(self.buffer.data[row as usize * DISPLAY_COL_COUNT as usize + x]);
            }
        }

        // restore cursor positions, only ypos is decremented (unless it was at
        // the first row = 0)
        self.set_cursor(prevx, prevy.saturating_sub(1));
    }

    fn inc_cursor(&mut self) {
        self.xpos += 1;
        if self.xpos >= DISPLAY_COL_COUNT {
            self.xpos = 0;
            if self.ypos + 1 >= DISPLAY_ROW_COUNT {
                let (posx, posy) = (self.xpos, self.ypos);
                #[cfg(feature = "scroll")]
                self.scroll();
                self.set_cursor(posx, posy);
            } else {
                self.ypos += 1;
            }
        }
        self.set_cursor(self.xpos, self.ypos);
    }

    #[cfg(feature = "builtin-font")]
    fn new_line(&mut self) {
        if self.ypos + 1 == DISPLAY_ROW_COUNT {
            #[cfg(feature = "scroll")]
            self.scroll();
        }
        self.set_cursor(0, (self.ypos + 1) % DISPLAY_ROW_COUNT);
    }

    fn send(&mut self, b: u8) {
        let op = if self.rotate_180 {
            u8::reverse_bits
        } else {
            core::convert::identity
        };
        self.backend.data(&[op(b)]);
    }

    fn send_iter(&mut self, b: impl IntoIterator<Item = u8>) {
        let op = if self.rotate_180 {
            u8::reverse_bits
        } else {
            core::convert::identity
        };
        self.backend.data_iter(b.into_iter().map(op));
    }

    fn reset_cursor(&mut self) {
        self.set_cursor(0, 0);
    }

    #[inline(always)]
    fn offset(&self) -> usize {
        self.ypos as usize * DISPLAY_COL_COUNT as usize + self.xpos as usize
    }

    pub fn display_mode(&mut self, mode: DisplayMode) {
        self.backend.command(Instruction::FunctionSet {
            power_down: false,
            addressing: Addressing::Horizontal,
            instruction_set: InstructionSet::Basic,
        });
        self.backend.command(Instruction::DisplayMode(mode));
    }
}

#[derive(Debug, Clone, Copy)]
pub enum Instruction {
    FunctionSet {
        /// Before entering Power-down mode, the RAM needs to
        /// be filled with ‘0’s to ensure the specified current
        /// consumption.
        power_down: bool,
        addressing: Addressing,
        instruction_set: InstructionSet,
    },

    Tcx(TempCoefficient),

    // Addressing(Addressing),
    DisplayMode(DisplayMode),

    CursorY(u8),

    CursorX(u8),

    Bias(Bias),

    Vop(u8),

    Nop,
}

impl Instruction {
    pub const fn function_set(addressing: Addressing, instruction_set: InstructionSet) -> Self {
        Self::FunctionSet {
            power_down: false,
            addressing,
            instruction_set,
        }
    }

    pub const fn requires_extended(self) -> bool {
        match self {
            Self::Tcx(_) | Self::Bias(_) | Self::Vop(_) => true,
            _ => false,
        }
    }

    pub const fn into_control_byte(self) -> u8 {
        #[inline(always)]
        const fn min(a: u8, b: u8) -> u8 {
            if a <= b {
                a
            } else {
                b
            }
        }

        match self {
            Instruction::FunctionSet {
                power_down,
                addressing,
                instruction_set,
            } => {
                let ext = matches!(instruction_set, InstructionSet::Extended) as u8;
                let vert_addr = (matches!(addressing, Addressing::Vertical) as u8) << 1;
                let pd = (power_down as u8) << 2;

                consts::FUNCTION_SET | pd | vert_addr | ext
            }
            Instruction::Tcx(temp_coefficient) => temp_coefficient.into_control_byte(),
            Instruction::DisplayMode(display_mode) => display_mode.into_control_byte(),
            Instruction::CursorY(y) => {
                let y = min(y, DISPLAY_ROW_COUNT - 1);
                consts::Y_ADDR | y
            }
            Instruction::CursorX(x) => {
                let x = min(x, DISPLAY_COL_COUNT - 1);
                consts::X_ADDR | x
            }
            Instruction::Bias(bias) => bias.into_control_byte(),
            Instruction::Vop(vop) => {
                let vop = min(vop, 0x7F);
                consts::VOP | vop
            }
            Instruction::Nop => 0,
        }
    }
}

#[derive(Debug, Default, Clone, Copy)]
pub enum Addressing {
    #[default]
    Horizontal,
    Vertical,
}

#[derive(Debug, Default, Clone, Copy)]
pub enum InstructionSet {
    #[default]
    Basic,
    Extended,
}

// impl From<Addressing> for Instruction {
//     fn from(value: Addressing) -> Self {
//         Instruction::FunctionSet {
//             power_down: false,
//             addressing: value,
//             extended_instruction_set: false,
//         }
//     }
// }

#[derive(Debug, Clone, Copy)]
pub enum DisplayMode {
    Blank = 0b00,
    Normal = 0b10,
    AllSegmentsOn = 0b01,
    Invert = 0b11,
}

impl DisplayMode {
    pub const fn into_control_byte(self) -> u8 {
        let as_u8 = self as u8;
        let d = (as_u8 & 0b10) << 1;
        let e = as_u8 & 0b01;

        consts::DISPLAY_CONTROL | d | e
    }
}

impl From<DisplayMode> for Instruction {
    fn from(value: DisplayMode) -> Self {
        Instruction::DisplayMode(value)
    }
}

#[derive(Debug, Clone, Copy)]
pub enum TempCoefficient {
    _0 = 0b00,
    _1 = 0b01,
    _2 = 0b10,
    _3 = 0b11,
}

impl TempCoefficient {
    pub const fn into_control_byte(self) -> u8 {
        consts::TEMP_COEFF | self as u8
    }
}

impl From<TempCoefficient> for Instruction {
    fn from(value: TempCoefficient) -> Self {
        Instruction::Tcx(value)
    }
}

/// | BS2 | BS1 | BS0 | n | Recommended Mux Rate |
/// |-----|-----|-----|---|----------------------|
/// | 0   | 0   | 0   | 7 | 1 : 100              |
/// | 0   | 0   | 1   | 6 | 1 : 80               |
/// | 0   | 1   | 0   | 5 | 1 : 65/1 : 65        |
/// | 0   | 1   | 1   | 4 | 1 : 48               |
/// | 1   | 0   | 0   | 3 | 1 : 40/1 : 34        |
/// | 1   | 0   | 1   | 2 | 1 : 24               |
/// | 1   | 1   | 0   | 1 | 1 : 18/1 : 16        |
/// | 1   | 1   | 1   | 0 | 1 : 10/1 : 9/1 : 8   |
#[derive(Debug, Clone, Copy)]
pub enum Bias {
    /// Rec. Mux Rate: `1 : 100`
    _7 = 0b000,

    /// Rec. Mux Rate: `1 : 80`
    _6 = 0b001,

    /// Rec. Mux Rate: `1 : 65/1 : 65`
    _5 = 0b010,

    /// Rec. Mux Rate: `1 : 48`
    _4 = 0b011,

    /// Rec. Mux Rate: `1 : 40/1 : 34`
    _3 = 0b100,

    /// Rec. Mux Rate: `1 : 24`
    _2 = 0b101,

    /// Rec. Mux Rate: `1 : 18/1 : 16`
    _1 = 0b110,

    /// Rec. Mux Rate: `1 : 10/1 : 9/1 : 8`
    _0 = 0b111,
}

impl Bias {
    pub const fn into_control_byte(self) -> u8 {
        consts::BIAS | self as u8
    }
}

impl From<Bias> for Instruction {
    fn from(value: Bias) -> Self {
        Instruction::Bias(value)
    }
}
