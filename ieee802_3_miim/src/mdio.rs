//! This module defines traits and structs used for
//! accessing MIIM over MDIO.

use crate::{Miim, RegisterAddress};

/// An MDIO PHY address.
///
/// The maximum PHY address is 31.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct PhyAddress(u8);

impl PhyAddress {
    /// Create a new PHY address.
    ///
    /// Returns `None` if `value > 31`.
    pub const fn new(value: u8) -> Option<Self> {
        if value <= 31 {
            Some(Self(value))
        } else {
            None
        }
    }

    /// Get the value of this address.
    pub const fn get(&self) -> u8 {
        self.0
    }
}

/// A trait used for implementing access to the Media Indepedent
/// Interface of an IEEE 802.3 compatible PHY over MDIO.
///
/// An MDIO transaction can fail, for example when the MAC's
/// management interface does not finish a transaction in time.
/// Implementations report such a failure through [`Mdio::Error`]
/// rather than returning made-up register contents.
///
/// An implementation that cannot fail can use
/// [`core::convert::Infallible`] as its error type. Callers can then
/// destructure the result without a panic path:
///
/// ```
/// # use core::convert::Infallible;
/// # use ieee802_3_miim::{mdio::{Mdio, PhyAddress}, RegisterAddress};
/// struct Registers([u16; 32]);
///
/// impl Mdio for Registers {
///     type Error = Infallible;
///
///     fn read(&mut self, _phy: PhyAddress, reg: RegisterAddress) -> Result<u16, Infallible> {
///         Ok(self.0[reg.get() as usize])
///     }
///
///     fn write(
///         &mut self,
///         _phy: PhyAddress,
///         reg: RegisterAddress,
///         data: u16,
///     ) -> Result<(), Infallible> {
///         self.0[reg.get() as usize] = data;
///         Ok(())
///     }
/// }
///
/// let mut bus = Registers([0; 32]);
/// let phy = PhyAddress::new(0).unwrap();
/// let reg = RegisterAddress::new(1).unwrap();
/// let Ok(()) = bus.write(phy, reg, 0x7809);
/// let Ok(value) = bus.read(phy, reg);
/// assert_eq!(value, 0x7809);
/// ```
pub trait Mdio {
    /// The error returned when an MDIO transaction fails.
    type Error: core::fmt::Debug;

    /// Read MIIM register `reg` from phy `phy` over MDIO.
    fn read(&mut self, phy: PhyAddress, reg: RegisterAddress) -> Result<u16, Self::Error>;

    /// Write `data` to MIIM register `reg` on phy `phy` over MDIO.
    fn write(
        &mut self,
        phy: PhyAddress,
        reg: RegisterAddress,
        data: u16,
    ) -> Result<(), Self::Error>;
}

impl<T> Mdio for &mut T
where
    T: Mdio,
{
    type Error = T::Error;

    fn read(&mut self, phy: PhyAddress, reg: RegisterAddress) -> Result<u16, Self::Error> {
        <T as Mdio>::read(self, phy, reg)
    }

    fn write(
        &mut self,
        phy: PhyAddress,
        reg: RegisterAddress,
        data: u16,
    ) -> Result<(), Self::Error> {
        <T as Mdio>::write(self, phy, reg, data)
    }
}

/// An MIIM compatible PHY that is accessible
/// over MDIO.
#[derive(Debug, Clone)]
pub struct MdioPhy<M: Mdio> {
    /// The MDIO instance used for accessing the bus.
    pub mdio: M,
    /// The address of the MII device on the MDIO bus.
    pub address: PhyAddress,
}

#[cfg(feature = "defmt")]
impl<M: Mdio> defmt::Format for MdioPhy<M> {
    fn format(&self, fmt: defmt::Formatter) {
        defmt::write!(fmt, "MdioPhy {{ address: {} }}", self.address)
    }
}

impl<M: Mdio> MdioPhy<M> {
    /// Create a struct for managing a device on bus `mdio` at
    /// address `address`.
    pub fn new(mdio: M, address: PhyAddress) -> Self {
        Self { mdio, address }
    }
}

impl<M: Mdio> Miim for MdioPhy<M> {
    type Error = M::Error;

    fn read_raw(&mut self, address: RegisterAddress) -> Result<u16, Self::Error> {
        let addr = self.address;
        self.mdio.read(addr, address)
    }

    fn write_raw(&mut self, address: RegisterAddress, value: u16) -> Result<(), Self::Error> {
        let addr = self.address;
        self.mdio.write(addr, address, value)
    }
}
