//! The public pages: the list of the reports, and each report.

use core::fmt::Write;

use crate::date::utc;
use crate::frame::{self, Frame};
use crate::registers::Scan;
use crate::report::{Report, Summary};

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
details summary{cursor:pointer;margin-bottom:.75rem}";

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
    page(&format!("Report {id}"), &b)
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
    fn a_report_shows_its_registers() {
        let Report::V1(mut v1) = Report::parse(sample().as_bytes()).unwrap();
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
