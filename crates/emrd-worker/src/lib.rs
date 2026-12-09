//! The debug reports of esp-miner-rs as a Cloudflare Worker.
//!
//! A miner publishes a report itself (`POST /v1/reports`) once its user agreed to; the Worker
//! checks it field by field, by its version ([`Report::parse`]), and hands its normal form to the
//! one Durable Object, `all`, which keeps it in its SQLite database with its version, the time it
//! came and a sequential id. Every report is public: `GET /v1/reports` and `/v1/reports/<id>` as
//! JSON (readable from any page), `/` and `/reports/<id>` as pages.
//!
//! Nothing of the sender is kept: not its address, which only keys the `UPLOADS` rate limit, nor
//! any header, and the Worker logs nothing. Nor does the sender learn which report is its own:
//! an upload is answered `{}`.

use emrd_core::{MAX_BODY, Report, Summary, html};
use serde::{Deserialize, Serialize};
use worker::*;

/// The Durable Object namespace's binding.
const BINDING: &str = "REPORTS";
/// The one object that keeps the reports.
const STORE: &str = "all";
/// The rate limit of each address's uploads.
const UPLOADS: &str = "UPLOADS";

/// The reports' table.
const SCHEMA: &str = "CREATE TABLE IF NOT EXISTS reports (\
    id INTEGER PRIMARY KEY AUTOINCREMENT, \
    received INTEGER NOT NULL, \
    version INTEGER NOT NULL, \
    firmware TEXT NOT NULL, \
    board_version TEXT NOT NULL, \
    family TEXT NOT NULL, \
    asic_model TEXT NOT NULL, \
    asic_count INTEGER NOT NULL, \
    chip_id TEXT NOT NULL, \
    status TEXT NOT NULL, \
    init_status TEXT NOT NULL, \
    body TEXT NOT NULL)";
/// The columns of a [`Summary`], by its JSON names.
const SUMMARY: &str = "id, received, version, firmware, board_version AS boardVersion, family, \
    asic_model AS asicModel, asic_count AS asicCount, chip_id AS chipId, status, \
    init_status AS initStatus";

/// A report's id, inside the Worker only.
#[derive(Serialize, Deserialize)]
struct Id {
    id: u64,
}

/// A report as kept.
#[derive(Serialize, Deserialize)]
struct Stored {
    received: u64,
    body: String,
}

/// A page of the list.
#[derive(Serialize, Deserialize)]
struct Page {
    reports: Vec<Summary>,
    /// The `before` of the next page, when there is one.
    older: Option<u64>,
}

/// Adds the headers that let any page read the API's GETs.
fn cors(mut response: Response) -> Result<Response> {
    let headers = response.headers_mut();
    headers.set("Access-Control-Allow-Origin", "*")?;
    headers.set("Access-Control-Allow-Methods", "GET, OPTIONS")?;
    headers.set("Access-Control-Allow-Headers", "Content-Type")?;
    headers.set("Access-Control-Max-Age", "86400")?;
    Ok(response)
}

/// An API error: `{"error": message}`.
fn error(message: &str, status: u16) -> Result<Response> {
    Ok(Response::from_json(&serde_json::json!({ "error": message }))?.with_status(status))
}

/// The page asked for: the reports before `?before=`.
fn before(url: &Url) -> Option<u64> {
    url.query_pairs()
        .find(|(k, _)| k == "before")
        .and_then(|(_, v)| v.parse().ok())
}

fn store(env: &Env) -> Result<Stub> {
    env.durable_object(BINDING)?.id_from_name(STORE)?.get_stub()
}

/// A page of the list, newest first.
async fn list(env: &Env, before: Option<u64>) -> Result<Page> {
    let path = match before {
        Some(b) => format!("https://reports/list?before={b}"),
        None => "https://reports/list".into(),
    };
    let mut reports: Vec<Summary> = store(env)?.fetch_with_str(&path).await?.json().await?;
    let older = (reports.len() > html::PAGE).then(|| reports[html::PAGE - 1].id);
    reports.truncate(html::PAGE);
    Ok(Page { reports, older })
}

/// Report `id`, if there is one.
async fn get(env: &Env, id: u64) -> Result<Option<Stored>> {
    let mut response = store(env)?
        .fetch_with_str(&format!("https://reports/get/{id}"))
        .await?;
    if response.status_code() == 404 {
        return Ok(None);
    }
    Ok(Some(response.json().await?))
}

/// `POST /v1/reports`: a report checked and kept, answered `{}`: the sender does not learn which
/// report is its own.
async fn upload(mut req: Request, env: &Env) -> Result<Response> {
    let announced = req
        .headers()
        .get("Content-Length")?
        .and_then(|l| l.parse::<usize>().ok());
    if announced.is_some_and(|l| l > MAX_BODY) {
        return error("a report takes at most 1 MiB", 413);
    }
    if let (Ok(limit), Some(address)) = (
        env.rate_limiter(UPLOADS),
        req.headers().get("CF-Connecting-IP")?,
    ) && !limit.limit(address).await?.success
    {
        return error("too many reports from here: try again in a minute", 429);
    }
    let body = req.bytes().await?;
    let report = match Report::parse(&body) {
        Ok(report) => report,
        Err(e) => return error(&e, 400),
    };
    let mut init = RequestInit::new();
    init.with_method(Method::Post)
        .with_body(Some(report.to_json().into()));
    let kept = store(env)?
        .fetch_with_request(Request::new_with_init("https://reports/store", &init)?)
        .await?;
    if kept.status_code() != 200 {
        return error("the report could not be kept", 500);
    }
    Ok(Response::from_json(&serde_json::json!({}))?.with_status(201))
}

/// A response kept by browsers and Cloudflare's cache for `seconds`.
fn cached(mut response: Response, seconds: u32) -> Result<Response> {
    response
        .headers_mut()
        .set("Cache-Control", &format!("public, max-age={seconds}"))?;
    Ok(response)
}

#[event(fetch)]
async fn fetch(req: Request, env: Env, _ctx: Context) -> Result<Response> {
    let url = req.url()?;
    let path = url.path().to_owned();
    let api = path == "/v1/reports" || path.starts_with("/v1/reports/");
    let method = req.method();
    if method == Method::Options {
        return match api {
            true => cors(Response::empty()?.with_status(204)),
            false => Response::error("not found", 404),
        };
    }
    let report_id = |prefix: &str| {
        path.strip_prefix(prefix)
            .and_then(|s| s.parse::<u64>().ok())
    };
    match (method, path.as_str()) {
        (Method::Post, "/v1/reports") => upload(req, &env).await,
        (Method::Get, "/v1/reports") => {
            let page = list(&env, before(&url)).await?;
            cors(Response::from_json(&page)?)
        }
        (Method::Get, "/") => {
            let first = before(&url);
            let page = list(&env, first).await?;
            cached(
                Response::from_html(html::list(&page.reports, page.older, first.is_none()))?,
                30,
            )
        }
        (Method::Get, _) if report_id("/v1/reports/").is_some() => {
            let id = report_id("/v1/reports/").unwrap_or(0);
            let Some(stored) = get(&env, id).await? else {
                return cors(error("no such report", 404)?);
            };
            let mut response = Response::ok(stored.body)?;
            let headers = response.headers_mut();
            headers.set("Content-Type", "application/json")?;
            if url.query_pairs().any(|(k, _)| k == "download") {
                headers.set(
                    "Content-Disposition",
                    &format!("attachment; filename=\"esp-miner-rs-report-{id}.json\""),
                )?;
            }
            cors(cached(response, 86_400)?)
        }
        (Method::Get, _) if report_id("/reports/").is_some() => {
            let id = report_id("/reports/").unwrap_or(0);
            let page = match get(&env, id).await? {
                Some(stored) => match Report::parse(stored.body.as_bytes()) {
                    Ok(report) => html::report(id, stored.received, &report),
                    Err(e) => return Response::error(format!("report {id}: {e}"), 500),
                },
                None => {
                    return Ok(Response::from_html(html::not_found(&format!(
                        "There is no report {id}."
                    )))?
                    .with_status(404));
                }
            };
            cached(Response::from_html(page)?, 86_400)
        }
        _ if api => cors(error("not found", 404)?),
        _ => Ok(Response::from_html(html::not_found("There is no such page."))?.with_status(404)),
    }
}

/// The reports, in the object's SQLite database.
#[durable_object]
pub struct Reports {
    state: State,
}

impl DurableObject for Reports {
    fn new(state: State, _env: Env) -> Self {
        // a failure here shows at the first query
        let _ = state.storage().sql().exec(SCHEMA, None);
        Self { state }
    }

    async fn fetch(&self, mut req: Request) -> Result<Response> {
        let url = req.url()?;
        let sql = self.state.storage().sql();
        match (req.method(), url.path()) {
            (Method::Post, "/store") => {
                let body = req.text().await?;
                let report = Report::parse(body.as_bytes()).map_err(Error::from)?;
                let received = Date::now().as_millis() / 1000;
                let s = report.summary(0, received);
                let kept: Id = sql
                    .exec(
                        "INSERT INTO reports (received, version, firmware, board_version, family, \
                         asic_model, asic_count, chip_id, status, init_status, body) \
                         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?) RETURNING id",
                        vec![
                            SqlStorageValue::try_from_i64(received as i64)?,
                            i64::from(s.version).into(),
                            s.firmware.into(),
                            s.board_version.into(),
                            s.family.into(),
                            s.asic_model.into(),
                            i64::from(s.asic_count).into(),
                            s.chip_id.into(),
                            s.status.into(),
                            s.init_status.into(),
                            report.to_json().into(),
                        ],
                    )?
                    .one()?;
                Response::from_json(&kept)
            }
            (Method::Get, "/list") => {
                let before = before(&url).unwrap_or(i64::MAX as u64).min(i64::MAX as u64);
                let reports: Vec<Summary> = sql
                    .exec(
                        &format!(
                            "SELECT {SUMMARY} FROM reports WHERE id < ? ORDER BY id DESC LIMIT ?"
                        ),
                        vec![
                            SqlStorageValue::try_from_i64(before as i64)
                                .unwrap_or(SqlStorageValue::Integer(1 << 52)),
                            (html::PAGE as i64 + 1).into(),
                        ],
                    )?
                    .to_array()?;
                Response::from_json(&reports)
            }
            (Method::Get, path) if path.starts_with("/get/") => {
                let Ok(id) = path["/get/".len()..].parse::<i64>() else {
                    return Response::error("no such report", 404);
                };
                let mut rows: Vec<Stored> = sql
                    .exec(
                        "SELECT received, body FROM reports WHERE id = ?",
                        vec![id.into()],
                    )?
                    .to_array()?;
                match rows.pop() {
                    Some(stored) => Response::from_json(&stored),
                    None => Response::error("no such report", 404),
                }
            }
            _ => Response::error("not found", 404),
        }
    }
}
