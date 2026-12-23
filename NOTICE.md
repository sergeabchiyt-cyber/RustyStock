# Notices

## OpenStock

RustyStock is a modified version of [OpenStock](https://github.com/Open-Dev-Society/OpenStock), by the Open Dev Society and the OpenStock contributors, used under the GNU Affero General Public License, version 3.

It was ported in December 2026 from commit [`56e5f31`](https://github.com/Open-Dev-Society/OpenStock/commit/56e5f31). The TypeScript was rewritten in Rust and plain JavaScript. Each file in `src/` that has a counterpart names it in its first lines.

These came over with few or no changes:

| Here | From OpenStock |
| --- | --- |
| `styles/`, apart from `app.css`, `landing.css` and `extras.css` | `app/globals.css`, `components/site/`, `components/shell/`, `components/site-pages/` |
| `messages/` | `messages/`, with RustyStock's name, and texts added for what is new |
| `data/`, apart from `countries.json` | `data/`, `lib/markets.ts`, `lib/market-holidays.ts`, `lib/seo/comparisons.ts` |
| `assets/logos/`, `assets/footer-listings.webp` | `public/logos/`, `public/site/` |

The people who wrote OpenStock, by merged pull requests in its changelog: ravixalgorithm (maintainer), keshav-005, ahmaddirar-ios, gugamorato-svg, octo-patch, pawisoon, akoweicollinxx, alexander-schneider, BambaSatoru, Bortlesboat, chinnsenn, Chukwuebuka-2003, cosark, cosmind-rusu, CrixusWen, dajiaohuang, ettoreciolli, fuxicodex, inshu5757, kuishou68, makeev, mhatipog, mjmcg, Mubashirrrr, muskanbandta23, nb-src, NicolasBohn, parmeetkxur, samki6576, simon-vasconcelos-lee, TPTBusiness, Yi-111-a. Its visual identity is by Priyanshuu00007.

RustyStock's name and logo are its own. It isn't run or endorsed by the Open Dev Society.

## Other work in this repository

- **Charts in the Windows app:** [Lightweight Charts](https://github.com/tradingview/lightweight-charts)™ 5.4.0, copyright © TradingView, Inc., Apache License 2.0, `app/chart/LICENSE-lightweight-charts.txt`. The library is unchanged. TradingView's site is <https://www.tradingview.com>.
- **Memory and keys in the Windows app:** [mimalloc](https://github.com/microsoft/mimalloc), MIT license, and [keyring](https://github.com/hwchen/keyring-rs), MIT or Apache License 2.0.
- **Icons:** [Lucide](https://lucide.dev), ISC license, `assets/LICENSE-lucide.txt`.
- **Fonts:** Inter, JetBrains Mono and IBM Plex Sans Arabic, SIL Open Font License, texts in `assets/fonts/`. `app/fonts/` has the same fonts for the Windows app: IBM's own files for Arabic, and Inter and JetBrains Mono turned from web fonts into TrueType files.
- **Country names:** [react-select-country-list](https://github.com/Chun-Lin/react-select-country-list), MIT license, with the Polish and Arabic names from Unicode's CLDR.
- **Styles:** `assets/app.css` is built with [Tailwind CSS](https://tailwindcss.com) and [tw-animate-css](https://github.com/Wombosvideo/tw-animate-css), both MIT license.
- **Company logos** in `assets/logos/` are trademarks of their owners, and only stand for those companies. OpenStock collected them from Simple Icons, svgl, Wikimedia Commons and the companies' own sites, and lists the source of each in `data/company-logo-sources.json`.

The MIT texts are in `licenses/`.
