//! What it looks like.

use crate::{
    App, Dialog, Draft, FIELD, Message, PAGE, Page, Stock, Zoom,
    art::{self, Icon, icon},
    before,
    data::{Range, Study, can_alert},
    heat, symbols, ta, theme,
};
use chrono::Utc;
use iced::{
    Alignment, Color, Element, Fill, Length, Padding, Shrink,
    widget::{
        Column, Row, button, center, column, container, mouse_area, opaque, pin, row, rule,
        scrollable, space, stack, text, text_input,
    },
};
use rustystock::{
    db::{Alert, Condition, List},
    market::{Article, Listing},
    markets::{MARKETS, Status, clock, format_span},
    messages::Lang,
    numbers,
    sma::{PERIODS, Side},
};

pub type View<'a> = Element<'a, Message>;

const SIDE: f32 = 236.0;
const EDGE: f32 = 28.0;

pub fn words<'a>(
    content: impl text::IntoFragment<'a>,
    size: f32,
    color: Color,
) -> iced::widget::Text<'a> {
    text(content).size(size).color(color)
}

pub fn strong<'a>(content: impl text::IntoFragment<'a>, size: f32) -> iced::widget::Text<'a> {
    words(content, size, theme::INK).font(theme::BOLD)
}

/// Prices and percentages, in digits of one width.
pub fn digits<'a>(
    content: impl text::IntoFragment<'a>,
    size: f32,
    color: Color,
) -> iced::widget::Text<'a> {
    words(content, size, color).font(theme::MONO).wrapping(text::Wrapping::None)
}

fn chip<'a>(percent: f64, size: f32) -> View<'a> {
    let (color, back) = if percent < 0.0 {
        (theme::DOWN, theme::DOWN_SOFT)
    } else {
        (theme::UP, theme::BRAND_SOFT)
    };
    let label = digits(numbers::percent(percent), size, color);
    container(label).padding([3, 7]).style(theme::chip(back)).into()
}

pub fn money(listing: &Listing) -> String {
    // Indices and currency pairs are numbers of their own, not amounts of money.
    if symbols::is_index(&listing.symbol)
        || listing.symbol.ends_with("=X")
        || listing.currency.is_empty()
    {
        return numbers::amount(listing.price, symbols::decimals(Some(listing), listing.price));
    }
    numbers::price(listing.price, &listing.currency)
}

fn small<'a>(label: impl Into<View<'a>>, message: Message) -> button::Button<'a, Message> {
    button(label).padding([6, 11]).on_press(message)
}

impl App {
    /// A line of things, from the right in Arabic.
    pub fn line<'a>(
        &self,
        items: impl IntoIterator<Item = View<'a>, IntoIter: DoubleEndedIterator>,
    ) -> Row<'a, Message> {
        let line = if self.lang == Lang::Ar {
            Row::with_children(items.into_iter().rev())
        } else {
            Row::with_children(items)
        };
        line.align_y(Alignment::Center)
    }

    pub fn start(&self) -> Alignment {
        if self.lang == Lang::Ar { Alignment::End } else { Alignment::Start }
    }

    pub fn end(&self) -> Alignment {
        if self.lang == Lang::Ar { Alignment::Start } else { Alignment::End }
    }

    pub fn lines<'a>(&self, items: impl IntoIterator<Item = View<'a>>) -> Column<'a, Message> {
        Column::with_children(items).align_x(self.start())
    }

    /// The width of the page beside the sidebar.
    fn width(&self) -> f32 {
        self.size.width - SIDE - EDGE * 2.0
    }

    /// A screen of 720 lines, less its taskbar and title. Things move closer together there, so
    /// a chart fits below what is above it.
    fn is_low(&self) -> bool {
        self.size.height < 760.0
    }

    /// Above and below the page, and between its parts.
    fn gaps(&self) -> (f32, f32) {
        if self.is_low() { (16.0, 13.0) } else { (24.0, 18.0) }
    }

    /// The name of a page, and when its market is open.
    fn page_head(&self, name: &'static str) -> View<'_> {
        let title = strong(self.say(name), 25.0).into();
        if self.is_low() {
            self.line([title, self.market_line()]).spacing(18).into()
        } else {
            self.lines([title, self.market_line()]).spacing(6).into()
        }
    }

    pub fn view(&self) -> View<'_> {
        let page = match &self.page {
            Page::Markets => self.markets(),
            Page::Heatmap => self.heatmap(),
            Page::Lists => self.watchlist(),
            Page::Alerts => self.alert_list(),
            Page::Stock(stock) => self.stock(stock),
        };
        let page = container(page).width(Fill).height(Fill);
        let divider = rule::vertical(1).style(theme::separator);
        let window =
            self.line([self.sidebar(), divider.into(), page.into()]).align_y(Alignment::Start);
        let mut layers = stack![window];
        if let Some(dialog) = &self.dialog {
            let place = Padding {
                top: if matches!(dialog, Dialog::Search { .. }) { 90.0 } else { 0.0 },
                ..Padding::ZERO
            };
            let content = opaque(self.dialog(dialog));
            let content = match dialog {
                Dialog::Search { .. } => {
                    container(content).center_x(Fill).height(Fill).padding(place)
                }
                _ => center(content),
            };
            layers = layers
                .push(opaque(mouse_area(content.style(theme::shade)).on_press(Message::Close)));
        }
        if let Some((_, words_, good)) = &self.notice {
            let (sign, color) =
                if *good { (Icon::BellRing, theme::BRAND) } else { (Icon::Close, theme::DOWN) };
            let note = self
                .line([icon(sign, 16.0, color), words(words_.as_str(), 14.0, theme::INK).into()]);
            let note = container(note.spacing(10)).padding([12, 18]).style(theme::dialog);
            layers = layers.push(container(note).center_x(Fill).align_bottom(Fill).padding(26));
        }
        layers.into()
    }

    // ---- the side ----

    fn sidebar(&self) -> View<'_> {
        let name = strong("RustyStock", 17.0);
        let head = self.line([art::mark(26.0), name.into()]).spacing(10);

        let hint = container(digits("Ctrl K", 11.0, theme::FAINT))
            .padding([2, 6])
            .style(theme::chip(theme::HOVER));
        let search = [
            icon(Icon::Search, 15.0, theme::FAINT),
            words(self.say("search"), 13.0, theme::FAINT).into(),
            space::horizontal().into(),
            hint.into(),
        ];
        let search = button(self.line(search).spacing(8)).width(Fill).padding([8, 10]);
        let search = search.style(theme::field).on_press(Message::Search(None));

        let waiting = self.alerts.iter().filter(|alert| alert.triggered.is_none()).count();
        let pages = [
            (Icon::Markets, "markets", Page::Markets, 0),
            (Icon::Heatmap, "heatmap", Page::Heatmap, 0),
            (Icon::Star, "watchlist", Page::Lists, 0),
            (Icon::Bell, "alerts", Page::Alerts, waiting),
        ];
        let pages = pages.map(|(sign, name, page, count)| {
            let here = self.page == page;
            let color = if here { theme::BRAND } else { theme::FAINT };
            let mut items = vec![
                icon(sign, 17.0, color),
                text(self.say(name)).size(14).font(theme::MEDIUM).into(),
            ];
            // Also keeps the name beside its icon when they start from the right.
            items.push(space::horizontal().into());
            if count > 0 {
                items.push(digits(count.to_string(), 12.0, theme::FAINT).into());
            }
            let item =
                button(self.line(items).spacing(11).width(Fill)).padding([8, 10]).width(Fill);
            item.style(theme::nav(here)).on_press(Message::Go(page)).into()
        });

        let mut side = vec![
            container(head).padding([2, 8]).into(),
            search.into(),
            self.lines(pages).spacing(2).into(),
        ];
        if let Some(list) = self.current_list().filter(|list| !list.items.is_empty()) {
            let name = words(self.list_name(list), 12.0, theme::FAINT).font(theme::MEDIUM);
            side.push(container(name).padding(Padding::from([0, 10]).top(6)).into());
            let rows = list.items.iter().map(|(symbol, name)| self.side_row(symbol, name));
            let rows = scrollable(self.lines(rows)).style(theme::scroll).height(Fill);
            side.push(rows.direction(thin()).into());
        } else {
            side.push(space::vertical().into());
        }
        side.push(self.foot());
        let side = self
            .lines(side)
            .spacing(if self.is_low() { 12 } else { 16 })
            .padding([18, 12])
            .width(SIDE)
            .height(Fill);
        container(side).style(theme::side).into()
    }

    fn side_row<'a>(&'a self, symbol: &'a str, name: &'a str) -> View<'a> {
        let listing = self.listing(symbol);
        let label = theme::fit(symbols::short(symbol), 13.0, 58.0);
        let percent = listing.map(|listing| listing.percent);
        let change = percent.map_or(String::new(), numbers::percent);
        let items = [
            art::logo(symbol, name, 22.0),
            container(words(label, 13.0, theme::INK).font(theme::MEDIUM))
                .width(60)
                .align_x(self.start())
                .into(),
            art::spark(self.course(symbol), listing.map(before), false, Fill, 20.0),
            container(digits(change, 12.0, theme::trend(percent.unwrap_or(0.0))))
                .width(62)
                .align_x(self.end())
                .into(),
        ];
        let stock = Stock { symbol: symbol.to_owned(), name: name.to_owned() };
        let here = self.page == Page::Stock(stock.clone());
        let row = button(self.line(items).spacing(8)).padding([7, 8]).width(Fill);
        row.style(theme::nav(here)).on_press(Message::Go(Page::Stock(stock))).into()
    }

    fn foot(&self) -> View<'_> {
        let keys = [
            icon(Icon::Key, 17.0, theme::FAINT),
            text(self.say("keys")).size(14).font(theme::MEDIUM).into(),
            space::horizontal().into(),
        ];
        let keys = button(self.line(keys).spacing(11).width(Fill)).padding([8, 10]).width(Fill);
        let keys = keys.style(theme::nav(false)).on_press(Message::Keys);

        let zoom = |sign, zoom| {
            button(words(sign, 14.0, theme::MUTED).font(theme::MEDIUM))
                .padding([1, 7])
                .style(theme::plain)
                .on_press(Message::Zoom(zoom))
                .into()
        };
        let state = match self.fresh {
            _ if self.failing => {
                let note = words(self.say("offline"), 12.0, theme::DOWN).width(Fill);
                self.line([icon(Icon::Offline, 13.0, theme::DOWN), note.into()]).spacing(7)
            }
            Some(at) => {
                let time = at.with_timezone(&chrono::Local).format("%H:%M:%S").to_string();
                let note = self.say("updated").replace("{time}", &time);
                self.line([dot(theme::BRAND), words(note, 12.0, theme::FAINT).into()]).spacing(8)
            }
            None => self
                .line([
                    dot(theme::LINE_STRONG),
                    words(self.say("waiting"), 12.0, theme::FAINT).into(),
                ])
                .spacing(8),
        };
        let languages = [(Lang::En, "English"), (Lang::Pl, "Polski"), (Lang::Ar, "العربية")];
        let languages = languages.map(|(lang, name)| {
            let color = if lang == self.lang { theme::INK } else { theme::FAINT };
            button(words(name, 12.0, color))
                .padding([2, 4])
                .style(theme::plain)
                .on_press(Message::Lang(lang))
                .into()
        });
        let state =
            self.line([state.width(Fill).into(), zoom("A−", Zoom::Out), zoom("A+", Zoom::In)]);
        let foot = self.lines([state.into(), self.line(languages).spacing(6).into()]).spacing(6);
        self.lines([keys.into(), container(foot).padding([0, 8]).into()]).spacing(10).into()
    }

    fn list_name<'a>(&'a self, list: &'a List) -> &'a str {
        if list.starred { self.say("starred") } else { &list.name }
    }

    // ---- shared pieces ----

    fn page<'a>(&self, content: impl IntoIterator<Item = View<'a>>) -> View<'a> {
        let (edge, gap) = self.gaps();
        let content =
            self.lines(content).spacing(gap).padding(Padding::from([edge, EDGE])).width(Fill);
        scrollable(content).id(PAGE).style(theme::scroll).height(Fill).direction(thin()).into()
    }

    pub fn card<'a>(
        &'a self,
        title: &'a str,
        more: Option<View<'a>>,
        body: impl Into<View<'a>>,
    ) -> View<'a> {
        let mut head = vec![strong(title, 14.0).into(), space::horizontal().into()];
        head.extend(more);
        let head = container(self.line(head)).padding(Padding::from([0, 6]));
        let content = self.lines([head.into(), body.into()]).spacing(12).width(Fill);
        container(content).padding(14).width(Fill).style(theme::card).into()
    }

    fn market_pills(&self) -> View<'_> {
        let now = Utc::now();
        let pills = MARKETS.iter().enumerate().map(|(at, market)| {
            let here = market.id == self.settings.market;
            let open = market.state(now).status == Status::Open;
            let name =
                self.lang.find(&format!("Markets.names.{}", market.id)).unwrap_or(&market.name);
            let items = [
                dot(if open { theme::UP } else { theme::LINE_STRONG }),
                text(name).size(13).into(),
            ];
            let pill = button(self.line(items).spacing(7)).padding([6, 11]);
            pill.style(theme::pill(here)).on_press(Message::Market(at)).into()
        });
        let pills: Vec<View> =
            if self.lang == Lang::Ar { pills.rev().collect() } else { pills.collect() };
        Row::with_children(pills).spacing(7).wrap().vertical_spacing(7).into()
    }

    /// "Open now · closes in 2h 14m".
    fn market_line(&self) -> View<'_> {
        let state = self.market().state(Utc::now());
        let words_ = match state.status {
            Status::Open => "MarketSwitcher.open",
            Status::Closed => "MarketSwitcher.closed",
            Status::Holiday => "MarketSwitcher.holiday",
            Status::Regular => "MarketSwitcher.regular",
        };
        let open = state.status == Status::Open;
        let place =
            self.market().time_zone.name().rsplit('/').next().unwrap_or_default().replace('_', " ");
        let mut items = vec![
            dot(if open { theme::UP } else { theme::FAINT }),
            words(self.say(words_), 13.0, if open { theme::UP } else { theme::MUTED }).into(),
            words(format!("{} {place}", clock(state.minutes)), 13.0, theme::FAINT).into(),
        ];
        if let Some(minutes) = state.closes_in.or(state.opens_in) {
            let when = self.say(if open { "closesIn" } else { "opensIn" });
            items.push(
                words(when.replace("{time}", &format_span(minutes)), 13.0, theme::FAINT).into(),
            );
        }
        self.line(items).spacing(9).into()
    }

    fn ranges(&self) -> View<'_> {
        let names = ["day", "week", "month", "halfYear", "thisYear", "year", "fiveYears", "all"];
        let ranges = Range::EVERY.into_iter().zip(names).map(|(range, name)| {
            let here = self.range() == range;
            let label = text(self.say(name)).size(12).font(theme::MEDIUM);
            button(label)
                .padding([4, 9])
                .style(theme::segment(here))
                .on_press(Message::Range(range))
                .into()
        });
        let ranges: Vec<View> = ranges.collect();
        container(self.line(ranges).spacing(2)).padding(3).style(theme::well).into()
    }

    /// The chart with the names and numbers of its lines over it.
    fn chart(&self, height: f32) -> View<'_> {
        let charted = &self.charted;
        if charted.bars.is_empty() {
            let note = if charted.loading { "loading" } else { "noChart" };
            return center(words(self.say(note), 13.0, theme::FAINT)).height(height).into();
        }
        let at = self.chart.hovered.filter(|at| *at < charted.bars.len());
        // Among other things on a page, the wheel moves the page.
        let detailed = matches!(self.page, Page::Stock(_));
        let mut layers = stack![self.chart.view(Message::Chart, detailed)];
        let bar = charted.bars[at.unwrap_or(charted.bars.len() - 1)];
        let places = symbols::decimals(None, bar.close);
        let show = |value: f64| numbers::amount(value, places);

        if detailed || at.is_some() {
            let color = theme::trend(bar.close - bar.open);
            let part = |name: &'static str, value: f64| -> View {
                row![digits(name, 12.0, theme::FAINT), digits(show(value), 12.0, color)]
                    .spacing(4)
                    .into()
            };
            let mut legend =
                Row::new().spacing(10).push(part("O", bar.open)).push(part("H", bar.high));
            legend = legend.push(part("L", bar.low)).push(part("C", bar.close));
            if bar.volume > 0.0 {
                let volume = digits(many(bar.volume), 12.0, theme::MUTED);
                legend = legend.push(row![digits("V", 12.0, theme::FAINT), volume].spacing(4));
            }
            layers = layers.push(pin(legend).x(8).y(6));
        }
        let panes = 0..self.chart.panes.len();
        for pane in panes {
            let mut names = Row::new().spacing(10);
            let mut any = false;
            for label in charted.labels.iter().filter(|label| label.pane == pane) {
                let value =
                    label.values.get(at.unwrap_or(charted.bars.len() - 1)).copied().flatten();
                let color = label.color.parse().unwrap_or(theme::MUTED);
                let value = value.map_or("–".into(), |value| {
                    if pane == 0 { show(value) } else { numbers::fixed(value, 2) }
                });
                let mut part = Row::new().spacing(4);
                if !label.name.is_empty() {
                    part = part.push(digits(label.name.as_str(), 12.0, theme::FAINT));
                }
                names = names.push(part.push(digits(value, 12.0, color)));
                any = true;
            }
            if any {
                let top = if pane == 0 { 24.0 } else { self.chart.panes[pane] + 6.0 };
                let room = (self.chart.size.width - 80.0).max(120.0);
                let names = container(names.wrap().vertical_spacing(4)).max_width(room);
                layers = layers.push(pin(names).x(8).y(top));
            }
        }
        container(layers).height(height).width(Fill).into()
    }

    /// What the chart is drawn with, and where all of TradingView is.
    fn chart_foot<'a>(&'a self, stock: &Stock) -> View<'a> {
        let credit =
            button(words(self.say("chartsBy"), 12.0, theme::FAINT)).padding(0).style(theme::link);
        let full = [
            words(self.say("fullChart"), 12.0, theme::MUTED).into(),
            icon(Icon::Leave, 13.0, theme::MUTED),
        ];
        let full = button(self.line(full).spacing(5)).padding([3, 7]).style(theme::plain);
        let foot = [
            credit
                .on_press(Message::Visit("https://www.tradingview.com/lightweight-charts/".into()))
                .into(),
            space::horizontal().into(),
            full.on_press(Message::Visit(symbols::full_chart(&stock.symbol))).into(),
        ];
        container(self.line(foot)).padding([0, 6]).into()
    }

    fn period_change(&self) -> Option<f64> {
        let first = self.charted.bars.get(self.charted.start)?;
        let last = self.charted.bars.last()?;
        (first.open > 0.0).then(|| (last.close / first.open - 1.0) * 100.0)
    }

    fn table<'a>(&'a self, stocks: impl IntoIterator<Item = Stock>, width: f32) -> View<'a> {
        let rows = stocks.into_iter().map(|stock| {
            let listing = self.listing(&stock.symbol);
            let name = theme::fit(&stock.name, 13.0, width - 340.0);
            let price = listing.map_or("–".into(), money);
            let label = self.lines([
                words(name, 13.0, theme::INK)
                    .font(theme::MEDIUM)
                    .wrapping(text::Wrapping::None)
                    .into(),
                digits(symbols::short(&stock.symbol).to_owned(), 12.0, theme::FAINT).into(),
            ]);
            let items = [
                art::logo(&stock.symbol, &stock.name, 30.0),
                label.spacing(2).width(Fill).into(),
                self.owned_spark(&stock.symbol, listing, 70.0),
                container(digits(price, 13.0, theme::INK)).width(100).align_x(self.end()).into(),
                container(listing.map(|listing| chip(listing.percent, 12.0)))
                    .width(76)
                    .align_x(self.end())
                    .into(),
            ];
            let row =
                button(self.line(items).spacing(12)).padding([7, 6]).width(Fill).style(theme::row);
            row.on_press(Message::Go(Page::Stock(stock))).into()
        });
        self.lines(rows).spacing(1).into()
    }

    fn owned_spark<'a>(&'a self, symbol: &str, listing: Option<&Listing>, width: f32) -> View<'a> {
        art::spark(self.course(symbol), listing.map(before), false, width, 26.0)
    }

    fn news_card(&self, most: usize) -> View<'_> {
        let articles = self.articles(most);
        let body = match self.summary() {
            Some(summary) => self.lines([summary, articles]).spacing(8).into(),
            None => articles,
        };
        self.card(self.say("news"), self.summarize_button(), body)
    }

    fn articles(&self, most: usize) -> View<'_> {
        if self.news.is_empty() {
            let note = if self.news_loading { "loading" } else { "noNews" };
            return container(words(self.say(note), 13.0, theme::FAINT)).padding([14, 6]).into();
        }
        let articles = self.news.iter().take(most).map(|article| self.article(article));
        self.lines(articles).spacing(1).into()
    }

    fn article<'a>(&'a self, article: &'a Article) -> View<'a> {
        let age = numbers::ago(self.lang, Utc::now().timestamp() - article.datetime);
        let under = format!("{} · {age}", article.source);
        // Headlines are in English, so they keep their own direction.
        let content = column![
            words(article.headline.as_str(), 13.5, theme::INK).line_height(1.4),
            words(under, 12.0, theme::FAINT),
        ];
        let row = button(content.spacing(4)).padding([8, 6]).width(Fill).style(theme::row);
        row.on_press(Message::Visit(article.url.clone())).into()
    }

    // ---- markets ----

    fn markets(&self) -> View<'_> {
        let tiles =
            self.tiles_of_market().enumerate().map(|(at, stock)| self.pulse_tile(at, stock));
        let tiles = self.line(tiles.collect::<Vec<_>>()).spacing(12).width(Fill);

        let subject = self.subject();
        let chart = subject.as_ref().map(|stock| {
            let mut title = vec![strong(stock.name.clone(), 14.0).into()];
            if let Some(change) = self.period_change().filter(|_| self.day != Range::Day) {
                title.push(chip(change, 12.0));
                title.push(words(self.say("over"), 12.0, theme::FAINT).into());
            }
            let open = button(words(self.say("openPage"), 12.0, theme::MUTED))
                .padding([5, 10])
                .style(theme::pill(false));
            title.push(space::horizontal().into());
            title.push(self.ranges());
            title.push(open.on_press(Message::Go(Page::Stock(stock.clone()))).into());
            let title = container(self.line(title).spacing(9)).padding(Padding::from([0, 6]));
            let height = (self.size.height * 0.36).clamp(240.0, 460.0);
            let body =
                self.lines([title.into(), self.chart(height), self.chart_foot(stock)]).spacing(8);
            container(body).padding(14).width(Fill).style(theme::card).into()
        });

        let names = self.tables();
        let tabs = names.into_iter().enumerate().map(|(at, name)| {
            let tab = button(text(name).size(12).font(theme::MEDIUM)).padding([4, 9]);
            tab.style(theme::segment(at == self.table)).on_press(Message::Table(at)).into()
        });
        let tabs =
            container(self.line(tabs.collect::<Vec<_>>()).spacing(2)).padding(3).style(theme::well);
        let rows = self.rows();
        let wide = self.width() > 860.0;
        let room = if wide { (self.width() - 14.0) * 6.0 / 11.0 } else { self.width() } - 24.0;
        let table: View = if rows.is_empty() {
            container(words(self.say("loading"), 13.0, theme::FAINT)).padding([14, 6]).into()
        } else {
            self.table(rows, room)
        };
        let table =
            container(self.lines([tabs.into(), table]).spacing(8)).padding(12).style(theme::card);
        let news = self.news_card(6);
        let under: View = if wide {
            let table = table.width(Length::FillPortion(6)).into();
            let news = container(news).width(Length::FillPortion(5)).into();
            self.line([table, news]).align_y(Alignment::Start).spacing(14).into()
        } else {
            self.lines([table.width(Fill).into(), news]).spacing(14).into()
        };
        let mut all = vec![self.page_head("markets"), self.market_pills(), tiles.into()];
        all.extend(chart);
        all.push(under);
        self.page(all)
    }

    fn pulse_tile<'a>(&'a self, at: usize, stock: Stock) -> View<'a> {
        let low = self.is_low();
        let listing = self.listing(&stock.symbol);
        let name = theme::fit(&stock.name, 13.0, self.width() / 4.0 - 98.0);
        let head = [
            words(name, 13.0, theme::MUTED)
                .font(theme::MEDIUM)
                .wrapping(text::Wrapping::None)
                .into(),
            space::horizontal().into(),
            container(listing.map(|listing| chip(listing.percent, 12.0))).height(20).into(),
        ];
        let price = strong(listing.map_or("–".into(), money), 20.0);
        let base = listing.map(before);
        let content = self.lines([
            self.line(head).into(),
            price.into(),
            art::spark(self.course(&stock.symbol), base, true, Fill, if low { 30.0 } else { 44.0 }),
        ]);
        let tile = button(content.spacing(if low { 5 } else { 8 }));
        let tile = tile.padding(if low { 12 } else { 14 }).width(Fill);
        tile.style(theme::tile(at == self.pulse)).on_press(Message::Pulse(at)).into()
    }

    // ---- heatmap ----

    fn heatmap(&self) -> View<'_> {
        let told: View = match &self.tile {
            Some(tile) => {
                let listing = self.listing(&tile.symbol);
                let mut items = vec![
                    art::logo(&tile.symbol, &tile.name, 26.0),
                    strong(tile.name.as_str(), 14.0).into(),
                    digits(symbols::short(&tile.symbol), 12.0, theme::FAINT).into(),
                ];
                if let Some(listing) = listing {
                    items.push(digits(money(listing), 14.0, theme::INK).into());
                    items.push(chip(listing.percent, 12.0));
                    if let Some(value) = worth(listing) {
                        items.push(digits(value, 12.0, theme::FAINT).into());
                    }
                }
                self.line(items).spacing(11).height(28).into()
            }
            None => {
                // Currencies have no market value, so their tiles are all alike.
                let size = if self.settings.market == "fx" { "" } else { self.say("sizedBy") };
                let hint = format!("{size} {}", self.say("hoverHint"));
                container(words(hint.trim().to_owned(), 13.0, theme::FAINT))
                    .height(28)
                    .align_y(Alignment::Center)
                    .into()
            }
        };
        let map: View = if self.tiles.is_empty() {
            center(words(self.say("loading"), 13.0, theme::FAINT)).into()
        } else {
            let scale = if self.settings.market == "fx" {
                1.0
            } else if self.settings.market == "crypto" {
                5.0
            } else {
                3.0
            };
            heat::view(&self.tiles, scale, self.scale * self.zoom, Message::Heat)
        };
        let map = container(map).padding(6).height(Fill).width(Fill).style(theme::card);
        let all = [self.page_head("heatmap"), self.market_pills(), told, map.into()];
        let (edge, gap) = self.gaps();
        self.lines(all)
            .spacing(gap.min(14.0))
            .padding(Padding::from([edge, EDGE]))
            .width(Fill)
            .height(Fill)
            .into()
    }

    // ---- one stock ----

    fn stock<'a>(&'a self, stock: &'a Stock) -> View<'a> {
        let listing = self.listing(&stock.symbol);
        let name =
            match listing.map(|listing| listing.name.as_str()).filter(|name| !name.is_empty()) {
                // The name it was found by is the tidier one.
                _ if !stock.name.is_empty() && stock.name != stock.symbol => {
                    symbols::tidy(&stock.symbol, &stock.name)
                }
                Some(name) => symbols::tidy(&stock.symbol, name),
                None => &stock.symbol,
            };
        // On a low window the price stands beside the name, which leaves the chart its line.
        let beside = self.is_low() && self.width() > 900.0;
        let room = self.width() - if beside { 660.0 } else { 330.0 };
        let mut under = vec![digits(symbols::short(&stock.symbol), 13.0, theme::MUTED).into()];
        if let Some(exchange) =
            self.company.as_ref().and_then(|company| company.exchange.as_deref())
        {
            under.push(words(symbols::exchange(exchange), 13.0, theme::FAINT).into());
        }
        let ticker = rustystock::tickers::find(&stock.symbol);
        if let Some(ticker) = ticker {
            let industry = theme::fit(&ticker.sub_industry, 13.0, (room - 125.0).max(100.0));
            let industry = words(industry, 13.0, theme::FAINT).wrapping(text::Wrapping::None);
            under.push(industry.into());
        }
        let label = self.lines([
            strong(theme::fit(name, 23.0, room.max(160.0)), 23.0)
                .wrapping(text::Wrapping::None)
                .into(),
            self.line(under).spacing(9).into(),
        ]);

        let starred = self.is_starred(&stock.symbol);
        let (sign, word) = if starred {
            (icon(Icon::StarFull, 15.0, theme::BRAND), "WatchlistButton.watching")
        } else {
            (icon(Icon::Star, 15.0, theme::MUTED), "WatchlistButton.watch")
        };
        let star = button(self.line([sign, text(self.say(word)).size(13).into()]).spacing(7))
            .padding([7, 12]);
        let mut actions =
            vec![star.style(theme::ghost).on_press(Message::Star(stock.clone())).into()];
        if can_alert(&stock.symbol) {
            let bell = [
                icon(Icon::Bell, 15.0, theme::PAPER_INK),
                text(self.say("setAlert")).size(13).font(theme::MEDIUM).into(),
            ];
            let bell = button(self.line(bell).spacing(7)).padding([7, 12]).style(theme::primary);
            actions.push(bell.on_press(Message::Draft(self.draft(stock))).into());
        }
        let mut head = vec![];
        if self.can_go_back() {
            let back = button(icon(Icon::Back, 18.0, theme::MUTED)).padding(8).style(theme::plain);
            head.push(back.on_press(Message::Back).into());
        }
        head.push(art::logo(&stock.symbol, name, 44.0));
        head.push(label.spacing(3).width(Fill).into());

        let size = if beside { 26.0 } else { 32.0 };
        let mut price = vec![strong(listing.map_or("–".into(), money), size).into()];
        if let Some(listing) = listing {
            let places = symbols::decimals(Some(listing), listing.price);
            let sign = if listing.change < 0.0 { "-" } else { "+" };
            let change = format!("{sign}{}", numbers::amount(listing.change.abs(), places));
            price.push(digits(change, 15.0, theme::trend(listing.change)).into());
            price.push(chip(listing.percent, 13.0));
            let since = if symbols::is_coin(&listing.symbol) { "lastDay" } else { "today" };
            price.push(words(self.say(since), 12.0, theme::FAINT).into());
        }

        let chart = self.stock_chart(stock);
        let more = [self.sentiment_card(), self.facts_card()].into_iter().flatten();
        let mut cards = vec![self.figures(listing), self.trend_card()];
        let stories = self.stories_card();
        let news = self.news_card(8);
        let body: View = if self.width() > 900.0 {
            cards.extend(more);
            let main = std::iter::once(chart).chain(stories).chain([news]);
            let main = self.lines(main).spacing(14).width(Fill);
            let side = self.lines(cards).spacing(14).width(290);
            self.line([main.into(), side.into()]).align_y(Alignment::Start).spacing(14).into()
        } else {
            let last = cards.pop().expect("two cards");
            let first = cards.pop().expect("two cards");
            let pair = [container(first).width(Fill).into(), container(last).width(Fill).into()];
            let pair = self.line(pair).align_y(Alignment::Start).spacing(14).into();
            let all = [chart, pair].into_iter().chain(more).chain(stories).chain([news]);
            self.lines(all).spacing(14).into()
        };
        let price = self.line(price).spacing(11).into();
        let actions = self.line(actions).spacing(8).into();
        if beside {
            head.extend([price, space().width(4).into(), actions]);
            return self.page([self.line(head).spacing(13).into(), body]);
        }
        head.push(actions);
        self.page([self.line(head).spacing(13).into(), price, body])
    }

    fn stock_chart<'a>(&'a self, stock: &Stock) -> View<'a> {
        let studies = [
            (Study::Candles, self.say("candles")),
            (Study::Volume, self.say("volume")),
            (Study::Fast, "SMA 20"),
            (Study::Slow, "SMA 50"),
            (Study::Long, "SMA 200"),
            (Study::Bollinger, "Bollinger"),
            (Study::Rsi, "RSI"),
            (Study::Macd, "MACD"),
        ];
        let studies = studies.map(|(study, name)| {
            let on = self.has(study);
            let button = button(text(name).size(12)).padding([4, 9]).style(theme::pill(on));
            button.on_press(Message::Study(study)).into()
        });
        let studies: Vec<View> = if self.lang == Lang::Ar {
            studies.into_iter().rev().collect()
        } else {
            studies.into()
        };
        let mut first = vec![self.ranges(), space::horizontal().into()];
        if let Some(change) = self.period_change() {
            first.push(chip(change, 12.0));
            first.push(words(self.say("over"), 12.0, theme::FAINT).into());
        }
        let extra =
            [Study::Rsi, Study::Macd].into_iter().filter(|study| self.has(*study)).count() as f32;
        // What is left of the window below everything above it.
        let above = if self.is_low() && self.width() > 900.0 { 232.0 } else { 420.0 };
        let height = (self.size.height - above).clamp(330.0, 700.0) + extra * 90.0;
        let body = self.lines([
            self.line(first).spacing(8).into(),
            Row::with_children(studies).spacing(6).wrap().vertical_spacing(6).into(),
            self.chart(height),
            self.chart_foot(stock),
        ]);
        container(body.spacing(10)).padding(14).width(Fill).style(theme::card).into()
    }

    fn fact<'a>(&self, name: &'a str, value: String) -> View<'a> {
        let value = digits(value, 12.5, theme::INK);
        self.line([
            words(name, 13.0, theme::FAINT).into(),
            space::horizontal().into(),
            value.into(),
        ])
        .into()
    }

    fn reach<'a>(&self, name: &'a str, low: f64, price: f64, high: f64) -> View<'a> {
        let places = symbols::decimals(None, high);
        // Low to high reads from the left in every language, like the chart.
        let ends = row![
            digits(numbers::amount(low, places), 12.0, theme::MUTED),
            space::horizontal(),
            digits(numbers::amount(high, places), 12.0, theme::MUTED)
        ];
        self.lines([
            words(name, 13.0, theme::FAINT).into(),
            art::between(low, price, high),
            ends.into(),
        ])
        .spacing(5)
        .into()
    }

    fn figures<'a>(&'a self, listing: Option<&'a Listing>) -> View<'a> {
        let Some(listing) = listing else {
            let note = words(self.say("loading"), 13.0, theme::FAINT);
            return self.card(self.say("figures"), None, container(note).padding([8, 6]));
        };
        let places = symbols::decimals(Some(listing), listing.price);
        let mut facts: Vec<View> = vec![];
        let mut add = |name: &'static str, value: Option<String>| {
            facts.extend(value.map(|value| self.fact(self.say(name), value)));
        };
        add("StockHeader.open", listing.open.map(|value| numbers::amount(value, places)));
        let close = listing.previous.filter(|_| !listing.symbol.ends_with("-USD"));
        add("StockHeader.prevClose", close.map(|value| numbers::amount(value, places)));
        add("volume", listing.volume.filter(|volume| *volume > 0.0).map(many));
        add("StockHeader.marketCap", worth(listing));
        if let Some(company) = self.company.as_ref().filter(|company| company.is_company) {
            add("StockHeader.pe", company.ratios.pe.map(|pe| numbers::fixed(pe, 1)));
            add("StockHeader.eps", company.ratios.eps.map(|eps| numbers::fixed(eps, 2)));
            add(
                "StockHeader.dividendYield",
                company.ratios.dividend_yield.map(|share| format!("{}%", numbers::fixed(share, 2))),
            );
            add(
                "StockHeader.nextEarnings",
                company.next_earnings.map(|day| numbers::short_date(self.lang, day)),
            );
        }
        if let Some((low, high)) = listing.low.zip(listing.high).filter(|(low, high)| high > low) {
            facts.push(self.reach(self.say("StockHeader.dayRange"), low, listing.price, high));
        }
        if let Some((low, high)) =
            listing.year_low.zip(listing.year_high).filter(|(low, high)| high > low)
        {
            facts.push(self.reach(self.say("yearRange"), low, listing.price, high));
        }
        let facts = self.lines(facts).spacing(11).width(Fill);
        self.card(self.say("figures"), None, container(facts).padding([0, 6]))
    }

    fn trend_card(&self) -> View<'_> {
        let Some(trend) = &self.trend else {
            let note = words(
                if self.charted.loading { self.say("loading") } else { "–" },
                13.0,
                theme::FAINT,
            );
            return self.card(self.say("trend"), None, container(note).padding([8, 6]));
        };
        let (word, color) = match trend.trend {
            ta::Trend::StrongUp => ("strongUp", theme::UP),
            ta::Trend::Up => ("up", theme::UP),
            ta::Trend::Mixed => ("mixed", theme::MUTED),
            ta::Trend::Down => ("down", theme::DOWN),
            ta::Trend::StrongDown => ("strongDown", theme::DOWN),
        };
        let all = (trend.up + trend.flat + trend.down).max(1) as f64;
        let lean = (trend.up as f64 - trend.down as f64) / all;
        let count = |count: usize, word: &'static str, color| {
            self.line([
                digits(count.to_string(), 13.0, color).into(),
                words(self.say(word), 12.0, theme::FAINT).into(),
            ])
            .spacing(5)
            .into()
        };
        let counts = [
            count(trend.up, "rising", theme::UP),
            count(trend.flat, "level", theme::MUTED),
            count(trend.down, "falling", theme::DOWN),
        ];
        let readings = trend.oscillators.iter().map(|reading| {
            let color = match reading.lean {
                ta::Lean::Up => theme::UP,
                ta::Lean::Flat => theme::INK,
                ta::Lean::Down => theme::DOWN,
            };
            let value = digits(numbers::fixed(reading.value, 2), 12.5, color);
            let name = words(reading.name.as_str(), 13.0, theme::FAINT);
            self.line([name.into(), space::horizontal().into(), value.into()]).into()
        });
        let dial = column![
            art::dial(lean),
            words(self.say(word), 15.0, color).font(theme::BOLD),
            self.line(counts).spacing(14)
        ]
        .spacing(8)
        .width(Fill)
        .align_x(Alignment::Center);
        let note = words(self.say("trendNote"), 12.0, theme::FAINT).line_height(1.45);
        let body = self
            .lines([dial.into(), self.lines(readings).spacing(9).into(), note.into()])
            .spacing(16);
        self.card(self.say("trend"), None, container(body).padding([0, 6]))
    }

    fn draft(&self, stock: &Stock) -> Draft {
        let price = self.listing(&stock.symbol).map(|listing| {
            let places = symbols::decimals(Some(listing), listing.price);
            numbers::fixed(listing.price, places)
        });
        Draft {
            stock: stock.clone(),
            average: false,
            side: Side::Above,
            price: price.unwrap_or_default(),
            period: 50,
            problem: None,
        }
    }

    // ---- watchlist ----

    fn watchlist(&self) -> View<'_> {
        let current = self.current_list();
        let add = [
            icon(Icon::Plus, 15.0, theme::PAPER_INK),
            text(self.say("addStock")).size(13).font(theme::MEDIUM).into(),
        ];
        let add = button(self.line(add).spacing(7)).padding([7, 12]).style(theme::primary);
        let mut head = vec![strong(self.say("watchlist"), 25.0).into(), space::horizontal().into()];
        if let Some(list) = current {
            if !list.starred {
                let bin =
                    button(icon(Icon::Trash, 16.0, theme::MUTED)).padding(8).style(theme::plain);
                head.push(bin.on_press(Message::AskDelete(list.id)).into());
            }
            head.push(add.on_press(Message::Search(Some(list.id))).into());
        }

        let mut tabs: Vec<View> = self
            .lists
            .iter()
            .map(|list| {
                let here = current.is_some_and(|current| current.id == list.id);
                let label = [
                    text(self.list_name(list)).size(13).into(),
                    digits(list.items.len().to_string(), 12.0, theme::FAINT).into(),
                ];
                let tab =
                    button(self.line(label).spacing(7)).padding([6, 11]).style(theme::pill(here));
                tab.on_press(Message::List(list.id)).into()
            })
            .collect();
        let new = self.line([
            icon(Icon::AddList, 14.0, theme::FAINT),
            words(self.say("NamedLists.newListTitle"), 13.0, theme::FAINT).into(),
        ]);
        tabs.push(
            small(new.spacing(7), Message::NewList(String::new())).style(theme::plain).into(),
        );
        if self.lang == Lang::Ar {
            tabs.reverse();
        }
        let tabs = Row::with_children(tabs).spacing(7).wrap().vertical_spacing(7);

        let body = match current {
            Some(list) if !list.items.is_empty() => self.list_table(list),
            _ => self.empty(Icon::Star, "emptyList", "emptyListText"),
        };
        self.page([self.line(head).spacing(8).into(), tabs.into(), body])
    }

    fn empty<'a>(&'a self, sign: Icon, title: &'static str, note: &'static str) -> View<'a> {
        let content = column![
            icon(sign, 26.0, theme::LINE_STRONG),
            strong(self.say(title), 15.0),
            words(self.say(note), 13.0, theme::FAINT)
        ];
        let content = content.spacing(9).align_x(Alignment::Center);
        container(content).center_x(Fill).padding(64).style(theme::card).into()
    }

    fn list_table<'a>(&'a self, list: &'a List) -> View<'a> {
        let wide = self.width() > 820.0;
        let title = |key: &'static str, width: Length, end: bool| -> View<'a> {
            let side = if end { self.end() } else { self.start() };
            container(words(self.say(key), 12.0, theme::FAINT)).width(width).align_x(side).into()
        };
        let mut heads = vec![
            title("name", Fill, false),
            title("today", 100.into(), false),
            title("price", 116.into(), true),
            title("change", 88.into(), true),
        ];
        if wide {
            heads.push(title("yearRange", 170.into(), false));
        }
        heads.push(space().width(76).into());
        let heads =
            container(self.line(heads).spacing(16)).padding(Padding::from([0, 8]).bottom(4));

        let rows = list.items.iter().map(|(symbol, name)| {
            let name = symbols::tidy(symbol, name);
            let stock = Stock { symbol: symbol.clone(), name: name.to_owned() };
            let listing = self.listing(symbol);
            let room = self.width() - if wide { 690.0 } else { 520.0 };
            let label = self.lines([
                words(theme::fit(name, 14.0, room.max(90.0)), 14.0, theme::INK)
                    .font(theme::MEDIUM)
                    .wrapping(text::Wrapping::None)
                    .into(),
                digits(symbols::short(symbol), 12.0, theme::FAINT).into(),
            ]);
            let who =
                self.line([art::logo(symbol, name, 34.0), label.spacing(2).into()]).spacing(12);
            let mut items = vec![
                container(who).width(Fill).align_x(self.start()).into(),
                self.owned_spark(symbol, listing, 100.0),
                container(digits(listing.map_or("–".into(), money), 14.0, theme::INK))
                    .width(116)
                    .align_x(self.end())
                    .into(),
                container(listing.map(|listing| chip(listing.percent, 12.0)))
                    .width(88)
                    .align_x(self.end())
                    .into(),
            ];
            if wide {
                let range = listing.and_then(|listing| {
                    Some(art::between(listing.year_low?, listing.price, listing.year_high?))
                });
                items.push(container(range).width(170).into());
            }
            let bell = button(icon(Icon::Bell, 15.0, theme::FAINT)).padding(8).style(theme::plain);
            let bell =
                bell.on_press_maybe(can_alert(symbol).then(|| Message::Draft(self.draft(&stock))));
            let remove =
                button(icon(Icon::Close, 15.0, theme::FAINT)).padding(8).style(theme::plain);
            items.push(
                self.line([bell.into(), remove.on_press(Message::Remove(stock.clone())).into()])
                    .spacing(4)
                    .width(76)
                    .into(),
            );
            let row =
                button(self.line(items).spacing(16)).padding([9, 8]).width(Fill).style(theme::row);
            row.on_press(Message::Go(Page::Stock(stock))).into()
        });
        let rows = std::iter::once(heads.into()).chain(rows);
        container(self.lines(rows).spacing(2)).padding(12).width(Fill).style(theme::card).into()
    }

    // ---- alerts ----

    fn alert_list(&self) -> View<'_> {
        let head = self.lines([
            strong(self.say("alerts"), 25.0).into(),
            words(self.say("alertNote"), 13.0, theme::FAINT).into(),
        ]);
        let body = if self.alerts.is_empty() {
            self.empty(Icon::Bell, "noAlerts", "noAlertsText")
        } else {
            let rows = self.alerts.iter().map(|alert| self.alert_row(alert));
            container(self.lines(rows).spacing(2)).padding(12).width(Fill).style(theme::card).into()
        };
        self.page([head.spacing(6).into(), body])
    }

    fn alert_row<'a>(&'a self, alert: &'a Alert) -> View<'a> {
        let listing = self.listing(&alert.symbol);
        let show = |value: f64| match listing {
            Some(listing) => money(&Listing { price: value, ..listing.clone() }),
            None => numbers::amount(value, symbols::decimals(None, value)),
        };
        let condition = match alert.condition {
            Condition::Price(side, target) => {
                let key =
                    if side == Side::Above { "AlertsPanel.above" } else { "AlertsPanel.below" };
                self.lang.f(key, &[("price", show(target).into())])
            }
            Condition::Average(side, period, average) => {
                let key = if side == Side::Above {
                    "AlertsPanel.aboveSma"
                } else {
                    "AlertsPanel.belowSma"
                };
                self.lang.f(
                    key,
                    &[("price", show(average).into()), ("period", (period as usize).into())],
                )
            }
        };
        let now = Utc::now().timestamp();
        let (state, color) = match alert.triggered {
            Some((_, price)) => {
                (self.say("wentOffAt").replace("{price}", &show(price)), theme::BRAND)
            }
            None if alert.expires_at <= now => {
                (self.say("AlertsPanel.status.expired").to_owned(), theme::FAINT)
            }
            None => (self.say("AlertsPanel.status.watching").to_owned(), theme::MUTED),
        };
        let name = match rustystock::tickers::find(&alert.symbol) {
            Some(ticker) => &ticker.name,
            None => listing.map_or(symbols::short(&alert.symbol), |listing| {
                symbols::tidy(&alert.symbol, &listing.name)
            }),
        };
        let sign = if alert.triggered.is_some() { Icon::BellRing } else { Icon::Bell };
        let label = self.lines([
            words(name, 14.0, theme::INK).font(theme::MEDIUM).into(),
            words(condition, 13.0, theme::MUTED).into(),
        ]);
        let remove = button(icon(Icon::Close, 15.0, theme::FAINT)).padding(8).style(theme::plain);
        let items = [
            art::logo(&alert.symbol, name, 34.0),
            label.spacing(2).width(Fill).into(),
            self.line([icon(sign, 14.0, color), words(state, 13.0, color).into()])
                .spacing(7)
                .into(),
            container(digits(listing.map_or("–".into(), money), 14.0, theme::INK))
                .width(120)
                .align_x(self.end())
                .into(),
            remove.on_press(Message::DeleteAlert(alert.id)).into(),
        ];
        let stock = Stock { symbol: alert.symbol.clone(), name: name.to_owned() };
        let row =
            button(self.line(items).spacing(14)).padding([9, 8]).width(Fill).style(theme::row);
        row.on_press(Message::Go(Page::Stock(stock))).into()
    }

    // ---- dialogs ----

    fn dialog<'a>(&'a self, dialog: &'a Dialog) -> View<'a> {
        match dialog {
            Dialog::Search { query, hits, picked, busy, .. } => {
                let field = text_input(self.say("SearchCommand.placeholder"), query)
                    .id(FIELD)
                    .on_input(Message::Query)
                    .on_submit(Message::PickCurrent)
                    .padding(0)
                    .size(16)
                    .align_x(self.start())
                    .style(theme::bare_input);
                let field =
                    self.line([icon(Icon::Search, 18.0, theme::FAINT), field.into()]).spacing(12);
                let rows = hits.iter().take(10).enumerate().map(|(at, hit)| {
                    let label = [
                        art::logo(&hit.symbol, &hit.name, 28.0),
                        container(
                            words(
                                theme::fit(symbols::tidy(&hit.symbol, &hit.name), 14.0, 330.0),
                                14.0,
                                theme::INK,
                            )
                            .wrapping(text::Wrapping::None),
                        )
                        .width(Fill)
                        .align_x(self.start())
                        .into(),
                        words(hit.exchange.as_str(), 12.0, theme::FAINT).into(),
                        digits(symbols::short(&hit.symbol), 12.0, theme::MUTED).into(),
                    ];
                    let row = button(self.line(label).spacing(12)).padding([7, 10]).width(Fill);
                    row.style(theme::nav(at == *picked)).on_press(Message::Pick(at)).into()
                });
                let body: View = if hits.is_empty() && !busy {
                    let none =
                        self.lang.f("SearchCommand.noMatch", &[("query", query.as_str().into())]);
                    container(words(none, 13.0, theme::FAINT)).padding([18, 10]).into()
                } else {
                    self.lines(rows).spacing(1).into()
                };
                let content = self.lines([
                    container(field).padding([15, 18]).into(),
                    rule::horizontal(1).style(theme::separator).into(),
                    container(body).padding(8).into(),
                    rule::horizontal(1).style(theme::separator).into(),
                    container(words(self.say("pick"), 12.0, theme::FAINT)).padding([10, 18]).into(),
                ]);
                container(content).width(580).height(Shrink).style(theme::dialog).into()
            }
            Dialog::Alert(draft) => self.alert_dialog(draft),
            Dialog::NewList { name, problem } => {
                let field = text_input(self.say("NamedLists.listName"), name)
                    .id(FIELD)
                    .on_input(Message::NewList);
                let field =
                    field.on_submit(Message::CreateList).padding(10).size(14).style(theme::input);
                self.form(
                    self.say("NamedLists.newListTitle"),
                    [field.into()],
                    *problem,
                    "NamedLists.create",
                    Message::CreateList,
                )
            }
            Dialog::DeleteList(id) => {
                let name = self
                    .lists
                    .iter()
                    .find(|list| list.id == *id)
                    .map_or("", |list| self.list_name(list));
                let ask = self.lang.f("NamedLists.deleteConfirm", &[("list", name.into())]);
                let ask = words(ask, 14.0, theme::MUTED).line_height(1.5);
                self.form(
                    self.say("delete"),
                    [ask.into()],
                    None,
                    "NamedLists.delete",
                    Message::DeleteList(*id),
                )
            }
        }
    }

    fn form<'a>(
        &'a self,
        title: impl text::IntoFragment<'a>,
        fields: impl IntoIterator<Item = View<'a>>,
        problem: Option<&'static str>,
        yes: &'static str,
        message: Message,
    ) -> View<'a> {
        let mut content = vec![strong(title, 17.0).into()];
        content.extend(fields);
        if let Some(problem) = problem {
            content.push(words(self.explain(problem), 13.0, theme::DOWN).into());
        }
        let no =
            button(text(self.say("Common.cancel")).size(13)).padding([8, 14]).style(theme::plain);
        let yes = button(text(self.say(yes)).size(13).font(theme::MEDIUM))
            .padding([8, 16])
            .style(theme::primary);
        let buttons = [
            space::horizontal().into(),
            no.on_press(Message::Close).into(),
            yes.on_press(message).into(),
        ];
        content.push(self.line(buttons).spacing(8).into());
        container(self.lines(content).spacing(16))
            .width(420)
            .padding(22)
            .style(theme::dialog)
            .into()
    }

    fn alert_dialog<'a>(&'a self, draft: &'a Draft) -> View<'a> {
        let choice = |name: &'a str, here: bool, new: Draft| -> View<'a> {
            let label = text(name).size(13).center().width(Fill);
            button(label)
                .padding([7, 10])
                .width(Fill)
                .style(theme::pill(here))
                .on_press(Message::Draft(new))
                .into()
        };
        let with = |change: &dyn Fn(&mut Draft)| {
            let mut new = Draft { problem: None, ..draft.clone() };
            change(&mut new);
            new
        };
        let kinds = [
            choice(
                self.say("CreateAlertModal.typePrice"),
                !draft.average,
                with(&|d| d.average = false),
            ),
            choice(
                self.say("CreateAlertModal.typeSma"),
                draft.average,
                with(&|d| d.average = true),
            ),
        ];
        let (above, below) = if draft.average {
            ("CreateAlertModal.crossesAbove", "CreateAlertModal.crossesBelow")
        } else {
            ("CreateAlertModal.risesAbove", "CreateAlertModal.fallsBelow")
        };
        let sides = [
            choice(self.say(above), draft.side == Side::Above, with(&|d| d.side = Side::Above)),
            choice(self.say(below), draft.side == Side::Below, with(&|d| d.side = Side::Below)),
        ];
        let listing = self.listing(&draft.stock.symbol);
        let who = self.line([
            art::logo(&draft.stock.symbol, &draft.stock.name, 26.0),
            words(theme::fit(&draft.stock.name, 14.0, 210.0), 14.0, theme::INK)
                .font(theme::MEDIUM)
                .into(),
            space::horizontal().into(),
            digits(listing.map_or("–".into(), money), 14.0, theme::MUTED).into(),
        ]);
        let last: View = if draft.average {
            let periods = PERIODS.map(|period| {
                let name = text(period.to_string()).size(13).center().width(Fill);
                let new = with(&|d| d.period = period);
                button(name)
                    .padding([7, 10])
                    .width(Fill)
                    .style(theme::pill(period == draft.period))
                    .on_press(Message::Draft(new))
                    .into()
            });
            self.lines([
                words(self.say("CreateAlertModal.smaPeriodLabel"), 13.0, theme::FAINT).into(),
                self.line(periods).spacing(8).into(),
            ])
            .spacing(7)
            .into()
        } else {
            let old = draft.clone();
            let field = text_input("0.00", &draft.price)
                .id(FIELD)
                .on_input(move |price| {
                    Message::Draft(Draft { price, problem: None, ..old.clone() })
                })
                .on_submit(Message::SetAlert)
                .font(theme::MONO)
                .padding(10)
                .size(15)
                .style(theme::input);
            self.lines([
                words(self.say("CreateAlertModal.targetPrice"), 13.0, theme::FAINT).into(),
                field.into(),
            ])
            .spacing(7)
            .into()
        };
        let fields = [
            who.spacing(10).into(),
            self.line(kinds).spacing(8).into(),
            self.line(sides).spacing(8).into(),
            last,
        ];
        self.form(
            self.say("CreateAlertModal.kicker"),
            fields,
            draft.problem,
            "setAlert",
            Message::SetAlert,
        )
    }
}

/// "37.2M", "31.71B".
fn many(count: f64) -> String {
    match numbers::market_cap(count).filter(|_| count >= 999.95e6) {
        Some(text) => text.trim_start_matches('$').to_owned(),
        None => numbers::compact(count as i64),
    }
}

/// "3.21T USD".
fn worth(listing: &Listing) -> Option<String> {
    let value = listing.market_cap.filter(|value| *value > 0.0)?;
    if listing.currency == "USD" {
        return numbers::market_cap(value);
    }
    let currency = &listing.currency;
    Some(format!("{} {currency}", many(value)))
}

pub fn dot<'a>(color: Color) -> View<'a> {
    container(space().width(7).height(7)).style(theme::chip(color)).into()
}

pub fn thin() -> scrollable::Direction {
    let bar = scrollable::Scrollbar::new().width(8).margin(2).scroller_width(5);
    scrollable::Direction::Vertical(bar)
}
