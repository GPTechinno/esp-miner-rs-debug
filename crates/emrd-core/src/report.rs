//! A report: an envelope that names its version, `{"version": 1, …}`, and the sections that
//! version holds. Version 1 holds `registers`, the ASIC register dump; version 2 adds `activity`
//! and `cores` next to it (`null` when the chain did not come up). A version this server does not
//! know is refused, and so is a key that its version does not name, at every level.

use serde::{Deserialize, Serialize};

use crate::registers::RegisterDump;
use crate::v2::{Activity, CoreScan};

/// The largest body taken.
pub const MAX_BODY: usize = 1 << 20;
/// The versions this server takes.
pub const VERSIONS: [u32; 2] = [1, 2];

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

/// A report, by its version.
#[derive(Debug, Clone, PartialEq)]
pub enum Report {
    V1(Box<V1>),
    V2(Box<V2>),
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
        }
    }

    /// The ASIC register dump, which every version holds.
    pub fn registers(&self) -> &RegisterDump {
        match self {
            Report::V1(r) => &r.registers,
            Report::V2(r) => &r.registers,
        }
    }

    /// The cores' activity, from version 2.
    pub fn activity(&self) -> Option<&Activity> {
        match self {
            Report::V1(_) => None,
            Report::V2(r) => r.activity.as_ref(),
        }
    }

    /// The core register reads, from version 2.
    pub fn cores(&self) -> Option<&CoreScan> {
        match self {
            Report::V1(_) => None,
            Report::V2(r) => r.cores.as_ref(),
        }
    }

    /// The report in its normal form, as it is stored.
    pub fn to_json(&self) -> String {
        match self {
            Report::V1(r) => serde_json::to_string(r),
            Report::V2(r) => serde_json::to_string(r),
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

    #[test]
    fn an_unknown_version_is_refused() {
        let body = sample().replacen("{\"version\":1,", "{\"version\":3,", 1);
        let e = Report::parse(body.as_bytes()).unwrap_err();
        assert!(e.contains("version 3 is not known"), "{e}");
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
