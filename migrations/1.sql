CREATE TABLE users (
    id             INTEGER PRIMARY KEY,
    email          TEXT    NOT NULL UNIQUE COLLATE NOCASE,
    name           TEXT    NOT NULL,
    password_hash  TEXT,                          -- NULL for accounts that only use Google or GitHub
    email_verified INTEGER NOT NULL DEFAULT 0,
    lang           TEXT    NOT NULL DEFAULT 'en',
    digest         INTEGER NOT NULL DEFAULT 0,
    digest_token   TEXT    NOT NULL UNIQUE,       -- unsubscribe links
    created_at     INTEGER NOT NULL
) STRICT;

CREATE TABLE sessions (
    token_hash TEXT    PRIMARY KEY,               -- SHA-256; the token itself is only in the cookie
    user_id    INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    expires_at INTEGER NOT NULL
) STRICT;
CREATE INDEX sessions_user ON sessions (user_id);

CREATE TABLE oauth_accounts (
    provider TEXT    NOT NULL,
    subject  TEXT    NOT NULL,
    user_id  INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    PRIMARY KEY (provider, subject)
) STRICT;

CREATE TABLE password_resets (
    token_hash TEXT    PRIMARY KEY,
    user_id    INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    expires_at INTEGER NOT NULL
) STRICT;

CREATE TABLE lists (
    id      INTEGER PRIMARY KEY,
    user_id INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    name    TEXT    NOT NULL,                     -- empty for the starred list
    starred INTEGER NOT NULL DEFAULT 0,
    UNIQUE (user_id, name)
) STRICT;

CREATE TABLE list_items (
    list_id  INTEGER NOT NULL REFERENCES lists (id) ON DELETE CASCADE,
    symbol   TEXT    NOT NULL,
    added_at INTEGER NOT NULL,
    PRIMARY KEY (list_id, symbol)
) STRICT;

CREATE TABLE alerts (
    id              INTEGER PRIMARY KEY,
    user_id         INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    symbol          TEXT    NOT NULL,
    kind            TEXT    NOT NULL CHECK (kind IN ('above', 'below', 'sma')),
    target          REAL,                         -- for above and below
    period          INTEGER,                      -- for sma
    side            INTEGER,                      -- for sma: was the price above (1) or below (-1)
    created_at      INTEGER NOT NULL,
    triggered_at    INTEGER,
    triggered_price REAL,
    seen            INTEGER NOT NULL DEFAULT 0
) STRICT;
CREATE INDEX alerts_user ON alerts (user_id);
CREATE INDEX alerts_active ON alerts (symbol) WHERE triggered_at IS NULL;

CREATE TABLE jobs (
    name     TEXT PRIMARY KEY,
    last_run TEXT NOT NULL
) STRICT;
