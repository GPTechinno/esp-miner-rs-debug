# esp-miner-rs-debug

The debug reports of [esp-miner-rs](https://github.com/bitaxeorg/esp-miner-rs) miners, kept and
shown publicly by a Cloudflare Worker. From its Logs page, a miner's user can ask for a debug
report; once they agree to send it to this server, the miner publishes it here itself, where
anyone can read it: the reports gather what the chips of many boards answer, for the reverse
engineering of the BM13xx ASICs.

Reports are versioned. **Version 1** holds the **ASIC register dump**: the miner hard resets its
chips, reads every register address (0x00 to 0xFF) of every chip twice, brings the chain up as
when it mines (recording the frames it sends), and reads every register twice again. The dump's
format is the one ESP-Miner's register dump mode writes (format 1). **Version 2** adds two sections
next to it, `null` when the chain did not come up: `activity`, a minute of fixed jobs with the
chips at difficulty 1, every nonce counted by chip, core (nonce bits 31:25) and small core, valid or
not, with the chips' hash counters read before and after and the first bytes the chain sent; and
`cores`, the core registers read through `CORE_REGISTER_CONTROL` (`0x3C`), on all the cores at
once and then a few on each core, each read followed by a read of `CORE_RESPONSE` (`0x40`). A
report's page shows each chip's rate by its nonces and by its counters, its nonces by core number,
and every core register read with the frames answered. **Version 3** adds `coresReset`: the same reads on all the cores right after the hard reset, before the init writes any core register (`null` when they could not be read). **Version 4** adds
`nonceProbe` (`null` when the chain did not come up): which bits of a nonce name the chip that
found it. One chip at a time mines a fixed job at difficulty 1, the others quiet: each chip at its
own address, then the first chip moved to the addresses 0x00, 0x01, 0x02, 0x04 … 0x80, then, on
the BM1368, BM1370 and BM1372/BM1373, at address 0x00 with its nonce offset register (`0x0C`) at
`0x80000000` and that with each of bits 0 to 15. Each measurement keeps, over its valid nonces,
the bits always set, the bits ever set, the values bits 31:17 took (a 4 KiB bitmap in base64) and
the first 16 responses; the page shows each one's bits and those an address or an offset set.

## Anonymity

A report holds the board (its version, family, ASIC model and count, voltage domains), the
firmware's version, the core voltage and frequency settings, and what was read from the chips and
sent to them: no address, name, network, pool or anything else of the sender.

- **Only the format.** A report is parsed into its version's fields alone: a version this server
  does not know is refused, and so is a key its version does not name, at any level; every
  string is short printable ASCII (the hex ones hex), every number and count bounded. What is
  stored is the report written back from those fields, with its version, the time it came
  (seconds, UTC) and a sequential id.
- **Nothing of the sender.** The Worker keeps no address and no header: the sender's address is
  only the key of the upload rate limit (`UPLOADS`, 10 reports a minute), which keeps it nowhere,
  and the Worker has no logs (`observability` off in `wrangler.toml`), since Workers Logs would
  keep each request's details.
- **Not even its own report.** An upload is answered `{}`: the sender does not learn which
  report is its own.
- **Public.** Every report is readable by anyone, as JSON and as a page. A report cannot be
  changed or deleted through the Worker.

## The API

| Request | Answer |
|---|---|
| `POST /v1/reports` (a report, JSON, at most 1 MiB) | `201 {}`; `400 {"error": "…"}` saying what is wrong; `413` too large; `429` too many from one address |
| `GET /v1/reports[?before=<id>]` | `{"reports": [summaries, newest first, 100 a page], "older": <the before of the next page> or null}` |
| `GET /v1/reports/<id>[?download]` | the report as stored (`?download`: as a file) |
| `GET /[?before=<id>]` | the list, as a page |
| `GET /reports/<id>` | the report, as a page: its version, its summary, its scans, a table of the registers of each stage (each chip's value; the two passes' differences and the changes since the stage before marked), the frames sent |

The miner publishes its report itself, so `POST` needs no CORS; the `GET`s of `/v1` answer any
page (`Access-Control-Allow-Origin: *`, their preflights included), to read the reports from
elsewhere.

A summary: `id`, `received` (seconds since the Unix epoch), `version`, `firmware`,
`boardVersion`, `family`, `asicModel`, `asicCount`, `chipId`, `status`, `initStatus`.

## The report

A report is an object that names its version, and the sections of that version:

```json
{"version": 1, "registers": {"format": 1, "status": "done", …}}
```

| Version | Sections |
|---|---|
| 1 | `registers`: the ASIC register dump, format 1 |

## The register dump, format 1

`format` (1), `status` (`done`, or `error` with `error`), `firmware`, `boardVersion`, `family`,
`asicModel`, `asicCount`, `voltageDomains`, `coreVoltage` (mV), `frequency` (MHz), `initStatus`
(`ok` once the chain came up), `initChipCount`, `scans`, `txDropped`, `tx`.

Each scan: `stage` (`reset` after the hard reset, before anything is written to the chips; `init`
once the chain is up), `pass` (from 0), `baud`, `coreVoltageActual` (mV), `frequencyActual`
(MHz), `frameLength` (9 or 11: the length of an answer frame as register 0x00's answer shows, 0
when it is not made of frames), `chipCount`, `chipId` (4 hex digits), `rx` (256 hex strings: for
each register address, the bytes the chain answered a read of it on all chips, `""` for no
answer). An answer frame is `AA 55`, the register's 4 bytes, the chip's address, the register's
address, then the CRC5 in the low bits of the last byte (9 bytes), or two more bytes before it
(11 bytes).

Each frame sent: `time` (ms from the start), `scan` (the scans done before it), `baud`, `data`
(hex).

## The crates

- `emrd-core`: the reports by version (`Report`), the register dump (`RegisterDump`), their checks
  and normal form, the summaries and the pages, apart from any runtime (host-tested).
- `emrd-worker`: the Worker. It checks an upload and hands its normal form to one Durable Object
  (`all`, of the class `Reports`), which keeps the reports in its SQLite database; it reads the
  list and the reports from it.

## Building and running

The flake's shell (`nix develop`, or direnv's `use flake`) has the Rust toolchain of
`rust-toolchain.toml` with the wasm32 target, `worker-build`, the `wasm-bindgen-cli` of the
version in `Cargo.lock`, and `wrangler`.

```sh
nix flake check                          # emrd-core, built and tested
wrangler dev                             # the Worker on http://localhost:8787
curl -X POST -H 'Content-Type: application/json' --data-binary @report.json http://localhost:8787/v1/reports
```

## Deploying

The CI (`.github/workflows/ci.yml`) checks every push and pull request, and deploys `main` with
`wrangler deploy` (which builds the Worker with `worker-build`). It needs, in the repository's
environment `cloudflare`, two secrets:

- `CLOUDFLARE_API_TOKEN`: a Cloudflare API token from the template *Edit Cloudflare Workers*;
- `CLOUDFLARE_ACCOUNT_ID`: the account's id.

The Worker then answers at `https://esp-miner-rs-debug.<account>.workers.dev`. Durable Objects
on SQLite storage are in Cloudflare's free plan, and the deploy creates the object's class from
the migration of `wrangler.toml`: nothing to create in the dashboard.

## License

GPL-3.0-or-later.
