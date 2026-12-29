use embedded_hal::delay::DelayNs;
use embedded_hal::digital::OutputPin;

use crate::{Instruction, Pcd8544Backend, DISPLAY_BYTES};

pub struct Pcd8544Gpio<CLK, DIN, DC, CS> {
    clk: CLK,
    din: DIN,
    dc: DC,
    cs: CS,
}

impl<CLK, DIN, DC, CS> Pcd8544Gpio<CLK, DIN, DC, CS>
where
    CLK: OutputPin,
    DIN: OutputPin,
    DC: OutputPin,
    CS: OutputPin,
{
    pub fn new<T: OutputPin, R: DelayNs>(
        clk: CLK,
        din: DIN,
        dc: DC,
        cs: CS,
        rst: Option<&mut T>,
        delay: &mut R,
    ) -> Pcd8544Gpio<CLK, DIN, DC, CS> {
        if let Some(r) = rst {
            _ = r.set_low();
            delay.delay_ms(2);
            _ = r.set_high();
            delay.delay_ms(2);
        }

        Pcd8544Gpio { clk, din, dc, cs }
    }

    fn send(&mut self, byte: u8) {
        for bit in (0..8).rev() {
            _ = self.clk.set_low();

            if (byte & (1 << bit)) != 0 {
                _ = self.din.set_high();
            } else {
                _ = self.din.set_low();
            }

            _ = self.clk.set_high();
        }
    }
}

impl<CLK, DIN, DC, CS> Pcd8544Backend for Pcd8544Gpio<CLK, DIN, DC, CS>
where
    CLK: OutputPin,
    DIN: OutputPin,
    DC: OutputPin,
    CS: OutputPin,
{
    fn command(&mut self, cmd: Instruction) {
        _ = self.dc.set_low();
        _ = self.cs.set_low();
        self.send(cmd.into_control_byte());
        _ = self.cs.set_high();
    }

    fn data(&mut self, data: &[u8]) {
        _ = self.dc.set_high();
        _ = self.cs.set_low();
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
        for byte in iter.into_iter().take(DISPLAY_BYTES) {
            self.send(byte);
        }
        _ = self.cs.set_high();
    }
}
