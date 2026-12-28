use std::io::Read;
use std::sync::{Arc, Mutex};
use std::thread;
use chrono::{Local, NaiveDate};
use serde::Deserialize;
use tiny_http::{Header, Request, Response, Server, StatusCode};

use crate::database::Database;
use crate::startup::{is_startup_enabled, toggle_startup};
use crate::tracker::TrackerState;

const UI_HTML: &str = include_str!("ui.html");
const UI_CSS: &str = include_str!("ui.css");
const UI_JS: &str = include_str!("ui.js");
const FAVICON_ICO: &[u8] = include_bytes!("../app_icon.ico");

fn respond_with(request: Request, body: String, content_type: &[u8]) {
    let mut resp = Response::from_string(body);
    resp.add_header(Header::from_bytes(&b"Access-Control-Allow-Origin"[..], &b"*"[..]).unwrap());
    resp.add_header(Header::from_bytes(&b"Cache-Control"[..], &b"no-cache, no-store"[..]).unwrap());
    resp.add_header(Header::from_bytes(&b"Content-Type"[..], content_type).unwrap());
    let _ = request.respond(resp);
}

fn query_param<'a>(query: &'a str, key: &str) -> Option<&'a str> {
    query.split('&').find_map(|pair| {
        let (k, v) = pair.split_once('=')?;
        if k == key {
            Some(v)
        } else {
            None
        }
    })
}

fn respond_json_same_origin(request: Request, body: String, status: StatusCode) {
    let mut resp = Response::from_string(body).with_status_code(status);
    resp.add_header(Header::from_bytes(&b"Cache-Control"[..], &b"no-cache, no-store"[..]).unwrap());
    resp.add_header(Header::from_bytes(&b"Content-Type"[..], &b"application/json"[..]).unwrap());
    let _ = request.respond(resp);
}

fn is_allowed_delete_origin(request: &Request) -> bool {
    let mut has_json = false;
    for h in request.headers() {
        if h.field.equiv("Origin") {
            let v = h.value.as_str();
            if v != "http://127.0.0.1:49222" && v != "http://localhost:49222" {
                return false;
            }
        }
        if h.field.equiv("Content-Type") && h.value.as_str().to_lowercase().contains("application/json") {
            has_json = true;
        }
    }
    has_json
}

fn read_json_body<T: for<'de> Deserialize<'de>>(request: &mut Request) -> Result<T, String> {
    let mut body = String::new();
    request
        .as_reader()
        .take(65536)
        .read_to_string(&mut body)
        .map_err(|_| "Failed to read request body".to_string())?;
    serde_json::from_str(&body).map_err(|e| format!("Invalid JSON: {}", e))
}

fn sync_state_after_delete(db: &Database, state: &Mutex<TrackerState>) {
    let today_str = Local::now().format("%Y-%m-%d").to_string();
    let mut s = state.lock().unwrap();
    let base = db.get_daily_total_excluding(&today_str, s.current_session_id);
    let total = db.get_daily_total(&today_str);
    s.today_base_total = base;
    s.today_total = total;
}

#[derive(Deserialize)]
struct DeleteAppReq {
    app: String,
    mode: String,
    date: Option<String>,
    start_date: Option<String>,
    end_date: Option<String>,
}

#[derive(Deserialize)]
struct DeleteSessionReq {
    id: i64,
}

#[derive(Deserialize)]
struct DeleteRangeReq {
    start_ts: f64,
    end_ts: f64,
    #[serde(default = "default_true")]
    browsers_only: bool,
    #[serde(default)]
    dry_run: bool,
}

fn default_true() -> bool {
    true
}

fn is_valid_date(s: &str) -> bool {
    NaiveDate::parse_from_str(s, "%Y-%m-%d").is_ok()
}

pub fn start_server(db: Arc<Database>, state: Arc<Mutex<TrackerState>>, server: Server) {
    thread::spawn(move || {
        for mut request in server.incoming_requests() {
            let url = request.url().to_string();
            let method = request.method().as_str().to_uppercase();

            let (path, query) = match url.split_once('?') {
                Some((p, q)) => (p, q),
                None => (url.as_str(), ""),
            };

            if method == "GET" && (path == "/" || path == "/index.html") {
                respond_with(request, UI_HTML.to_string(), &b"text/html; charset=utf-8"[..]);
                continue;
            }

            if method == "GET" && path == "/ui.css" {
                respond_with(request, UI_CSS.to_string(), b"text/css; charset=utf-8");
                continue;
            }
            if method == "GET" && path == "/ui.js" {
                respond_with(request, UI_JS.to_string(), b"text/javascript; charset=utf-8");
                continue;
            }

            if method == "GET" && path == "/favicon.ico" {
                let mut resp = Response::from_data(FAVICON_ICO.to_vec());
                resp.add_header(Header::from_bytes(&b"Content-Type"[..], &b"image/x-icon"[..]).unwrap());
                resp.add_header(Header::from_bytes(&b"Cache-Control"[..], &b"public, max-age=86400"[..]).unwrap());
                let _ = request.respond(resp);
                continue;
            }

            if method == "GET" && path == "/api/status" {
                let (app, cat, start, base_total, live_total, is_idle) = {
                    let s = state.lock().unwrap();
                    (
                        s.current_app.clone(),
                        s.current_category.clone(),
                        s.session_start_time,
                        s.today_base_total,
                        s.live_today_total(),
                        s.is_idle,
                    )
                };

                let startup = is_startup_enabled();
                let json = serde_json::json!({
                    "current_app": app,
                    "current_category": cat,
                    "session_start_time": start,
                    "today_base_total": base_total,
                    "today_total": live_total,
                    "is_idle": is_idle,
                    "startup_enabled": startup,
                });

                respond_with(request, json.to_string(), &b"application/json"[..]);
                continue;
            }

            if method == "GET" && path == "/api/day" {
                let date = query_param(query, "date").unwrap_or("");
                let today_str = Local::now().format("%Y-%m-%d").to_string();
                let total = if date == today_str {
                    state.lock().unwrap().live_today_total()
                } else {
                    db.get_daily_total(date)
                };
                let breakdown = db.get_daily_breakdown_for_today(date, &today_str);

                let json = serde_json::json!({
                    "total": total,
                    "breakdown": breakdown,
                });

                respond_with(request, json.to_string(), &b"application/json"[..]);
                continue;
            }

            if method == "GET" && path == "/api/weekly" {
                let today = Local::now().date_naive();
                let live_today = state.lock().unwrap().live_today_total();
                let weekly = db.get_weekly_data(today, live_today);
                let json = serde_json::to_string(&weekly).unwrap_or_else(|_| "[]".to_string());

                respond_with(request, json, &b"application/json"[..]);
                continue;
            }

            if method == "GET" && path == "/api/week" {
                let end_date = query_param(query, "end_date");
                let today = Local::now().date_naive();
                let live_today = state.lock().unwrap().live_today_total();
                let summary = db.get_week_summary(end_date, today, live_today);
                let json = serde_json::to_string(&summary).unwrap_or_else(|_| "{}".to_string());

                respond_with(request, json, &b"application/json"[..]);
                continue;
            }

            if method == "GET" && path == "/api/week/app" {
                let end_date = query_param(query, "end_date");
                let app = query_param(query, "app").unwrap_or("");
                let decoded_app = urlencoding_decode(app);
                let today = Local::now().date_naive();
                let days = db.get_week_app_daily(end_date, today, &decoded_app);
                let json = serde_json::to_string(&days).unwrap_or_else(|_| "[]".to_string());

                respond_with(request, json, &b"application/json"[..]);
                continue;
            }

            if method == "GET" && path == "/api/overview" {
                let today = Local::now().date_naive();
                let live_today = state.lock().unwrap().live_today_total();
                let overview = db.get_overview(today, live_today);
                let json = serde_json::to_string(&overview).unwrap_or_else(|_| "{}".to_string());

                respond_with(request, json, &b"application/json"[..]);
                continue;
            }

            if method == "GET" && path == "/api/sessions" {
                let date = query_param(query, "date").unwrap_or("");
                let app = query_param(query, "app").unwrap_or("");

                let decoded_app = urlencoding_decode(app);
                let sessions = db.get_app_sessions(date, &decoded_app);
                let json = serde_json::to_string(&sessions).unwrap_or_else(|_| "[]".to_string());

                respond_with(request, json, &b"application/json"[..]);
                continue;
            }

            if method == "POST" && path == "/api/startup/toggle" {
                let (ok, enabled) = toggle_startup();
                let json = serde_json::json!({
                    "success": ok,
                    "enabled": enabled
                });

                respond_with(request, json.to_string(), &b"application/json"[..]);
                continue;
            }

            if method == "POST" && path == "/api/delete/app" {
                if !is_allowed_delete_origin(&request) {
                    respond_json_same_origin(
                        request,
                        r#"{"error":"Forbidden"}"#.to_string(),
                        StatusCode(403),
                    );
                    continue;
                }
                let req: DeleteAppReq = match read_json_body(&mut request) {
                    Ok(r) => r,
                    Err(e) => {
                        respond_json_same_origin(
                            request,
                            serde_json::json!({ "error": e }).to_string(),
                            StatusCode(400),
                        );
                        continue;
                    }
                };
                if req.app.trim().is_empty() {
                    respond_json_same_origin(
                        request,
                        r#"{"error":"Missing app name"}"#.to_string(),
                        StatusCode(400),
                    );
                    continue;
                }
                let range: Result<(Option<String>, Option<String>), &str> = match req.mode.as_str() {
                    "daily" => match req.date.as_deref() {
                        Some(d) if is_valid_date(d) => Ok((Some(d.to_string()), Some(d.to_string()))),
                        _ => Err("Invalid date"),
                    },
                    "weekly" => match (req.start_date.as_deref(), req.end_date.as_deref()) {
                        (Some(s), Some(e)) if is_valid_date(s) && is_valid_date(e) && s <= e => {
                            Ok((Some(s.to_string()), Some(e.to_string())))
                        }
                        _ => Err("Invalid date range"),
                    },
                    "lifetime" => Ok((None, None)),
                    _ => Err("Invalid mode"),
                };
                let (start_d, end_d) = match range {
                    Ok(pair) => pair,
                    Err(msg) => {
                        respond_json_same_origin(
                            request,
                            serde_json::json!({ "error": msg }).to_string(),
                            StatusCode(400),
                        );
                        continue;
                    }
                };
                match db.delete_app(&req.app, start_d.as_deref(), end_d.as_deref()) {
                    Ok(res) => {
                        sync_state_after_delete(&db, &state);
                        respond_json_same_origin(
                            request,
                            serde_json::to_string(&res).unwrap_or_else(|_| "{}".to_string()),
                            StatusCode(200),
                        );
                    }
                    Err(e) => {
                        respond_json_same_origin(
                            request,
                            serde_json::json!({ "error": e.to_string() }).to_string(),
                            StatusCode(500),
                        );
                    }
                }
                continue;
            }

            if method == "POST" && path == "/api/delete/session" {
                if !is_allowed_delete_origin(&request) {
                    respond_json_same_origin(
                        request,
                        r#"{"error":"Forbidden"}"#.to_string(),
                        StatusCode(403),
                    );
                    continue;
                }
                let req: DeleteSessionReq = match read_json_body(&mut request) {
                    Ok(r) => r,
                    Err(e) => {
                        respond_json_same_origin(
                            request,
                            serde_json::json!({ "error": e }).to_string(),
                            StatusCode(400),
                        );
                        continue;
                    }
                };
                match db.delete_session(req.id) {
                    Ok(res) => {
                        sync_state_after_delete(&db, &state);
                        respond_json_same_origin(
                            request,
                            serde_json::to_string(&res).unwrap_or_else(|_| "{}".to_string()),
                            StatusCode(200),
                        );
                    }
                    Err(e) => {
                        respond_json_same_origin(
                            request,
                            serde_json::json!({ "error": e.to_string() }).to_string(),
                            StatusCode(500),
                        );
                    }
                }
                continue;
            }

            if method == "POST" && path == "/api/delete/range" {
                if !is_allowed_delete_origin(&request) {
                    respond_json_same_origin(
                        request,
                        r#"{"error":"Forbidden"}"#.to_string(),
                        StatusCode(403),
                    );
                    continue;
                }
                let req: DeleteRangeReq = match read_json_body(&mut request) {
                    Ok(r) => r,
                    Err(e) => {
                        respond_json_same_origin(
                            request,
                            serde_json::json!({ "error": e }).to_string(),
                            StatusCode(400),
                        );
                        continue;
                    }
                };
                if !req.start_ts.is_finite() || !req.end_ts.is_finite() || req.end_ts < req.start_ts {
                    respond_json_same_origin(
                        request,
                        r#"{"error":"Invalid time range"}"#.to_string(),
                        StatusCode(400),
                    );
                    continue;
                }
                match db.delete_time_range(req.start_ts, req.end_ts, req.browsers_only, req.dry_run) {
                    Ok(res) => {
                        if !req.dry_run {
                            sync_state_after_delete(&db, &state);
                        }
                        respond_json_same_origin(
                            request,
                            serde_json::to_string(&res).unwrap_or_else(|_| "{}".to_string()),
                            StatusCode(200),
                        );
                    }
                    Err(e) => {
                        respond_json_same_origin(
                            request,
                            serde_json::json!({ "error": e.to_string() }).to_string(),
                            StatusCode(500),
                        );
                    }
                }
                continue;
            }

            // 404
            let resp = Response::from_string("Not Found").with_status_code(StatusCode(404));
            let _ = request.respond(resp);
        }
    });
}

fn urlencoding_decode(input: &str) -> String {
    let mut result = String::new();
    let mut chars = input.chars().peekable();

    while let Some(ch) = chars.next() {
        if ch == '%' {
            let hex: String = chars.by_ref().take(2).collect();
            if let Ok(byte) = u8::from_str_radix(&hex, 16) {
                result.push(byte as char);
            }
        } else if ch == '+' {
            result.push(' ');
        } else {
            result.push(ch);
        }
    }
    result
}
