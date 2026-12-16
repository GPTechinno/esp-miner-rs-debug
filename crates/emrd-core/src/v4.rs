//! The section version 4 adds: `nonceProbe`, which bits of a nonce name the chip that found it.
//! One chip at a time answers at difficulty 1 on a fixed job, the others quiet: each chip at its
//! own address (phase `chip`), then chip 0 moved to other addresses (`address`), then, on the
//! chips with a nonce offset, chip 0 at address 0 with other offsets (`offset`). A measurement
//! keeps, over its valid nonces, the bits always set (`and`), the bits ever set (`or`), the values
//! the top bits took (`set`) and the first responses (`rx`).
//!
//! A nonce word `W` is a response's four nonce bytes in the order they came, read most
//! significant byte first.

use serde::{Deserialize, Serialize};

use crate::registers::{hex, most, real, text};

/// The nonce word's top bits whose values are kept: 31:17.
pub const TOP_BITS: u32 = 15;
/// Bytes of a measurement's set: a bit per value of the top bits.
pub const SET_BYTES: usize = 1 << (TOP_BITS - 3);
/// Bytes of a measurement's first responses at most.
pub const MAX_RX: usize = 16 * 11;
/// Job ids a measurement keeps at most.
pub const MAX_JOB_IDS: usize = 16;
/// Measurements a probe holds at most: a chip each, 9 addresses, 17 offsets.
pub const MAX_MEASUREMENTS: usize = 255 + 9 + 17;

/// The probe.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct NonceProbe {
    /// `done`, or why it stopped.
    pub status: String,
    /// The chips' frequency, in MHz.
    pub frequency: f64,
    /// A measurement ends with this many valid nonces, or after `window` ms.
    pub enough: u32,
    pub window: u64,
    /// The nonce word's top bits whose values `set` keeps: 15.
    pub top_bits: u32,
    /// The fixed job, `null` without memory for the probe.
    pub job: Option<Job>,
    pub measurements: Vec<Measurement>,
}

/// The fixed job: a measurement's `n`th job is this one with `ntime + n`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Job {
    /// 8 hex digits each.
    pub version: String,
    pub version_mask: String,
    /// Display order, 64 hex digits each.
    pub prev_hash: String,
    pub merkle_root: String,
    pub ntime: String,
    pub nbits: String,
}

/// What a measurement changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Phase {
    /// A chip at its own address.
    Chip,
    /// Chip 0 at another address.
    Address,
    /// Chip 0 at address 0 with another nonce offset.
    Offset,
}

/// A measurement.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Measurement {
    pub phase: Phase,
    pub chip: u8,
    pub address: u8,
    /// The nonce offset register's value written (8 hex digits), `null` when left as the bring-up
    /// made it.
    pub offset: Option<String>,
    /// Whether the chip answered at its new address, `null` when it was not moved.
    pub taken: Option<bool>,
    pub valid: u32,
    pub invalid: u32,
    /// Nonces of jobs sent before the measurement.
    pub other_jobs: u32,
    /// In ms.
    pub duration: u64,
    pub jobs: u32,
    /// The ids its first jobs went with.
    pub job_ids: Vec<u8>,
    /// Over its valid nonces (8 hex digits each), `null` without one.
    pub and: Option<String>,
    pub or: Option<String>,
    /// The values the top bits took, a bit each (value `v` at byte `v / 8`, bit `v % 8`), in
    /// base64; `null` without a valid nonce.
    pub set: Option<String>,
    /// The first bytes the chain sent during it, in hex.
    pub rx: String,
}

fn word(name: &str, value: &mut str) -> Result<(), String> {
    if value.len() != 8 {
        return Err(format!("{name} must be 8 hex digits"));
    }
    hex(name, value, 4)
}

fn hash(name: &str, value: &mut str) -> Result<(), String> {
    if value.len() != 64 {
        return Err(format!("{name} must be 64 hex digits"));
    }
    hex(name, value, 32)
}

const BASE64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// The bytes of padded standard base64 `text`, `None` if it is not exactly that.
pub fn base64(text: &str) -> Option<Vec<u8>> {
    let text = text.as_bytes();
    if !text.len().is_multiple_of(4) {
        return None;
    }
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    for (i, group) in text.chunks(4).enumerate() {
        let last = i + 1 == text.len() / 4;
        let pad = group.iter().rev().take_while(|&&c| c == b'=').count();
        if pad > 2 || (pad > 0 && !last) {
            return None;
        }
        let mut n = 0u32;
        for &c in &group[..4 - pad] {
            let v = BASE64.iter().position(|&b| b == c)? as u32;
            n = n << 6 | v;
        }
        n <<= 6 * pad as u32;
        let bytes = [(n >> 16) as u8, (n >> 8) as u8, n as u8];
        // the bits a padded group leaves must be zero, so that one text gives one value
        if bytes[3 - pad..].iter().any(|&b| b != 0) {
            return None;
        }
        out.extend_from_slice(&bytes[..3 - pad]);
    }
    Some(out)
}

impl NonceProbe {
    /// Checks every field, and lowers the case of the hex ones.
    pub fn check(&mut self) -> Result<(), String> {
        text("the nonce probe's status", &self.status, 1, 64)?;
        real("the nonce probe's frequency", self.frequency, 0.0, 2000.0)?;
        most("enough", self.enough, 1_000_000)?;
        most("window", self.window, 600_000)?;
        if self.top_bits != TOP_BITS {
            return Err(format!("topBits must be {TOP_BITS}"));
        }
        if let Some(job) = self.job.as_mut() {
            word("the job's version", &mut job.version)?;
            word("the job's versionMask", &mut job.version_mask)?;
            hash("prevHash", &mut job.prev_hash)?;
            hash("merkleRoot", &mut job.merkle_root)?;
            word("ntime", &mut job.ntime)?;
            word("nbits", &mut job.nbits)?;
        }
        most("measurements", self.measurements.len(), MAX_MEASUREMENTS)?;
        for m in &mut self.measurements {
            match (m.phase, &m.offset, m.taken) {
                (Phase::Chip, None, None) => {}
                (Phase::Chip, _, _) => {
                    return Err(
                        "a chip's own measurement writes no offset and moves no chip".into(),
                    );
                }
                (Phase::Address, _, Some(_)) => {}
                (Phase::Offset, Some(_), Some(_)) => {}
                _ => return Err("a moved chip's measurement tells whether it moved".into()),
            }
            if let Some(offset) = m.offset.as_mut() {
                word("an offset", offset)?;
            }
            most("a measurement's duration", m.duration, 600_000)?;
            most("a measurement's jobIds", m.job_ids.len(), MAX_JOB_IDS)?;
            most("a measurement's jobIds", m.job_ids.len(), m.jobs as usize)?;
            match (m.valid, m.and.as_mut(), m.or.as_mut(), &m.set) {
                (0, None, None, None) => {}
                (0, _, _, _) => {
                    return Err("a measurement without a valid nonce has no bits".into());
                }
                (valid, Some(and), Some(or), Some(set)) => {
                    word("and", and)?;
                    word("or", or)?;
                    let (a, o) = (parse_word(and), parse_word(or));
                    if a & !o != 0 {
                        return Err("and must hold only bits of or".into());
                    }
                    let set = base64(set)
                        .filter(|s| s.len() == SET_BYTES)
                        .ok_or(format!("set must be {SET_BYTES} bytes in base64"))?;
                    let seen: u32 = set.iter().map(|b| b.count_ones()).sum();
                    if seen == 0 || seen > valid {
                        return Err("set must hold from one value to one a valid nonce".into());
                    }
                }
                _ => return Err("a measurement with valid nonces has and, or and set".into()),
            }
            hex("a measurement's rx", &mut m.rx, MAX_RX)?;
        }
        Ok(())
    }
}

/// An 8-hex-digit word, checked before.
pub fn parse_word(hex: &str) -> u32 {
    u32::from_str_radix(hex, 16).unwrap_or(0)
}

impl Measurement {
    /// The values the top bits took, in order, from its set.
    pub fn values(&self) -> Vec<u16> {
        let Some(set) = self.set.as_deref().and_then(base64) else {
            return Vec::new();
        };
        (0..set.len() * 8)
            .filter(|&v| set[v / 8] >> (v % 8) & 1 == 1)
            .map(|v| v as u16)
            .collect()
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A set of `values`, in base64.
    pub(crate) fn set_of(values: &[u16]) -> String {
        let mut set = vec![0u8; SET_BYTES];
        for &v in values {
            set[usize::from(v) / 8] |= 1 << (v % 8);
        }
        let mut out = String::new();
        for chunk in set.chunks(3) {
            let b = [
                chunk[0],
                *chunk.get(1).unwrap_or(&0),
                *chunk.get(2).unwrap_or(&0),
            ];
            let n = u32::from(b[0]) << 16 | u32::from(b[1]) << 8 | u32::from(b[2]);
            for i in 0..4 {
                out.push(if i <= chunk.len() {
                    BASE64[(n >> (18 - 6 * i) & 63) as usize] as char
                } else {
                    '='
                });
            }
        }
        out
    }

    /// A probe of one chip: its own measurement, address 0x10 taken, address 0x20 not, and one
    /// offset.
    pub(crate) fn sample_probe() -> serde_json::Value {
        serde_json::json!({
            "status": "done", "frequency": 525, "enough": 2000, "window": 5000, "topBits": 15,
            "job": {
                "version": "20000000", "versionMask": "1FFFE000",
                "prevHash": "ab".repeat(32), "merkleRoot": "cd".repeat(32),
                "ntime": "65123456", "nbits": "17034567"
            },
            "measurements": [
                {"phase": "chip", "chip": 0, "address": 0, "offset": null, "taken": null,
                 "valid": 3, "invalid": 1, "otherJobs": 0, "duration": 5000, "jobs": 3,
                 "jobIds": [8, 16, 24], "and": "02000000", "or": "fe7fffff",
                 "set": set_of(&[0x0100, 0x7f00, 0x7f3f]), "rx": "AA55"},
                {"phase": "address", "chip": 0, "address": 16, "offset": "00000000", "taken": true,
                 "valid": 2, "invalid": 0, "otherJobs": 1, "duration": 4200, "jobs": 3,
                 "jobIds": [0, 8, 16], "and": "03000000", "or": "ff7fffff",
                 "set": set_of(&[0x0180, 0x7f80]), "rx": ""},
                {"phase": "address", "chip": 0, "address": 32, "offset": "00000000", "taken": false,
                 "valid": 0, "invalid": 0, "otherJobs": 0, "duration": 0, "jobs": 0,
                 "jobIds": [], "and": null, "or": null, "set": null, "rx": ""},
                {"phase": "offset", "chip": 0, "address": 0, "offset": "80000100", "taken": true,
                 "valid": 1, "invalid": 0, "otherJobs": 0, "duration": 5000, "jobs": 3,
                 "jobIds": [0], "and": "04020000", "or": "04020000",
                 "set": set_of(&[0x0201]), "rx": ""}
            ]
        })
    }

    fn probe(value: serde_json::Value) -> Result<NonceProbe, String> {
        let mut probe: NonceProbe = serde_json::from_value(value).map_err(|e| e.to_string())?;
        probe.check()?;
        Ok(probe)
    }

    #[test]
    fn base64_takes_only_its_padded_form() {
        assert_eq!(base64("TWFu").unwrap(), b"Man");
        assert_eq!(base64("TWE=").unwrap(), b"Ma");
        assert_eq!(base64("TQ==").unwrap(), b"M");
        assert!(base64("TWE").is_none());
        assert!(base64("TQ==TWFu").is_none());
        assert!(base64("TR==").is_none());
        assert!(base64("TW-u").is_none());
        assert_eq!(base64(&set_of(&[1, 0x7fff])).unwrap().len(), SET_BYTES);
    }

    #[test]
    fn a_probe_parses_and_lowers_its_hex() {
        let p = probe(sample_probe()).unwrap();
        assert_eq!(p.job.as_ref().unwrap().version_mask, "1fffe000");
        assert_eq!(p.measurements[0].rx, "aa55");
        assert_eq!(p.measurements[0].values(), [0x0100, 0x7f00, 0x7f3f]);
        assert_eq!(p.measurements[1].phase, Phase::Address);
        assert!(p.measurements[2].values().is_empty());
    }

    #[test]
    fn a_probe_is_checked_field_by_field() {
        let cases: [(&str, serde_json::Value); 11] = [
            ("/topBits", 16.into()),
            ("/job/prevHash", "ab".into()),
            ("/measurements/0/offset", "00000000".into()),
            ("/measurements/1/taken", serde_json::Value::Null),
            ("/measurements/3/offset", serde_json::Value::Null),
            ("/measurements/0/and", "1".into()),
            ("/measurements/0/and", "ff000000".into()),
            ("/measurements/0/set", "AAAA".into()),
            ("/measurements/0/set", set_of(&[1, 2, 3, 4]).into()),
            ("/measurements/2/and", "00000000".into()),
            ("/measurements/0/rx", "a".repeat(2 * MAX_RX + 2).into()),
        ];
        for (at, value) in cases {
            let mut v = sample_probe();
            *v.pointer_mut(at).unwrap() = value;
            assert!(probe(v).is_err(), "{at}");
        }
        let mut v = sample_probe();
        v["measurements"][0]["pool"] = "x".into();
        assert!(probe(v).is_err());
        let mut v = sample_probe();
        v["measurements"][0]["phase"] = "walk".into();
        assert!(probe(v).is_err());
    }
}
