//! The debug reports of esp-miner-rs, apart from any runtime.
//!
//! A report is what a miner publishes when its user asks for a debug report and agrees to send
//! it. It is versioned ([`Report`]): version 1 holds the ASIC register dump ([`RegisterDump`],
//! ESP-Miner's format 1), every register address of the chips read after a hard reset and again
//! once the chain is brought up, with the frames sent to bring it up; later versions add sections
//! next to it: version 2 the cores' activity during a minute of fixed jobs and the core registers
//! ([`v2`]), version 3 the core registers right after the hard reset too, version 4 which bits
//! of a nonce name the chip that found it ([`v4`]). A report is checked field by field and kept in
//! its normal form only
//! ([`Report::parse`]), so that nothing but what its version names is ever stored: no address,
//! name, network or pool of the sender.

pub mod date;
pub mod frame;
pub mod html;
pub mod registers;
pub mod report;
pub mod v2;
pub mod v4;

pub use registers::{RegisterDump, Scan, Tx};
pub use report::{MAX_BODY, Report, Summary, V1, V2, V3, V4, VERSIONS};
