//! SQLite storage. One connection behind a mutex is plenty: every query is an indexed
//! lookup that takes microseconds, and all of them run on the blocking thread pool.

use crate::{
    lists::{MAX_ACTIVE_ALERTS, MAX_LISTS, MAX_SYMBOLS},
    messages::Lang,
    sma::Side,
};
use rusqlite::{Connection, OptionalExtension, Row, params};
use std::{
    path::Path,
    sync::{Arc, Mutex},
};

const ALERT_DAYS: i64 = 90;

#[derive(Debug, thiserror::Error)]
pub enum DbError {
    #[error("database: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("database task stopped")]
    Stopped,
}

type Result<T> = std::result::Result<T, DbError>;

#[derive(Clone)]
pub struct Db(Arc<Mutex<Connection>>);

/// What the sign-up form asks besides a name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Profile {
    pub country: String,
    pub goal: String,
    pub risk: String,
    pub industry: String,
}

impl Default for Profile {
    fn default() -> Self {
        Self {
            country: "US".into(),
            goal: "Growth".into(),
            risk: "Medium".into(),
            industry: "Technology".into(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct User {
    pub id: i64,
    pub email: String,
    pub name: String,
    pub has_password: bool,
    pub lang: Lang,
    pub digest: bool,
    pub digest_token: String,
    pub created_at: i64,
    pub profile: Profile,
}

impl User {
    const COLUMNS: &'static str = "users.id, users.email, users.name, users.password_hash IS NOT NULL, users.lang, \
         users.digest, users.digest_token, users.created_at, users.country, users.goal, users.risk, users.industry";

    fn read(row: &Row) -> rusqlite::Result<Self> {
        Ok(Self {
            id: row.get(0)?,
            email: row.get(1)?,
            name: row.get(2)?,
            has_password: row.get(3)?,
            lang: Lang::parse(&row.get::<_, String>(4)?).unwrap_or_default(),
            digest: row.get(5)?,
            digest_token: row.get(6)?,
            created_at: row.get(7)?,
            profile: Profile {
                country: row.get(8)?,
                goal: row.get(9)?,
                risk: row.get(10)?,
                industry: row.get(11)?,
            },
        })
    }
}

#[derive(Debug, Clone)]
pub struct List {
    pub id: i64,
    pub name: String,
    pub starred: bool,
    /// Symbols with the company name saved with them, newest first.
    pub items: Vec<(String, String)>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Condition {
    /// The price is at the level or past it.
    Price(Side, f64),
    /// The price crosses its moving average over this many days. `f64` is the latest average.
    Average(Side, u32, f64),
}

impl Condition {
    pub fn side(self) -> Side {
        match self {
            Self::Price(side, _) | Self::Average(side, ..) => side,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Alert {
    pub id: i64,
    pub user_id: i64,
    pub symbol: String,
    pub condition: Condition,
    /// Which side of the average the price was on last time.
    pub last: Option<Side>,
    pub created_at: i64,
    pub expires_at: i64,
    pub triggered: Option<(i64, f64)>,
}

fn side_from(value: i64) -> Side {
    if value > 0 { Side::Above } else { Side::Below }
}

fn side_value(side: Side) -> i64 {
    if side == Side::Above { 1 } else { -1 }
}

impl Alert {
    const COLUMNS: &'static str = "id, user_id, symbol, kind, target, period, side, created_at, \
                                   triggered_at, triggered_price, upward, expires_at";

    fn read(row: &Row) -> rusqlite::Result<Self> {
        let target = row.get::<_, Option<f64>>(4)?.unwrap_or(0.0);
        Ok(Self {
            id: row.get(0)?,
            user_id: row.get(1)?,
            symbol: row.get(2)?,
            condition: match row.get::<_, String>(3)?.as_str() {
                "above" => Condition::Price(Side::Above, target),
                "below" => Condition::Price(Side::Below, target),
                _ => Condition::Average(
                    side_from(row.get(10)?),
                    row.get::<_, Option<u32>>(5)?.unwrap_or(50),
                    target,
                ),
            },
            last: row.get::<_, Option<i64>>(6)?.map(side_from),
            created_at: row.get(7)?,
            expires_at: row.get(11)?,
            triggered: row.get::<_, Option<i64>>(8)?.zip(row.get::<_, Option<f64>>(9)?),
        })
    }
}

/// How a Google or GitHub sign-in ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Social {
    Known(i64),
    New(i64),
    /// The address already has an account that signs in another way.
    EmailTaken,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Added {
    Yes,
    Full,
    Duplicate,
    Missing,
}

pub fn now() -> i64 {
    chrono::Utc::now().timestamp()
}

fn is_unique_violation(error: &rusqlite::Error) -> bool {
    error.sqlite_error_code() == Some(rusqlite::ErrorCode::ConstraintViolation)
}

fn collect<T>(
    connection: &Connection,
    sql: &str,
    params: impl rusqlite::Params,
    read: impl FnMut(&Row) -> rusqlite::Result<T>,
) -> rusqlite::Result<Vec<T>> {
    connection.prepare_cached(sql)?.query_map(params, read)?.collect()
}

fn insert_user(c: &Connection, new: &NewUser, verified: bool) -> rusqlite::Result<i64> {
    c.execute(
        "INSERT INTO users (email, name, password_hash, email_verified, lang, digest_token, created_at,
                            country, goal, risk, industry)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
        params![
            new.email,
            new.name,
            new.password_hash,
            verified,
            new.lang.code(),
            new.digest_token,
            now(),
            new.profile.country,
            new.profile.goal,
            new.profile.risk,
            new.profile.industry,
        ],
    )?;
    let id = c.last_insert_rowid();
    c.execute("INSERT INTO lists (user_id, name, starred) VALUES (?1, '', 1)", [id])?;
    Ok(id)
}

pub struct NewUser {
    pub email: String,
    pub name: String,
    pub password_hash: Option<String>,
    pub lang: Lang,
    pub digest_token: String,
    pub profile: Profile,
}

impl Db {
    pub fn open(path: &Path) -> Result<Self> {
        Self::prepare(Connection::open(path)?)
    }

    pub fn in_memory() -> Result<Self> {
        Self::prepare(Connection::open_in_memory()?)
    }

    fn prepare(mut connection: Connection) -> Result<Self> {
        connection.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;
             PRAGMA foreign_keys = ON;
             PRAGMA busy_timeout = 5000;",
        )?;
        let migrations = [include_str!("../migrations/1.sql"), include_str!("../migrations/2.sql")];
        let version: usize = connection.query_row("PRAGMA user_version", [], |row| row.get(0))?;
        for (i, migration) in migrations.iter().enumerate().skip(version) {
            let transaction = connection.transaction()?;
            transaction.execute_batch(migration)?;
            transaction.pragma_update(None, "user_version", i + 1)?;
            transaction.commit()?;
        }
        Ok(Self(Arc::new(Mutex::new(connection))))
    }

    async fn call<T: Send + 'static>(
        &self,
        work: impl FnOnce(&mut Connection) -> rusqlite::Result<T> + Send + 'static,
    ) -> Result<T> {
        let connection = self.0.clone();
        tokio::task::spawn_blocking(move || {
            // A panic elsewhere can't leave SQLite half-written, so a poisoned lock is fine.
            let mut connection = connection.lock().unwrap_or_else(|e| e.into_inner());
            work(&mut connection)
        })
        .await
        .map_err(|_| DbError::Stopped)?
        .map_err(DbError::from)
    }

    // ---- accounts ----

    /// `None` when the address is taken.
    pub async fn create_user(&self, new: NewUser) -> Result<Option<i64>> {
        self.call(move |c| {
            let transaction = c.transaction()?;
            match insert_user(&transaction, &new, false) {
                Ok(id) => {
                    transaction.commit()?;
                    Ok(Some(id))
                }
                Err(error) if is_unique_violation(&error) => Ok(None),
                Err(error) => Err(error),
            }
        })
        .await
    }

    /// Whose lists the desktop app shows: it has no sign-in, so whoever was here first.
    pub async fn first_user(&self) -> Result<Option<User>> {
        self.call(|c| {
            let sql = format!("SELECT {} FROM users ORDER BY id LIMIT 1", User::COLUMNS);
            c.query_row(&sql, [], User::read).optional()
        })
        .await
    }

    pub async fn password_hash(&self, email: String) -> Result<Option<(i64, Option<String>)>> {
        self.call(move |c| {
            c.query_row("SELECT id, password_hash FROM users WHERE email = ?1", [email], |row| {
                Ok((row.get(0)?, row.get(1)?))
            })
            .optional()
        })
        .await
    }

    pub async fn user(&self, id: i64) -> Result<Option<User>> {
        self.call(move |c| {
            let sql = format!("SELECT {} FROM users WHERE id = ?1", User::COLUMNS);
            c.query_row(&sql, [id], User::read).optional()
        })
        .await
    }

    pub async fn update_profile(&self, id: i64, name: String, profile: Profile) -> Result<()> {
        self.call(move |c| {
            c.execute(
                "UPDATE users SET name = ?2, country = ?3, goal = ?4, risk = ?5, industry = ?6
                 WHERE id = ?1",
                params![id, name, profile.country, profile.goal, profile.risk, profile.industry],
            )
            .map(drop)
        })
        .await
    }

    pub async fn set_lang(&self, id: i64, lang: Lang) -> Result<()> {
        self.call(move |c| {
            c.execute("UPDATE users SET lang = ?2 WHERE id = ?1", params![id, lang.code()])
                .map(drop)
        })
        .await
    }

    pub async fn set_digest(&self, id: i64, on: bool) -> Result<()> {
        self.call(move |c| {
            c.execute("UPDATE users SET digest = ?2 WHERE id = ?1", params![id, on]).map(drop)
        })
        .await
    }

    /// The ways of signing in besides a password: "google", "github".
    pub async fn providers(&self, id: i64) -> Result<Vec<String>> {
        self.call(move |c| {
            let sql = "SELECT DISTINCT provider FROM oauth_accounts WHERE user_id = ?1 ORDER BY 1";
            collect(c, sql, [id], |row| row.get(0))
        })
        .await
    }

    /// Sets a password and signs out every session except `keep`.
    pub async fn set_password(&self, id: i64, hash: String, keep: Option<String>) -> Result<()> {
        self.call(move |c| {
            let transaction = c.transaction()?;
            transaction
                .execute("UPDATE users SET password_hash = ?2 WHERE id = ?1", params![id, hash])?;
            transaction.execute(
                "DELETE FROM sessions WHERE user_id = ?1 AND token_hash IS NOT ?2",
                params![id, keep],
            )?;
            transaction.commit()
        })
        .await
    }

    pub async fn delete_user(&self, id: i64) -> Result<()> {
        self.call(move |c| c.execute("DELETE FROM users WHERE id = ?1", [id]).map(drop)).await
    }

    pub async fn stop_digest(&self, token: String) -> Result<bool> {
        self.call(move |c| {
            c.execute("UPDATE users SET digest = 0 WHERE digest_token = ?1", [token])
                .map(|changed| changed > 0)
        })
        .await
    }

    pub async fn digest_readers(&self) -> Result<Vec<User>> {
        self.call(|c| {
            let sql = format!("SELECT {} FROM users WHERE digest = 1", User::COLUMNS);
            collect(c, &sql, [], User::read)
        })
        .await
    }

    /// Finds or creates the account behind a Google or GitHub sign-in. `new.email` must have been
    /// verified by the provider. It never joins an account that signs in another way.
    pub async fn social_user(
        &self,
        provider: &'static str,
        subject: String,
        new: NewUser,
        allow_new: bool,
    ) -> Result<Option<Social>> {
        self.call(move |c| {
            let transaction = c.transaction()?;
            let known = transaction
                .query_row(
                    "SELECT user_id FROM oauth_accounts WHERE provider = ?1 AND subject = ?2",
                    [provider, &subject],
                    |row| row.get(0),
                )
                .optional()?;
            if let Some(id) = known {
                return Ok(Some(Social::Known(id)));
            }
            let taken = transaction.query_row(
                "SELECT EXISTS (SELECT 1 FROM users WHERE email = ?1)",
                [&new.email],
                |row| row.get(0),
            )?;
            if taken {
                return Ok(Some(Social::EmailTaken));
            }
            if !allow_new {
                return Ok(None);
            }
            let id = insert_user(&transaction, &new, true)?;
            transaction.execute(
                "INSERT INTO oauth_accounts (provider, subject, user_id) VALUES (?1, ?2, ?3)",
                params![provider, subject, id],
            )?;
            transaction.commit()?;
            Ok(Some(Social::New(id)))
        })
        .await
    }

    // ---- sessions and password resets ----

    pub async fn add_session(
        &self,
        token_hash: String,
        user_id: i64,
        expires_at: i64,
    ) -> Result<()> {
        self.call(move |c| {
            c.execute("DELETE FROM sessions WHERE expires_at < ?1", [now()])?;
            c.execute(
                "INSERT INTO sessions (token_hash, user_id, expires_at) VALUES (?1, ?2, ?3)",
                params![token_hash, user_id, expires_at],
            )
            .map(drop)
        })
        .await
    }

    pub async fn session_user(&self, token_hash: String) -> Result<Option<User>> {
        self.call(move |c| {
            let sql = format!(
                "SELECT {} FROM sessions JOIN users ON users.id = sessions.user_id
                 WHERE sessions.token_hash = ?1 AND sessions.expires_at > ?2",
                User::COLUMNS
            );
            c.prepare_cached(&sql)?.query_row(params![token_hash, now()], User::read).optional()
        })
        .await
    }

    pub async fn end_session(&self, token_hash: String) -> Result<()> {
        self.call(move |c| {
            c.execute("DELETE FROM sessions WHERE token_hash = ?1", [token_hash]).map(drop)
        })
        .await
    }

    pub async fn end_other_sessions(&self, user_id: i64, keep: String) -> Result<()> {
        self.call(move |c| {
            c.execute(
                "DELETE FROM sessions WHERE user_id = ?1 AND token_hash <> ?2",
                params![user_id, keep],
            )
            .map(drop)
        })
        .await
    }

    /// Stores a reset token if the address has an account. Any earlier token stops working.
    pub async fn start_reset(
        &self,
        email: String,
        token_hash: String,
        expires_at: i64,
    ) -> Result<Option<User>> {
        self.call(move |c| {
            let sql = format!("SELECT {} FROM users WHERE email = ?1", User::COLUMNS);
            let Some(user) = c.query_row(&sql, [email], User::read).optional()? else {
                return Ok(None);
            };
            c.execute(
                "DELETE FROM password_resets WHERE user_id = ?1 OR expires_at < ?2",
                params![user.id, now()],
            )?;
            c.execute(
                "INSERT INTO password_resets (token_hash, user_id, expires_at) VALUES (?1, ?2, ?3)",
                params![token_hash, user.id, expires_at],
            )?;
            Ok(Some(user))
        })
        .await
    }

    pub async fn reset_is_valid(&self, token_hash: String) -> Result<bool> {
        self.call(move |c| {
            c.query_row(
                "SELECT EXISTS (SELECT 1 FROM password_resets WHERE token_hash = ?1 AND expires_at > ?2)",
                params![token_hash, now()],
                |row| row.get(0),
            )
        })
        .await
    }

    /// Uses up a reset token: sets the password, marks the address as proven, ends all sessions.
    pub async fn finish_reset(
        &self,
        token_hash: String,
        password_hash: String,
    ) -> Result<Option<i64>> {
        self.call(move |c| {
            let transaction = c.transaction()?;
            let user: Option<i64> = transaction
                .query_row(
                    "DELETE FROM password_resets WHERE token_hash = ?1 AND expires_at > ?2 RETURNING user_id",
                    params![token_hash, now()],
                    |row| row.get(0),
                )
                .optional()?;
            if let Some(id) = user {
                transaction.execute(
                    "UPDATE users SET password_hash = ?2, email_verified = 1 WHERE id = ?1",
                    params![id, password_hash],
                )?;
                transaction.execute("DELETE FROM sessions WHERE user_id = ?1", [id])?;
            }
            transaction.commit()?;
            Ok(user)
        })
        .await
    }

    // ---- lists ----

    /// The starred list first, then the named ones, newest first.
    pub async fn lists(&self, user_id: i64) -> Result<Vec<List>> {
        self.call(move |c| {
            let mut lists = collect(
                c,
                "SELECT id, name, starred FROM lists WHERE user_id = ?1 ORDER BY starred DESC, id DESC",
                [user_id],
                |row| {
                    Ok(List {
                        id: row.get(0)?,
                        name: row.get(1)?,
                        starred: row.get(2)?,
                        items: vec![],
                    })
                },
            )?;
            for list in &mut lists {
                list.items = collect(
                    c,
                    "SELECT symbol, company FROM list_items WHERE list_id = ?1
                     ORDER BY added_at DESC, symbol",
                    [list.id],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )?;
            }
            Ok(lists)
        })
        .await
    }

    pub async fn create_list(&self, user_id: i64, name: String) -> Result<(Added, i64)> {
        self.call(move |c| {
            let transaction = c.transaction()?;
            let count: usize = transaction.query_row(
                "SELECT count(*) FROM lists WHERE user_id = ?1 AND starred = 0",
                [user_id],
                |row| row.get(0),
            )?;
            if count >= MAX_LISTS {
                return Ok((Added::Full, 0));
            }
            let added = transaction.execute(
                "INSERT INTO lists (user_id, name) VALUES (?1, ?2)",
                params![user_id, name],
            );
            match added {
                Ok(_) => {
                    let id = transaction.last_insert_rowid();
                    transaction.commit()?;
                    Ok((Added::Yes, id))
                }
                Err(error) if is_unique_violation(&error) => Ok((Added::Duplicate, 0)),
                Err(error) => Err(error),
            }
        })
        .await
    }

    pub async fn delete_list(&self, user_id: i64, list_id: i64) -> Result<bool> {
        self.call(move |c| {
            c.execute(
                "DELETE FROM lists WHERE id = ?2 AND user_id = ?1 AND starred = 0",
                params![user_id, list_id],
            )
            .map(|changed| changed > 0)
        })
        .await
    }

    /// Adds to a list the user owns. `list_id` of `None` means the starred list.
    pub async fn add_item(
        &self,
        user_id: i64,
        list_id: Option<i64>,
        symbol: String,
        company: String,
    ) -> Result<Added> {
        self.call(move |c| {
            let transaction = c.transaction()?;
            let list: Option<i64> = transaction
                .query_row(
                    "SELECT id FROM lists WHERE user_id = ?1 AND (id = ?2 OR (?2 IS NULL AND starred = 1))",
                    params![user_id, list_id],
                    |row| row.get(0),
                )
                .optional()?;
            let Some(list) = list else {
                return Ok(Added::Missing);
            };
            let count: usize = transaction.query_row(
                "SELECT count(*) FROM list_items WHERE list_id = ?1 AND symbol <> ?2",
                params![list, symbol],
                |row| row.get(0),
            )?;
            if count >= MAX_SYMBOLS {
                return Ok(Added::Full);
            }
            transaction.execute(
                "INSERT INTO list_items (list_id, symbol, company, added_at) VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT (list_id, symbol) DO UPDATE SET company = ?3",
                params![list, symbol, company, now()],
            )?;
            transaction.commit()?;
            Ok(Added::Yes)
        })
        .await
    }

    pub async fn remove_item(
        &self,
        user_id: i64,
        list_id: Option<i64>,
        symbol: String,
    ) -> Result<bool> {
        self.call(move |c| {
            let list: Option<i64> = c
                .query_row(
                    "SELECT id FROM lists WHERE user_id = ?1 AND (id = ?2 OR (?2 IS NULL AND starred = 1))",
                    params![user_id, list_id],
                    |row| row.get(0),
                )
                .optional()?;
            let Some(list) = list else {
                return Ok(false);
            };
            c.execute(
                "DELETE FROM list_items WHERE list_id = ?1 AND symbol = ?2",
                params![list, symbol],
            )?;
            Ok(true)
        })
        .await
    }

    // ---- alerts ----

    pub async fn alerts(&self, user_id: i64) -> Result<Vec<Alert>> {
        self.call(move |c| {
            let sql = format!(
                "SELECT {} FROM alerts WHERE user_id = ?1
                 ORDER BY created_at DESC, id DESC",
                Alert::COLUMNS
            );
            collect(c, &sql, [user_id], Alert::read)
        })
        .await
    }

    /// Every alert still waiting. Ones past their last day are left alone.
    pub async fn active_alerts(&self) -> Result<Vec<Alert>> {
        self.call(|c| {
            let sql = format!(
                "SELECT {} FROM alerts WHERE triggered_at IS NULL AND expires_at > ?1",
                Alert::COLUMNS
            );
            collect(c, &sql, [now()], Alert::read)
        })
        .await
    }

    pub async fn add_alert(
        &self,
        user_id: i64,
        symbol: String,
        condition: Condition,
        last: Option<Side>,
    ) -> Result<Added> {
        self.call(move |c| {
            let transaction = c.transaction()?;
            let now = now();
            let count: usize = transaction.query_row(
                "SELECT count(*) FROM alerts
                 WHERE user_id = ?1 AND triggered_at IS NULL AND expires_at > ?2",
                [user_id, now],
                |row| row.get(0),
            )?;
            if count >= MAX_ACTIVE_ALERTS {
                return Ok(Added::Full);
            }
            let (kind, target, period) = match condition {
                Condition::Price(Side::Above, target) => ("above", target, None),
                Condition::Price(Side::Below, target) => ("below", target, None),
                Condition::Average(_, period, average) => ("sma", average, Some(period)),
            };
            transaction.execute(
                "INSERT INTO alerts (user_id, symbol, kind, target, period, side, created_at,
                                     upward, expires_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                params![
                    user_id,
                    symbol,
                    kind,
                    target,
                    period,
                    last.map(side_value),
                    now,
                    condition.side() == Side::Above,
                    now + ALERT_DAYS * 86_400,
                ],
            )?;
            transaction.commit()?;
            Ok(Added::Yes)
        })
        .await
    }

    pub async fn delete_alert(&self, user_id: i64, id: i64) -> Result<bool> {
        self.call(move |c| {
            c.execute("DELETE FROM alerts WHERE id = ?2 AND user_id = ?1", [user_id, id])
                .map(|changed| changed > 0)
        })
        .await
    }

    /// Remembers which side of its average the price is on, and the average.
    pub async fn follow_average(&self, id: i64, last: Option<Side>, average: f64) -> Result<()> {
        self.call(move |c| {
            c.execute(
                "UPDATE alerts SET side = coalesce(?2, side), target = ?3
                 WHERE id = ?1 AND triggered_at IS NULL",
                params![id, last.map(side_value), average],
            )
            .map(drop)
        })
        .await
    }

    /// Marks an alert as triggered. False if it already was, or is gone: two overlapping checks
    /// can hold the same alert, and only one of them may email it.
    pub async fn trigger_alert(&self, id: i64, price: f64, average: Option<f64>) -> Result<bool> {
        self.call(move |c| {
            c.execute(
                "UPDATE alerts SET triggered_at = ?2, triggered_price = ?3, target = coalesce(?4, target)
                 WHERE id = ?1 AND triggered_at IS NULL",
                params![id, now(), price, average],
            )
            .map(|changed| changed > 0)
        })
        .await
    }

    /// Puts an alert back when its email couldn't be sent.
    pub async fn release_alert(&self, id: i64) -> Result<()> {
        self.call(move |c| {
            c.execute(
                "UPDATE alerts SET triggered_at = NULL, triggered_price = NULL WHERE id = ?1",
                [id],
            )
            .map(drop)
        })
        .await
    }

    // ---- jobs ----

    /// Claims a run of a scheduled job. True only for the first caller with this `run`.
    pub async fn claim_job(&self, name: &'static str, run: String) -> Result<bool> {
        self.call(move |c| {
            c.execute(
                "INSERT INTO jobs (name, last_run) VALUES (?1, ?2)
                 ON CONFLICT (name) DO UPDATE SET last_run = ?2 WHERE last_run <> ?2",
                params![name, run],
            )
            .map(|changed| changed > 0)
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn person(email: &str, password: Option<&str>) -> NewUser {
        NewUser {
            email: email.into(),
            name: "Test".into(),
            password_hash: password.map(Into::into),
            lang: Lang::En,
            digest_token: email.into(),
            profile: Profile::default(),
        }
    }

    async fn with_user() -> (Db, i64) {
        let db = Db::in_memory().unwrap();
        let id = db.create_user(person("a@b.c", Some("x"))).await.unwrap().unwrap();
        (db, id)
    }

    #[test]
    fn an_older_database_is_brought_up_to_date() {
        let old = Connection::open_in_memory().unwrap();
        old.execute_batch(include_str!("../migrations/1.sql")).unwrap();
        old.execute_batch(
            "PRAGMA user_version = 1;
             INSERT INTO users (id, email, name, digest_token, created_at) VALUES (1, 'a@b.c', 'A', 't', 0);
             INSERT INTO lists (id, user_id, name, starred) VALUES (1, 1, '', 1);
             INSERT INTO list_items VALUES (1, 'BTC-USD', 0), (1, 'BRK-B', 0), (1, 'SAP.DE', 0);
             INSERT INTO alerts (user_id, symbol, kind, period, side, created_at)
             VALUES (1, 'AAPL', 'sma', 50, 1, 100);",
        )
        .unwrap();
        let db = Db::prepare(old).unwrap();
        let connection = db.0.lock().unwrap();
        let symbols: Vec<String> =
            collect(&connection, "SELECT symbol FROM list_items ORDER BY 1", [], |r| r.get(0))
                .unwrap();
        assert_eq!(symbols, ["BINANCE:BTCUSDT", "BRK.B", "SAP.DE"]);
        let sql = format!("SELECT {} FROM alerts", Alert::COLUMNS);
        let alert = connection.query_row(&sql, [], Alert::read).unwrap();
        assert_eq!(alert.condition, Condition::Average(Side::Below, 50, 0.0));
        assert_eq!((alert.last, alert.expires_at), (Some(Side::Above), 100 + 90 * 86_400));
    }

    #[tokio::test]
    async fn emails_are_unique_whatever_the_case() {
        let (db, _) = with_user().await;
        assert_eq!(db.create_user(person("A@B.C", None)).await.unwrap(), None);
    }

    #[tokio::test]
    async fn lists_have_limits_and_owners() {
        let (db, id) = with_user().await;
        let other = db.create_user(person("d@e.f", None)).await.unwrap().unwrap();
        let add = |user, list, symbol: String| db.add_item(user, list, symbol, "Name".into());
        for i in 0..MAX_SYMBOLS {
            assert_eq!(add(id, None, format!("S{i}")).await.unwrap(), Added::Yes);
        }
        assert_eq!(add(id, None, "EXTRA".into()).await.unwrap(), Added::Full);
        // Adding again only renames it, also when the list is full.
        assert_eq!(add(id, None, "S1".into()).await.unwrap(), Added::Yes);
        assert_eq!(db.lists(id).await.unwrap()[0].items.len(), MAX_SYMBOLS);

        let (_, list) = db.create_list(id, "Chips".into()).await.unwrap();
        assert_eq!(db.create_list(id, "Chips".into()).await.unwrap().0, Added::Duplicate);
        assert_eq!(add(other, Some(list), "NVDA".into()).await.unwrap(), Added::Missing);
        assert!(!db.remove_item(other, Some(list), "NVDA".into()).await.unwrap());
        assert!(!db.delete_list(other, list).await.unwrap());
        for i in 1..MAX_LISTS {
            assert_eq!(db.create_list(id, format!("L{i}")).await.unwrap().0, Added::Yes);
        }
        assert_eq!(db.create_list(id, "One more".into()).await.unwrap().0, Added::Full);
        assert!(db.delete_list(id, list).await.unwrap());
        let starred = db.lists(id).await.unwrap()[0].id;
        assert!(!db.delete_list(id, starred).await.unwrap());
    }

    #[tokio::test]
    async fn an_alert_fires_once_unless_it_is_released() {
        let (db, id) = with_user().await;
        let above = Condition::Price(Side::Above, 10.0);
        db.add_alert(id, "AAPL".into(), above, None).await.unwrap();
        let alert = db.active_alerts().await.unwrap().remove(0);
        assert_eq!(alert.condition, above);
        assert!(db.trigger_alert(alert.id, 11.0, None).await.unwrap());
        assert!(!db.trigger_alert(alert.id, 12.0, None).await.unwrap());
        assert!(db.active_alerts().await.unwrap().is_empty());
        assert_eq!(db.alerts(id).await.unwrap()[0].triggered.unwrap().1, 11.0);
        db.release_alert(alert.id).await.unwrap();
        assert!(db.trigger_alert(alert.id, 12.0, None).await.unwrap());
    }

    #[tokio::test]
    async fn an_average_alert_keeps_its_side_and_average() {
        let (db, id) = with_user().await;
        let down = Condition::Average(Side::Below, 50, 100.0);
        db.add_alert(id, "AAPL".into(), down, Some(Side::Above)).await.unwrap();
        let alert = db.active_alerts().await.unwrap().remove(0);
        assert_eq!((alert.condition, alert.last), (down, Some(Side::Above)));
        db.follow_average(alert.id, None, 101.0).await.unwrap();
        let alert = db.active_alerts().await.unwrap().remove(0);
        assert_eq!(alert.last, Some(Side::Above));
        assert_eq!(alert.condition, Condition::Average(Side::Below, 50, 101.0));
    }

    #[tokio::test]
    async fn active_alerts_are_limited() {
        let (db, id) = with_user().await;
        let add = || db.add_alert(id, "AAPL".into(), Condition::Price(Side::Above, 1.0), None);
        for _ in 0..MAX_ACTIVE_ALERTS {
            assert_eq!(add().await.unwrap(), Added::Yes);
        }
        assert_eq!(add().await.unwrap(), Added::Full);
    }

    #[tokio::test]
    async fn a_social_sign_in_never_joins_another_account() {
        let (db, id) = with_user().await;
        let try_with =
            |email, allow| db.social_user("github", "42".into(), person(email, None), allow);
        assert_eq!(try_with("a@b.c", true).await.unwrap(), Some(Social::EmailTaken));
        assert_eq!(try_with("new@b.c", false).await.unwrap(), None);
        let Some(Social::New(new)) = try_with("new@b.c", true).await.unwrap() else { panic!() };
        assert_ne!(new, id);
        // Known from now on, even if the address at the provider changes.
        assert_eq!(try_with("a@b.c", false).await.unwrap(), Some(Social::Known(new)));
        assert_eq!(db.providers(new).await.unwrap(), ["github"]);
    }

    #[tokio::test]
    async fn reset_tokens_work_once_and_expire() {
        let (db, id) = with_user().await;
        db.add_session("s".into(), id, now() + 100).await.unwrap();
        db.start_reset("a@b.c".into(), "old".into(), now() - 1).await.unwrap();
        assert_eq!(db.finish_reset("old".into(), "h".into()).await.unwrap(), None);
        db.start_reset("a@b.c".into(), "t".into(), now() + 100).await.unwrap();
        assert_eq!(db.finish_reset("t".into(), "h".into()).await.unwrap(), Some(id));
        assert_eq!(db.finish_reset("t".into(), "h".into()).await.unwrap(), None);
        assert!(db.session_user("s".into()).await.unwrap().is_none());
    }

    #[tokio::test]
    async fn deleting_a_user_removes_everything() {
        let (db, id) = with_user().await;
        db.add_item(id, None, "AAPL".into(), String::new()).await.unwrap();
        let average = Condition::Average(Side::Above, 50, 1.0);
        db.add_alert(id, "AAPL".into(), average, None).await.unwrap();
        db.delete_user(id).await.unwrap();
        assert!(db.lists(id).await.unwrap().is_empty());
        assert!(db.active_alerts().await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn jobs_run_once_per_period() {
        let (db, _) = with_user().await;
        assert!(db.claim_job("digest", "2026-W52".into()).await.unwrap());
        assert!(!db.claim_job("digest", "2026-W52".into()).await.unwrap());
        assert!(db.claim_job("digest", "2026-W53".into()).await.unwrap());
    }
}
