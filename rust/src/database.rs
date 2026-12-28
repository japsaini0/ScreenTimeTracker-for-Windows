use std::collections::{BTreeMap, HashMap, HashSet};
use std::env;
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};
use chrono::{DateTime, Datelike, Duration, Local, NaiveDate, Utc};
use rusqlite::{params, Connection, Result};
use serde::{Deserialize, Serialize};

use crate::smart_detect::{get_category_color, is_browser};

pub fn get_db_path() -> PathBuf {
    let app_data = env::var("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("."));
    let dir = app_data.join("ScreenTimeTracker");
    let _ = fs::create_dir_all(&dir);
    dir.join("screentime.db")
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppBreakdown {
    pub name: String,
    pub seconds: f64,
    pub category: String,
    pub color: String,
    pub percentage: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionDetail {
    pub id: i64,
    pub title: String,
    pub start: String,
    pub end: String,
    pub duration: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeleteResult {
    pub deleted_sessions: usize,
    pub deleted_seconds: f64,
    pub affected_dates: usize,
    pub dry_run: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DayTotal {
    pub date: String,
    pub day: String,
    pub seconds: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WeekAppBreakdown {
    pub name: String,
    pub seconds: f64,
    pub daily_avg_seconds: f64,
    pub category: String,
    pub color: String,
    pub percentage: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WeekSummary {
    pub start_date: String,
    pub end_date: String,
    pub days: Vec<DayTotal>,
    pub total_seconds: f64,
    pub daily_avg_seconds: f64,
    pub active_daily_avg_seconds: f64,
    pub active_days: usize,
    pub prev_week_total_seconds: f64,
    pub prev_week_daily_avg_seconds: f64,
    pub breakdown: Vec<WeekAppBreakdown>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PeakDay {
    pub date: String,
    pub seconds: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WeeklyTrendPoint {
    pub week_start: String,
    pub week_end: String,
    pub label: String,
    pub total_seconds: f64,
    pub daily_avg_seconds: f64,
    pub active_days: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OverviewStats {
    pub lifetime_seconds: f64,
    pub prior_days_total_seconds: f64,
    pub first_date: Option<String>,
    pub latest_date: Option<String>,
    pub active_days: usize,
    pub calendar_days: usize,
    pub active_weeks: usize,
    pub daily_avg_active_seconds: f64,
    pub daily_avg_calendar_seconds: f64,
    pub weekly_avg_active_seconds: f64,
    pub rolling_7d_total_seconds: f64,
    pub rolling_7d_daily_avg_seconds: f64,
    pub rolling_7d_active_days: usize,
    pub prev_7d_total_seconds: f64,
    pub prev_7d_daily_avg_seconds: f64,
    pub peak_day: Option<PeakDay>,
    pub recent_weeks: Vec<WeeklyTrendPoint>,
    pub lifetime_breakdown: Vec<WeekAppBreakdown>,
}

pub struct Database {
    conn: Mutex<Connection>,
}

impl Database {
    pub fn new() -> Result<Self> {
        let path = get_db_path();
        let conn = Connection::open(path)?;
        Self::from_connection(conn)
    }

    pub fn from_connection(conn: Connection) -> Result<Self> {
        conn.execute_batch(
            "PRAGMA journal_mode=WAL;
             PRAGMA synchronous=NORMAL;
             PRAGMA cache_size=-2000;
             PRAGMA temp_store=MEMORY;
             CREATE TABLE IF NOT EXISTS sessions (
                 id INTEGER PRIMARY KEY AUTOINCREMENT,
                 date TEXT NOT NULL,
                 app_name TEXT NOT NULL,
                 display_name TEXT NOT NULL,
                 window_title TEXT,
                 start_time REAL NOT NULL,
                 end_time REAL,
                 duration_seconds REAL DEFAULT 0,
                 category TEXT DEFAULT 'Other',
                 icon_path TEXT
             );
             CREATE INDEX IF NOT EXISTS idx_sessions_date ON sessions(date);
             CREATE INDEX IF NOT EXISTS idx_sessions_app ON sessions(app_name);
             CREATE INDEX IF NOT EXISTS idx_sessions_display ON sessions(display_name);

             CREATE TABLE IF NOT EXISTS daily_summary (
                 date TEXT NOT NULL,
                 display_name TEXT NOT NULL,
                 total_seconds REAL DEFAULT 0,
                 category TEXT DEFAULT 'Other',
                 PRIMARY KEY (date, display_name)
             );",
        )?;

        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    fn now_secs() -> f64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs_f64()
    }

    pub fn start_session(
        &self,
        app_name: &str,
        display_name: &str,
        window_title: &str,
        category: &str,
    ) -> Result<i64> {
        let conn = self.conn.lock().unwrap();
        let now = Self::now_secs();
        let today = Local::now().format("%Y-%m-%d").to_string();

        conn.execute(
            "INSERT INTO sessions (date, app_name, display_name, window_title, start_time, category)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![today, app_name, display_name, window_title, now, category],
        )?;

        Ok(conn.last_insert_rowid())
    }

    pub fn end_session(&self, session_id: i64) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        let now = Self::now_secs();
        conn.execute(
            "UPDATE sessions SET end_time = ?1, duration_seconds = ?1 - start_time
             WHERE id = ?2 AND end_time IS NULL",
            params![now, session_id],
        )?;
        Ok(())
    }

    pub fn update_session_duration(&self, session_id: i64) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        let now = Self::now_secs();
        conn.execute(
            "UPDATE sessions SET end_time = ?1, duration_seconds = ?1 - start_time
             WHERE id = ?2",
            params![now, session_id],
        )?;
        Ok(())
    }

    pub fn rebuild_daily_summary(&self, date_str: &str) -> Result<()> {
        let mut conn = self.conn.lock().unwrap();
        let has_sessions: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sessions WHERE date = ?1 AND duration_seconds > 0",
                params![date_str],
                |row| row.get(0),
            )
            .unwrap_or(0);
        if has_sessions == 0 {
            return Ok(());
        }

        let tx = conn.transaction()?;
        tx.execute(
            "DELETE FROM daily_summary WHERE date = ?1",
            params![date_str],
        )?;
        tx.execute(
            "INSERT INTO daily_summary (date, display_name, total_seconds, category)
             SELECT date, display_name, SUM(duration_seconds), category
             FROM sessions
             WHERE date = ?1 AND duration_seconds > 0
             GROUP BY date, display_name",
            params![date_str],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn get_daily_total(&self, date_str: &str) -> f64 {
        let conn = self.conn.lock().unwrap();
        let stmt = conn
            .prepare("SELECT SUM(total_seconds) FROM daily_summary WHERE date = ?1")
            .ok();
        if let Some(mut stmt) = stmt {
            let res: Result<Option<f64>> = stmt.query_row(params![date_str], |row| row.get(0));
            res.unwrap_or(None).unwrap_or(0.0)
        } else {
            0.0
        }
    }

    pub fn get_daily_total_excluding(&self, date_str: &str, exclude_session_id: Option<i64>) -> f64 {
        let conn = self.conn.lock().unwrap();
        let res: Result<Option<f64>> = match exclude_session_id {
            Some(id) => conn.query_row(
                "SELECT SUM(duration_seconds) FROM sessions
                 WHERE date = ?1 AND duration_seconds > 0 AND id != ?2",
                params![date_str, id],
                |row| row.get(0),
            ),
            None => conn.query_row(
                "SELECT SUM(duration_seconds) FROM sessions
                 WHERE date = ?1 AND duration_seconds > 0",
                params![date_str],
                |row| row.get(0),
            ),
        };
        res.unwrap_or(None).unwrap_or(0.0)
    }

    fn query_day_apps_map(
        conn: &Connection,
        date_str: &str,
        prefer_sessions: bool,
    ) -> HashMap<String, (f64, String)> {
        let mut map = HashMap::new();
        if prefer_sessions {
            if let Ok(mut stmt) = conn.prepare(
                "SELECT display_name, SUM(duration_seconds), category
                 FROM sessions
                 WHERE date = ?1 AND duration_seconds > 0
                 GROUP BY display_name",
            ) {
                if let Ok(rows) = stmt.query_map(params![date_str], |row| {
                    let name: String = row.get(0)?;
                    let secs: f64 = row.get(1)?;
                    let cat: String = row.get(2)?;
                    Ok((name, secs, cat))
                }) {
                    for (name, secs, cat) in rows.flatten() {
                        map.insert(name, (secs, cat));
                    }
                }
            }
            if !map.is_empty() {
                return map;
            }
        }

        if let Ok(mut stmt) = conn.prepare(
            "SELECT display_name, total_seconds, category
             FROM daily_summary
             WHERE date = ?1 AND total_seconds > 0",
        ) {
            if let Ok(rows) = stmt.query_map(params![date_str], |row| {
                let name: String = row.get(0)?;
                let secs: f64 = row.get(1)?;
                let cat: String = row.get(2)?;
                Ok((name, secs, cat))
            }) {
                for (name, secs, cat) in rows.flatten() {
                    map.insert(name, (secs, cat));
                }
            }
        }
        map
    }

    fn merge_app_entries(
        target: &mut HashMap<String, (f64, String)>,
        source: HashMap<String, (f64, String)>,
    ) {
        for (name, (secs, cat)) in source {
            if secs <= 0.0 {
                continue;
            }
            let entry = target.entry(name).or_insert((0.0, cat.clone()));
            entry.0 += secs;
            if entry.1 == "Other" && cat != "Other" {
                entry.1 = cat;
            }
        }
    }

    fn merge_apps_into(
        target: &mut HashMap<String, (f64, String)>,
        conn: &Connection,
        sql: &str,
        params_vec: &[&dyn rusqlite::ToSql],
    ) {
        if let Ok(mut stmt) = conn.prepare(sql) {
            if let Ok(rows) = stmt.query_map(params_vec, |row| {
                let name: String = row.get(0)?;
                let secs: f64 = row.get(1)?;
                let cat: String = row.get(2)?;
                Ok((name, secs, cat))
            }) {
                for (name, secs, cat) in rows.flatten() {
                    if secs <= 0.0 {
                        continue;
                    }
                    let entry = target.entry(name).or_insert((0.0, cat.clone()));
                    entry.0 += secs;
                    if entry.1 == "Other" && cat != "Other" {
                        entry.1 = cat;
                    }
                }
            }
        }
    }

    fn finalize_week_breakdown(
        map: HashMap<String, (f64, String)>,
        divisor_days: f64,
        limit: Option<usize>,
    ) -> Vec<WeekAppBreakdown> {
        let total_sum: f64 = map.values().map(|(s, _)| *s).sum();
        let mut items: Vec<(String, f64, String)> = map
            .into_iter()
            .map(|(name, (secs, cat))| (name, secs, cat))
            .collect();
        items.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
        if let Some(lim) = limit {
            items.truncate(lim);
        }

        let div = if divisor_days > 0.0 { divisor_days } else { 1.0 };
        items
            .into_iter()
            .map(|(name, seconds, category)| {
                let color = get_category_color(&category).to_string();
                let percentage = if total_sum > 0.0 {
                    (seconds / total_sum) * 100.0
                } else {
                    0.0
                };
                WeekAppBreakdown {
                    name,
                    seconds,
                    daily_avg_seconds: seconds / div,
                    category,
                    color,
                    percentage,
                }
            })
            .collect()
    }

    pub fn get_daily_breakdown_for_today(&self, date_str: &str, today_str: &str) -> Vec<AppBreakdown> {
        let conn = self.conn.lock().unwrap();
        let map = Self::query_day_apps_map(&conn, date_str, date_str == today_str);
        let total: f64 = map.values().map(|(s, _)| *s).sum();

        let mut items: Vec<(String, f64, String)> = map
            .into_iter()
            .map(|(name, (secs, cat))| (name, secs, cat))
            .collect();
        items.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));

        items
            .into_iter()
            .map(|(name, seconds, category)| {
                let color = get_category_color(&category).to_string();
                let percentage = if total > 0.0 {
                    (seconds / total) * 100.0
                } else {
                    0.0
                };
                AppBreakdown {
                    name,
                    seconds,
                    category,
                    color,
                    percentage,
                }
            })
            .collect()
    }

    pub fn get_app_sessions(&self, date_str: &str, display_name: &str) -> Vec<SessionDetail> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = match conn.prepare(
            "SELECT id, window_title, start_time, end_time, duration_seconds
             FROM sessions
             WHERE date = ?1 AND display_name = ?2
             ORDER BY start_time DESC
             LIMIT 50",
        ) {
            Ok(s) => s,
            Err(_) => return Vec::new(),
        };

        let rows = stmt.query_map(params![date_str, display_name], |row| {
            let id: i64 = row.get(0)?;
            let title: Option<String> = row.get(1)?;
            let start_ts: f64 = row.get(2)?;
            let end_ts: Option<f64> = row.get(3)?;
            let duration: Option<f64> = row.get(4)?;

            let start_dt = DateTime::<Utc>::from_timestamp(start_ts as i64, 0)
                .map(|dt| dt.with_timezone(&Local).format("%I:%M %p").to_string())
                .unwrap_or_else(|| "--:--".to_string());

            let end_dt = match end_ts {
                Some(ts) => DateTime::<Utc>::from_timestamp(ts as i64, 0)
                    .map(|dt| dt.with_timezone(&Local).format("%I:%M %p").to_string())
                    .unwrap_or_else(|| "Active".to_string()),
                None => "Active".to_string(),
            };

            Ok(SessionDetail {
                id,
                title: title.unwrap_or_default(),
                start: start_dt,
                end: end_dt,
                duration: duration.unwrap_or(0.0),
            })
        });

        match rows {
            Ok(iter) => iter.filter_map(|r| r.ok()).collect(),
            Err(_) => Vec::new(),
        }
    }

    fn rebuild_summary_dates_tx(tx: &rusqlite::Transaction<'_>, dates: &HashSet<String>) -> Result<()> {
        for date_str in dates {
            tx.execute(
                "DELETE FROM daily_summary WHERE date = ?1",
                params![date_str],
            )?;
            tx.execute(
                "INSERT INTO daily_summary (date, display_name, total_seconds, category)
                 SELECT date, display_name, SUM(duration_seconds), category
                 FROM sessions
                 WHERE date = ?1 AND duration_seconds > 0
                 GROUP BY date, display_name",
                params![date_str],
            )?;
        }
        Ok(())
    }

    fn vacuum_best_effort(conn: &Connection) {
        let _ = conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE); VACUUM; PRAGMA wal_checkpoint(TRUNCATE);");
    }

    pub fn delete_session(&self, session_id: i64) -> Result<DeleteResult> {
        let mut conn = self.conn.lock().unwrap();
        let meta: Option<(String, f64)> = conn
            .query_row(
                "SELECT date, COALESCE(duration_seconds, 0) FROM sessions WHERE id = ?1",
                params![session_id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .ok();

        let Some((date_str, secs)) = meta else {
            return Ok(DeleteResult {
                deleted_sessions: 0,
                deleted_seconds: 0.0,
                affected_dates: 0,
                dry_run: false,
            });
        };

        let tx = conn.transaction()?;
        let deleted = tx.execute("DELETE FROM sessions WHERE id = ?1", params![session_id])?;
        let mut dates = HashSet::new();
        dates.insert(date_str);
        Self::rebuild_summary_dates_tx(&tx, &dates)?;
        tx.commit()?;
        Self::vacuum_best_effort(&conn);

        Ok(DeleteResult {
            deleted_sessions: deleted,
            deleted_seconds: secs,
            affected_dates: dates.len(),
            dry_run: false,
        })
    }

    pub fn delete_app(
        &self,
        display_name: &str,
        start_date: Option<&str>,
        end_date: Option<&str>,
    ) -> Result<DeleteResult> {
        let mut conn = self.conn.lock().unwrap();
        let mut affected_dates = HashSet::new();
        let mut deleted_seconds = 0.0;
        let mut session_count = 0usize;

        let (sess_sql, sum_sql, use_range) = match (start_date, end_date) {
            (Some(_), Some(_)) => (
                "SELECT date, COALESCE(duration_seconds, 0) FROM sessions
                 WHERE display_name = ?1 AND date >= ?2 AND date <= ?3",
                "SELECT date, COALESCE(total_seconds, 0) FROM daily_summary
                 WHERE display_name = ?1 AND date >= ?2 AND date <= ?3",
                true,
            ),
            _ => (
                "SELECT date, COALESCE(duration_seconds, 0) FROM sessions WHERE display_name = ?1",
                "SELECT date, COALESCE(total_seconds, 0) FROM daily_summary WHERE display_name = ?1",
                false,
            ),
        };

        {
            let mut stmt = conn.prepare(sess_sql)?;
            let mut collect_row = |row: &rusqlite::Row<'_>| -> Result<(String, f64)> {
                Ok((row.get(0)?, row.get(1)?))
            };
            let rows: Vec<(String, f64)> = if use_range {
                stmt.query_map(
                    params![display_name, start_date.unwrap(), end_date.unwrap()],
                    &mut collect_row,
                )?
                .filter_map(|r| r.ok())
                .collect()
            } else {
                stmt.query_map(params![display_name], &mut collect_row)?
                    .filter_map(|r| r.ok())
                    .collect()
            };
            for (d, s) in rows {
                affected_dates.insert(d);
                deleted_seconds += s;
                session_count += 1;
            }
        }

        // Also handle summary-only legacy dates that have no rows in sessions.
        let mut summary_only_dates = HashSet::new();
        {
            let mut stmt = conn.prepare(sum_sql)?;
            let mut collect_row = |row: &rusqlite::Row<'_>| -> Result<(String, f64)> {
                Ok((row.get(0)?, row.get(1)?))
            };
            let rows: Vec<(String, f64)> = if use_range {
                stmt.query_map(
                    params![display_name, start_date.unwrap(), end_date.unwrap()],
                    &mut collect_row,
                )?
                .filter_map(|r| r.ok())
                .collect()
            } else {
                stmt.query_map(params![display_name], &mut collect_row)?
                    .filter_map(|r| r.ok())
                    .collect()
            };
            for (d, s) in rows {
                if !affected_dates.contains(&d) {
                    summary_only_dates.insert(d);
                    deleted_seconds += s;
                }
            }
        }

        if session_count == 0 && summary_only_dates.is_empty() {
            return Ok(DeleteResult {
                deleted_sessions: 0,
                deleted_seconds: 0.0,
                affected_dates: 0,
                dry_run: false,
            });
        }

        let tx = conn.transaction()?;
        let deleted = if use_range {
            let s = start_date.unwrap();
            let e = end_date.unwrap();
            let n = tx.execute(
                "DELETE FROM sessions WHERE display_name = ?1 AND date >= ?2 AND date <= ?3",
                params![display_name, s, e],
            )?;
            tx.execute(
                "DELETE FROM daily_summary WHERE display_name = ?1 AND date >= ?2 AND date <= ?3",
                params![display_name, s, e],
            )?;
            n
        } else {
            let n = tx.execute(
                "DELETE FROM sessions WHERE display_name = ?1",
                params![display_name],
            )?;
            tx.execute(
                "DELETE FROM daily_summary WHERE display_name = ?1",
                params![display_name],
            )?;
            n
        };

        // Rebuild only dates that actually had session rows, preserving summary-only legacy dates.
        let mut rebuild_dates = HashSet::new();
        for d in &affected_dates {
            let remaining: i64 = tx
                .query_row(
                    "SELECT COUNT(*) FROM sessions WHERE date = ?1",
                    params![d],
                    |row| row.get(0),
                )
                .unwrap_or(0);
            if remaining > 0 {
                rebuild_dates.insert(d.clone());
            } else {
                tx.execute("DELETE FROM daily_summary WHERE date = ?1", params![d])?;
            }
        }
        Self::rebuild_summary_dates_tx(&tx, &rebuild_dates)?;
        tx.commit()?;
        Self::vacuum_best_effort(&conn);

        let all_dates_count = affected_dates.len() + summary_only_dates.len();
        Ok(DeleteResult {
            deleted_sessions: deleted,
            deleted_seconds,
            affected_dates: all_dates_count,
            dry_run: false,
        })
    }

    pub fn delete_time_range(
        &self,
        start_ts: f64,
        end_ts: f64,
        browsers_only: bool,
        dry_run: bool,
    ) -> Result<DeleteResult> {
        let mut conn = self.conn.lock().unwrap();
        let mut matched_ids = Vec::new();
        let mut affected_dates = HashSet::new();
        let mut deleted_seconds = 0.0;

        {
            let mut stmt = conn.prepare(
                "SELECT id, date, app_name, COALESCE(duration_seconds, 0)
                 FROM sessions
                 WHERE start_time <= ?2 AND COALESCE(end_time, start_time + COALESCE(duration_seconds, 0)) >= ?1",
            )?;
            let rows = stmt.query_map(params![start_ts, end_ts], |row| {
                let id: i64 = row.get(0)?;
                let date: String = row.get(1)?;
                let app: String = row.get(2)?;
                let dur: f64 = row.get(3)?;
                Ok((id, date, app, dur))
            })?;
            for (id, date, app, dur) in rows.flatten() {
                if browsers_only && !is_browser(&app) {
                    continue;
                }
                matched_ids.push(id);
                affected_dates.insert(date);
                deleted_seconds += dur;
            }
        }

        if dry_run || matched_ids.is_empty() {
            return Ok(DeleteResult {
                deleted_sessions: matched_ids.len(),
                deleted_seconds,
                affected_dates: affected_dates.len(),
                dry_run,
            });
        }

        let tx = conn.transaction()?;
        for chunk in matched_ids.chunks(400) {
            let placeholders = vec!["?"; chunk.len()].join(",");
            let sql = format!("DELETE FROM sessions WHERE id IN ({})", placeholders);
            let params_vec: Vec<&dyn rusqlite::ToSql> =
                chunk.iter().map(|id| id as &dyn rusqlite::ToSql).collect();
            tx.execute(&sql, params_vec.as_slice())?;
        }
        Self::rebuild_summary_dates_tx(&tx, &affected_dates)?;
        tx.commit()?;
        Self::vacuum_best_effort(&conn);

        Ok(DeleteResult {
            deleted_sessions: matched_ids.len(),
            deleted_seconds,
            affected_dates: affected_dates.len(),
            dry_run: false,
        })
    }

    pub fn get_weekly_data(&self, today: NaiveDate, live_today_total: f64) -> Vec<DayTotal> {
        let conn = self.conn.lock().unwrap();
        let week_ago = today - Duration::days(6);

        let today_str = today.format("%Y-%m-%d").to_string();
        let week_ago_str = week_ago.format("%Y-%m-%d").to_string();

        let mut map = HashMap::new();
        if let Ok(mut stmt) = conn.prepare(
            "SELECT date, SUM(total_seconds)
             FROM daily_summary
             WHERE date >= ?1 AND date <= ?2
             GROUP BY date",
        ) {
            if let Ok(rows) = stmt.query_map(params![week_ago_str, today_str], |row| {
                let d: String = row.get(0)?;
                let secs: Option<f64> = row.get(1)?;
                Ok((d, secs.unwrap_or(0.0)))
            }) {
                for item in rows.flatten() {
                    map.insert(item.0, item.1);
                }
            }
        }
        if live_today_total > 0.0 {
            map.insert(today_str, live_today_total);
        }

        let mut results = Vec::new();
        for i in (0..=6).rev() {
            let d = today - Duration::days(i);
            let d_str = d.format("%Y-%m-%d").to_string();
            let day_name = d.format("%a").to_string();
            let secs = *map.get(&d_str).unwrap_or(&0.0);
            results.push(DayTotal {
                date: d_str,
                day: day_name,
                seconds: secs,
            });
        }
        results
    }

    pub fn get_week_summary(
        &self,
        end_date_str: Option<&str>,
        today: NaiveDate,
        live_today_total: f64,
    ) -> WeekSummary {
        let parsed_end = end_date_str
            .and_then(|s| NaiveDate::parse_from_str(s, "%Y-%m-%d").ok())
            .unwrap_or(today)
            .min(today);
        let start_date = parsed_end - Duration::days(6);
        let prev_end = start_date - Duration::days(1);
        let prev_start = prev_end - Duration::days(6);

        let today_str = today.format("%Y-%m-%d").to_string();
        let start_str = start_date.format("%Y-%m-%d").to_string();
        let end_str = parsed_end.format("%Y-%m-%d").to_string();
        let prev_start_str = prev_start.format("%Y-%m-%d").to_string();

        let conn = self.conn.lock().unwrap();
        let mut day_map: HashMap<String, f64> = HashMap::new();
        if let Ok(mut stmt) = conn.prepare(
            "SELECT date, SUM(total_seconds)
             FROM daily_summary
             WHERE date >= ?1 AND date <= ?2
             GROUP BY date",
        ) {
            if let Ok(rows) = stmt.query_map(params![prev_start_str, end_str], |row| {
                let d: String = row.get(0)?;
                let secs: Option<f64> = row.get(1)?;
                Ok((d, secs.unwrap_or(0.0)))
            }) {
                for (d, s) in rows.flatten() {
                    day_map.insert(d, s);
                }
            }
        }
        if live_today_total > 0.0 {
            day_map.insert(today_str.clone(), live_today_total);
        }

        let mut days = Vec::with_capacity(7);
        let mut total_seconds = 0.0;
        let mut active_days = 0usize;
        for i in (0..=6).rev() {
            let d = parsed_end - Duration::days(i);
            let d_str = d.format("%Y-%m-%d").to_string();
            let secs = *day_map.get(&d_str).unwrap_or(&0.0);
            if secs > 0.0 {
                active_days += 1;
            }
            total_seconds += secs;
            days.push(DayTotal {
                date: d_str,
                day: d.format("%a").to_string(),
                seconds: secs,
            });
        }

        let mut prev_week_total_seconds = 0.0;
        for i in 0..=6 {
            let d = prev_start + Duration::days(i);
            let d_str = d.format("%Y-%m-%d").to_string();
            prev_week_total_seconds += *day_map.get(&d_str).unwrap_or(&0.0);
        }

        let mut app_map: HashMap<String, (f64, String)> = HashMap::new();
        Self::merge_apps_into(
            &mut app_map,
            &conn,
            "SELECT display_name, SUM(total_seconds), category
             FROM daily_summary
             WHERE date >= ?1 AND date <= ?2 AND date != ?3
             GROUP BY display_name",
            params![start_str, end_str, today_str],
        );

        if today >= start_date && today <= parsed_end {
            let today_apps = Self::query_day_apps_map(&conn, &today_str, true);
            Self::merge_app_entries(&mut app_map, today_apps);
        }

        let breakdown = Self::finalize_week_breakdown(app_map, 7.0, None);
        let daily_avg_seconds = total_seconds / 7.0;
        let active_daily_avg_seconds = if active_days > 0 {
            total_seconds / (active_days as f64)
        } else {
            0.0
        };

        WeekSummary {
            start_date: start_str,
            end_date: end_str,
            days,
            total_seconds,
            daily_avg_seconds,
            active_daily_avg_seconds,
            active_days,
            prev_week_total_seconds,
            prev_week_daily_avg_seconds: prev_week_total_seconds / 7.0,
            breakdown,
        }
    }

    pub fn get_week_app_daily(
        &self,
        end_date_str: Option<&str>,
        today: NaiveDate,
        display_name: &str,
    ) -> Vec<DayTotal> {
        let parsed_end = end_date_str
            .and_then(|s| NaiveDate::parse_from_str(s, "%Y-%m-%d").ok())
            .unwrap_or(today)
            .min(today);
        let start_date = parsed_end - Duration::days(6);
        let start_str = start_date.format("%Y-%m-%d").to_string();
        let end_str = parsed_end.format("%Y-%m-%d").to_string();
        let today_str = today.format("%Y-%m-%d").to_string();

        let conn = self.conn.lock().unwrap();
        let mut map: HashMap<String, f64> = HashMap::new();
        if let Ok(mut stmt) = conn.prepare(
            "SELECT date, total_seconds
             FROM daily_summary
             WHERE date >= ?1 AND date <= ?2 AND date != ?3 AND display_name = ?4",
        ) {
            if let Ok(rows) = stmt.query_map(
                params![start_str, end_str, today_str, display_name],
                |row| {
                    let d: String = row.get(0)?;
                    let s: f64 = row.get(1)?;
                    Ok((d, s))
                },
            ) {
                for (d, s) in rows.flatten() {
                    map.insert(d, s);
                }
            }
        }

        if today >= start_date && today <= parsed_end {
            let today_secs: f64 = conn
                .query_row(
                    "SELECT SUM(duration_seconds) FROM sessions
                     WHERE date = ?1 AND display_name = ?2 AND duration_seconds > 0",
                    params![today_str, display_name],
                    |row| row.get::<_, Option<f64>>(0),
                )
                .unwrap_or(None)
                .unwrap_or_else(|| {
                    conn.query_row(
                        "SELECT total_seconds FROM daily_summary WHERE date = ?1 AND display_name = ?2",
                        params![today_str, display_name],
                        |row| row.get(0),
                    )
                    .unwrap_or(0.0)
                });
            if today_secs > 0.0 {
                map.insert(today_str, today_secs);
            }
        }

        let mut days = Vec::with_capacity(7);
        for i in (0..=6).rev() {
            let d = parsed_end - Duration::days(i);
            let d_str = d.format("%Y-%m-%d").to_string();
            days.push(DayTotal {
                date: d_str.clone(),
                day: d.format("%a %b %d").to_string(),
                seconds: *map.get(&d_str).unwrap_or(&0.0),
            });
        }
        days
    }

    pub fn get_overview(&self, today: NaiveDate, live_today_total: f64) -> OverviewStats {
        let today_str = today.format("%Y-%m-%d").to_string();
        let conn = self.conn.lock().unwrap();

        let mut date_map: BTreeMap<String, f64> = BTreeMap::new();
        let mut prior_days_total_seconds = 0.0;

        if let Ok(mut stmt) = conn.prepare(
            "SELECT date, SUM(total_seconds)
             FROM daily_summary
             WHERE date != ?1 AND total_seconds > 0
             GROUP BY date
             ORDER BY date ASC",
        ) {
            if let Ok(rows) = stmt.query_map(params![today_str], |row| {
                let d: String = row.get(0)?;
                let secs: Option<f64> = row.get(1)?;
                Ok((d, secs.unwrap_or(0.0)))
            }) {
                for (d, secs) in rows.flatten() {
                    if secs > 0.0 {
                        prior_days_total_seconds += secs;
                        date_map.insert(d, secs);
                    }
                }
            }
        }

        let today_total = if live_today_total > 0.0 {
            live_today_total
        } else {
            conn.query_row(
                "SELECT SUM(total_seconds) FROM daily_summary WHERE date = ?1",
                params![today_str],
                |row| row.get::<_, Option<f64>>(0),
            )
            .unwrap_or(None)
            .unwrap_or(0.0)
        };

        if today_total > 0.0 {
            date_map.insert(today_str.clone(), today_total);
        }

        let lifetime_seconds = prior_days_total_seconds + today_total;
        let active_days = date_map.len();
        let first_date = date_map.keys().next().cloned();
        let latest_date = date_map.keys().next_back().cloned();

        let calendar_days = first_date
            .as_deref()
            .and_then(|s| NaiveDate::parse_from_str(s, "%Y-%m-%d").ok())
            .map(|first| (today - first).num_days().max(0) as usize + 1)
            .unwrap_or(0);

        let mut week_set: HashSet<(i32, u32)> = HashSet::new();
        let mut peak_day: Option<PeakDay> = None;
        for (d_str, &secs) in &date_map {
            if let Ok(d) = NaiveDate::parse_from_str(d_str, "%Y-%m-%d") {
                let iw = d.iso_week();
                week_set.insert((iw.year(), iw.week()));
            }
            if peak_day.as_ref().map_or(true, |p| secs > p.seconds) {
                peak_day = Some(PeakDay {
                    date: d_str.clone(),
                    seconds: secs,
                });
            }
        }
        let active_weeks = week_set.len();

        let daily_avg_active_seconds = if active_days > 0 {
            lifetime_seconds / (active_days as f64)
        } else {
            0.0
        };
        let daily_avg_calendar_seconds = if calendar_days > 0 {
            lifetime_seconds / (calendar_days as f64)
        } else {
            0.0
        };
        let weekly_avg_active_seconds = if active_weeks > 0 {
            lifetime_seconds / (active_weeks as f64)
        } else {
            0.0
        };

        let mut rolling_7d_total_seconds = 0.0;
        let mut rolling_7d_active_days = 0usize;
        for i in 0..=6 {
            let d_str = (today - Duration::days(i)).format("%Y-%m-%d").to_string();
            let secs = *date_map.get(&d_str).unwrap_or(&0.0);
            if secs > 0.0 {
                rolling_7d_active_days += 1;
            }
            rolling_7d_total_seconds += secs;
        }

        let mut prev_7d_total_seconds = 0.0;
        for i in 7..=13 {
            let d_str = (today - Duration::days(i)).format("%Y-%m-%d").to_string();
            prev_7d_total_seconds += *date_map.get(&d_str).unwrap_or(&0.0);
        }

        let mut recent_weeks = Vec::with_capacity(12);
        for k in (0..12).rev() {
            let w_end = today - Duration::days(7 * k);
            let w_start = w_end - Duration::days(6);
            let mut w_tot = 0.0;
            let mut w_act = 0usize;
            for i in 0..=6 {
                let d_str = (w_start + Duration::days(i)).format("%Y-%m-%d").to_string();
                let secs = *date_map.get(&d_str).unwrap_or(&0.0);
                if secs > 0.0 {
                    w_act += 1;
                }
                w_tot += secs;
            }
            recent_weeks.push(WeeklyTrendPoint {
                week_start: w_start.format("%Y-%m-%d").to_string(),
                week_end: w_end.format("%Y-%m-%d").to_string(),
                label: format!("{} {}", w_start.format("%b"), w_start.day()),
                total_seconds: w_tot,
                daily_avg_seconds: w_tot / 7.0,
                active_days: w_act,
            });
        }

        let mut lifetime_app_map: HashMap<String, (f64, String)> = HashMap::new();
        Self::merge_apps_into(
            &mut lifetime_app_map,
            &conn,
            "SELECT display_name, SUM(total_seconds), category
             FROM daily_summary
             WHERE date != ?1 AND total_seconds > 0
             GROUP BY display_name",
            params![today_str],
        );

        let today_apps = Self::query_day_apps_map(&conn, &today_str, true);
        Self::merge_app_entries(&mut lifetime_app_map, today_apps);

        let lifetime_breakdown =
            Self::finalize_week_breakdown(lifetime_app_map, active_days.max(1) as f64, Some(25));

        OverviewStats {
            lifetime_seconds,
            prior_days_total_seconds,
            first_date,
            latest_date,
            active_days,
            calendar_days,
            active_weeks,
            daily_avg_active_seconds,
            daily_avg_calendar_seconds,
            weekly_avg_active_seconds,
            rolling_7d_total_seconds,
            rolling_7d_daily_avg_seconds: rolling_7d_total_seconds / 7.0,
            rolling_7d_active_days,
            prev_7d_total_seconds,
            prev_7d_daily_avg_seconds: prev_7d_total_seconds / 7.0,
            peak_day,
            recent_weeks,
            lifetime_breakdown,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seed_summary(db: &Database, date: &str, app: &str, secs: f64, cat: &str) {
        let conn = db.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO daily_summary (date, display_name, total_seconds, category)
             VALUES (?1, ?2, ?3, ?4)",
            params![date, app, secs, cat],
        )
        .unwrap();
    }

    #[test]
    fn empty_db_averages_are_zero() {
        let db = Database::from_connection(Connection::open_in_memory().unwrap()).unwrap();
        let today = NaiveDate::from_ymd_opt(2026, 12, 8).unwrap();
        let ov = db.get_overview(today, 0.0);
        assert_eq!(ov.lifetime_seconds, 0.0);
        assert_eq!(ov.active_days, 0);
        assert_eq!(ov.daily_avg_active_seconds, 0.0);
        assert_eq!(ov.weekly_avg_active_seconds, 0.0);
        let wk = db.get_week_summary(None, today, 0.0);
        assert_eq!(wk.total_seconds, 0.0);
        assert_eq!(wk.daily_avg_seconds, 0.0);
        assert_eq!(wk.active_days, 0);
    }

    #[test]
    fn overview_and_weekly_averages_match_records() {
        let db = Database::from_connection(Connection::open_in_memory().unwrap()).unwrap();
        // Prior ISO week (2026-11-30 Mon, 2026-12-01 Tue)
        seed_summary(&db, "2026-11-30", "VS Code", 3600.0, "Development");
        seed_summary(&db, "2026-12-01", "YouTube", 7200.0, "Entertainment");
        // Current 7-day rolling window (2026-12-02 .. 2026-12-08)
        seed_summary(&db, "2026-12-02", "VS Code", 7200.0, "Development");
        seed_summary(&db, "2026-12-07", "VS Code", 1800.0, "Development");
        // Live today (2026-12-08) via sessions table
        {
            let conn = db.conn.lock().unwrap();
            conn.execute(
                "INSERT INTO sessions (date, app_name, display_name, window_title, start_time, end_time, duration_seconds, category)
                 VALUES ('2026-12-08', 'code.exe', 'VS Code', 'main.rs', 100.0, 3700.0, 3600.0, 'Development')",
                [],
            )
            .unwrap();
        }

        let today = NaiveDate::from_ymd_opt(2026, 12, 8).unwrap();
        let ov = db.get_overview(today, 3600.0);

        // Total: 3600 + 7200 + 7200 + 1800 + 3600 = 23400s
        assert!((ov.lifetime_seconds - 23400.0).abs() < 1e-6);
        assert!((ov.prior_days_total_seconds - 19800.0).abs() < 1e-6);
        assert_eq!(ov.active_days, 5);
        assert_eq!(ov.calendar_days, 9); // Nov 30 .. Dec 8
        assert_eq!(ov.active_weeks, 2); // ISO weeks: Nov30-Dec6 and Dec7-Dec13
        assert!((ov.daily_avg_active_seconds - (23400.0 / 5.0)).abs() < 1e-6);
        assert!((ov.weekly_avg_active_seconds - (23400.0 / 2.0)).abs() < 1e-6);
        // Rolling 7d (Dec 2..Dec 8): 7200 + 1800 + 3600 = 12600s
        assert!((ov.rolling_7d_total_seconds - 12600.0).abs() < 1e-6);
        assert!((ov.rolling_7d_daily_avg_seconds - (12600.0 / 7.0)).abs() < 1e-6);
        assert_eq!(ov.rolling_7d_active_days, 3);
        // Prev 7d (Nov 25..Dec 1): 3600 + 7200 = 10800s
        assert!((ov.prev_7d_total_seconds - 10800.0).abs() < 1e-6);
        assert_eq!(ov.peak_day.as_ref().unwrap().seconds, 7200.0);
        assert_eq!(ov.lifetime_breakdown[0].name, "VS Code");
        assert!((ov.lifetime_breakdown[0].seconds - 16200.0).abs() < 1e-6);

        let wk = db.get_week_summary(Some("2026-12-08"), today, 3600.0);
        assert_eq!(wk.start_date, "2026-12-02");
        assert_eq!(wk.end_date, "2026-12-08");
        assert!((wk.total_seconds - 12600.0).abs() < 1e-6);
        assert!((wk.daily_avg_seconds - 1800.0).abs() < 1e-6);
        assert!((wk.active_daily_avg_seconds - 4200.0).abs() < 1e-6);
        assert_eq!(wk.active_days, 3);
        assert_eq!(wk.breakdown.len(), 1);
        assert_eq!(wk.breakdown[0].name, "VS Code");
        assert!((wk.breakdown[0].seconds - 12600.0).abs() < 1e-6);

        let app_days = db.get_week_app_daily(Some("2026-12-08"), today, "VS Code");
        assert_eq!(app_days.len(), 7);
        assert!((app_days.iter().map(|d| d.seconds).sum::<f64>() - 12600.0).abs() < 1e-6);

        let today_bd = db.get_daily_breakdown_for_today("2026-12-08", "2026-12-08");
        assert_eq!(today_bd.len(), 1);
        assert_eq!(today_bd[0].name, "VS Code");
    }

    #[test]
    fn deletes_session_app_and_time_range_and_rebuilds_summary() {
        let db = Database::from_connection(Connection::open_in_memory().unwrap()).unwrap();
        {
            let conn = db.conn.lock().unwrap();
            conn.execute_batch(
                "INSERT INTO sessions (id, date, app_name, display_name, window_title, start_time, end_time, duration_seconds, category) VALUES
                 (1, '2026-12-24', 'chrome.exe', 'Site A', 'Site A - Google Chrome', 1000.0, 1100.0, 100.0, 'Browsing'),
                 (2, '2026-12-24', 'chrome.exe', 'Site A', 'Site A - Google Chrome', 1200.0, 1300.0, 100.0, 'Browsing'),
                 (3, '2026-12-24', 'chrome.exe', 'Site B', 'Site B - Google Chrome', 1400.0, 1550.0, 150.0, 'Browsing'),
                 (4, '2026-12-24', 'code.exe', 'VS Code', 'main.rs', 1450.0, 1650.0, 200.0, 'Development'),
                 (5, '2026-12-23', 'chrome.exe', 'Site A', 'Site A - Google Chrome', 500.0, 560.0, 60.0, 'Browsing');
                 INSERT INTO daily_summary (date, display_name, total_seconds, category) VALUES
                 ('2026-12-24', 'Site A', 200.0, 'Browsing'),
                 ('2026-12-24', 'Site B', 150.0, 'Browsing'),
                 ('2026-12-24', 'VS Code', 200.0, 'Development'),
                 ('2026-12-23', 'Site A', 60.0, 'Browsing');",
            )
            .unwrap();
        }

        // Delete a single session
        let res = db.delete_session(1).unwrap();
        assert_eq!(res.deleted_sessions, 1);
        assert!((db.get_daily_total("2026-12-24") - 450.0).abs() < 1e-6);

        // Dry-run range delete with browsers_only=true skips VS Code (id=4)
        let preview = db.delete_time_range(1350.0, 1700.0, true, true).unwrap();
        assert_eq!(preview.deleted_sessions, 1);
        assert!(preview.dry_run);
        assert!((db.get_daily_total("2026-12-24") - 450.0).abs() < 1e-6);

        // Commit range delete with browsers_only=true
        let range_res = db.delete_time_range(1350.0, 1700.0, true, false).unwrap();
        assert_eq!(range_res.deleted_sessions, 1);
        assert!((db.get_daily_total("2026-12-24") - 300.0).abs() < 1e-6);

        // Delete Site A on 2026-12-24 only (keeps 2026-12-23)
        let app_day = db
            .delete_app("Site A", Some("2026-12-24"), Some("2026-12-24"))
            .unwrap();
        assert_eq!(app_day.deleted_sessions, 1);
        assert!((db.get_daily_total("2026-12-24") - 200.0).abs() < 1e-6);
        assert!((db.get_daily_total("2026-12-23") - 60.0).abs() < 1e-6);

        // Delete Site A across lifetime (removes 2026-12-23 and clears summary row)
        let app_all = db.delete_app("Site A", None, None).unwrap();
        assert_eq!(app_all.deleted_sessions, 1);
        assert!((db.get_daily_total("2026-12-23") - 0.0).abs() < 1e-6);
    }
}
