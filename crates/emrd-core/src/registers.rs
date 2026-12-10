//! The ASIC register dump, format 1, as ESP-Miner's register dump mode and esp-miner-rs write it:
//! the `registers` section of a report.

use serde::{Deserialize, Serialize};

/// Register addresses a scan reads: 0x00 to 0xFF.
pub const REGISTERS: usize = 256;
/// Scans a dump holds at most (two passes of each stage are sent today).
pub const MAX_SCANS: usize = 8;
/// Frames sent to the chips a dump holds at most.
pub const MAX_TX: usize = 4096;
/// Bytes kept of the answer to a read, or of a frame sent.
pub const MAX_BYTES: usize = 128;

/// An ASIC register dump: the board, the settings, the scans of every register address, and the
/// frames sent to bring the chain up.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct RegisterDump {
    /// 1.
    pub format: u32,
    /// `done`, or `error` when the dump stopped early.
    pub status: String,
    /// Why it stopped, or empty.
    pub error: String,
    /// The firmware's name and version.
    pub firmware: String,
    /// The board's version number (`204`, `601`, `1201`, …).
    pub board_version: String,
    /// The board's family (`Ultra`, `Gamma`, …).
    pub family: String,
    /// The ASIC's model (`BM1366`, …).
    pub asic_model: String,
    /// The chips the board carries.
    pub asic_count: u16,
    pub voltage_domains: u16,
    /// The core voltage setting, in mV.
    pub core_voltage: u16,
    /// The frequency setting, in MHz.
    pub frequency: f64,
    /// `ok` once the chain came up, else why not.
    pub init_status: String,
    /// The chips found by the chain's bring-up.
    pub init_chip_count: u16,
    pub scans: Vec<Scan>,
    /// Frames sent that were not kept.
    pub tx_dropped: u32,
    pub tx: Vec<Tx>,
}

/// One read of every register address, on every chip at once.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Scan {
    /// `reset` (after the hard reset, before anything is written) or `init` (once the chain is
    /// up).
    pub stage: String,
    /// The read of the stage, from 0: two reads tell the registers that change by themselves.
    pub pass: u8,
    /// The serial link's baudrate.
    pub baud: u32,
    /// The core voltage read back, in mV.
    pub core_voltage_actual: i16,
    /// The chips' frequency, in MHz.
    pub frequency_actual: f64,
    /// The length of an answer frame, 9 or 11 bytes, as register 0x00's answer shows; 0 when that
    /// answer is not made of frames.
    pub frame_length: u8,
    /// The chips that answered register 0x00.
    pub chip_count: u8,
    /// The chip id of the first chip, four hex digits.
    pub chip_id: String,
    /// For each register address, the bytes answered, in hex (empty: no answer).
    pub rx: Vec<String>,
}

/// A frame sent to the chips while the chain was brought up.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Tx {
    /// Milliseconds from the start of the dump.
    pub time: u32,
    /// The scans done before it.
    pub scan: u8,
    /// The serial link's baudrate.
    pub baud: u32,
    /// The frame, in hex.
    pub data: String,
}

/// Checks `s` is printable ASCII of `min` to `max` bytes.
pub(crate) fn text(name: &str, s: &str, min: usize, max: usize) -> Result<(), String> {
    if s.len() < min || s.len() > max {
        return Err(format!("{name} must be {min} to {max} characters"));
    }
    if !s.bytes().all(|b| (0x20..=0x7E).contains(&b)) {
        return Err(format!("{name} must be printable ASCII"));
    }
    Ok(())
}

/// Checks `s` is hex of whole bytes, at most `max` of them, and lowers its case.
pub(crate) fn hex(name: &str, s: &mut str, max: usize) -> Result<(), String> {
    if !s.len().is_multiple_of(2) || s.len() > 2 * max || !s.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return Err(format!("{name} must be hex of at most {max} bytes"));
    }
    s.make_ascii_lowercase();
    Ok(())
}

/// Checks `v` is a number from `min` to `max`.
pub(crate) fn real(name: &str, v: f64, min: f64, max: f64) -> Result<(), String> {
    if !v.is_finite() || v < min || v > max {
        return Err(format!("{name} must be from {min} to {max}"));
    }
    Ok(())
}

pub(crate) fn most<T: PartialOrd + core::fmt::Display>(
    name: &str,
    v: T,
    max: T,
) -> Result<(), String> {
    if v > max {
        return Err(format!("{name} must be at most {max}"));
    }
    Ok(())
}

impl RegisterDump {
    /// Checks every field, and lowers the case of the hex ones.
    pub fn check(&mut self) -> Result<(), String> {
        if self.format != 1 {
            return Err("format must be 1".into());
        }
        if self.status != "done" && self.status != "error" {
            return Err("status must be done or error".into());
        }
        text("error", &self.error, 0, 64)?;
        text("firmware", &self.firmware, 1, 64)?;
        text("boardVersion", &self.board_version, 1, 16)?;
        text("family", &self.family, 1, 32)?;
        text("asicModel", &self.asic_model, 1, 32)?;
        most("asicCount", self.asic_count, 255)?;
        most("voltageDomains", self.voltage_domains, 64)?;
        most("coreVoltage", self.core_voltage, 5000)?;
        real("frequency", self.frequency, 0.0, 2000.0)?;
        text("initStatus", &self.init_status, 0, 64)?;
        most("initChipCount", self.init_chip_count, 255)?;
        most("scans", self.scans.len(), MAX_SCANS)?;
        for scan in &mut self.scans {
            if scan.stage.is_empty()
                || scan.stage.len() > 16
                || !scan.stage.bytes().all(|b| b.is_ascii_lowercase())
            {
                return Err("a scan's stage must be 1 to 16 lowercase letters".into());
            }
            most("a scan's pass", scan.pass, 15)?;
            most("a scan's baud", scan.baud, 20_000_000)?;
            real("frequencyActual", scan.frequency_actual, 0.0, 2000.0)?;
            if ![0, 9, 11].contains(&scan.frame_length) {
                return Err("frameLength must be 0, 9 or 11".into());
            }
            most("chipCount", scan.chip_count, 255)?;
            if scan.chip_id.len() != 4 {
                return Err("chipId must be 4 hex digits".into());
            }
            hex("chipId", &mut scan.chip_id, 2)?;
            if scan.rx.len() != REGISTERS {
                return Err(format!("a scan's rx must hold {REGISTERS} answers"));
            }
            for rx in &mut scan.rx {
                hex("an rx answer", rx, MAX_BYTES)?;
            }
        }
        most("txDropped", self.tx_dropped, 1_000_000)?;
        most("tx", self.tx.len(), MAX_TX)?;
        let scans = self.scans.len();
        for tx in &mut self.tx {
            most("a frame's scan", usize::from(tx.scan), scans)?;
            most("a frame's baud", tx.baud, 20_000_000)?;
            hex("a frame's data", &mut tx.data, MAX_BYTES)?;
            if tx.data.is_empty() {
                return Err("a frame's data must not be empty".into());
            }
        }
        Ok(())
    }

    /// The chip id the scans read: the first scan's that has one.
    pub fn chip_id(&self) -> &str {
        self.scans
            .iter()
            .find(|s| s.frame_length != 0)
            .map(|s| s.chip_id.as_str())
            .unwrap_or("")
    }

    /// The stages of the scans, in their order.
    pub fn stages(&self) -> Vec<&str> {
        let mut stages: Vec<&str> = Vec::new();
        for scan in &self.scans {
            if !stages.contains(&scan.stage.as_str()) {
                stages.push(&scan.stage);
            }
        }
        stages
    }

    /// The scans of `stage`, by pass.
    pub fn scans_of(&self, stage: &str) -> Vec<&Scan> {
        let mut scans: Vec<&Scan> = self.scans.iter().filter(|s| s.stage == stage).collect();
        scans.sort_by_key(|s| s.pass);
        scans
    }
}

#[cfg(test)]
pub(crate) use tests::{framed, sample, sample_dump};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::report::Report;

    /// A chip's 9-byte answer in hex: `AA 55`, the value, the chip's address, the register's,
    /// the CRC5.
    pub(crate) fn framed(value: u32, chip: u8, register: u8) -> String {
        let mut f = vec![0xAA, 0x55];
        f.extend(value.to_be_bytes());
        f.extend([chip, register, 0]);
        f[8] = (0..32)
            .find(|&c| {
                f[8] = c;
                crate::frame::crc5(&f[2..]) == 0
            })
            .unwrap();
        f.iter().map(|b| format!("{b:02x}")).collect()
    }

    /// A dump of one chip, as ESP-Miner writes it: register `r` reads `r << 24` after the reset,
    /// and nothing answers once the chain is up.
    pub(crate) fn sample_dump() -> String {
        let reset: Vec<String> = (0..REGISTERS)
            .map(|r| format!("\"{}\"", framed((r as u32) << 24, 0, r as u8)))
            .collect();
        let empty: Vec<String> = (0..REGISTERS).map(|_| "\"\"".into()).collect();
        format!(
            "{{\"format\":1,\"status\":\"done\",\"error\":\"\",\"firmware\":\"esp-miner-rs 0.2.0\",\
             \"boardVersion\":\"204\",\"family\":\"Ultra\",\"asicModel\":\"BM1366\",\"asicCount\":1,\
             \"voltageDomains\":1,\"coreVoltage\":1200,\"frequency\":500,\"initStatus\":\"ok\",\
             \"initChipCount\":1,\"scans\":[\
             {{\"stage\":\"reset\",\"pass\":0,\"baud\":115200,\"coreVoltageActual\":1191,\"frequencyActual\":50,\
             \"frameLength\":9,\"chipCount\":1,\"chipId\":\"1366\",\"rx\":[{}]}},\
             {{\"stage\":\"init\",\"pass\":0,\"baud\":1000000,\"coreVoltageActual\":1191,\"frequencyActual\":500,\
             \"frameLength\":0,\"chipCount\":0,\"chipId\":\"0000\",\"rx\":[{}]}}],\
             \"txDropped\":0,\"tx\":[{{\"time\":12,\"scan\":1,\"baud\":115200,\"data\":\"55AA51090000A4900000000000\"}}]}}",
            reset.join(","),
            empty.join(",")
        )
    }

    /// A report of version 1 around [`sample_dump`].
    pub(crate) fn sample() -> String {
        format!("{{\"version\":1,\"registers\":{}}}", sample_dump())
    }

    /// The register dump of a report's body.
    fn parse(body: &str) -> Result<RegisterDump, String> {
        Report::parse(body.as_bytes()).map(|r| r.registers().clone())
    }

    #[test]
    fn a_dump_parses_and_keeps_its_normal_form() {
        let dump = parse(&sample()).unwrap();
        assert_eq!(dump.board_version, "204");
        assert_eq!(dump.scans.len(), 2);
        assert_eq!(dump.tx[0].data, "55aa51090000a4900000000000");
        assert_eq!(dump.chip_id(), "1366");
        assert_eq!(dump.stages(), vec!["reset", "init"]);
    }

    #[test]
    fn an_unknown_key_is_refused() {
        let body = sample().replacen("\"format\":1,", "\"format\":1,\"hostname\":\"bitaxe\",", 1);
        let e = parse(&body).unwrap_err();
        assert!(e.contains("unknown field"), "{e}");
        let body = sample().replacen("\"pass\":0,", "\"pass\":0,\"ip\":\"1.2.3.4\",", 1);
        assert!(parse(&body).is_err());
    }

    #[test]
    fn a_missing_key_is_refused() {
        let body = sample().replacen("\"txDropped\":0,", "", 1);
        assert!(parse(&body).is_err());
    }

    #[test]
    fn bounds_are_checked() {
        let cases = [
            ("\"format\":1", "\"format\":2"),
            ("\"status\":\"done\"", "\"status\":\"running\""),
            ("\"boardVersion\":\"204\"", "\"boardVersion\":\"\""),
            ("\"family\":\"Ultra\"", "\"family\":\"Ul\\ntra\""),
            (
                "\"firmware\":\"esp-miner-rs 0.2.0\"",
                &format!("\"firmware\":\"{}\"", "x".repeat(65)),
            ),
            ("\"frequency\":500", "\"frequency\":-1"),
            ("\"chipId\":\"1366\"", "\"chipId\":\"13g6\""),
            ("\"frameLength\":9", "\"frameLength\":10"),
            ("\"stage\":\"reset\"", "\"stage\":\"Reset\""),
            (
                "\"data\":\"55AA51090000A4900000000000\"",
                "\"data\":\"55A\"",
            ),
            ("\"scan\":1,", "\"scan\":3,"),
        ];
        for (from, to) in cases {
            let body = sample().replacen(from, to, 1);
            assert_ne!(body, sample(), "{from}");
            assert!(parse(&body).is_err(), "{to} taken");
        }
        let body = sample().replacen("\"\"]}],", "\"\",\"\"]}],", 1);
        assert!(parse(&body).is_err(), "257 answers taken");
        let long = format!("\"{}\"", "ab".repeat(MAX_BYTES + 1));
        let body = sample().replacen("\"rx\":[\"\"", &format!("\"rx\":[{long}"), 1);
        assert!(parse(&body).is_err(), "a long answer taken");
    }
}
