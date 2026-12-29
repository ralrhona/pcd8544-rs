use embedded_hal::delay::DelayNs;
use embedded_hal::digital::OutputPin;
use embedded_hal::spi::SpiBus;

use crate::{Instruction, Pcd8544Backend, DISPLAY_BYTES};

pub struct Pcd8544Spi<SPI, DC, CS> {
    spi: SPI,
    dc: DC,
    cs: CS,
}

impl<SPI, DC, CS> Pcd8544Spi<SPI, DC, CS>
where
    SPI: SpiBus,
    DC: OutputPin,
    CS: OutputPin,
{
    pub fn new<T: OutputPin, R: DelayNs>(
        spi: SPI,
        dc: DC,
        cs: CS,
        rst: Option<&mut T>,
        delay: &mut R,
    ) -> Pcd8544Spi<SPI, DC, CS> {
        if let Some(r) = rst {
            let _ = r.set_low();
            delay.delay_ns(1);
            let _ = r.set_high();
        }

        Pcd8544Spi { spi, dc, cs }
    }
}

impl<SPI, DC, CS> Pcd8544Backend for Pcd8544Spi<SPI, DC, CS>
where
    SPI: SpiBus,
    DC: OutputPin,
    CS: OutputPin,
{
    fn command(&mut self, cmd: Instruction) {
        let _ = self.dc.set_low();
        let _ = self.cs.set_low();
        let _ = self.spi.write(&[cmd.into_byte()]);
        let _ = self.cs.set_high();
    }

    fn data(&mut self, data: &[u8]) {
        let _ = self.dc.set_high();
        let _ = self.cs.set_low();
        let _ = self.spi.write(data);
        let _ = self.cs.set_high();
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
