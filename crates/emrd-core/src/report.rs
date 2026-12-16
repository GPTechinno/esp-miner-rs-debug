//! A report: an envelope that names its version, `{"version": 1, …}`, and the sections that
//! version holds. Version 1 holds `registers`, the ASIC register dump; version 2 adds `activity`
//! and `cores` next to it (`null` when the chain did not come up); version 3 adds `coresReset`, the
//! core registers read right after the hard reset (`null` when they could not be read); version 4
//! adds `nonceProbe`, which bits of a nonce name the chip that found it (`null` when the chain did
//! not come up). A version this server does not know is refused, and so is a key that its version
//! does not name, at every level.

use serde::{Deserialize, Serialize};

use crate::registers::RegisterDump;
use crate::v2::{Activity, CoreScan};
use crate::v4::NonceProbe;

/// The largest body taken.
pub const MAX_BODY: usize = 1 << 20;
/// The versions this server takes.
pub const VERSIONS: [u32; 4] = [1, 2, 3, 4];

/// A report of version 1: the ASIC register dump.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct V1 {
    /// 1.
    pub version: u32,
    pub registers: RegisterDump,
}

/// A report of version 2: the register dump, the cores' activity during a minute of fixed jobs,
/// and the core registers.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct V2 {
    /// 2.
    pub version: u32,
    pub registers: RegisterDump,
    pub activity: Option<Activity>,
    pub cores: Option<CoreScan>,
}

/// A report of version 3: version 2's sections and the core registers right after the hard
/// reset.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct V3 {
    /// 3.
    pub version: u32,
    pub registers: RegisterDump,
    pub activity: Option<Activity>,
    pub cores: Option<CoreScan>,
    #[serde(rename = "coresReset")]
    pub cores_reset: Option<CoreScan>,
}

/// A report of version 4: version 3's sections and the nonce probe.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct V4 {
    /// 4.
    pub version: u32,
    pub registers: RegisterDump,
    pub activity: Option<Activity>,
    pub cores: Option<CoreScan>,
    #[serde(rename = "coresReset")]
    pub cores_reset: Option<CoreScan>,
    #[serde(rename = "nonceProbe")]
    pub nonce_probe: Option<NonceProbe>,
}

/// A report, by its version.
#[derive(Debug, Clone, PartialEq)]
pub enum Report {
    V1(Box<V1>),
    V2(Box<V2>),
    V3(Box<V3>),
    V4(Box<V4>),
}

/// What tells a report's version, before its version's fields are read.
#[derive(Deserialize)]
struct Envelope {
    version: Option<u32>,
}

/// What lists show of a report.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    pub id: u64,
    /// When it came, in seconds since the Unix epoch.
    pub received: u64,
    pub version: u32,
    pub firmware: String,
    pub board_version: String,
    pub family: String,
    pub asic_model: String,
    pub asic_count: u16,
    /// The chip id the scans read, or empty.
    pub chip_id: String,
    pub status: String,
    pub init_status: String,
}

impl Report {
    /// The report of a request's body, checked and in its normal form, or what is wrong with it.
    pub fn parse(body: &[u8]) -> Result<Self, String> {
        if body.len() > MAX_BODY {
            return Err(format!("a report takes at most {MAX_BODY} bytes"));
        }
        let envelope: Envelope = serde_json::from_slice(body)
            .map_err(|e| format!("not a report (an object with a whole version): {e}"))?;
        match envelope.version {
            None => Err("a report must name its version".into()),
            Some(1) => {
                let mut report: V1 = serde_json::from_slice(body)
                    .map_err(|e| format!("not a version 1 report: {e}"))?;
                report.registers.check()?;
                Ok(Report::V1(Box::new(report)))
            }
            Some(2) => {
                let mut report: V2 = serde_json::from_slice(body)
                    .map_err(|e| format!("not a version 2 report: {e}"))?;
                report.registers.check()?;
                if let Some(activity) = report.activity.as_mut() {
                    activity.check()?;
                }
                if let Some(cores) = report.cores.as_mut() {
                    cores.check()?;
                }
                Ok(Report::V2(Box::new(report)))
            }
            Some(3) => {
                let mut report: V3 = serde_json::from_slice(body)
                    .map_err(|e| format!("not a version 3 report: {e}"))?;
                report.registers.check()?;
                if let Some(activity) = report.activity.as_mut() {
                    activity.check()?;
                }
                for cores in [report.cores.as_mut(), report.cores_reset.as_mut()]
                    .into_iter()
                    .flatten()
                {
                    cores.check()?;
                }
                Ok(Report::V3(Box::new(report)))
            }
            Some(4) => {
                let mut report: V4 = serde_json::from_slice(body)
                    .map_err(|e| format!("not a version 4 report: {e}"))?;
                report.registers.check()?;
                if let Some(activity) = report.activity.as_mut() {
                    activity.check()?;
                }
                for cores in [report.cores.as_mut(), report.cores_reset.as_mut()]
                    .into_iter()
                    .flatten()
                {
                    cores.check()?;
                }
                if let Some(probe) = report.nonce_probe.as_mut() {
                    probe.check()?;
                }
                Ok(Report::V4(Box::new(report)))
            }
            Some(v) => Err(format!(
                "version {v} is not known here: this server takes version {}",
                VERSIONS.map(|v| v.to_string()).join(", ")
            )),
        }
    }

    pub fn version(&self) -> u32 {
        match self {
            Report::V1(r) => r.version,
            Report::V2(r) => r.version,
            Report::V3(r) => r.version,
            Report::V4(r) => r.version,
        }
    }

    /// The ASIC register dump, which every version holds.
    pub fn registers(&self) -> &RegisterDump {
        match self {
            Report::V1(r) => &r.registers,
            Report::V2(r) => &r.registers,
            Report::V3(r) => &r.registers,
            Report::V4(r) => &r.registers,
        }
    }

    /// The cores' activity, from version 2.
    pub fn activity(&self) -> Option<&Activity> {
        match self {
            Report::V1(_) => None,
            Report::V2(r) => r.activity.as_ref(),
            Report::V3(r) => r.activity.as_ref(),
            Report::V4(r) => r.activity.as_ref(),
        }
    }

    /// The core register reads once the chips have mined, from version 2.
    pub fn cores(&self) -> Option<&CoreScan> {
        match self {
            Report::V1(_) => None,
            Report::V2(r) => r.cores.as_ref(),
            Report::V3(r) => r.cores.as_ref(),
            Report::V4(r) => r.cores.as_ref(),
        }
    }

    /// The core register reads right after the hard reset, from version 3.
    pub fn cores_reset(&self) -> Option<&CoreScan> {
        match self {
            Report::V1(_) | Report::V2(_) => None,
            Report::V3(r) => r.cores_reset.as_ref(),
            Report::V4(r) => r.cores_reset.as_ref(),
        }
    }

    /// The nonce probe, from version 4.
    pub fn nonce_probe(&self) -> Option<&NonceProbe> {
        match self {
            Report::V4(r) => r.nonce_probe.as_ref(),
            _ => None,
        }
    }

    /// The report in its normal form, as it is stored.
    pub fn to_json(&self) -> String {
        match self {
            Report::V1(r) => serde_json::to_string(r),
            Report::V2(r) => serde_json::to_string(r),
            Report::V3(r) => serde_json::to_string(r),
            Report::V4(r) => serde_json::to_string(r),
        }
        .expect("a report serializes")
    }

    /// Its summary, with its id and time of arrival.
    pub fn summary(&self, id: u64, received: u64) -> Summary {
        let d = self.registers();
        Summary {
            id,
            received,
            version: self.version(),
            firmware: d.firmware.clone(),
            board_version: d.board_version.clone(),
            family: d.family.clone(),
            asic_model: d.asic_model.clone(),
            asic_count: d.asic_count,
            chip_id: d.chip_id().into(),
            status: d.status.clone(),
            init_status: d.init_status.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registers::{sample, sample_dump};
    use crate::v2::tests::{sample_v2, sample_v2_with};

    #[test]
    fn a_version_1_report_parses_and_keeps_its_normal_form() {
        let report = Report::parse(sample().as_bytes()).unwrap();
        assert_eq!(report.version(), 1);
        assert_eq!(report.registers().board_version, "204");
        let json = report.to_json();
        assert!(json.starts_with("{\"version\":1,\"registers\":{\"format\":1,"));
        assert_eq!(Report::parse(json.as_bytes()).unwrap(), report);
    }

    #[test]
    fn a_report_without_a_version_is_refused() {
        let e =
            Report::parse(format!("{{\"registers\":{}}}", sample_dump()).as_bytes()).unwrap_err();
        assert!(e.contains("must name its version"), "{e}");
        // the register dump alone, as ESP-Miner serves it, is not a report
        assert!(Report::parse(sample_dump().as_bytes()).is_err());
        assert!(Report::parse(b"[1]").is_err());
        assert!(Report::parse(b"{\"version\":\"1\"}").is_err());
    }

    #[test]
    fn a_version_2_report_parses_and_keeps_its_normal_form() {
        let report = Report::parse(sample_v2().as_bytes()).unwrap();
        assert_eq!(report.version(), 2);
        let activity = report.activity().unwrap();
        assert_eq!(activity.core_count(true, 0, 5), 3);
        assert_eq!(report.cores().unwrap().reads.len(), 2);
        let json = report.to_json();
        assert!(json.starts_with("{\"version\":2,\"registers\":{\"format\":1,"));
        assert_eq!(Report::parse(json.as_bytes()).unwrap(), report);
        // its sections are null when the chain did not come up
        let body = format!(
            "{{\"version\":2,\"registers\":{},\"activity\":null,\"cores\":null}}",
            sample_dump()
        );
        let report = Report::parse(body.as_bytes()).unwrap();
        assert!(report.activity().is_none() && report.cores().is_none());
        assert_eq!(report.summary(1, 0).version, 2);
    }

    #[test]
    fn a_version_2_report_is_checked_field_by_field() {
        for (from, to) in [
            ("\"cores\":128", "\"cores\":127"),
            ("\"smallCores\":16", "\"smallCores\":17"),
            ("\"versionMask\":\"1fffe000\"", "\"versionMask\":\"1fffe0\""),
            ("\"reg\":4,", "\"reg\":32,"),
            ("\"latched\":\"aa55", "\"latched\":\"zz55"),
            (
                "\"status\":\"done\",\"duration\"",
                "\"status\":\"\",\"duration\"",
            ),
            ("\"jobs\":30,", "\"jobs\":30,\"pool\":\"x\","),
        ] {
            let body = sample_v2_with(from, to);
            assert!(Report::parse(body.as_bytes()).is_err(), "{to}");
        }
        // a row of counts too short
        let body = sample_v2_with("\"validCounts\":[\"", "\"validCounts\":[\"00");
        assert!(Report::parse(body.as_bytes()).is_err());
        // version 1 has no such section
        let body = sample_v2().replacen("{\"version\":2,", "{\"version\":1,", 1);
        assert!(Report::parse(body.as_bytes()).is_err());
    }

    /// [`sample_v2`] as a version 3 report, its reads at reset those of `cores` or `null`.
    fn sample_v3(reset: bool) -> String {
        let mut v: serde_json::Value = serde_json::from_str(&sample_v2()).unwrap();
        v["version"] = 3.into();
        v["coresReset"] = if reset {
            v["cores"].clone()
        } else {
            serde_json::Value::Null
        };
        v.to_string()
    }

    #[test]
    fn a_version_3_report_holds_the_reads_at_reset() {
        let report = Report::parse(sample_v3(true).as_bytes()).unwrap();
        assert_eq!(report.version(), 3);
        assert_eq!(report.cores_reset().unwrap().reads.len(), 2);
        assert_eq!(report.cores().unwrap().reads.len(), 2);
        assert_eq!(Report::parse(report.to_json().as_bytes()).unwrap(), report);
        let report = Report::parse(sample_v3(false).as_bytes()).unwrap();
        assert!(report.cores_reset().is_none());
        // a write to one core
        let mut v: serde_json::Value = serde_json::from_str(&sample_v3(true)).unwrap();
        v["cores"]["reads"][1]["measure"] =
            serde_json::json!({"reg": 12, "value": 90, "undo": 0, "core": 5});
        let report = Report::parse(v.to_string().as_bytes()).unwrap();
        assert_eq!(
            report.cores().unwrap().reads[1].measure.unwrap().core,
            Some(5)
        );
        assert!(report.to_json().contains("\"core\":5}"));
        // checked as the other reads are
        let body = sample_v3(true).replacen("\"reg\":4,", "\"reg\":40,", 2);
        assert!(Report::parse(body.as_bytes()).is_err());
        // version 2 has no such section
        let body = sample_v3(true).replacen("\"version\":3", "\"version\":2", 1);
        assert!(Report::parse(body.as_bytes()).is_err());
    }

    /// [`sample_v3`] as a version 4 report, with the nonce probe or `null`.
    fn sample_v4(probe: bool) -> String {
        let mut v: serde_json::Value = serde_json::from_str(&sample_v3(true)).unwrap();
        v["version"] = 4.into();
        v["nonceProbe"] = if probe {
            crate::v4::tests::sample_probe()
        } else {
            serde_json::Value::Null
        };
        v.to_string()
    }

    #[test]
    fn a_version_4_report_holds_the_nonce_probe() {
        let report = Report::parse(sample_v4(true).as_bytes()).unwrap();
        assert_eq!(report.version(), 4);
        assert_eq!(report.nonce_probe().unwrap().measurements.len(), 4);
        assert_eq!(report.cores_reset().unwrap().reads.len(), 2);
        assert_eq!(Report::parse(report.to_json().as_bytes()).unwrap(), report);
        assert!(report.to_json().contains("\"versionMask\":\"1fffe000\""));
        let report = Report::parse(sample_v4(false).as_bytes()).unwrap();
        assert!(report.nonce_probe().is_none());
        assert_eq!(report.summary(1, 0).version, 4);
        // checked as the probe is
        let body = sample_v4(true).replacen("\"topBits\":15", "\"topBits\":14", 1);
        assert!(Report::parse(body.as_bytes()).is_err());
        // version 3 has no such section
        let body = sample_v4(true).replacen("\"version\":4", "\"version\":3", 1);
        assert!(Report::parse(body.as_bytes()).is_err());
    }

    #[test]
    fn an_unknown_version_is_refused() {
        let body = sample().replacen("{\"version\":1,", "{\"version\":5,", 1);
        let e = Report::parse(body.as_bytes()).unwrap_err();
        assert!(e.contains("version 5 is not known"), "{e}");
        let body = sample().replacen("{\"version\":1,", "{\"version\":0,", 1);
        assert!(Report::parse(body.as_bytes()).is_err());
    }

    #[test]
    fn an_unknown_section_is_refused() {
        let body = sample().replacen("{\"version\":1,", "{\"version\":1,\"cores\":{},", 1);
        let e = Report::parse(body.as_bytes()).unwrap_err();
        assert!(e.contains("unknown field `cores`"), "{e}");
        let body = sample().replacen("{\"version\":1,", "{\"version\":1,\"hostname\":\"x\",", 1);
        assert!(Report::parse(body.as_bytes()).is_err());
        assert!(Report::parse(b"{\"version\":1}").is_err());
    }

    #[test]
    fn a_large_body_is_refused() {
        let body = vec![b' '; MAX_BODY + 1];
        assert!(Report::parse(&body).unwrap_err().contains("at most"));
    }

    #[test]
    fn the_summary_names_the_version_and_the_board() {
        let report = Report::parse(sample().as_bytes()).unwrap();
        let s = report.summary(7, 1_796_000_000);
        assert_eq!((s.id, s.version), (7, 1));
        assert_eq!(s.asic_model, "BM1366");
        assert_eq!(s.chip_id, "1366");
    }
}
