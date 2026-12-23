# RustyStock

A stock market dashboard you run yourself. One program, one database file, no accounts with data providers.

![The United States market page: four indexes with sparklines above a heatmap of large companies](docs/markets.png)

RustyStock covers the same ground as [OpenStock](https://github.com/Open-Dev-Society/OpenStock), written from scratch in Rust. It shares no code, text or artwork with OpenStock, and isn't affiliated with it.

## What it does

- **Nine markets:** the United States, India, Germany, Canada, Australia, Saudi Arabia, Poland, crypto and currencies. Each has its main indexes, a heatmap, the biggest moves, a sortable table and news.
- **Charts:** candles or a line, from one day to the full history. Twelve indicators, from moving averages and Bollinger bands to VWAP, RSI, MACD, Stochastic and ATR. Trend lines, price levels, rectangles and Fibonacci stay where you drew them.
- **Company pages:** revenue and profit by year and quarter, margins, valuation, dividends, analyst targets, a technical summary, news and SEC filings.
- **Watchlists:** 50 starred symbols, plus ten named lists of 50.
- **Alerts:** a price, or the 20, 50, 100 or 200-day average being crossed. They show in the app, and by email if you set up SMTP.
- **A weekly email,** for those who ask for it, with an optional summary written by a language model you choose.
- **English, Polish and Arabic,** in light and dark, from phones to wide screens. Arabic is laid out right to left.
- **Search** anything Yahoo Finance lists. Press <kbd>/</kbd> or <kbd>Ctrl</kbd> <kbd>K</kbd>.

![A stock page: the price, and a one-year candle chart with moving averages](docs/stock.png)

## Run it

You need [Rust](https://rustup.rs) 1.85 or newer and a C compiler, which SQLite is built with.

```sh
cargo run --release
```

Then open <http://localhost:3000>. The database is created on the first start.

With Docker:

```sh
docker compose up --build
```

### On a server

1. Build with `cargo build --release` and copy `target/release/rustystock` over. Pages, fonts and scripts are inside it.
2. Put a reverse proxy with HTTPS in front, such as Caddy or nginx, and set `BASE_URL` to your public address and `TRUST_PROXY=true`.
3. Create your account, then set `ALLOW_SIGNUPS=false` if it's only for you. `REQUIRE_LOGIN=true` hides every page from visitors.
4. Back up the database file. It holds all accounts, lists and alerts.

`rustystock check` tests your settings, market data and email, and tells you what's wrong.

## Settings

Everything is optional. Set environment variables, or copy [`.env.example`](.env.example) to `.env`; it explains each one.

| To get | Set |
| --- | --- |
| Alerts and password resets by email | `SMTP_HOST`, `SMTP_USER`, `SMTP_PASSWORD`, `MAIL_FROM` |
| Real-time US prices | `FINNHUB_API_KEYS` |
| SEC filings on US stocks | `SEC_CONTACT_EMAIL` |
| Google or GitHub sign-in | `GOOGLE_CLIENT_ID` and `GOOGLE_CLIENT_SECRET`, or the `GITHUB_` pair |
| A link to your own version's source on every page | `SOURCE_URL` |
| A written summary in the weekly email | `AI_BASE_URL`, `AI_API_KEY`, `AI_MODEL` |

Without SMTP, password reset links are written to the server's log.

## Where the prices come from

Prices, charts, company figures and news come from Yahoo Finance. Its endpoints need no key, but they aren't an official API: they can change or refuse requests without notice, and Yahoo's terms are written with personal use in mind. Check them before you put this in front of the public.

Prices can be delayed by 15 minutes or more, depending on the exchange. Stock pages say how late. When Yahoo stops answering, RustyStock keeps showing the last prices it has.

Nothing here is financial advice.

## API

The pages use a small JSON API that you can use too. It's described at `/api` on your server.

```sh
curl 'localhost:3000/api/quotes?symbols=AAPL,BTC-USD'
curl 'localhost:3000/api/candles/SAP.DE?range=6m&indicators=sma50,rsi'
```

## Working on it

```sh
cargo test                              # everything, against stand-ins for Yahoo, GitHub and SMTP
cargo test --test live -- --ignored     # checks every listed symbol against the real Yahoo
cargo clippy --all-targets
cargo fmt
```

| Where | What |
| --- | --- |
| `src/market/` | Yahoo, Finnhub and SEC clients, and the list of markets |
| `src/web/` | Pages, forms and the JSON API |
| `src/ta.rs` | Indicators |
| `src/jobs.rs` | Alerts and the weekly email |
| `src/i18n.rs` | Every piece of text, in every language |
| `assets/` | Styles and scripts, with no build step |

To add a language, add a variant to `Lang` and a column to the table in `src/i18n.rs`. A missing translation doesn't compile.

To add a market, add an entry to `src/market/universe.rs`, then run the live test.

Pages work without JavaScript, apart from the chart. Please keep it that way.

## License

Copyright © 2026 RustyStock contributors.

RustyStock is free software under the [GNU Affero General Public License, version 3](LICENSE). You can use, change and share it, including commercially. If you share it, or let people use a changed version over a network, you have to offer them the source of that version under the same license. It comes without any warranty.

Set `SOURCE_URL` to where your version lives, and every page links to it.

The fonts in `assets/fonts` are Archivo and Readex Pro, under the SIL Open Font License. The company list in `data/` comes from the SEC and is in the public domain.
