use embedded_hal::delay::DelayNs;
use embedded_hal::digital::OutputPin;
use embedded_hal::spi::SpiBus;

use crate::{Instruction, Pcd8544Backend, DISPLAY_BYTES};

pub struct Pcd8544Spi<SPI, DC, CS, D> {
    spi: SPI,
    dc: DC,
    cs: CS,
    delay: D,
}

impl<SPI, DC, CS, D> Pcd8544Spi<SPI, DC, CS, D>
where
    SPI: SpiBus,
    DC: OutputPin,
    CS: OutputPin,
    D: DelayNs,
{
    pub fn new<T: OutputPin>(spi: SPI, dc: DC, cs: CS, rst: Option<&mut T>, mut delay: D) -> Self {
        if let Some(r) = rst {
            let _ = r.set_low();
            delay.delay_ns(100);
            let _ = r.set_high();
        }

        Self { spi, dc, cs, delay }
    }
}

impl<SPI, DC, CS, D> Pcd8544Backend for Pcd8544Spi<SPI, DC, CS, D>
where
    SPI: SpiBus,
    DC: OutputPin,
    CS: OutputPin,
    D: DelayNs,
{
    fn command(&mut self, cmd: Instruction) {
        _ = self.dc.set_low();
        _ = self.cs.set_low();
        self.delay.delay_ns(100);
        _ = self.spi.write(&[cmd.into_byte()]);
        _ = self.cs.set_high();
    }

    fn data(&mut self, data: &[u8]) {
        _ = self.dc.set_high();
        _ = self.cs.set_low();
        self.delay.delay_ns(100);
        _ = self.spi.write(data);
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
            _ = self.spi.write(&[byte]);
        }
        _ = self.cs.set_high();
    }
}
