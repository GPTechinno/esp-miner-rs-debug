//! The public pages: the list of the reports, and each report.

use core::fmt::Write;

use crate::date::utc;
use crate::frame::{self, Frame};
use crate::registers::Scan;
use crate::report::{Report, Summary};
use crate::v2::{Activity, CoreRead, CoreScan};
use crate::v4::{self, Measurement, NonceProbe, Phase};

/// Reports a page of the list shows.
pub const PAGE: usize = 100;

/// The colours of AxeOS's dark theme.
const STYLE: &str = "*{box-sizing:border-box}html{font-size:14px}\
:root{--bg:#070D17;--card:#0B1219;--card-border:#1A2632;--border:#454d59;--text:rgba(255,255,255,.87);--muted:rgba(255,255,255,.6);--primary:#F80421}\
body{margin:0;background:var(--bg);color:var(--text);font-family:-apple-system,'Segoe UI',Roboto,sans-serif;line-height:1.3}\
a{color:var(--primary)}\
header{display:flex;align-items:center;gap:1rem;height:4.5rem;padding:0 2rem;background:var(--card);border-bottom:1px solid var(--card-border)}\
header a{color:var(--text);text-decoration:none;font-size:1.35rem;font-weight:500}\
header span{color:var(--muted);font-size:.85rem;align-self:flex-end;margin-bottom:1rem}\
main{max-width:76rem;margin:2rem auto;padding:0 1rem}\
.card{background:var(--card);border:1px solid var(--card-border);border-radius:2px;padding:1.5rem;margin-bottom:1rem;overflow-x:auto}\
h2{font-size:1.75rem;font-weight:500;margin:0 0 1rem}h3{font-size:1.25rem;font-weight:500;margin:0 0 .75rem}\
p{margin:0 0 .75rem}\
table{border-collapse:collapse}\
th,td{text-align:left;padding:.35rem .75rem;border-bottom:1px solid var(--card-border);white-space:nowrap;vertical-align:top}\
th{color:var(--muted);font-weight:500}\
table.kv th{padding-left:0}\
tr:hover td{background:rgba(255,255,255,.03)}\
.mono,td.v{font-family:ui-monospace,Menlo,Consolas,monospace}\
.muted{color:var(--muted)}\
.volatile{color:#eab308}.changed{color:#22c55e}.bad{color:#ef4444}\
.legend{margin-bottom:.75rem}.legend span{margin-right:1.5rem}\
.paging{display:flex;gap:1.5rem;margin-top:1rem}\
details summary{cursor:pointer;margin-bottom:.75rem}\
table.grid td{padding:.2rem .35rem;text-align:right;min-width:2.6rem}";

/// `s` escaped for HTML text and attributes.
pub fn esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }
    out
}

/// A whole page around `body`.
fn page(title: &str, body: &str) -> String {
    format!(
        "<!doctype html><html lang='en'><head><meta charset='utf-8'>\
         <meta name='viewport' content='width=device-width, initial-scale=1'>\
         <title>{}</title><style>{STYLE}</style></head><body>\
         <header><a href='/'>esp-miner-rs debug reports</a><span>anonymous, public</span></header>\
         <main>{body}</main></body></html>",
        esc(title)
    )
}

/// A page saying what was not found.
pub fn not_found(what: &str) -> String {
    page(
        "Not found",
        &format!(
            "<div class='card'><h2>Not found</h2><p>{}</p><p><a href='/'>All the reports</a></p></div>",
            esc(what)
        ),
    )
}

/// The list: `reports` newest first, `older` the id to list from for the next page, `newest`
/// whether this is the first page.
pub fn list(reports: &[Summary], older: Option<u64>, newest: bool) -> String {
    let mut b = String::from(
        "<div class='card'><h2>Debug reports</h2>\
         <p>What esp-miner-rs miners published, when their users asked for a debug report from \
         the Logs page and agreed to send it. A report holds the board, the ASIC and the firmware, the \
         voltage and frequency settings, and what was read from the chips: no address, name, \
         network or pool. Each is public, here and as JSON at <a href='/v1/reports'>/v1/reports</a>.</p>",
    );
    if reports.is_empty() {
        b.push_str("<p class='muted'>No report yet.</p>");
    } else {
        b.push_str(
            "<table><tr><th>#</th><th>Received (UTC)</th><th>Version</th><th>Firmware</th><th>Board</th>\
             <th>ASIC</th><th>Chip id</th><th>Bring-up</th></tr>",
        );
        for r in reports {
            let _ = write!(
                b,
                "<tr><td><a href='/reports/{0}'>{0}</a></td><td>{1}</td><td>v{2}</td><td>{3}</td>\
                 <td>{4} <span class='muted'>{5}</span></td><td>{6} &times; {7}</td><td class='mono'>{8}</td><td>{9}</td></tr>",
                r.id,
                utc(r.received),
                r.version,
                esc(&r.firmware),
                esc(&r.board_version),
                esc(&r.family),
                esc(&r.asic_model),
                r.asic_count,
                esc(&r.chip_id),
                if r.status == "error" {
                    "<span class='bad'>error</span>".into()
                } else {
                    esc(&r.init_status)
                }
            );
        }
        b.push_str("</table>");
    }
    b.push_str("<div class='paging'>");
    if !newest {
        b.push_str("<a href='/'>Newest</a>");
    }
    if let Some(older) = older {
        let _ = write!(b, "<a href='/?before={older}'>Older</a>");
    }
    b.push_str("</div></div>");
    page("esp-miner-rs debug reports", &b)
}

/// The frames of a scan's answer to `register`: `None` for no answer, `Err` for bytes that are
/// not frames.
fn answer(scan: &Scan, register: usize) -> Option<Result<Vec<Frame>, String>> {
    let hex = &scan.rx[register];
    if hex.is_empty() {
        return None;
    }
    let bytes = frame::bytes(hex);
    let length = match scan.frame_length {
        0 => frame::frame_length(&bytes).unwrap_or(0),
        l => l,
    };
    Some(frame::frames(&bytes, length).ok_or_else(|| hex.clone()))
}

/// What a stage's heading says.
fn stage_title(stage: &str) -> String {
    match stage {
        "reset" => "Registers after the hard reset".into(),
        "init" => "Registers once the chain is up".into(),
        s => format!("Registers: {}", esc(s)),
    }
}

/// The register table of `stage`; `before`, the first scan of the stage before, marks what
/// changed since.
fn stage_table(b: &mut String, stage: &str, scans: &[&Scan], before: Option<&Scan>) {
    let Some(first) = scans.first() else {
        return;
    };
    // the chips, by the frames of register 0x00
    let chips: Vec<u8> = match answer(first, 0) {
        Some(Ok(frames)) => frames.iter().map(|f| f.chip).collect(),
        _ => Vec::new(),
    };
    let columns = chips.len().max(1);
    let _ = write!(
        b,
        "<div class='card' id='{}'><h3>{}</h3><p class='muted'>{} pass(es) at {} baud; each cell \
         is a register's value as the chip answered it.</p><div class='legend'>\
         <span class='volatile'>a &rarr; b: the passes differ</span>",
        esc(stage),
        stage_title(stage),
        scans.len(),
        first.baud
    );
    if before.is_some() {
        b.push_str("<span class='changed'>changed since the stage before</span>");
    }
    b.push_str("<span class='bad'>bad CRC</span></div><table><tr><th>Register</th>");
    if chips.is_empty() {
        b.push_str("<th>Answer</th>");
    }
    // chips not addressed yet all answer from address 0x00: their order tells them apart
    for (i, chip) in chips.iter().enumerate() {
        let _ = write!(
            b,
            "<th>Chip {} <span class='muted'>@0x{chip:02x}</span></th>",
            i + 1
        );
    }
    b.push_str("</tr>");
    for register in 0..first.rx.len() {
        let _ = write!(b, "<tr><td class='v'>0x{register:02x}</td>");
        let answers: Vec<_> = scans.iter().map(|s| answer(s, register)).collect();
        match &answers[0] {
            None => {
                let _ = write!(b, "<td class='muted' colspan='{columns}'>&mdash;</td>");
            }
            Some(Err(raw)) => {
                let _ = write!(
                    b,
                    "<td class='v bad' colspan='{columns}' title='not frames'>{}</td>",
                    esc(raw)
                );
            }
            Some(Ok(frames)) => {
                let earlier = before.and_then(|s| match answer(s, register) {
                    Some(Ok(f)) => Some(f),
                    _ => None,
                });
                for (i, f) in frames.iter().enumerate().take(columns.max(frames.len())) {
                    let mut text = format!("{:08x}", f.value);
                    let mut class = "v";
                    for later in answers.iter().skip(1) {
                        let v = match later {
                            Some(Ok(l)) => l.get(i).map(|l| l.value),
                            _ => None,
                        };
                        if v != Some(f.value) {
                            class = "v volatile";
                            match v {
                                Some(v) => {
                                    let _ = write!(text, " &rarr; {v:08x}");
                                }
                                None => text.push_str(" &rarr; &mdash;"),
                            }
                        }
                    }
                    if class == "v"
                        && let Some(earlier) = &earlier
                        && earlier.get(i).map(|e| e.value) != Some(f.value)
                    {
                        class = "v changed";
                    }
                    if !f.crc {
                        class = "v bad";
                    }
                    let _ = write!(b, "<td class='{class}'>{text}</td>");
                }
            }
        }
        b.push_str("</tr>");
    }
    b.push_str("</table></div>");
}

/// A frame in hex, its bytes apart.
fn spaced(hex: &str) -> String {
    let mut out = String::with_capacity(hex.len() * 3 / 2);
    for (i, pair) in hex.as_bytes().chunks(2).enumerate() {
        if i > 0 {
            out.push(' ');
        }
        out.push_str(core::str::from_utf8(pair).unwrap_or(""));
    }
    out
}

/// What a version holds.
fn version_text(report: &Report) -> &'static str {
    match report {
        Report::V1(_) => "the ASIC register dump",
        Report::V2(_) => "the register dump, the cores' activity and their registers",
        Report::V3(_) => {
            "the register dump, the cores' activity and their registers, after the mining and at reset"
        }
        Report::V4(_) => {
            "the register dump, the cores' activity and their registers, after the mining and at \
             reset, and the nonce bits of each chip"
        }
    }
}

/// A report's page.
pub fn report(id: u64, received: u64, report: &Report) -> String {
    let mut b = String::new();
    let dump = report.registers();
    let status = if dump.status == "error" {
        format!("<span class='bad'>error: {}</span>", esc(&dump.error))
    } else {
        "done".into()
    };
    let _ = write!(
        b,
        "<div class='card'><h2>Report {id}</h2><table class='kv'>\
         <tr><th>Received (UTC)</th><td>{}</td></tr>\
         <tr><th>Version</th><td>v{} <span class='muted'>({})</span></td></tr>\
         <tr><th>Firmware</th><td>{}</td></tr>\
         <tr><th>Board</th><td>{} ({})</td></tr>\
         <tr><th>ASIC</th><td>{} &times; {}, {} voltage domain(s)</td></tr>\
         <tr><th>Settings</th><td>{} mV, {} MHz</td></tr>\
         <tr><th>Bring-up</th><td>{}, {} chip(s) found</td></tr>\
         <tr><th>Dump</th><td>{status}</td></tr>\
         <tr><th>Frames sent</th><td>{} kept, {} dropped</td></tr></table>\
         <p style='margin-top:1rem'><a href='/v1/reports/{id}'>JSON</a> &middot; \
         <a href='/v1/reports/{id}?download'>Download</a> &middot; <a href='/'>All the reports</a></p></div>",
        utc(received),
        report.version(),
        version_text(report),
        esc(&dump.firmware),
        esc(&dump.board_version),
        esc(&dump.family),
        esc(&dump.asic_model),
        dump.asic_count,
        dump.voltage_domains,
        dump.core_voltage,
        dump.frequency,
        esc(&dump.init_status),
        dump.init_chip_count,
        dump.tx.len(),
        dump.tx_dropped,
    );
    b.push_str(
        "<div class='card'><h3>Scans</h3><table><tr><th>Stage</th><th>Pass</th><th>Baud</th>\
         <th>Core voltage</th><th>Frequency</th><th>Frame</th><th>Chips</th><th>Chip id</th>\
         <th>Addresses answered</th></tr>",
    );
    for s in &dump.scans {
        let answered = s.rx.iter().filter(|r| !r.is_empty()).count();
        let _ = write!(
            b,
            "<tr><td>{}</td><td>{}</td><td>{}</td><td>{} mV</td><td>{} MHz</td><td>{} bytes</td>\
             <td>{}</td><td class='mono'>{}</td><td>{answered} / {}</td></tr>",
            esc(&s.stage),
            s.pass,
            s.baud,
            s.core_voltage_actual,
            s.frequency_actual,
            s.frame_length,
            s.chip_count,
            esc(&s.chip_id),
            s.rx.len()
        );
    }
    b.push_str("</table></div>");
    let stages = dump.stages();
    let mut before: Option<&Scan> = None;
    for stage in &stages {
        let scans = dump.scans_of(stage);
        stage_table(&mut b, stage, &scans, before);
        before = scans.first().copied();
    }
    let _ = write!(
        b,
        "<div class='card'><details><summary>{} frame(s) sent to bring the chain up</summary>\
         <table><tr><th>#</th><th>Time</th><th>After scan</th><th>Baud</th><th>Frame</th></tr>",
        dump.tx.len()
    );
    for (i, tx) in dump.tx.iter().enumerate() {
        let _ = write!(
            b,
            "<tr><td>{i}</td><td>{} ms</td><td>{}</td><td>{}</td><td class='v'>{}</td></tr>",
            tx.time,
            tx.scan,
            tx.baud,
            spaced(&tx.data)
        );
    }
    b.push_str("</table></details></div>");
    if let Some(activity) = report.activity() {
        activity_cards(&mut b, activity);
    }
    if let Some(cores) = report.cores() {
        core_cards(&mut b, cores, &dump.asic_model, "Core registers");
    }
    if let Some(cores) = report.cores_reset() {
        core_cards(
            &mut b,
            cores,
            &dump.asic_model,
            "Core registers after the hard reset",
        );
    }
    if let Some(probe) = report.nonce_probe() {
        probe_cards(&mut b, probe);
    }
    page(&format!("Report {id}"), &b)
}

/// A nonce word's bits from 31 to 0, a group of 8 apart: `1` set in every valid nonce, `0` in
/// none, `.` in some.
fn word_bits(and: u32, or: u32) -> String {
    let mut out = String::with_capacity(35);
    for bit in (0..32).rev() {
        out.push(if and >> bit & 1 == 1 {
            '1'
        } else if or >> bit & 1 == 0 {
            '0'
        } else {
            '.'
        });
        if bit % 8 == 0 && bit > 0 {
            out.push(' ');
        }
    }
    out
}

/// The bits set in every valid nonce of `m` and in none of `base`'s (`+n`), and the other way
/// round (`-n`).
fn moved_bits(m: &Measurement, base: &Measurement) -> String {
    let (Some(and), Some(or), Some(base_and), Some(base_or)) = (
        m.and.as_deref(),
        m.or.as_deref(),
        base.and.as_deref(),
        base.or.as_deref(),
    ) else {
        return "&mdash;".into();
    };
    let (and, or) = (v4::parse_word(and), v4::parse_word(or));
    let (base_and, base_or) = (v4::parse_word(base_and), v4::parse_word(base_or));
    let set = and & !base_or;
    let cleared = base_and & !or;
    let mut bits: Vec<String> = Vec::new();
    for bit in (0..32).rev() {
        if set >> bit & 1 == 1 {
            bits.push(format!("+{bit}"));
        }
        if cleared >> bit & 1 == 1 {
            bits.push(format!("&minus;{bit}"));
        }
    }
    if bits.is_empty() {
        "none".into()
    } else {
        bits.join(" ")
    }
}

/// The measurement each one of `phase` is compared with: chip 0 at its own address, chip 0 at
/// address 0, the offset enable alone.
fn probe_base(probe: &NonceProbe, phase: Phase) -> Option<&Measurement> {
    probe.measurements.iter().find(|m| {
        m.phase == phase
            && m.valid > 0
            && match phase {
                Phase::Chip => m.chip == 0,
                Phase::Address => m.address == 0,
                Phase::Offset => m.offset.as_deref() == Some("80000000"),
            }
    })
}

/// The nonce probe: its job, and each measurement's bits.
fn probe_cards(b: &mut String, p: &NonceProbe) {
    let _ = write!(
        b,
        "<div class='card'><h3>Nonce bits of each chip</h3><p class='muted'>One chip at a time \
         mined a fixed job at difficulty 1, the others quiet: each chip at its own address, then chip 1 \
         moved to other addresses, then at address 0x00 with other nonce offsets. W is a nonce's four \
         bytes in the order they came, read most significant first; its core number is W bits 31:25.</p>\
         <table class='kv'><tr><th>Status</th><td>{}</td></tr>\
         <tr><th>Frequency</th><td>{} MHz</td></tr>\
         <tr><th>A measurement</th><td>{} valid nonces or {:.1} s</td></tr>",
        esc(&p.status),
        p.frequency,
        p.enough,
        p.window as f64 / 1000.0,
    );
    if let Some(job) = &p.job {
        let _ = write!(
            b,
            "<tr><th>Job</th><td class='mono'>version {} mask {} ntime {} (+1 a job) nbits {}</td></tr>\
             <tr><th>Previous block</th><td class='mono'>{}</td></tr>\
             <tr><th>Merkle root</th><td class='mono'>{}</td></tr>",
            esc(&job.version),
            esc(&job.version_mask),
            esc(&job.ntime),
            esc(&job.nbits),
            esc(&job.prev_hash),
            esc(&job.merkle_root),
        );
    }
    b.push_str("</table></div>");
    let _ = write!(
        b,
        "<div class='card'><h3>Measurements</h3><p class='legend muted'><span>W bits: 1 in every valid \
         nonce, 0 in none, . in some</span><span>Against: the bits set in every valid nonce and in none \
         of chip 1 at its own address, at address 0x00, or with the offset enable alone (&minus; the \
         other way round)</span></p><table><tr><th>#</th><th>Phase</th><th>Chip</th><th>Address</th>\
         <th>Offset</th><th>Moved</th><th>Valid</th><th>Invalid</th><th>Other jobs</th><th>Time</th>\
         <th>W bits 31 &rarr; 0</th><th>Against</th><th>W[31:17] values</th></tr>"
    );
    for (i, m) in p.measurements.iter().enumerate() {
        let phase = match m.phase {
            Phase::Chip => "chip",
            Phase::Address => "address",
            Phase::Offset => "offset",
        };
        let moved = match m.taken {
            Some(true) => "yes",
            Some(false) => "<span class='bad'>no</span>",
            None => "&mdash;",
        };
        let bits = match (m.and.as_deref(), m.or.as_deref()) {
            (Some(and), Some(or)) => word_bits(v4::parse_word(and), v4::parse_word(or)),
            _ => "&mdash;".into(),
        };
        let against = match probe_base(p, m.phase) {
            Some(base) if !core::ptr::eq(base, m) => moved_bits(m, base),
            _ => "&mdash;".into(),
        };
        let _ = write!(
            b,
            "<tr><td>{}</td><td>{phase}</td><td>{}</td><td class='mono'>0x{:02x}</td><td class='mono'>{}</td>\
             <td>{moved}</td><td>{}</td><td>{}</td><td>{}</td><td>{:.1} s</td><td class='v'>{bits}</td>\
             <td class='mono'>{against}</td><td>{}</td></tr>",
            i + 1,
            u16::from(m.chip) + 1,
            m.address,
            m.offset.as_deref().map_or("&mdash;".into(), esc),
            m.valid,
            m.invalid,
            m.other_jobs,
            m.duration as f64 / 1000.0,
            m.values().len(),
        );
    }
    b.push_str("</table></div><div class='card'><details><summary>The first responses of each measurement</summary><table>");
    for (i, m) in p.measurements.iter().enumerate() {
        let _ = write!(
            b,
            "<tr><td>{}</td><td class='v' style='white-space:normal;word-break:break-all'>{}</td></tr>",
            i + 1,
            spaced(&m.rx)
        );
    }
    b.push_str("</table></details></div>");
}

/// Hashes behind a count of a hash counter, or a nonce at difficulty 1.
const HASHES_PER_COUNT: f64 = 4_294_967_296.0;

/// GH/s of `counts` in `ms`.
fn ghs(counts: f64, ms: u64) -> String {
    if ms == 0 {
        return "&mdash;".into();
    }
    format!(
        "{:.1}",
        counts * HASHES_PER_COUNT / (ms as f64 / 1000.0) / 1e9
    )
}

/// The cores' activity: the window, each chip's rates by its nonces and by its counters, and its
/// cores' nonces.
fn activity_cards(b: &mut String, a: &Activity) {
    let _ = write!(
        b,
        "<div class='card'><h3>Cores' activity</h3><p class='muted'>The chips mined fixed jobs at \
         difficulty 1: every nonce counted by chip, by core (nonce bits 31:25) and by small core.</p>\
         <table class='kv'><tr><th>Status</th><td>{}</td></tr>\
         <tr><th>Duration</th><td>{:.1} s</td></tr>\
         <tr><th>Frequency</th><td>{} MHz</td></tr>\
         <tr><th>Difficulty</th><td>{}</td></tr>\
         <tr><th>Version mask</th><td class='mono'>{}</td></tr>\
         <tr><th>Jobs sent</th><td>{}</td></tr>\
         <tr><th>Nonces</th><td>{} valid, {} invalid</td></tr>\
         <tr><th>Other answers</th><td>{} of jobs no longer known, {} not nonces</td></tr></table></div>",
        esc(&a.status),
        a.duration as f64 / 1000.0,
        a.frequency,
        a.difficulty,
        esc(&a.version_mask),
        a.jobs,
        a.valid,
        a.invalid,
        a.unknown_job,
        a.other_responses
    );
    let (first, last) = (a.readings.first(), a.readings.last());
    let elapsed = match (first, last) {
        (Some(f), Some(l)) => l.time.saturating_sub(f.time),
        _ => 0,
    };
    b.push_str(
        "<div class='card'><h3>Rates</h3><table><tr><th>Chip</th><th>Nonces</th><th>GH/s by nonces</th>\
         <th>GH/s by counter</th><th>Hash domains (GH/s)</th><th>Nonce errors</th>\
         <th>Core numbers seen</th><th>Small cores seen</th></tr>",
    );
    let small = usize::from(a.small_cores);
    for chip in 0..=usize::from(a.chips) {
        let valid: u32 = (0..128).map(|c| a.core_count(true, chip, c)).sum();
        let invalid: u32 = (0..128).map(|c| a.core_count(false, chip, c)).sum();
        if chip == usize::from(a.chips) && valid + invalid == 0 {
            break;
        }
        let name = if chip == usize::from(a.chips) {
            "no known chip".into()
        } else {
            format!("{}", chip + 1)
        };
        let counters =
            |reading: Option<&crate::v2::Reading>| reading.and_then(|r| r.chips.get(chip)).cloned();
        let (start, end) = (counters(first), counters(last));
        let total = match (
            start.as_ref().and_then(|s| s.total),
            end.as_ref().and_then(|e| e.total),
        ) {
            (Some(s), Some(e)) if elapsed > 0 => ghs(f64::from(e.wrapping_sub(s)), elapsed),
            _ => "&mdash;".into(),
        };
        let domains = match (
            start.as_ref().and_then(|s| s.domains.clone()),
            end.as_ref().and_then(|e| e.domains.clone()),
        ) {
            (Some(s), Some(e)) if elapsed > 0 => s
                .iter()
                .zip(&e)
                .map(|(s, e)| ghs(f64::from(e.wrapping_sub(*s)), elapsed))
                .collect::<Vec<_>>()
                .join(", "),
            _ => "&mdash;".into(),
        };
        let errors = match (start.and_then(|s| s.errors), end.and_then(|e| e.errors)) {
            (Some(s), Some(e)) => format!("{}", e.wrapping_sub(s)),
            _ => "&mdash;".into(),
        };
        let cores_seen = (0..128)
            .filter(|&c| a.core_count(true, chip, c) > 0)
            .count();
        let small_seen = (0..128)
            .flat_map(|c| (0..small).map(move |s| (c, s)))
            .filter(|&(c, s)| a.count(true, chip, c, s) > 0)
            .count();
        let _ = write!(
            b,
            "<tr><td>{name}</td><td>{valid} <span class='muted'>+ {invalid} invalid</span></td>\
             <td>{}</td><td>{total}</td><td>{domains}</td><td>{errors}</td><td>{cores_seen} / 128</td>\
             <td>{small_seen} / {}</td></tr>",
            ghs(f64::from(valid) * f64::from(a.difficulty), a.duration),
            128 * small
        );
    }
    b.push_str("</table></div>");
    for chip in 0..usize::from(a.chips) {
        core_grid(b, a, chip);
    }
    let _ = write!(
        b,
        "<div class='card'><details><summary>The first {} bytes the chain sent</summary>\
         <p class='v' style='white-space:normal;word-break:break-all'>{}</p></details></div>",
        a.rx.len() / 2,
        spaced(&a.rx)
    );
}

/// A chip's valid nonces by core number, 16 a row, shaded by their count.
fn core_grid(b: &mut String, a: &Activity, chip: usize) {
    let counts: Vec<u32> = (0..128).map(|c| a.core_count(true, chip, c)).collect();
    let invalid: Vec<u32> = (0..128).map(|c| a.core_count(false, chip, c)).collect();
    let most = counts.iter().copied().max().unwrap_or(0).max(1);
    let _ = write!(
        b,
        "<div class='card'><h3>Chip {}: valid nonces by core number</h3><p class='muted'>Core numbers \
         0x00 to 0x7F, 16 a row; a red number counts invalid nonces.</p><table class='grid'><tr><th></th>",
        chip + 1
    );
    for column in 0..16 {
        let _ = write!(b, "<th>+{column:x}</th>");
    }
    b.push_str("</tr>");
    for row in 0..8 {
        let _ = write!(b, "<tr><th class='mono'>0x{:02x}</th>", row * 16);
        for column in 0..16 {
            let core = row * 16 + column;
            let alpha = f64::from(counts[core]) / f64::from(most) * 0.6;
            let _ = write!(
                b,
                "<td style='background:rgba(34,197,94,{alpha:.2})' title='core 0x{core:02x}'>{}",
                counts[core]
            );
            if invalid[core] > 0 {
                let _ = write!(b, " <span class='bad'>{}</span>", invalid[core]);
            }
            b.push_str("</td>");
        }
        b.push_str("</tr>");
    }
    b.push_str("</table></div>");
}

/// The names of the core registers of the BM1368 and later.
fn core_register_name(model: &str, reg: u8) -> &'static str {
    if !["BM1368", "BM1370", "BM1372", "BM1373"].contains(&model) {
        return "";
    }
    match reg {
        0 => "CLOCK_DELAY_CTRL",
        1 => "CORE_FRONT_ERROR",
        2 => "CORE_EN",
        3 => "HASH_CLOCK_CTRL",
        4 => "HASH_CLOCK_COUNTER",
        5 => "TIMING_BORROW_MONITOR_CTRL",
        6 => "PG_MONT",
        8 => "AUTO_CLK_EN",
        9 => "JOB_VALID_CNT",
        10 => "GOLD_TICKET_CNT",
        11 => "CLOCK_SELECT_CTRL",
        12 => "FAKE_NONCE_DATA",
        13 => "NONCE_BIN_OVERFLOW_CONTROL",
        14 => "CORE_MID_ERROR",
        15 => "PROCESS_MONITOR_CTRL",
        16 => "PROCESS_MONITOR_DATA",
        22 => "OCV_PULSE_WIDTH",
        23 => "OCV_SEL",
        _ => "",
    }
}

/// An answer in hex: its frames' values by chip when it is made of frames, else its bytes.
fn answer_text(hex: &str) -> String {
    if hex.is_empty() {
        return "<span class='muted'>&mdash;</span>".into();
    }
    let bytes = frame::bytes(hex);
    match frame::frame_length(&bytes).and_then(|l| frame::frames(&bytes, l)) {
        Some(frames) => frames
            .iter()
            .map(|f| {
                let class = if f.crc { "" } else { " class='bad'" };
                format!(
                    "<span{class}>@0x{:02x} r0x{:02x} {:08x}</span>",
                    f.chip, f.register, f.value
                )
            })
            .collect::<Vec<_>>()
            .join("<br>"),
        None => format!(
            "{} <span class='muted'>({} bytes)</span>",
            spaced(hex),
            bytes.len()
        ),
    }
}

fn read_row(b: &mut String, read: &CoreRead, model: &str) {
    let core = read.core.map_or("all".to_string(), |c| format!("{c}"));
    let measure = read.measure.map_or("".to_string(), |m| {
        let on = m.core.map_or(String::new(), |c| format!(" on core {c}"));
        format!("{} = 0x{:02x}{on}, then 0x{:02x}", m.reg, m.value, m.undo)
    });
    let _ = write!(
        b,
        "<tr><td>{} <span class='muted'>{}</span></td><td class='mono'>0x{:02x}</td><td>{core}</td>\
         <td>{measure}</td><td class='v'>{}{}</td><td class='v'>{}</td></tr>",
        read.reg,
        core_register_name(model, read.reg),
        read.data,
        answer_text(&read.rx),
        if read.rx_dropped > 0 {
            format!(
                " <span class='bad'>+{} bytes dropped</span>",
                read.rx_dropped
            )
        } else {
            String::new()
        },
        answer_text(&read.latched)
    );
}

/// The core register reads: on all the cores, then on each core.
fn core_cards(b: &mut String, c: &CoreScan, model: &str, title: &str) {
    let word = |w: &Option<String>| w.as_deref().map_or("&mdash;".to_string(), esc);
    let _ = write!(
        b,
        "<div class='card'><h3>{title}</h3><p class='muted'>Each read goes to \
         CORE_REGISTER_CONTROL (0x3C); the chain's answer, then its answer to a read of CORE_RESPONSE \
         (0x40), which holds a core and the value it last returned.</p><table class='kv'>\
         <tr><th>Status</th><td>{}</td></tr><tr><th>Baud</th><td>{}</td></tr>\
         <tr><th>Frequency</th><td>{} MHz</td></tr>\
         <tr><th>MISC_CONTROL</th><td class='mono'>{} &rarr; {}</td></tr>\
         <tr><th>Ticket mask</th><td class='mono'>{}</td></tr>\
         <tr><th>CORE_RESPONSE before</th><td class='v'>{}</td></tr>\
         <tr><th>Reads</th><td>{} kept, {} dropped</td></tr></table></div>",
        esc(&c.status),
        c.baud,
        c.frequency,
        word(&c.misc_control),
        word(&c.misc_control_written),
        word(&c.ticket_mask),
        answer_text(&c.response_before),
        c.reads.len(),
        c.dropped
    );
    let head = "<table><tr><th>Register</th><th>Value field</th><th>Core</th><th>Measure</th>\
                <th>Chain's answer</th><th>CORE_RESPONSE after</th></tr>";
    let _ = write!(
        b,
        "<div class='card'><h3>{title}: on all the cores</h3>{head}"
    );
    for read in c.reads.iter().filter(|r| r.core.is_none()) {
        read_row(b, read, model);
    }
    b.push_str("</table></div>");
    let each = c.reads.iter().filter(|r| r.core.is_some()).count();
    if each > 0 {
        let _ = write!(
            b,
            "<div class='card'><details><summary>{each} read(s) of one core</summary>{head}"
        );
        for read in c.reads.iter().filter(|r| r.core.is_some()) {
            read_row(b, read, model);
        }
        b.push_str("</table></details></div>");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registers::{framed, sample};

    #[test]
    fn text_is_escaped() {
        assert_eq!(
            esc("<a href='x'>&\"</a>"),
            "&lt;a href=&#39;x&#39;&gt;&amp;&quot;&lt;/a&gt;"
        );
    }

    #[test]
    fn the_list_links_each_report() {
        let report = Report::parse(sample().as_bytes()).unwrap();
        let reports = vec![
            report.summary(2, 1_796_000_000),
            report.summary(1, 1_795_000_000),
        ];
        let html = list(&reports, Some(1), true);
        assert!(html.contains("<a href='/reports/2'>2</a>"));
        assert!(html.contains("BM1366 &times; 1"));
        assert!(html.contains("<th>Version</th>"));
        assert!(html.contains("<td>v1</td>"));
        assert!(html.contains("/?before=1"));
        assert!(!html.contains(">Newest<"));
        assert!(list(&[], None, true).contains("No report yet"));
    }

    #[test]
    fn a_version_2_report_shows_its_activity_and_core_registers() {
        let body = crate::v2::tests::sample_v2().replace("\"BM1366\"", "\"BM1370\"");
        let report = Report::parse(body.as_bytes()).unwrap();
        let html = report_page(&report);
        assert!(html.contains("Cores' activity"));
        // core 5 of chip 1 found 3 nonces
        assert!(html.contains("title='core 0x05'>3"));
        // 3 nonces in 60 s, and 14990 counts in 60.01 s
        assert!(html.contains("<td>0.2</td><td>1072.8</td>"), "{html}");
        assert!(html.contains("HASH_CLOCK_COUNTER"));
        assert!(html.contains("@0x00 r0x40 00004800"));
        assert!(html.contains("1 read(s) of one core"));
    }

    #[test]
    fn a_version_4_report_shows_the_nonce_bits() {
        let mut v: serde_json::Value =
            serde_json::from_str(&crate::v2::tests::sample_v2()).unwrap();
        v["version"] = 4.into();
        v["coresReset"] = serde_json::Value::Null;
        v["nonceProbe"] = crate::v4::tests::sample_probe();
        let report = Report::parse(v.to_string().as_bytes()).unwrap();
        let html = report_page(&report);
        assert!(html.contains("Nonce bits of each chip"));
        assert!(html.contains("2000 valid nonces or 5.0 s"));
        // chip 1 at its own address: bit 25 in every nonce, bits 24 and 23 in none
        assert!(
            html.contains("<td class='v'>......10 0....... ........ ........</td>"),
            "{html}"
        );
        // no measurement at address 0x00 here: the one at 0x10 is compared with nothing
        assert!(
            html.contains("<td class='mono'>0x10</td><td class='mono'>00000000</td><td>yes</td>")
        );
        assert!(html.contains("<span class='bad'>no</span>"));
        // the offset enable alone is not measured either
        assert!(html.contains("80000100"));
    }

    #[test]
    fn moved_bits_name_the_bits_an_address_sets() {
        let m = |and: &str, or: &str| Measurement {
            phase: Phase::Address,
            chip: 0,
            address: 0,
            offset: None,
            taken: Some(true),
            valid: 1,
            invalid: 0,
            other_jobs: 0,
            duration: 0,
            jobs: 1,
            job_ids: vec![],
            and: Some(and.into()),
            or: Some(or.into()),
            set: None,
            rx: String::new(),
        };
        let base = m("00000000", "fe7fffff");
        assert_eq!(moved_bits(&m("01000000", "ff7fffff"), &base), "+24");
        assert_eq!(moved_bits(&base, &base), "none");
        assert_eq!(
            moved_bits(&m("00000000", "fe5fffff"), &m("00200000", "fe7fffff")),
            "&minus;21"
        );
        assert_eq!(
            word_bits(0x8000_0001, 0xC000_0001),
            "1.000000 00000000 00000000 00000001"
        );
    }

    fn report_page(report: &Report) -> String {
        super::report(9, 1_796_000_000, report)
    }

    #[test]
    fn a_report_shows_its_registers() {
        let Report::V1(mut v1) = Report::parse(sample().as_bytes()).unwrap() else {
            panic!("a version 1 report");
        };
        // a second reset pass where register 0x10 changed by itself
        let mut again = v1.registers.scans[0].clone();
        again.pass = 1;
        again.rx[0x10] = framed(0x1100_0000, 0, 0x10);
        v1.registers.scans.insert(1, again);
        let html = report(3, 1_796_000_000, &Report::V1(v1));
        assert!(html.contains("v1 <span class='muted'>(the ASIC register dump)</span>"));
        assert!(html.contains("Registers after the hard reset"));
        assert!(html.contains("Chip 1 <span class='muted'>@0x00</span>"));
        assert!(html.contains("10000000 &rarr; 11000000"));
        assert!(html.contains("class='v volatile'"));
        // the init scan answered nothing
        assert!(html.contains("Registers once the chain is up"));
        assert!(html.contains("55 aa 51 09"));
        assert!(html.contains("/v1/reports/3?download"));
    }
}
