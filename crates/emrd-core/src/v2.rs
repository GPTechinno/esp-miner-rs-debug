//! The sections version 2 adds next to the register dump: `activity`, what the chips' cores do
//! during a minute of fixed jobs at difficulty 1, and `cores`, the core registers read through
//! `CORE_REGISTER_CONTROL` (`0x3C`) with `CORE_RESPONSE` (`0x40`) read after each.

use serde::{Deserialize, Serialize};

use crate::registers::{hex, most, real, text};

/// Core numbers of a nonce (its bits 31:25).
pub const CORE_IDS: u16 = 128;
/// Small cores of a core at most.
pub const MAX_SMALL_CORES: u16 = 16;
/// Hash domains of a chip at most.
pub const MAX_DOMAINS: usize = 8;
/// The first bytes the chain sent during the minute, at most.
pub const MAX_RX_HEAD: usize = 11 * 1024;
/// Core register reads a section holds at most.
pub const MAX_CORE_READS: usize = 1024;
/// Bytes kept of the chain's answer to one core register read at most.
pub const MAX_CORE_RX: usize = 16 * 1024;
/// Bytes of an answer to a read of `CORE_RESPONSE` at most.
pub const MAX_LATCHED: usize = 512;

/// A minute of fixed jobs at difficulty 1: every nonce counted by chip, core and small core.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Activity {
    /// `done`, or why it stopped.
    pub status: String,
    /// How long the chips mined, in ms.
    pub duration: u64,
    /// The chips' frequency, in MHz.
    pub frequency: f64,
    /// The chips' difficulty: 1.
    pub difficulty: u32,
    /// The version bits the chips rolled, 8 hex digits.
    pub version_mask: String,
    /// The chips counted.
    pub chips: u16,
    /// Core numbers of a nonce: 128.
    pub cores: u16,
    pub small_cores: u16,
    pub jobs: u32,
    /// Nonces meeting difficulty 1, and those that do not.
    pub valid: u32,
    pub invalid: u32,
    /// Nonces of a job no longer known, and answers that were not nonces.
    pub unknown_job: u32,
    pub other_responses: u32,
    /// The chips' counters at the start and at the end.
    pub readings: Vec<Reading>,
    /// By chip, then one for the nonces of no known chip: a 16-bit count for each core and small
    /// core, core after core, in hex.
    pub valid_counts: Vec<String>,
    pub invalid_counts: Vec<String>,
    /// The first bytes the chain sent, in hex.
    pub rx: String,
}

/// The chips' counters at `time` ms from the start.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Reading {
    pub time: u64,
    pub chips: Vec<ChipCounters>,
}

/// A chip's counters, `null` when it did not answer: its hash counter (a count each 2^32 hashes),
/// those of its hash domains, its nonce error counter.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChipCounters {
    pub total: Option<u32>,
    pub domains: Option<Vec<u32>>,
    pub errors: Option<u32>,
}

impl Activity {
    /// Checks every field, and lowers the case of the hex ones.
    pub fn check(&mut self) -> Result<(), String> {
        text("an activity's status", &self.status, 1, 64)?;
        most("duration", self.duration, 3_600_000)?;
        real("an activity's frequency", self.frequency, 0.0, 2000.0)?;
        if self.difficulty == 0 {
            return Err("difficulty must be at least 1".into());
        }
        if self.version_mask.len() != 8 {
            return Err("versionMask must be 8 hex digits".into());
        }
        hex("versionMask", &mut self.version_mask, 4)?;
        most("an activity's chips", self.chips, 255)?;
        if self.cores != CORE_IDS {
            return Err(format!("cores must be {CORE_IDS}"));
        }
        if self.small_cores == 0 || self.small_cores > MAX_SMALL_CORES {
            return Err(format!("smallCores must be 1 to {MAX_SMALL_CORES}"));
        }
        most("readings", self.readings.len(), 2)?;
        for reading in &self.readings {
            most("a reading's time", reading.time, 3_600_000)?;
            most("a reading's chips", reading.chips.len(), 255)?;
            for chip in &reading.chips {
                if let Some(domains) = &chip.domains {
                    most("a chip's domains", domains.len(), MAX_DOMAINS)?;
                }
            }
        }
        let rows = usize::from(self.chips) + 1;
        let row = 4 * usize::from(self.cores) * usize::from(self.small_cores);
        for (name, counts) in [
            ("validCounts", &mut self.valid_counts),
            ("invalidCounts", &mut self.invalid_counts),
        ] {
            if counts.len() != rows {
                return Err(format!("{name} must hold a row per chip and one more"));
            }
            for counts in counts.iter_mut() {
                if counts.len() != row {
                    return Err(format!("a row of {name} must be {row} hex digits"));
                }
                hex(name, counts, row / 2)?;
            }
        }
        hex("an activity's rx", &mut self.rx, MAX_RX_HEAD)
    }

    /// The count of `chip` (`chips` for no known chip), core and small core.
    pub fn count(&self, valid: bool, chip: usize, core: usize, small_core: usize) -> u16 {
        let rows = if valid {
            &self.valid_counts
        } else {
            &self.invalid_counts
        };
        let at = 4 * (core * usize::from(self.small_cores) + small_core);
        rows.get(chip)
            .and_then(|r| r.get(at..at + 4))
            .and_then(|h| u16::from_str_radix(h, 16).ok())
            .unwrap_or(0)
    }

    /// The nonces of a chip's core, all its small cores.
    pub fn core_count(&self, valid: bool, chip: usize, core: usize) -> u32 {
        (0..usize::from(self.small_cores))
            .map(|s| u32::from(self.count(valid, chip, core, s)))
            .sum()
    }
}

/// The core register reads.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct CoreScan {
    /// `done`, or why it stopped.
    pub status: String,
    pub baud: u32,
    pub frequency: f64,
    /// `MISC_CONTROL` (`0x18`) as read, and as written for the reads (8 hex digits).
    pub misc_control: Option<String>,
    pub misc_control_written: Option<String>,
    /// The ticket mask written to keep the nonces away meanwhile.
    pub ticket_mask: Option<String>,
    /// The answer to a read of `CORE_RESPONSE` before any core register read.
    pub response_before: String,
    /// Reads that did not fit.
    pub dropped: u32,
    pub reads: Vec<CoreRead>,
}

/// One read of a core register.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct CoreRead {
    pub reg: u8,
    /// The value field of the read.
    pub data: u8,
    /// The core read, or `null` for all of them.
    pub core: Option<u16>,
    /// The write to every core before the read, undone after.
    pub measure: Option<Measure>,
    /// What the chain answered, in hex, and the bytes that did not fit.
    pub rx: String,
    pub rx_dropped: u32,
    /// The answer to the read of `CORE_RESPONSE` after it.
    pub latched: String,
}

/// The write to a core register before a read (the start of a measurement, or a test value), and
/// the value written after it: to every core, or to `core` alone (from version 3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Measure {
    pub reg: u8,
    pub value: u8,
    pub undo: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub core: Option<u16>,
}

fn word(name: &str, value: &mut Option<String>) -> Result<(), String> {
    match value {
        Some(v) if v.len() == 8 => hex(name, v, 4),
        Some(_) => Err(format!("{name} must be 8 hex digits")),
        None => Ok(()),
    }
}

impl CoreScan {
    /// Checks every field, and lowers the case of the hex ones.
    pub fn check(&mut self) -> Result<(), String> {
        text("the core reads' status", &self.status, 1, 64)?;
        most("the core reads' baud", self.baud, 20_000_000)?;
        real("the core reads' frequency", self.frequency, 0.0, 2000.0)?;
        word("miscControl", &mut self.misc_control)?;
        word("miscControlWritten", &mut self.misc_control_written)?;
        word("ticketMask", &mut self.ticket_mask)?;
        hex("responseBefore", &mut self.response_before, 128)?;
        most("dropped", self.dropped, 1_000_000)?;
        most("reads", self.reads.len(), MAX_CORE_READS)?;
        for read in &mut self.reads {
            most("a read's register", read.reg, 31)?;
            if let Some(core) = read.core {
                most("a read's core", core, 511)?;
            }
            if let Some(measure) = &read.measure {
                most("a measure's register", measure.reg, 31)?;
                if let Some(core) = measure.core {
                    most("a measure's core", core, 511)?;
                }
            }
            hex("a read's rx", &mut read.rx, MAX_CORE_RX)?;
            most("rxDropped", read.rx_dropped, 1_000_000)?;
            hex("a read's latched answer", &mut read.latched, MAX_LATCHED)?;
        }
        Ok(())
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use crate::registers::{framed, sample_dump};

    /// A row of counts of one chip: `ones` small cores of core 5 found one nonce each.
    fn row(ones: usize) -> String {
        let mut row = "0000".repeat(128 * 16);
        for s in 0..ones {
            let at = 4 * (5 * 16 + s);
            row.replace_range(at..at + 4, "0001");
        }
        row
    }

    /// A version 2 report of one chip, its activity and two core register reads.
    pub(crate) fn sample_v2() -> String {
        format!(
            "{{\"version\":2,\"registers\":{},\"activity\":{{\"status\":\"done\",\"duration\":60000,\
             \"frequency\":525,\"difficulty\":1,\"versionMask\":\"1fffe000\",\"chips\":1,\"cores\":128,\
             \"smallCores\":16,\"jobs\":30,\"valid\":3,\"invalid\":1,\"unknownJob\":0,\"otherResponses\":2,\
             \"readings\":[{{\"time\":0,\"chips\":[{{\"total\":10,\"domains\":[1,2,3,4],\"errors\":0}}]}},\
             {{\"time\":60010,\"chips\":[{{\"total\":15000,\"domains\":null,\"errors\":null}}]}}],\
             \"validCounts\":[\"{}\",\"{}\"],\"invalidCounts\":[\"{}\",\"{}\"],\"rx\":\"AA55\"}},\
             \"cores\":{{\"status\":\"done\",\"baud\":1000000,\"frequency\":525,\"miscControl\":\"f000c100\",\
             \"miscControlWritten\":\"ff0fc100\",\"ticketMask\":\"fffffffe\",\"responseBefore\":\"\",\
             \"dropped\":0,\"reads\":[\
             {{\"reg\":0,\"data\":0,\"core\":null,\"measure\":null,\"rx\":\"\",\"rxDropped\":0,\"latched\":\"{}\"}},\
             {{\"reg\":4,\"data\":0,\"core\":7,\"measure\":{{\"reg\":3,\"value\":1,\"undo\":0}},\"rx\":\"0102\",\
             \"rxDropped\":0,\"latched\":\"\"}}]}}}}",
            sample_dump(),
            row(3),
            row(0),
            row(1),
            row(0),
            framed(0x4800, 0, 0x40),
        )
    }

    /// [`sample_v2`] with its first `from` made `to`.
    pub(crate) fn sample_v2_with(from: &str, to: &str) -> String {
        let sample = sample_v2();
        assert!(sample.contains(from), "{from}");
        sample.replacen(from, to, 1)
    }
}
