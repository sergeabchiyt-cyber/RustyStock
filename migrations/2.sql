-- The sign-up form's questions. They set the first market on the dashboard and the welcome email.
ALTER TABLE users ADD COLUMN country TEXT NOT NULL DEFAULT 'US';
ALTER TABLE users ADD COLUMN goal TEXT NOT NULL DEFAULT 'Growth';
ALTER TABLE users ADD COLUMN risk TEXT NOT NULL DEFAULT 'Medium';
ALTER TABLE users ADD COLUMN industry TEXT NOT NULL DEFAULT 'Technology';

-- The name shown when no source has one. Empty when none was saved.
ALTER TABLE list_items ADD COLUMN company TEXT NOT NULL DEFAULT '';

-- Moving-average alerts now wait for a cross in one direction: up (1) or down (0). Their `target`
-- holds the latest average.
ALTER TABLE alerts ADD COLUMN upward INTEGER NOT NULL DEFAULT 1;
ALTER TABLE alerts ADD COLUMN expires_at INTEGER NOT NULL DEFAULT 0;
UPDATE alerts SET expires_at = created_at + 90 * 86400;
UPDATE alerts SET upward = 0 WHERE kind = 'sma' AND side = 1;

-- Coins and share classes are spelled differently from here on.
UPDATE OR IGNORE list_items SET symbol = 'BINANCE:' || replace(symbol, '-USD', 'USDT') WHERE symbol LIKE '%-USD';
UPDATE alerts SET symbol = 'BINANCE:' || replace(symbol, '-USD', 'USDT') WHERE symbol LIKE '%-USD';
UPDATE OR IGNORE list_items SET symbol = replace(symbol, '-', '.') WHERE symbol LIKE '%-_';
UPDATE alerts SET symbol = replace(symbol, '-', '.') WHERE symbol LIKE '%-_';
