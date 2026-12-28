use embedded_hal::delay::DelayNs;
use embedded_hal::digital::OutputPin;

use crate::{Instruction, Pcd8544Backend, DISPLAY_BYTES};

pub struct Pcd8544Gpio<CLK, DIN, DC, CS, D> {
    clk: CLK,
    din: DIN,
    dc: DC,
    cs: CS,
    delay: D,
}

impl<CLK, DIN, DC, CS, D> Pcd8544Gpio<CLK, DIN, DC, CS, D>
where
    CLK: OutputPin,
    DIN: OutputPin,
    DC: OutputPin,
    CS: OutputPin,
    D: DelayNs,
{
    pub fn new<T: OutputPin>(
        clk: CLK,
        din: DIN,
        dc: DC,
        cs: CS,
        rst: Option<&mut T>,
        mut delay: D,
    ) -> Self {
        if let Some(r) = rst {
            let _ = r.set_low();
            delay.delay_ns(100);
            let _ = r.set_high();
        }

        Self {
            clk,
            din,
            dc,
            cs,
            delay,
        }
    }

    fn send(&mut self, byte: u8) {
        for bit in (0..8).rev() {
            if (byte & (1 << bit)) != 0 {
                let _ = self.din.set_high();
            } else {
                let _ = self.din.set_low();
            }

            self.delay.delay_ns(100);
            _ = self.clk.set_high();
            self.delay.delay_ns(100);
            _ = self.clk.set_low();
        }
    }
}

impl<CLK, DIN, DC, CS, D> Pcd8544Backend for Pcd8544Gpio<CLK, DIN, DC, CS, D>
where
    CLK: OutputPin,
    DIN: OutputPin,
    DC: OutputPin,
    CS: OutputPin,
    D: DelayNs,
{
    fn command(&mut self, cmd: Instruction) {
        _ = self.dc.set_low();
        _ = self.cs.set_low();
        self.delay.delay_ns(100);
        self.send(cmd.into_byte());
        _ = self.cs.set_high();
    }

    fn data(&mut self, data: &[u8]) {
        _ = self.dc.set_high();
        _ = self.cs.set_low();
        self.delay.delay_ns(100);
        for byte in data {
            self.send(*byte);
        }
        _ = self.cs.set_high();
    }

    fn data_iter<I>(&mut self, iter: I)
    where
        I: IntoIterator<Item = u8>,
    {
        _ = self.dc.set_high();
        _ = self.cs.set_low();
        self.delay.delay_ns(100);
        for byte in iter.into_iter().take(DISPLAY_BYTES) {
            self.send(byte);
        }
        _ = self.cs.set_high();
    }
}
