#![cfg_attr(not(test), no_std)]
#![deny(missing_docs)]
#![doc = include_str!("../README.md")]

pub mod mdio;

pub mod mmd;
use mmd::Mmd;

pub mod registers;
use registers::*;

use crate::registers::{
    auto_negotiation::AutonegotiationAdvertisement, leader_follower::LeaderFollowerControl,
};

mod link_state;
pub use link_state::{GetLinkStateProcess, LinkStateError};

/// A MIIM register address.
///
/// The maximum MIIM register address is 31.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct RegisterAddress(u8);

impl RegisterAddress {
    /// Create a new register address.
    ///
    /// Returns `None` if `value > 31`.
    pub const fn new(value: u8) -> Option<Self> {
        if value < 32 {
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

/// The state of an (R)(G)MII link.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct LinkState {
    /// The speed of the link.
    pub speed: LinkSpeed,
    /// The duplex mode of the link.
    pub duplex: Duplex,
}

/// All link speeds that may be supported by a normal (R)(G)MII PHY.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum LinkSpeed {
    /// 10 Mbps
    Mbps10,
    /// 100 Mbps
    Mbps100,
    /// 1000 Mbps
    Mbps1000,
}

/// The PHY IDENT of a [`Miim`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct PhyIdent(u16, u16);

impl PhyIdent {
    /// Create a new PhyIdent
    ///
    /// `phy_ident_1` should be the contents of the ID1 register
    /// of the PHY, and `phy_ident_2` should be the contents of the
    /// ID2 register of the PHY.
    pub const fn new(phy_ident_1: u16, phy_ident_2: u16) -> Self {
        Self(phy_ident_1, phy_ident_2)
    }

    /// The raw values of this PhyIdent
    pub const fn raw(&self) -> (u16, u16) {
        (self.0, self.1)
    }

    /// The raw value of this PhyIdent, as u32
    pub const fn raw_u32(&self) -> u32 {
        (self.0 as u32) << 16 | (self.1 as u32)
    }

    /// The OUI of this PhyIdent
    pub const fn oui(&self) -> u32 {
        (self.0 as u32) << 6 & (self.1 as u32) >> 10
    }

    /// The model number of this PhyIdent
    pub const fn model_number(&self) -> u8 {
        (self.1 >> 4) as u8 & 0x3F
    }

    /// The revision number of this PhyIdent
    pub const fn revision(&self) -> u8 {
        (self.1) as u8 & 0x0F
    }

    /// Determine whether `self` and `other` are the same model from
    /// the same manufacturer, i.e. that their `oui`s and
    /// `model_number`s are identical.
    pub const fn is_same_mode(&self, other: &Self) -> bool {
        self.oui() == other.oui() && self.model_number() == other.model_number()
    }
}

/// An IEEE 802.3 compatible PHY that can be managed
/// using the Media Independent Interface Management (MIIM)
/// Interface.
///
/// Every register access can fail, and every function that accesses
/// a register returns [`Miim::Error`] when one does. A function that
/// performs several accesses stops at the first one that fails. The
/// accesses before it have taken effect: a sequence of writes may be
/// left partly applied, and bits that clear on read may already be
/// cleared.
///
/// An implementation that cannot fail can use
/// [`core::convert::Infallible`] as its error type, and callers can
/// then write `let Ok(status) = phy.status();`.
pub trait Miim {
    /// The error returned when a register access fails.
    type Error: core::fmt::Debug;

    /// Read the MIIM register at `address`.
    ///
    /// This is a read as specified by Clause 22 of
    /// the standard.
    #[doc(alias = "clause22_read")]
    #[doc(alias = "clause 22")]
    fn read_raw(&mut self, address: RegisterAddress) -> Result<u16, Self::Error>;

    /// Write `value` to the MIIM register at `address`.
    ///
    /// This is a write as specified by Clause 22 of
    /// the standard.
    #[doc(alias = "clause22_write")]
    #[doc(alias = "clause 22")]
    fn write_raw(&mut self, address: RegisterAddress, value: u16) -> Result<(), Self::Error>;

    /// Read `Register` on this PHY.
    #[doc(alias = "clause 22")]
    fn read<R: Register>(&mut self) -> Result<R, Self::Error> {
        let raw = self.read_raw(R::ADDRESS)?;
        Ok(raw.into())
    }

    /// Write `Register` on this PHY.
    #[doc(alias = "clause 22")]
    fn write<R: Register>(&mut self, value: R) -> Result<(), Self::Error> {
        let raw = value.into();
        self.write_raw(R::ADDRESS, raw)
    }

    /// Modify `Register` on this PHY.
    ///
    /// If the read fails, `f` is not called and nothing is written.
    fn modify<R: Register, F>(&mut self, f: F) -> Result<(), Self::Error>
    where
        F: FnOnce(&mut R),
    {
        let mut value = self.read()?;
        f(&mut value);
        self.write(value)
    }

    /// Check if the PHY is currently resetting
    fn is_resetting(&mut self) -> Result<bool, Self::Error> {
        Ok(self.read::<BasicControl>()?.reset())
    }

    /// Reset the PHY. Verify that the reset has completed by checking
    /// [`Self::is_resetting() == Ok(false)`][Self::is_resetting] before continuing usage.
    fn reset(&mut self) -> Result<(), Self::Error> {
        self.modify(|bcr: &mut BasicControl| {
            bcr.set_reset(true);
        })
    }

    /// Perform a reset and block until the reset has completed
    ///
    /// Returns the first error that occurs while starting the reset
    /// or while polling for its completion.
    fn blocking_reset(&mut self) -> Result<(), Self::Error> {
        self.reset()?;
        while self.is_resetting()? {}
        Ok(())
    }

    /// Read the basic status register for this PHY.
    fn status(&mut self) -> Result<BasicStatus, Self::Error> {
        self.read()
    }

    /// Check if the PHY reports its link as being up
    fn phy_link_up(&mut self) -> Result<bool, Self::Error> {
        Ok(self.status()?.link_status())
    }

    /// Read the PHY identifier for this PHY.
    ///
    /// Returns `Ok(None)` if the PHY does not support extended capabilities, i.e.
    /// [`Self::status()`][Self::status] reports
    /// `extended_capabilities() == false`
    fn phy_ident(&mut self) -> Result<Option<PhyIdent>, Self::Error> {
        if self.status()?.extended_capabilities() {
            const PHY_IDENT_1: RegisterAddress = RegisterAddress::new(2).unwrap();
            const PHY_IDENT_2: RegisterAddress = RegisterAddress::new(3).unwrap();

            let msb = self.read_raw(PHY_IDENT_1)?;
            let lsb = self.read_raw(PHY_IDENT_2)?;
            Ok(Some(PhyIdent::new(msb, lsb)))
        } else {
            Ok(None)
        }
    }

    /// The best advertisement this PHY supports and restart autonegotation.
    ///
    /// "Best", in this case, means largest amount of supported features
    fn set_best_autonegotation_advertisement(&mut self) -> Result<(), Self::Error> {
        let status: BasicStatus = self.read()?;

        // Extended capabilities are required to configure
        // autonegotiation.
        if !status.extended_capabilities() {
            return Ok(());
        }

        // Extended status == 1000BASE-T able
        if status.extended_status() {
            let extended: ExtendedStatus = self.read()?;
            let _1000base_t_fd = extended._1000base_t_fd();
            let _1000base_t_hd = extended._1000base_t_hd();

            self.modify(|r: &mut LeaderFollowerControl| {
                r.set__1000base_t_fd(_1000base_t_fd);
                r.set__1000base_t_hd(_1000base_t_hd);
            })?;
        }

        // Ignore 100baset4
        let _100base_x_fd = status._100base_x_fd();
        let _100base_x_hd = status._100base_x_hd();
        let _10base_t_fd = status._10base_t_fd();
        let _10base_t_hd = status._10base_t_hd();

        self.modify(|r: &mut AutonegotiationAdvertisement| {
            let mut tech_ability = r.technology_ability();
            tech_ability.set__100base_tx_fd(_100base_x_fd);
            tech_ability.set__100base_tx_hd(_100base_x_hd);
            tech_ability.set__10base_t_fd(_10base_t_fd);
            tech_ability.set__10base_t_hd(_10base_t_hd);
            r.set_technology_ability(tech_ability);
        })?;

        self.modify(|bcr: &mut BasicControl| {
            bcr.set_link_config(LinkConfig::Autonegotiate { restart: true });
        })
    }

    /// Get the current link state of this PHY.
    ///
    /// The outer `Result` reports a failed register access. The inner
    /// `Result` is the link state determined from the registers that
    /// were read.
    ///
    /// If you wish to perform the process of determining the link
    /// state of a spec-compilant PHY by other means, check out
    /// [`GetLinkStateProcess::start`] and [`GetLinkStateProcess::oneshot`].
    fn get_link_state(&mut self) -> Result<Result<LinkState, LinkStateError>, Self::Error> {
        use core::ops::ControlFlow;

        let process = match GetLinkStateProcess::start(self.read()?, self.read()?) {
            ControlFlow::Continue(c) => c,
            ControlFlow::Break(res) => return Ok(res),
        };

        let process = match process.next(self.read()?, self.read()?, self.read()?) {
            ControlFlow::Continue(c) => c,
            ControlFlow::Break(res) => return Ok(res),
        };

        Ok(process.next(self.read()?, self.read()?))
    }

    /// Set the autonegotiation advertisement and restart the autonegotiation
    /// process
    ///
    /// This is a no-op if the PHY does not support extended capabilities, i.e.
    /// [`Self::status()`][Self::status] reports
    /// `extended_capabilities() == false`
    fn set_autonegotiation_advertisement(
        &mut self,
        ad: AutonegotiationAdvertisement,
    ) -> Result<(), Self::Error> {
        let status = self.status()?;
        if !status.extended_capabilities() {
            return Ok(());
        }

        self.write(ad)?;

        self.modify(|bcr: &mut BasicControl| {
            bcr.set_link_config(LinkConfig::Autonegotiate { restart: true });
        })
    }

    /// Read an MMD register
    ///
    /// This is a read as specified by Clause 45 of
    /// the standard. The default implementation uses
    /// Clause 22 reads (see [`Mmd::read`]) to perform
    /// this operation.
    #[doc(alias = "clause45_read")]
    #[doc(alias = "clause 45")]
    fn mmd_read(
        &mut self,
        device_address: arbitrary_int::u5,
        reg_address: u16,
    ) -> Result<u16, Self::Error>
    where
        Self: Sized,
    {
        Mmd::read(self, device_address, reg_address)
    }

    /// Write an MMD register
    ///
    /// This is a write as specified by Clause 45 of
    /// the standard. The default implementation uses
    /// Clause 22 writes (see [`Mmd::write`]) to perform
    /// this operation.
    #[doc(alias = "clause45_write")]
    #[doc(alias = "clause 45")]
    fn mmd_write(
        &mut self,
        device_address: arbitrary_int::u5,
        reg_address: u16,
        reg_value: u16,
    ) -> Result<(), Self::Error>
    where
        Self: Sized,
    {
        Mmd::write(self, device_address, reg_address, reg_value)
    }
}

#[cfg(test)]
mod link_ordering {
    use crate::{registers::Duplex, LinkSpeed, LinkState, Miim, RegisterAddress};

    #[test]
    fn gig_greatest() {
        assert!(LinkSpeed::Mbps1000 > LinkSpeed::Mbps100);
        assert!(LinkSpeed::Mbps1000 > LinkSpeed::Mbps10);
    }

    #[test]
    fn _100_bigger_than_10() {
        assert!(LinkSpeed::Mbps100 > LinkSpeed::Mbps10);
    }

    #[test]
    fn duplex_ordering() {
        assert!(Duplex::Full > Duplex::Half);
    }

    #[test]
    fn link_state_ordering() {
        assert!(
            LinkState {
                speed: LinkSpeed::Mbps1000,
                duplex: Duplex::Full
            } > LinkState {
                speed: LinkSpeed::Mbps1000,
                duplex: Duplex::Half
            }
        );

        assert!(
            LinkState {
                speed: LinkSpeed::Mbps1000,
                duplex: Duplex::Full
            } > LinkState {
                speed: LinkSpeed::Mbps100,
                duplex: Duplex::Full
            }
        )
    }

    struct MockPhy {
        registers: [u16; 16],
    }

    impl Miim for MockPhy {
        type Error = core::convert::Infallible;

        fn read_raw(&mut self, address: RegisterAddress) -> Result<u16, Self::Error> {
            Ok(self.registers[address.get() as usize])
        }

        fn write_raw(&mut self, address: RegisterAddress, value: u16) -> Result<(), Self::Error> {
            self.registers[address.get() as usize] = value;
            Ok(())
        }
    }

    const GIGABIT_GIGABIT_PARTNER: MockPhy = MockPhy {
        #[rustfmt::skip]
        registers: [
            0x1000, 0x79ad, 0x001c, 0xc800, 0x0de1, 0xc1e1, 0x006d, 0x2001,
            0x6001, 0x0200, 0x3800, 0x0000, 0x0000, 0x0000, 0x0000, 0x2000,
        ],
    };

    const GIGABIT_100M_PARTNER: MockPhy = MockPhy {
        #[rustfmt::skip]
        registers: [
            0x1040, 0x79ad, 0x001c, 0xc800, 0x0de1, 0x51e1, 0x0065, 0x2001,
            0x0000, 0x0200, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x2000,
        ],
    };

    const GIGABIT_10M_PARTNER: MockPhy = MockPhy {
        #[rustfmt::skip]
        registers: [
        0x1000, 0x79ad, 0x001c, 0xc800, 0x01e1, 0x4061, 0x0067, 0x2801,
        0x0000, 0x0200, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x2000,
        ],
    };

    const LINK_NOT_UP: MockPhy = MockPhy {
        #[rustfmt::skip]
        registers: [
            0x1000, 0x7989, 0x001c, 0xc800, 0x0de1, 0x0000, 0x0064, 2801,
            0x0000, 0x0200, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 2000,
        ],
    };

    const AUTONEG_INCOMPLETE: MockPhy = MockPhy {
        #[rustfmt::skip]
        registers: [
            // Same as LINK_NOT_UP, but with link status bit set
            0x1000, 0x7989 | (1 << 2), 0x001c, 0xc800, 0x0de1, 0x0000, 0x0064, 2801,
            0x0000, 0x0200, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 2000,
        ],
    };

    #[test]
    fn link_not_up() {
        let mut phy = LINK_NOT_UP;

        let Ok(state) = phy.get_link_state();

        assert_eq!(state, Err(crate::LinkStateError::NoLink))
    }

    #[test]
    fn autoneg_incomplete() {
        let mut phy = AUTONEG_INCOMPLETE;

        let Ok(state) = phy.get_link_state();

        assert_eq!(
            state,
            Err(crate::LinkStateError::AutonegotiationNotCompleted)
        )
    }

    #[test]
    fn link_state_10fd() {
        let mut phy = GIGABIT_10M_PARTNER;

        let Ok(state) = phy.get_link_state();

        assert_eq!(
            state,
            Ok(LinkState {
                speed: crate::LinkSpeed::Mbps10,
                duplex: crate::registers::Duplex::Full
            })
        )
    }

    #[test]
    fn link_state_100fd() {
        let mut phy = GIGABIT_100M_PARTNER;

        let Ok(state) = phy.get_link_state();

        assert_eq!(
            state,
            Ok(LinkState {
                speed: crate::LinkSpeed::Mbps100,
                duplex: crate::registers::Duplex::Full
            })
        )
    }

    #[test]
    fn link_state_1gfd() {
        let mut phy = GIGABIT_GIGABIT_PARTNER;

        let Ok(state) = phy.get_link_state();

        assert_eq!(
            state,
            Ok(LinkState {
                speed: crate::LinkSpeed::Mbps1000,
                duplex: crate::registers::Duplex::Full
            })
        )
    }
}

#[cfg(test)]
mod fallible_access {
    use arbitrary_int::u5;

    use crate::{
        mdio::{Mdio, MdioPhy, PhyAddress},
        registers::BasicControl,
        Miim, RegisterAddress,
    };

    #[derive(Debug, PartialEq)]
    struct Timeout;

    /// An MDIO bus that times out on a chosen access and records
    /// every access it completes.
    struct FlakyMdio {
        registers: [u16; 32],
        /// Fail reads of register `.0` once it has been read `.1` times.
        fail_read: Option<(u8, usize)>,
        /// Fail writes of register `.0` once it has been written `.1` times.
        fail_write: Option<(u8, usize)>,
        accesses: Vec<(&'static str, u8, u16)>,
    }

    impl FlakyMdio {
        fn new(registers: [u16; 32]) -> Self {
            Self {
                registers,
                fail_read: None,
                fail_write: None,
                accesses: Vec::new(),
            }
        }

        fn fails(&self, kind: &str, rule: Option<(u8, usize)>, reg: u8) -> bool {
            let Some((fail_reg, after)) = rule else {
                return false;
            };
            let done = self
                .accesses
                .iter()
                .filter(|(k, r, _)| *k == kind && *r == reg)
                .count();
            fail_reg == reg && done >= after
        }
    }

    impl Mdio for FlakyMdio {
        type Error = Timeout;

        fn read(&mut self, _phy: PhyAddress, reg: RegisterAddress) -> Result<u16, Timeout> {
            if self.fails("read", self.fail_read, reg.get()) {
                return Err(Timeout);
            }
            let value = self.registers[reg.get() as usize];
            self.accesses.push(("read", reg.get(), value));
            Ok(value)
        }

        fn write(
            &mut self,
            _phy: PhyAddress,
            reg: RegisterAddress,
            data: u16,
        ) -> Result<(), Timeout> {
            if self.fails("write", self.fail_write, reg.get()) {
                return Err(Timeout);
            }
            self.registers[reg.get() as usize] = data;
            self.accesses.push(("write", reg.get(), data));
            Ok(())
        }
    }

    fn phy(mdio: &mut FlakyMdio) -> MdioPhy<&mut FlakyMdio> {
        MdioPhy::new(mdio, PhyAddress::new(1).unwrap())
    }

    /// A gigabit PHY with a gigabit link partner, so that
    /// `get_link_state` reaches its last stage.
    fn gigabit_link() -> [u16; 32] {
        let mut registers = [0; 32];
        registers[..16].copy_from_slice(&[
            0x1000, 0x79ad, 0x001c, 0xc800, 0x0de1, 0xc1e1, 0x006d, 0x2001, 0x6001, 0x0200, 0x3800,
            0x0000, 0x0000, 0x0000, 0x0000, 0x2000,
        ]);
        registers
    }

    #[test]
    fn read_error_reaches_caller() {
        let mut mdio = FlakyMdio::new([0; 32]);
        mdio.fail_read = Some((1, 0));

        assert_eq!(phy(&mut mdio).status().map(|_| ()), Err(Timeout));
        assert_eq!(phy(&mut mdio).phy_link_up(), Err(Timeout));
        assert_eq!(phy(&mut mdio).phy_ident(), Err(Timeout));
        assert_eq!(phy(&mut mdio).get_link_state(), Err(Timeout));
    }

    #[test]
    fn get_link_state_succeeds_without_failure() {
        let mut mdio = FlakyMdio::new(gigabit_link());

        let state = phy(&mut mdio).get_link_state();

        assert!(matches!(state, Ok(Ok(_))));
    }

    #[test]
    fn get_link_state_error_in_later_stages() {
        // Register 6 is read in the second stage, register 10 in the third.
        for reg in [6, 10] {
            let mut mdio = FlakyMdio::new(gigabit_link());
            mdio.fail_read = Some((reg, 0));

            assert_eq!(
                phy(&mut mdio).get_link_state(),
                Err(Timeout),
                "register {reg}"
            );
        }
    }

    #[test]
    fn modify_writes_nothing_when_read_fails() {
        let mut mdio = FlakyMdio::new([0; 32]);
        mdio.fail_read = Some((0, 0));

        let mut called = false;
        let result = phy(&mut mdio).modify(|_: &mut BasicControl| called = true);

        assert_eq!(result, Err(Timeout));
        assert!(!called);
        assert!(mdio.accesses.is_empty());
    }

    #[test]
    fn modify_returns_write_error() {
        let mut mdio = FlakyMdio::new([0; 32]);
        mdio.fail_write = Some((0, 0));

        let result = phy(&mut mdio).modify(|r: &mut BasicControl| r.set_reset(true));

        assert_eq!(result, Err(Timeout));
        assert_eq!(mdio.accesses, [("read", 0, 0)]);
    }

    #[test]
    fn blocking_reset_returns_poll_error() {
        let mut mdio = FlakyMdio::new([0; 32]);
        // The read and write that start the reset succeed. The first
        // poll of register 0 fails.
        mdio.fail_read = Some((0, 1));

        assert_eq!(phy(&mut mdio).blocking_reset(), Err(Timeout));
        assert_eq!(mdio.accesses, [("read", 0, 0), ("write", 0, 0x8000)]);
    }

    #[test]
    fn set_best_advertisement_stops_at_failed_write() {
        let mut mdio = FlakyMdio::new(gigabit_link());
        // Fail the write of the autonegotiation advertisement (register 4),
        // after the 1000BASE-T advertisement (register 9) has been written.
        mdio.fail_write = Some((4, 0));

        let result = phy(&mut mdio).set_best_autonegotation_advertisement();

        assert_eq!(result, Err(Timeout));
        assert!(mdio.accesses.contains(&("write", 9, 0x0200)));
        // Autonegotiation was not restarted.
        assert!(!mdio
            .accesses
            .iter()
            .any(|(k, r, _)| *k == "write" && *r == 0));
    }

    #[test]
    fn mmd_read_sequence_and_value() {
        let mut mdio = FlakyMdio::new([0; 32]);

        // The mock does not model an MMD, so the data read back is the
        // last value written to register 14: the MMD register address.
        let value = phy(&mut mdio).mmd_read(u5::new(3), 0x8010);

        assert_eq!(value, Ok(0x8010));
        assert_eq!(
            mdio.accesses,
            [
                ("write", 13, 0x0003),
                ("write", 14, 0x8010),
                ("write", 13, 0x4003),
                ("read", 14, 0x8010),
            ]
        );
    }

    #[test]
    fn mmd_read_stops_at_first_failed_access() {
        let mut mdio = FlakyMdio::new([0; 32]);
        mdio.fail_write = Some((14, 0));

        let result = phy(&mut mdio).mmd_read(u5::new(3), 0x8010);

        assert_eq!(result, Err(Timeout));
        // Only the first write to the MMD access control register completed.
        assert_eq!(mdio.accesses, [("write", 13, 0x0003)]);
    }

    #[test]
    fn mmd_write_sequence_unchanged() {
        let mut mdio = FlakyMdio::new([0; 32]);

        phy(&mut mdio)
            .mmd_write(u5::new(3), 0x8010, 0xabcd)
            .unwrap();

        assert_eq!(
            mdio.accesses,
            [
                ("write", 13, 0x0003),
                ("write", 14, 0x8010),
                ("write", 13, 0x4003),
                ("write", 14, 0xabcd),
            ]
        );
    }
}
