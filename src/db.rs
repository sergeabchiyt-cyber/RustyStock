//! SQLite storage. One connection behind a mutex is plenty: every query is an indexed
//! lookup that takes microseconds, and all of them run on the blocking thread pool.

use crate::i18n::Lang;
use rusqlite::{Connection, OptionalExtension, Row, params};
use std::{
    path::Path,
    sync::{Arc, Mutex},
};

pub const MAX_ITEMS: i64 = 50;
pub const MAX_LISTS: i64 = 10;
pub const MAX_ALERTS: i64 = 50;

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

#[derive(Debug, Clone)]
pub struct User {
    pub id: i64,
    pub email: String,
    pub name: String,
    pub has_password: bool,
    pub lang: Lang,
    pub digest: bool,
    pub digest_token: String,
}

impl User {
    const COLUMNS: &'static str = "users.id, users.email, users.name, users.password_hash IS NOT NULL, users.lang, \
         users.digest, users.digest_token";

    fn read(row: &Row) -> rusqlite::Result<Self> {
        Ok(Self {
            id: row.get(0)?,
            email: row.get(1)?,
            name: row.get(2)?,
            has_password: row.get(3)?,
            lang: Lang::parse(&row.get::<_, String>(4)?).unwrap_or_default(),
            digest: row.get(5)?,
            digest_token: row.get(6)?,
        })
    }
}

#[derive(Debug, Clone)]
pub struct List {
    pub id: i64,
    pub name: String,
    pub starred: bool,
    pub symbols: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Condition {
    Above(f64),
    Below(f64),
    /// Crosses its moving average over this many days, in either direction.
    Average(u32),
}

#[derive(Debug, Clone)]
pub struct Alert {
    pub id: i64,
    pub user_id: i64,
    pub symbol: String,
    pub condition: Condition,
    pub side: Option<i8>,
    pub created_at: i64,
    pub triggered: Option<(i64, f64)>,
}

impl Alert {
    const COLUMNS: &'static str = "id, user_id, symbol, kind, target, period, side, created_at, \
                                   triggered_at, triggered_price";

    fn read(row: &Row) -> rusqlite::Result<Self> {
        let target = row.get::<_, Option<f64>>(4)?.unwrap_or(0.0);
        Ok(Self {
            id: row.get(0)?,
            user_id: row.get(1)?,
            symbol: row.get(2)?,
            condition: match row.get::<_, String>(3)?.as_str() {
                "above" => Condition::Above(target),
                "below" => Condition::Below(target),
                _ => Condition::Average(row.get::<_, Option<u32>>(5)?.unwrap_or(50)),
            },
            side: row.get(6)?,
            created_at: row.get(7)?,
            triggered: row.get::<_, Option<i64>>(8)?.zip(row.get::<_, Option<f64>>(9)?),
        })
    }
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
        "INSERT INTO users (email, name, password_hash, email_verified, lang, digest_token, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            new.email,
            new.name,
            new.password_hash,
            verified,
            new.lang.code(),
            new.digest_token,
            now()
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
        let migrations = [include_str!("schema.sql")];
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

    pub async fn update_profile(
        &self,
        id: i64,
        name: String,
        lang: Lang,
        digest: bool,
    ) -> Result<()> {
        self.call(move |c| {
            c.execute(
                "UPDATE users SET name = ?2, lang = ?3, digest = ?4 WHERE id = ?1",
                params![id, name, lang.code(), digest],
            )
            .map(drop)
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

    /// Finds or creates the account behind a Google or GitHub sign-in.
    ///
    /// `new.email` must have been verified by the provider. If someone registered that address
    /// with a password but never proved they own it, the password and its sessions are dropped,
    /// so an account can't be planted in advance of its real owner arriving.
    pub async fn oauth_user(
        &self,
        provider: &'static str,
        subject: String,
        new: NewUser,
    ) -> Result<(i64, bool)> {
        self.call(move |c| {
            let transaction = c.transaction()?;
            let linked = transaction
                .query_row(
                    "SELECT user_id FROM oauth_accounts WHERE provider = ?1 AND subject = ?2",
                    [provider, &subject],
                    |row| row.get(0),
                )
                .optional()?;
            if let Some(id) = linked {
                return Ok((id, false));
            }
            let existing: Option<(i64, bool)> = transaction
                .query_row(
                    "SELECT id, email_verified FROM users WHERE email = ?1",
                    [&new.email],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )
                .optional()?;
            let id = match existing {
                None => insert_user(&transaction, &new, true)?,
                Some((id, verified)) => {
                    if !verified {
                        transaction.execute(
                            "UPDATE users SET password_hash = NULL, email_verified = 1 WHERE id = ?1",
                            [id],
                        )?;
                        transaction.execute("DELETE FROM sessions WHERE user_id = ?1", [id])?;
                    }
                    id
                }
            };
            transaction.execute(
                "INSERT INTO oauth_accounts (provider, subject, user_id) VALUES (?1, ?2, ?3)",
                params![provider, subject, id],
            )?;
            transaction.commit()?;
            Ok((id, existing.is_none()))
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

    /// The signed-in user and how many triggered alerts they haven't looked at.
    pub async fn session_user(&self, token_hash: String) -> Result<Option<(User, u32)>> {
        self.call(move |c| {
            let sql = format!(
                "SELECT {}, (SELECT count(*) FROM alerts
                             WHERE user_id = users.id AND triggered_at IS NOT NULL AND seen = 0)
                 FROM sessions JOIN users ON users.id = sessions.user_id
                 WHERE sessions.token_hash = ?1 AND sessions.expires_at > ?2",
                User::COLUMNS
            );
            c.prepare_cached(&sql)?
                .query_row(params![token_hash, now()], |row| Ok((User::read(row)?, row.get(7)?)))
                .optional()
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

    /// The starred list first, then named lists by name.
    pub async fn lists(&self, user_id: i64) -> Result<Vec<List>> {
        self.call(move |c| {
            let mut lists = collect(
                c,
                "SELECT id, name, starred FROM lists WHERE user_id = ?1
                 ORDER BY starred DESC, name COLLATE NOCASE",
                [user_id],
                |row| {
                    Ok(List {
                        id: row.get(0)?,
                        name: row.get(1)?,
                        starred: row.get(2)?,
                        symbols: vec![],
                    })
                },
            )?;
            for list in &mut lists {
                list.symbols = collect(
                    c,
                    "SELECT symbol FROM list_items WHERE list_id = ?1 ORDER BY added_at DESC, symbol",
                    [list.id],
                    |row| row.get(0),
                )?;
            }
            Ok(lists)
        })
        .await
    }

    pub async fn create_list(&self, user_id: i64, name: String) -> Result<(Added, i64)> {
        self.call(move |c| {
            let transaction = c.transaction()?;
            let count: i64 = transaction.query_row(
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

    pub async fn rename_list(&self, user_id: i64, list_id: i64, name: String) -> Result<Added> {
        self.call(move |c| {
            let changed = c.execute(
                "UPDATE lists SET name = ?3 WHERE id = ?2 AND user_id = ?1 AND starred = 0",
                params![user_id, list_id, name],
            );
            match changed {
                Ok(0) => Ok(Added::Missing),
                Ok(_) => Ok(Added::Yes),
                Err(error) if is_unique_violation(&error) => Ok(Added::Duplicate),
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
            let count: i64 = transaction.query_row(
                "SELECT count(*) FROM list_items WHERE list_id = ?1 AND symbol <> ?2",
                params![list, symbol],
                |row| row.get(0),
            )?;
            if count >= MAX_ITEMS {
                return Ok(Added::Full);
            }
            let added = transaction.execute(
                "INSERT OR IGNORE INTO list_items (list_id, symbol, added_at) VALUES (?1, ?2, ?3)",
                params![list, symbol, now()],
            )?;
            transaction.commit()?;
            Ok(if added > 0 { Added::Yes } else { Added::Duplicate })
        })
        .await
    }

    pub async fn remove_item(
        &self,
        user_id: i64,
        list_id: Option<i64>,
        symbol: String,
    ) -> Result<()> {
        self.call(move |c| {
            c.execute(
                "DELETE FROM list_items WHERE symbol = ?3 AND list_id IN
                 (SELECT id FROM lists WHERE user_id = ?1 AND (id = ?2 OR (?2 IS NULL AND starred = 1)))",
                params![user_id, list_id, symbol],
            )
            .map(drop)
        })
        .await
    }

    // ---- alerts ----

    pub async fn alerts(&self, user_id: i64) -> Result<Vec<Alert>> {
        self.call(move |c| {
            let sql = format!(
                "SELECT {} FROM alerts WHERE user_id = ?1
                 ORDER BY triggered_at DESC, created_at DESC, id DESC",
                Alert::COLUMNS
            );
            collect(c, &sql, [user_id], Alert::read)
        })
        .await
    }

    pub async fn active_alerts(&self) -> Result<Vec<Alert>> {
        self.call(|c| {
            let sql = format!("SELECT {} FROM alerts WHERE triggered_at IS NULL", Alert::COLUMNS);
            collect(c, &sql, [], Alert::read)
        })
        .await
    }

    pub async fn add_alert(
        &self,
        user_id: i64,
        symbol: String,
        condition: Condition,
        side: Option<i8>,
    ) -> Result<Added> {
        self.call(move |c| {
            let transaction = c.transaction()?;
            let count: i64 = transaction.query_row(
                "SELECT count(*) FROM alerts WHERE user_id = ?1 AND triggered_at IS NULL",
                [user_id],
                |row| row.get(0),
            )?;
            if count >= MAX_ALERTS {
                return Ok(Added::Full);
            }
            let (kind, target, period) = match condition {
                Condition::Above(target) => ("above", Some(target), None),
                Condition::Below(target) => ("below", Some(target), None),
                Condition::Average(period) => ("sma", None, Some(period)),
            };
            transaction.execute(
                "INSERT INTO alerts (user_id, symbol, kind, target, period, side, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![user_id, symbol, kind, target, period, side, now()],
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

    pub async fn set_alert_side(&self, id: i64, side: i8) -> Result<()> {
        self.call(move |c| {
            c.execute("UPDATE alerts SET side = ?2 WHERE id = ?1", params![id, side]).map(drop)
        })
        .await
    }

    /// Marks an alert as triggered. False if it already was, or is gone.
    pub async fn trigger_alert(&self, id: i64, price: f64) -> Result<bool> {
        self.call(move |c| {
            c.execute(
                "UPDATE alerts SET triggered_at = ?2, triggered_price = ?3
                 WHERE id = ?1 AND triggered_at IS NULL",
                params![id, now(), price],
            )
            .map(|changed| changed > 0)
        })
        .await
    }

    pub async fn mark_alerts_seen(&self, user_id: i64) -> Result<()> {
        self.call(move |c| {
            c.execute(
                "UPDATE alerts SET seen = 1 WHERE user_id = ?1 AND triggered_at IS NOT NULL",
                [user_id],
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
        }
    }

    async fn with_user() -> (Db, i64) {
        let db = Db::in_memory().unwrap();
        let id = db.create_user(person("a@b.c", Some("x"))).await.unwrap().unwrap();
        (db, id)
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
        for i in 0..MAX_ITEMS {
            assert_eq!(db.add_item(id, None, format!("S{i}")).await.unwrap(), Added::Yes);
        }
        assert_eq!(db.add_item(id, None, "EXTRA".into()).await.unwrap(), Added::Full);
        assert_eq!(db.add_item(id, None, "S1".into()).await.unwrap(), Added::Duplicate);

        let (_, list) = db.create_list(id, "Chips".into()).await.unwrap();
        assert_eq!(db.create_list(id, "Chips".into()).await.unwrap().0, Added::Duplicate);
        assert_eq!(db.add_item(other, Some(list), "X".into()).await.unwrap(), Added::Missing);
        assert!(!db.delete_list(other, list).await.unwrap());
        for i in 1..MAX_LISTS {
            assert_eq!(db.create_list(id, format!("L{i}")).await.unwrap().0, Added::Yes);
        }
        assert_eq!(db.create_list(id, "one too many".into()).await.unwrap().0, Added::Full);

        let starred = db.lists(id).await.unwrap().remove(0);
        assert!(starred.starred && !db.delete_list(id, starred.id).await.unwrap());
    }

    #[tokio::test]
    async fn an_alert_triggers_once() {
        let (db, id) = with_user().await;
        db.add_alert(id, "AAPL".into(), Condition::Above(10.0), None).await.unwrap();
        let alert = db.active_alerts().await.unwrap().remove(0);
        assert_eq!(alert.condition, Condition::Above(10.0));
        assert!(db.trigger_alert(alert.id, 11.0).await.unwrap());
        assert!(!db.trigger_alert(alert.id, 12.0).await.unwrap());
        assert!(db.active_alerts().await.unwrap().is_empty());
        assert_eq!(db.alerts(id).await.unwrap()[0].triggered.unwrap().1, 11.0);
    }

    #[tokio::test]
    async fn oauth_drops_a_password_nobody_verified() {
        let (db, id) = with_user().await;
        db.add_session("planted".into(), id, now() + 100).await.unwrap();
        let (same, created) =
            db.oauth_user("github", "42".into(), person("a@b.c", None)).await.unwrap();
        assert_eq!((same, created), (id, false));
        assert!(!db.user(id).await.unwrap().unwrap().has_password);
        assert!(db.session_user("planted".into()).await.unwrap().is_none());
    }

    #[tokio::test]
    async fn oauth_keeps_a_verified_password() {
        let (db, id) = with_user().await;
        db.start_reset("a@b.c".into(), "t".into(), now() + 100).await.unwrap();
        assert_eq!(db.finish_reset("t".into(), "new".into()).await.unwrap(), Some(id));
        db.oauth_user("google", "7".into(), person("a@b.c", None)).await.unwrap();
        assert!(db.user(id).await.unwrap().unwrap().has_password);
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
        db.add_item(id, None, "AAPL".into()).await.unwrap();
        db.add_alert(id, "AAPL".into(), Condition::Average(50), Some(1)).await.unwrap();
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
