# RustyStock

A Rust port of [OpenStock](https://github.com/Open-Dev-Society/OpenStock): TradingView charts, watchlists, price alerts and nine markets, on your own server. One program and one database file.

![The dashboard: index prices, leading companies and a heatmap of the S&P 500](docs/dashboard.webp)

OpenStock is made by the [Open Dev Society](https://opendevsociety.org) and its contributors. This port keeps its features, rules, texts and design, and replaces what runs them: Next.js, MongoDB, Inngest and Kit became Rust, SQLite and plain SMTP. RustyStock is a separate project, not run or endorsed by them. [NOTICE.md](NOTICE.md) says what came from where.

## What it does

- **A dashboard for nine markets:** the United States, India, Germany, Canada, Australia, Saudi Arabia, Poland, crypto and forex, with market hours, index prices, a heatmap and news.
- **Company pages:** a TradingView chart with your own indicators, key figures, technicals, financials, and SEC filings for the S&P 500 and the Nasdaq-100.
- **Watchlists:** 50 starred symbols, plus ten named lists of 50.
- **Price alerts** on US stocks and crypto: a price, or the 20, 50, 100 or 200-day average being crossed. They show on the watchlist page, and by email once you set up SMTP.
- **A weekly email** with the market's news, for those who ask for it.
- **Search with <kbd>⌘K</kbd>** or <kbd>Ctrl</kbd> <kbd>K</kbd>, and pages that open as tabs.
- **English, Polish and Arabic,** with Arabic laid out right to left.
- **Public pages:** a home page, a directory of 518 US companies, six guides, help, and how it works.

![A company page: Apple's price, key figures, SEC filings and chart](docs/stock.webp)

## Run it

### Download it

The [Releases page](https://github.com/sergeabchiyt-cyber/RustyStock/releases) has one ready-made file for each system, with nothing to install:

- **Windows 10 and 11:** `RustyStock.exe` is [an app of its own](#the-windows-app). Double-click it. The file isn't signed, so Windows may warn you first: choose **More info**, then **Run anyway**.
- **Linux and macOS:** run `chmod +x` on the file, start it from a terminal, and open <http://localhost:3000>. Your accounts and lists are in `rustystock.db`, which appears in the same folder. A `.env` file with [settings](#settings) goes there too.

### The Windows app

![The Windows app: Apple's price, chart with indicators and key figures](docs/app.webp)

A native window with no browser inside: one file of about 18 MB that needs less than 100 MB of memory. Charts are drawn by TradingView's [Lightweight Charts](https://www.tradingview.com/lightweight-charts/). There is no account to make.

- **It has** the nine markets, heatmaps, stock pages with six indicators, news, watchlists and price alerts, in all three languages.
- **Alerts** are checked every minute while the app is open.
- **Shortcuts:** <kbd>Ctrl</kbd> <kbd>K</kbd> or <kbd>/</kbd> searches, <kbd>Ctrl</kbd> <kbd>1</kbd> to <kbd>4</kbd> change the page, <kbd>Alt</kbd> <kbd>←</kbd> goes back, <kbd>F5</kbd> refreshes, and <kbd>Ctrl</kbd> <kbd>,</kbd> opens the API keys.
- **Size:** it is laid out for 720p and 1080p screens, and shows everything larger in a large window. **A−** and **A+** at the bottom left, or <kbd>Ctrl</kbd> <kbd>−</kbd> and <kbd>Ctrl</kbd> <kbd>+</kbd>, change that; <kbd>Ctrl</kbd> <kbd>0</kbd> undoes it.
- **Your lists and alerts** are in `%LOCALAPPDATA%\RustyStock`. If there is a `rustystock.db` beside the program, it uses that one instead.

#### API keys

The app works without any. **API keys**, at the bottom left, opens a window where you can add these:

![The window for API keys](docs/keys.webp)

| Service | What it adds |
| --- | --- |
| [Finnhub](https://finnhub.io/register) | For US stocks: prices, company figures and news from Finnhub instead of Yahoo Finance |
| SEC filings (your email address, no key) | A card with the annual and quarterly reports of companies in the S&P 500 and the Nasdaq-100 |
| [Adanos](https://adanos.org) | A card with what Reddit, X, the news and Polymarket say about a US stock |
| [AlphAI](https://alphai.io) | News about US stocks, rated for relevance |
| Email (any mail server, such as Gmail) | An email when an alert goes off |
| [Gemini](https://aistudio.google.com/apikey), MiniMax, Siray, or anything that speaks OpenAI's format | A button that sums up the news in a few sentences |

A key is checked with its service before it is saved, and works at once. Keys are kept in Windows Credential Manager, encrypted for your account, and each is only sent to its own service. On Linux and macOS they are in `keys.json` in the app's data folder, which only your account can read.

To build the app, with the newest stable Rust: `cd app`, then `cargo build --release`.

### Build the website

You need [Rust](https://rustup.rs) 1.85 or newer and a C compiler, which SQLite is built with.

```sh
git clone https://github.com/sergeabchiyt-cyber/RustyStock.git
cd RustyStock
cargo run --release
```

Then open <http://localhost:3000>. The database is created on the first start.

Compiling leaves several hundred megabytes in `target/`. The program itself is one file of about 17 MB, `target/release/rustystock`. Copy it somewhere else, and `cargo clean` frees the rest.

With Docker:

```sh
docker compose up --build
```

### On a server

1. Build with `cargo build --release` and copy `target/release/rustystock` over. Pages, fonts, logos and scripts are inside it.
2. Put a reverse proxy with HTTPS in front, such as Caddy or nginx, and set `BASE_URL` to your public address and `TRUST_PROXY=true`.
3. Create your account, then set `ALLOW_SIGNUPS=false` if it's only for you.
4. Back up the database file. It holds all accounts, lists and alerts.

`rustystock check` tests your settings, market data, email and language model, and tells you what's wrong.

## Settings

Everything is optional. Set environment variables, or copy [`.env.example`](.env.example) to `.env`; it explains each one.

| To get | Set |
| --- | --- |
| Prices, news and search from Finnhub instead of Yahoo Finance | `FINNHUB_API_KEYS` |
| Alerts, password resets and the weekly email | `SMTP_HOST`, `SMTP_USER`, `SMTP_PASSWORD`, `MAIL_FROM` |
| SEC filings on company pages | `SEC_CONTACT_EMAIL` |
| Hourly prices, to share one key between many people. Turns alerts off | `DATA_MODE=cached` |
| Google or GitHub sign-in | `GOOGLE_CLIENT_ID` and `GOOGLE_CLIENT_SECRET`, or the `GITHUB_` pair |
| Welcome and weekly emails written by a language model | `GEMINI_API_KEY`, `MINIMAX_API_KEY`, `SIRAY_API_KEY`, or `AI_BASE_URL`, `AI_API_KEY` and `AI_MODEL` |
| Sentiment from Reddit, X, news and Polymarket | `ADANOS_API_KEY` |
| News scored for relevance | `ALPHAI_API_KEY` |
| A link to your own version's source on every page | `SOURCE_URL` |

Without SMTP, password reset links are written to the server's log.

## Where the data comes from

Charts, heatmaps, technicals and financials are [TradingView](https://www.tradingview.com/widget/) widgets, loaded in the visitor's browser with their branding intact.

Prices beside them come from [Finnhub](https://finnhub.io) when you set a key, and from Yahoo Finance otherwise. Finnhub's free plan is for personal use. Yahoo's endpoints need no key, but they aren't an official API: they can change or refuse requests without notice, and their terms are written with personal use in mind. Check both before you put this in front of the public. The public pages never print these prices.

Nothing here is financial advice.

## What is different from OpenStock

- No sponsors, donations, testimonials, changelog, terms page or paid plan. The home page is adapted to that.
- It works without a Finnhub key.
- Realtime mode is the default, and a setting instead of a build option.
- An alert also shows on the watchlist page when it fires, so it's useful without email.
- The weekly email goes to people who turn it on in their profile, from your own mail server instead of Kit.
- You can delete your account, set a password after signing in with Google or GitHub, and close sign-ups.
- Pages are HTML from the server. Forms, lists and alerts work without JavaScript; charts, search and live prices need it.

## Working on it

```sh
cargo test                              # everything, against stand-ins for the services
cargo test --test live -- --ignored     # the real Yahoo Finance and SEC
cargo clippy --all-targets
cargo fmt
```

Pushing a tag such as `v0.2.0` builds the ready-made files and publishes them as a release.

| Where | What |
| --- | --- |
| `src/market/` | Finnhub, Yahoo, SEC, Adanos and AlphAI clients, and the cache in front of them |
| `src/markets.rs`, `src/symbols.rs` | Market hours and holidays, and how each service spells a symbol |
| `src/web/` | Pages, forms and what the script asks for |
| `src/jobs.rs`, `src/emails.rs` | Alerts, the weekly email and the welcome email |
| `messages/` | Every text of the app, in each language |
| `data/` | Markets, holidays, companies, logos, countries, guides |
| `assets/app.js`, `assets/site.js` | The scripts, with no build step |
| `app/` | The Windows app, with its own `Cargo.toml`: `src/view.rs` is the screen, `src/chart.rs` and `chart/` run Lightweight Charts without a browser |
| `styles/` | The styles. After a change: `cd styles && npm install && npm run build` |

`tests/fixtures/` has answers printed by OpenStock's own code. The tests compare the port's market hours, symbols, numbers, messages and links with them.

The styles are built with Tailwind, and the result, `assets/app.css`, is in the repository. You only need Node to change them.

## License

RustyStock is free software under the [GNU Affero General Public License, version 3](LICENSE), like OpenStock. You can use, change and share it, including commercially. If you share it, or let people use a changed version over a network, you have to offer them the source of that version under the same license. It comes without any warranty.

Set `SOURCE_URL` to where your version lives, and every page links to it.

Copyright © the Open Dev Society and the OpenStock contributors, for the work this is ported from. Copyright © 2026 RustyStock contributors, for the port.
