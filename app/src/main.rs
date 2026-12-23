//! RustyStock as a program of its own: a native window drawn by the processor, with no browser
//! inside. The prices, lists and alerts come from the same library as the website.
#![cfg_attr(windows, windows_subsystem = "windows")]

mod art;
mod chart;
mod data;
mod extras;
mod heat;
mod keys;
mod panel;
mod symbols;
mod ta;
mod theme;
mod view;
mod words;

use chart::{Bar, Chart, Line, Pane, Shown, Values};
use chrono::{DateTime, Utc};
use data::{Core, INDEX, Range, Refusal, Settings, Study, Wish};
use extras::{Extra, Extras, Summary};
use iced::{
    Event, Point, Size, Subscription, Task, event, keyboard,
    keyboard::key::Named,
    time::{Duration, Instant},
    widget::{
        operation::{focus, focus_next, focus_previous, select_all, snap_to},
        scrollable::RelativeOffset,
    },
    window,
};
use keys::Keys;
use panel::{Did, Panel};
use rustystock::{
    db::{Alert, List},
    market::{Article, Company, Hit, Listing},
    markets::{self, MARKETS},
    messages::Lang,
    sma::Side,
};
use std::{
    collections::HashMap,
    path::PathBuf,
    sync::atomic::{AtomicU32, Ordering::Relaxed},
};
use words::say;

/// Windows' own keeps most of what was freed, and the memory taken doubles with use.
#[global_allocator]
static MEMORY: mimalloc::MiMalloc = mimalloc::MiMalloc;

/// Runs what waits for the network. One thread is plenty: each keeps memory of its own.
struct Waiting(tokio::runtime::Runtime);

impl iced::Executor for Waiting {
    fn new() -> std::io::Result<Self> {
        let mut runtime = tokio::runtime::Builder::new_multi_thread();
        runtime.worker_threads(1).max_blocking_threads(4).enable_all().build().map(Self)
    }

    fn spawn(&self, future: impl Future<Output = ()> + Send + 'static) {
        drop(self.0.spawn(future));
    }

    fn enter<R>(&self, run: impl FnOnce() -> R) -> R {
        let _inside = self.0.enter();
        run()
    }

    fn block_on<T>(&self, future: impl Future<Output = T>) -> T {
        self.0.block_on(future)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Stock {
    /// Ours, as kept in lists.
    pub symbol: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Page {
    Markets,
    Heatmap,
    Lists,
    Alerts,
    Stock(Stock),
}

#[derive(Debug, Clone)]
pub enum Dialog {
    Search { query: String, hits: Vec<Hit>, picked: usize, busy: bool, into: Option<i64> },
    Alert(Draft),
    NewList { name: String, problem: Option<Refusal> },
    DeleteList(i64),
}

/// An alert being filled in.
#[derive(Debug, Clone)]
pub struct Draft {
    pub stock: Stock,
    pub average: bool,
    pub side: Side,
    pub price: String,
    pub period: u32,
    pub problem: Option<Refusal>,
}

/// A line's name on the chart, its color and its values.
pub struct Label {
    pub name: String,
    pub color: &'static str,
    pub values: Values,
    /// Which part of the chart it is in.
    pub pane: usize,
}

/// What the chart is of, and what came for it.
#[derive(Default)]
pub struct Charted {
    of: Option<(String, Range)>,
    at: Option<Instant>,
    pub loading: bool,
    pub bars: Vec<Bar>,
    pub start: usize,
    pub labels: Vec<Label>,
}

pub struct App {
    core: Core,
    folder: PathBuf,
    pub settings: Settings,
    pub lang: Lang,
    pub page: Page,
    back: Vec<Page>,
    window: window::Id,
    /// Of the page, in its own units: a larger zoom makes it smaller.
    pub size: Size,
    zoom: f32,
    /// The screen's pixels for each of the system's units.
    scale: f32,
    focused: bool,
    keys: Keys,
    panel: Panel,
    /// By Yahoo's symbols.
    pub quotes: HashMap<String, Listing>,
    pub courses: HashMap<String, Vec<f64>>,
    courses_at: Option<Instant>,
    index_at: Option<Instant>,
    pub fresh: Option<DateTime<Utc>>,
    pub failing: bool,
    pub lists: Vec<List>,
    pub list: Option<i64>,
    pub alerts: Vec<Alert>,
    /// The tile whose chart the markets page shows, and the table under it.
    pub pulse: usize,
    pub table: usize,
    pub day: Range,
    pub chart: Chart,
    pub charted: Charted,
    pub trend: Option<ta::Technicals>,
    pub company: Option<Company>,
    pub news: Vec<Article>,
    news_of: String,
    extras: Extras,
    pub news_loading: bool,
    pub tiles: Vec<heat::Group>,
    pub tile: Option<heat::Tile>,
    pub dialog: Option<Dialog>,
    pub notice: Option<(u64, String, bool)>,
    notices: u64,
}

#[derive(Debug, Clone)]
pub enum Message {
    Chart(chart::Input),
    Frame,
    Window(window::Id, window::Event),
    /// How large the page really is, after everything on it changed size.
    Sized(Size),
    /// How large the screen is.
    Screen(Size),
    Key(window::Id, Key),
    Zoom(Zoom),
    /// Opens the window for the keys.
    Keys,
    Panel(Did),
    Extra(String, Extra),
    Summarize,
    Go(Page),
    Back,
    Market(usize),
    Pulse(usize),
    Table(usize),
    Range(Range),
    Study(Study),
    Lang(Lang),
    Refresh,
    Prices(Option<Vec<Listing>>),
    Courses(HashMap<String, Vec<f64>>),
    Bars(String, Range, Option<Vec<Bar>>),
    /// A year of days for the trend, when the chart shows something else.
    Days(String, Option<Vec<Bar>>),
    Company(String, Option<Company>),
    News(String, Vec<Article>),
    Lists(Vec<List>),
    List(i64),
    Alerts(Vec<Alert>),
    CheckAlerts,
    Checked(usize),
    Heat(heat::Did),
    Search(Option<i64>),
    Query(String),
    Hits(String, Vec<Hit>),
    Pick(usize),
    PickCurrent,
    Star(Stock),
    Remove(Stock),
    Draft(Draft),
    SetAlert,
    AlertSet(Result<(), Refusal>),
    DeleteAlert(i64),
    NewList(String),
    CreateList,
    ListCreated(Result<i64, Refusal>),
    AskDelete(i64),
    DeleteList(i64),
    Close,
    Changed(Result<(), Refusal>),
    Visit(String),
    Told(String, bool),
    Forget(u64),
    Nothing,
}

#[derive(Debug, Clone, Copy)]
pub enum Zoom {
    In,
    Out,
    /// Back to what suits the window.
    Usual,
}

/// How large things can be.
const ZOOMS: [f32; 6] = [0.85, 1.0, 1.15, 1.3, 1.5, 1.75];

/// The narrowest and lowest page that still has room for everything.
const LEAST: Size = Size::new(940.0, 600.0);

/// How large to show things in a window of this size: larger on a full HD screen, where the
/// usual size is small, and never so large that things no longer fit beside each other.
fn zoom_for(window: Size, chosen: Option<f32>) -> f32 {
    let usual = if window.width >= 2200.0 && window.height >= 1100.0 {
        1.3
    } else if window.width >= 1600.0 && window.height >= 800.0 {
        1.15
    } else {
        1.0
    };
    chosen.unwrap_or(usual).min((window.width / LEAST.width).max(1.0))
}

#[derive(Debug, Clone)]
pub enum Key {
    Search,
    Escape,
    Up,
    Down,
    Back,
    Refresh,
    Page(usize),
    /// Letters from before the search field had the cursor.
    Typed(String),
    /// To the next field, or the one before.
    Tab(bool),
    Zoom(Zoom),
    Keys,
}

/// The part that scrolls, to put it back at its top.
pub const PAGE: &str = "page";

/// The search field, to put the cursor in it.
pub const FIELD: &str = "field";

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let folder = data::folder();
    let settings = data::settings(&folder);
    let keys = keys::load(&folder);
    let opened = tokio::runtime::Builder::new_current_thread().enable_all().build()?;
    let (core, lang) = opened
        .block_on(Core::open(&folder, &keys))
        .map_err(|error| format!("{}: {error}", folder.display()))?;

    let start =
        move || App::new(core.clone(), folder.clone(), settings.clone(), keys.clone(), lang);
    let mut app = iced::daemon(start, App::update, App::window)
        .title(App::title)
        .theme(|_: &App, _| theme::theme())
        .scale_factor(|app: &App, _| app.zoom)
        .subscription(App::subscription)
        .executor::<Waiting>()
        .default_font(theme::SANS);
    for font in theme::FONTS {
        app = app.font(font);
    }
    Ok(app.run()?)
}

/// The zoom of the window about to open, in hundredths. What finds its place on the screen can
/// carry nothing with it.
static OPENING: AtomicU32 = AtomicU32::new(100);

/// Opens a window of this size, in the units of a page with this zoom, amid the screen.
fn open(size: Size, least: Size, zoom: f32) -> (window::Id, Task<window::Id>) {
    OPENING.store((zoom * 100.0).round() as u32, Relaxed);
    window::open(window::Settings {
        size,
        min_size: Some(least),
        // `Centered` takes the size for the system's, and puts a larger page off the middle.
        position: window::Position::SpecificWith(|page, screen| {
            let zoom = OPENING.load(Relaxed) as f32 / 100.0;
            let middle = |page: f32, screen: f32| ((screen - page * zoom) / 2.0).max(0.0);
            Point::new(middle(page.width, screen.width), middle(page.height, screen.height))
        }),
        icon: window::icon::from_rgba(include_bytes!("../icon.rgba").to_vec(), 64, 64).ok(),
        exit_on_close_request: false,
        ..window::Settings::default()
    })
}

impl App {
    fn new(
        core: Core,
        folder: PathBuf,
        settings: Settings,
        keys: Keys,
        lang: Lang,
    ) -> (Self, Task<Message>) {
        let size = Size::new(settings.width, settings.height);
        let zoom = zoom_for(size, settings.zoom);
        let size = size * (1.0 / zoom);
        let (window, opened) = open(size, LEAST, zoom);
        let mut app = Self {
            page: Page::Markets,
            back: vec![],
            window,
            size,
            zoom,
            scale: 1.0,
            focused: true,
            keys,
            panel: Panel::new(),
            quotes: HashMap::new(),
            courses: HashMap::new(),
            courses_at: None,
            index_at: None,
            fresh: None,
            failing: false,
            lists: vec![],
            list: None,
            alerts: vec![],
            pulse: 0,
            table: 0,
            day: Range::Day,
            chart: Chart::new().expect("the chart library is part of the program"),
            charted: Charted::default(),
            trend: None,
            company: None,
            news: vec![],
            news_of: String::new(),
            extras: Extras::default(),
            news_loading: false,
            tiles: vec![],
            tile: None,
            dialog: None,
            notice: None,
            notices: 0,
            core,
            folder,
            settings,
            lang,
        };
        let ready = Task::batch([
            app.load_lists(),
            app.load_alerts(),
            app.arrive(),
            opened.then(|id| {
                let scale = window::scale_factor(id)
                    .map(move |scale| Message::Window(id, window::Event::Rescaled(scale)));
                let screen = window::monitor_size(id)
                    .map(|size| size.map_or(Message::Nothing, Message::Screen));
                Task::batch([scale, screen])
            }),
        ]);
        (app, ready)
    }

    fn window(&self, id: window::Id) -> iced::Element<'_, Message> {
        if self.panel.window == Some(id) { self.panel() } else { self.view() }
    }

    fn title(&self, id: window::Id) -> String {
        if self.panel.window == Some(id) {
            return format!("{} · RustyStock", self.say("keys"));
        }
        match &self.page {
            Page::Stock(stock) => format!("{} · RustyStock", stock.name),
            _ => "RustyStock".into(),
        }
    }

    fn subscription(&self) -> Subscription<Message> {
        let pause = Duration::from_secs(if self.focused { 15 } else { 60 });
        let mut all = vec![
            iced::time::every(pause).map(|_| Message::Refresh),
            iced::time::every(Duration::from_secs(60)).map(|_| Message::CheckAlerts),
            event::listen_with(hear),
        ];
        if self.chart.is_moving() {
            all.push(iced::time::every(Duration::from_millis(16)).map(|_| Message::Frame));
        }
        Subscription::batch(all)
    }

    // ---- what is on screen ----

    pub fn say(&self, key: &'static str) -> &'static str {
        say(self.lang, key)
    }

    pub fn market(&self) -> &'static markets::Market {
        markets::market(Some(&self.settings.market))
    }

    /// The four tiles of the market in view.
    pub fn tiles_of_market(&self) -> impl Iterator<Item = Stock> + use<> {
        let tiles = symbols::pulse(self.market());
        tiles.into_iter().map(|(symbol, name)| Stock { symbol, name })
    }

    /// What the chart should be of.
    pub fn subject(&self) -> Option<Stock> {
        match &self.page {
            Page::Stock(stock) => Some(stock.clone()),
            Page::Markets => self.tiles_of_market().nth(self.pulse),
            _ => None,
        }
    }

    pub fn range(&self) -> Range {
        if matches!(self.page, Page::Stock(_)) { self.settings.range } else { self.day }
    }

    pub fn has(&self, study: Study) -> bool {
        self.settings.studies.contains(&study)
    }

    pub fn listing(&self, symbol: &str) -> Option<&Listing> {
        self.quotes.get(&symbols::yahoo(symbol)?)
    }

    pub fn course(&self, symbol: &str) -> &[f64] {
        let found = symbols::yahoo(symbol).and_then(|yahoo| self.courses.get(&yahoo));
        found.map_or(&[], Vec::as_slice)
    }

    pub fn current_list(&self) -> Option<&List> {
        let chosen = self.lists.iter().find(|list| Some(list.id) == self.list);
        chosen.or_else(|| self.lists.iter().find(|list| list.starred))
    }

    pub fn is_starred(&self, symbol: &str) -> bool {
        self.lists.iter().any(|list| list.starred && list.items.iter().any(|(s, _)| s == symbol))
    }

    pub fn can_go_back(&self) -> bool {
        !self.back.is_empty()
    }

    fn has_index(&self) -> bool {
        self.settings.market == "us" && matches!(self.page, Page::Markets | Page::Heatmap)
    }

    /// The names of the tables on the markets page. The first two are the index's extremes.
    pub fn tables(&self) -> Vec<String> {
        let extremes = [self.say("gainers"), self.say("losers")].map(str::to_owned);
        let groups = self.market().groups.iter().map(|group| self.group_name(&group.title));
        let extremes = extremes.into_iter().filter(|_| self.settings.market == "us");
        extremes.chain(groups).collect()
    }

    fn group_name(&self, title: &str) -> String {
        let key = format!("Markets.groups.{}", rustystock::messages::message_key(title));
        self.lang.find(&key).unwrap_or(title).to_owned()
    }

    pub fn rows(&self) -> Vec<Stock> {
        const MOST: usize = 6;
        let extremes = if self.settings.market == "us" { 2 } else { 0 };
        if self.table >= extremes {
            let group = self.market().groups.get(self.table - extremes);
            let listed = group.into_iter().flat_map(|group| &group.symbols).take(MOST);
            return listed
                .map(|(symbol, name)| Stock { symbol: symbols::own(symbol), name: name.clone() })
                .collect();
        }
        let mut all: Vec<_> = INDEX
            .iter()
            .filter_map(|(yahoo, ticker)| Some((self.quotes.get(yahoo)?.percent, ticker)))
            .collect();
        all.sort_by(|a, b| b.0.total_cmp(&a.0));
        if self.table == 1 {
            all.reverse();
        }
        let named = |(_, ticker): (f64, &rustystock::tickers::Ticker)| Stock {
            symbol: ticker.symbol.clone(),
            name: ticker.name.clone(),
        };
        all.into_iter().take(MOST).map(|(percent, ticker)| named((percent, *ticker))).collect()
    }

    /// Everything with a line of its own on screen.
    fn in_view(&self) -> Vec<String> {
        let mut all: Vec<String> = vec![];
        if let Some(list) = self.current_list() {
            all.extend(list.items.iter().map(|(symbol, _)| symbol.clone()));
        }
        match &self.page {
            Page::Markets => {
                all.extend(self.tiles_of_market().map(|stock| stock.symbol));
                all.extend(self.rows().into_iter().map(|stock| stock.symbol));
            }
            Page::Stock(stock) => all.push(stock.symbol.clone()),
            Page::Alerts => all.extend(self.alerts.iter().map(|alert| alert.symbol.clone())),
            Page::Heatmap | Page::Lists => {}
        }
        let mut all: Vec<String> = all.iter().filter_map(|symbol| symbols::yahoo(symbol)).collect();
        all.sort();
        all.dedup();
        all
    }

    fn draw_tiles(&mut self) {
        if self.page != Page::Heatmap {
            return;
        }
        let tile = |yahoo: &str, symbol: &str, name: &str| {
            let listing = self.quotes.get(yahoo)?;
            Some(heat::Tile {
                symbol: symbol.to_owned(),
                name: name.to_owned(),
                label: symbols::short(symbol).to_owned(),
                value: listing.market_cap,
                percent: listing.percent,
            })
        };
        let mut groups: Vec<heat::Group> = vec![];
        if self.settings.market == "us" {
            for (yahoo, ticker) in INDEX.iter() {
                let Some(tile) = tile(yahoo, &ticker.symbol, &ticker.name) else { continue };
                match groups.iter_mut().find(|group| group.name == ticker.sector) {
                    Some(group) => group.tiles.push(tile),
                    None => {
                        groups.push(heat::Group { name: ticker.sector.clone(), tiles: vec![tile] })
                    }
                }
            }
        } else {
            for group in &self.market().groups {
                let tiles = group.symbols.iter().filter_map(|(symbol, name)| {
                    let own = symbols::own(symbol);
                    let mut tile = tile(&symbols::yahoo(symbol)?, &own, name)?;
                    // Numbers say nothing in Riyadh, so tiles there carry names.
                    if tile.label.bytes().all(|b| b.is_ascii_digit()) {
                        tile.label.clone_from(name);
                    }
                    Some(tile)
                });
                groups.push(heat::Group {
                    name: self.group_name(&group.title),
                    tiles: tiles.collect(),
                });
            }
        }
        groups.retain(|group| !group.tiles.is_empty());
        self.tiles = groups;
    }

    // ---- asking for things ----

    fn load_lists(&self) -> Task<Message> {
        Task::perform(self.core.clone().lists(), Message::Lists)
    }

    fn load_alerts(&self) -> Task<Message> {
        Task::perform(self.core.clone().alerts(), Message::Alerts)
    }

    /// A page was opened, or its market changed.
    fn arrive(&mut self) -> Task<Message> {
        self.tile = None;
        self.draw_tiles();
        let top = snap_to(PAGE, RelativeOffset::START);
        Task::batch([
            top,
            self.refresh(),
            self.load_chart(),
            self.load_news(),
            self.load_company(),
            self.load_extras(),
        ])
    }

    /// The keys changed: asks again for what they have a say in.
    fn use_keys(&mut self) -> Task<Message> {
        self.core = self.core.with(&self.keys);
        self.news_of.clear();
        Task::batch([self.refresh(), self.load_news(), self.load_company(), self.load_extras()])
    }

    fn refresh(&mut self) -> Task<Message> {
        let old = |at: Option<Instant>, seconds: u64| {
            at.is_none_or(|at| at.elapsed().as_secs() >= seconds)
        };
        let lines = self.in_view();
        let mut wanted = lines.clone();
        if self.page == Page::Heatmap && self.settings.market != "us" {
            let listed = self.market().groups.iter().flat_map(|group| &group.symbols);
            wanted.extend(listed.filter_map(|(symbol, _)| symbols::yahoo(symbol)));
        }
        if self.has_index() && old(self.index_at, 55) {
            self.index_at = Some(Instant::now());
            wanted.extend(INDEX.iter().map(|(yahoo, _)| yahoo.clone()));
        }
        wanted.sort();
        wanted.dedup();

        let mut tasks = vec![self.load_courses(lines)];
        if !wanted.is_empty() {
            let open = match &self.page {
                Page::Stock(stock) => Some(stock.symbol.clone()),
                _ => None,
            };
            tasks.push(Task::perform(self.core.clone().board(wanted, open), Message::Prices));
        }
        let pause = if self.range().is_intraday() { 60 } else { 300 };
        if self.charted.of.is_some() && self.subject().is_some() && old(self.charted.at, pause) {
            tasks.push(self.ask_bars());
        }
        Task::batch(tasks)
    }

    fn load_courses(&mut self, mut lines: Vec<String>) -> Task<Message> {
        if self.courses_at.is_some_and(|at| at.elapsed().as_secs() < 180) {
            lines.retain(|yahoo| !self.courses.contains_key(yahoo));
        } else {
            self.courses_at = Some(Instant::now());
        }
        if lines.is_empty() {
            return Task::none();
        }
        Task::perform(self.core.clone().courses(lines), Message::Courses)
    }

    fn load_chart(&mut self) -> Task<Message> {
        let wanted =
            self.subject().and_then(|stock| Some((symbols::yahoo(&stock.symbol)?, self.range())));
        if wanted.is_none() || wanted == self.charted.of {
            // The same prices can need other lines: the markets page has none.
            self.draw_chart(false);
            return Task::none();
        }
        let same =
            matches!((&wanted, &self.charted.of), (Some((new, _)), Some((old, _))) if new == old);
        if !same {
            self.trend = None;
        }
        self.charted = Charted { of: wanted, loading: true, ..Charted::default() };
        self.ask_bars()
    }

    fn ask_bars(&mut self) -> Task<Message> {
        let Some((yahoo, range)) = self.charted.of.clone() else { return Task::none() };
        self.charted.at = Some(Instant::now());
        let asked = yahoo.clone();
        let bars = Task::perform(self.core.clone().bars(yahoo.clone(), range), move |bars| {
            Message::Bars(asked.clone(), range, bars)
        });
        if range.is_daily() || self.trend.is_some() || !matches!(self.page, Page::Stock(_)) {
            return bars;
        }
        let asked = yahoo.clone();
        let days = Task::perform(self.core.clone().bars(yahoo, Range::Year), move |bars| {
            Message::Days(asked.clone(), bars)
        });
        Task::batch([bars, days])
    }

    fn load_company(&mut self) -> Task<Message> {
        self.company = None;
        let Page::Stock(stock) = &self.page else { return Task::none() };
        let price = self.listing(&stock.symbol).map(|listing| listing.price);
        let symbol = stock.symbol.clone();
        Task::perform(self.core.clone().company(symbol.clone(), price), move |company| {
            Message::Company(symbol.clone(), company)
        })
    }

    fn load_news(&mut self) -> Task<Message> {
        let (of, symbol, searches) = match &self.page {
            Page::Markets => {
                // Yahoo finds news by symbol; for whole phrases it has none.
                let search = match self.settings.market.as_str() {
                    "in" => "^NSEI",
                    "de" => "^GDAXI",
                    "ca" => "^GSPTSE",
                    "au" => "^AXJO",
                    "pl" => "^STOXX50E",
                    "crypto" => "bitcoin",
                    "fx" => "EURUSD=X",
                    _ => "^GSPC",
                };
                (search.to_owned(), None, vec![search.to_owned()])
            }
            Page::Stock(stock) => {
                let symbol = stock.symbol.clone();
                let searches = symbols::yahoo(&symbol).into_iter().chain([stock.name.clone()]);
                (symbol.clone(), Some(symbol), searches.collect())
            }
            _ => return Task::none(),
        };
        if of == self.news_of && !self.news.is_empty() {
            return Task::none();
        }
        self.news_of.clone_from(&of);
        self.news.clear();
        self.extras.summary = Summary::None;
        self.news_loading = true;
        Task::perform(self.core.clone().news(symbol, searches), move |news| {
            Message::News(of.clone(), news)
        })
    }

    /// Takes the newest price into the chart's last bar.
    fn follow(&mut self) -> bool {
        let charted = &mut self.charted;
        let listing = charted.of.as_ref().and_then(|(yahoo, _)| self.quotes.get(yahoo));
        let Some((listing, bar)) = listing.zip(charted.bars.last_mut()) else { return false };
        let price = listing.price;
        let moved = bar.close != price;
        (bar.close, bar.high, bar.low) = (price, bar.high.max(price), bar.low.min(price));
        moved
    }

    /// Puts the prices on the chart, with the lines asked for.
    fn draw_chart(&mut self, keep: bool) {
        if self.charted.bars.is_empty() {
            return;
        }
        let range = self.range();
        let bars = std::mem::take(&mut self.charted.bars);
        let closes: Vec<f64> = bars.iter().map(|bar| bar.close).collect();
        let mut labels: Vec<Label> = vec![];
        let mut lines = vec![];
        let mut panes = vec![];
        let detailed = matches!(self.page, Page::Stock(_));
        if detailed {
            let mut line = |name: String, color, values: Values| {
                lines.push(Line { values: values.clone(), color, width: 1, bars: false });
                labels.push(Label { name, color, values, pane: 0 });
            };
            for (study, period, color) in [
                (Study::Fast, 20, "#e9b44c"),
                (Study::Slow, 50, "#6aa9ff"),
                (Study::Long, 200, "#c792ea"),
            ] {
                if self.has(study) {
                    line(format!("SMA {period}"), color, ta::sma(&closes, period));
                }
            }
            if self.has(Study::Bollinger) {
                let band = ta::bollinger(&closes, 20, 2.0);
                line("BB".into(), "#8b897f", band.upper);
                line(String::new(), "#8b897f", band.lower);
            }
            if self.has(Study::Rsi) {
                let values = ta::rsi(&closes, 14);
                panes.push(Pane {
                    lines: vec![Line {
                        values: values.clone(),
                        color: "#a78bfa",
                        width: 1,
                        bars: false,
                    }],
                    levels: vec![70.0, 30.0],
                });
                labels.push(Label {
                    name: "RSI 14".into(),
                    color: "#a78bfa",
                    values,
                    pane: panes.len(),
                });
            }
            if self.has(Study::Macd) {
                let macd = ta::macd(&closes, 12, 26, 9);
                let pane = panes.len() + 1;
                panes.push(Pane {
                    lines: vec![
                        Line { values: macd.histogram, color: "#47d9bb", width: 1, bars: true },
                        Line { values: macd.line.clone(), color: "#6aa9ff", width: 1, bars: false },
                        Line {
                            values: macd.signal.clone(),
                            color: "#e9b44c",
                            width: 1,
                            bars: false,
                        },
                    ],
                    levels: vec![],
                });
                labels.push(Label {
                    name: "MACD 12 26 9".into(),
                    color: "#6aa9ff",
                    values: macd.line,
                    pane,
                });
                labels.push(Label {
                    name: String::new(),
                    color: "#e9b44c",
                    values: macd.signal,
                    pane,
                });
            }
        }
        let last = bars.last().map_or(0.0, |bar| bar.close);
        let listing = self.charted.of.as_ref().and_then(|(yahoo, _)| self.quotes.get(yahoo));
        let start = range.start(&bars);
        // A day is judged against yesterday's close, anything longer by where it began. So is a
        // coin's day: its change is that of 24 hours, and the chart starts at midnight.
        let coin = listing.is_some_and(|listing| symbols::is_coin(&listing.symbol));
        let base = match listing.map(before) {
            Some(previous) if range == Range::Day && !coin => previous,
            _ => bars[start].open,
        };
        let months = (0..12).map(|month| rustystock::numbers::month_day(self.lang, month, 1));
        let months =
            months.map(|text| text.replace(|c: char| c.is_ascii_digit(), "").trim().to_owned());
        self.chart.show(&Shown {
            bars: &bars,
            months: months.collect(),
            intraday: range.is_intraday(),
            candles: detailed && self.has(Study::Candles),
            volume: detailed && self.has(Study::Volume) && bars.iter().any(|bar| bar.volume > 0.0),
            rising: last >= base,
            precision: symbols::decimals(listing, last),
            up: "#47d9bb",
            down: "#f4796f",
            lines,
            panes,
            from: start,
            keep,
        });
        self.charted.start = start;
        self.charted.bars = bars;
        self.charted.labels = labels;
    }

    fn tell(&mut self, text: String, good: bool) -> Task<Message> {
        self.notices += 1;
        let id = self.notices;
        self.notice = Some((id, text, good));
        let time = Duration::from_secs(if good { 5 } else { 7 });
        Task::perform(async move { tokio::time::sleep(time).await }, move |()| Message::Forget(id))
    }

    fn save(&self) {
        data::save_settings(&self.folder, &self.settings);
    }

    fn go(&mut self, page: Page) -> Task<Message> {
        self.dialog = None;
        if page == self.page {
            return Task::none();
        }
        self.back.push(std::mem::replace(&mut self.page, page));
        // Nobody goes back further than this.
        if self.back.len() > 50 {
            self.back.remove(0);
        }
        self.arrive()
    }

    // ---- what happened ----

    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Chart(input) => self.chart.input(input),
            Message::Frame => self.chart.tick(),
            Message::Window(id, event) => return self.on_window(id, event),
            Message::Sized(size) => {
                let before = self.zoom;
                self.fit(size);
                return self.fit_again(before);
            }
            Message::Screen(screen) => {
                // With a taskbar and a title it wouldn't all be on the screen.
                if self.size.width > screen.width || self.size.height > screen.height - 80.0 {
                    return window::maximize(self.window, true);
                }
            }
            Message::Key(id, key) => return self.on_key(id, key),
            Message::Zoom(zoom) => return self.set_zoom(zoom),
            Message::Keys => return self.open_keys(),
            Message::Panel(did) => return self.on_panel(did),
            Message::Extra(of, extra) => self.on_extra(&of, extra),
            Message::Summarize => return self.summarize(),
            Message::Go(page) => return self.go(page),
            Message::Back => {
                self.dialog = None;
                if let Some(page) = self.back.pop() {
                    self.page = page;
                    return self.arrive();
                }
            }
            Message::Market(at) => {
                self.settings.market.clone_from(&MARKETS[at].id);
                (self.pulse, self.table) = (0, 0);
                self.save();
                return self.arrive();
            }
            Message::Pulse(at) => {
                self.pulse = at;
                return self.load_chart();
            }
            Message::Table(at) => {
                self.table = at;
                return self.refresh();
            }
            Message::Range(range) => {
                if matches!(self.page, Page::Stock(_)) {
                    self.settings.range = range;
                    self.save();
                } else {
                    self.day = range;
                }
                return self.load_chart();
            }
            Message::Study(study) => {
                if self.has(study) {
                    self.settings.studies.retain(|s| *s != study);
                } else {
                    self.settings.studies.push(study);
                }
                self.save();
                self.draw_chart(true);
            }
            Message::Lang(lang) => {
                self.lang = lang;
                self.extras.summary = Summary::None;
                self.draw_chart(true);
                self.draw_tiles();
                return Task::perform(self.core.clone().set_lang(lang), |()| Message::Nothing);
            }
            Message::Refresh => return self.refresh(),
            Message::Prices(None) => self.failing = true,
            Message::Prices(Some(found)) => {
                self.failing = false;
                self.fresh = Some(Utc::now());
                let first = self.quotes.is_empty();
                self.quotes
                    .extend(found.into_iter().map(|listing| (listing.symbol.clone(), listing)));
                self.draw_tiles();
                let moved = self.follow();
                if first || moved {
                    self.draw_chart(true);
                }
                // The day's best and worst are only known now.
                let lines = self.in_view();
                return self.load_courses(lines);
            }
            Message::Courses(found) => self.courses.extend(found),
            Message::Bars(yahoo, range, found) => {
                if self.charted.of != Some((yahoo, range)) {
                    return Task::none();
                }
                let again = !self.charted.loading;
                self.charted.loading = false;
                let Some(bars) = found else { return Task::none() };
                if range.is_daily() {
                    self.trend = ta::technicals(&bars);
                }
                self.charted.bars = bars;
                self.follow();
                self.draw_chart(again);
            }
            Message::Days(yahoo, found) => {
                if self.charted.of.as_ref().is_some_and(|(of, _)| *of == yahoo) {
                    self.trend = found.and_then(|bars| ta::technicals(&bars));
                }
            }
            Message::Company(symbol, company) => {
                if matches!(&self.page, Page::Stock(stock) if stock.symbol == symbol) {
                    self.company = company;
                }
            }
            Message::News(of, news) => {
                if of == self.news_of {
                    self.news = news;
                    self.news_loading = false;
                }
            }
            Message::Lists(lists) => {
                self.lists = lists;
                return self.refresh();
            }
            Message::List(id) => {
                self.list = Some(id);
                return self.refresh();
            }
            Message::Alerts(alerts) => {
                self.alerts = alerts;
                return self.refresh();
            }
            Message::CheckAlerts => {
                if self.alerts.iter().any(|alert| alert.triggered.is_none()) {
                    return Task::perform(self.core.clone().check_alerts(), Message::Checked);
                }
            }
            Message::Checked(0) => {}
            Message::Checked(_) => return self.went_off(),
            Message::Heat(heat::Did::Over(tile)) => self.tile = tile,
            Message::Heat(heat::Did::Open(tile)) => {
                return self.go(Page::Stock(Stock { symbol: tile.symbol, name: tile.name }));
            }
            Message::Search(into) => {
                let hits = rustystock::market::popular();
                self.dialog = Some(Dialog::Search {
                    query: String::new(),
                    hits,
                    picked: 0,
                    busy: false,
                    into,
                });
                return focus(FIELD);
            }
            Message::Query(text) => {
                let Some(Dialog::Search { query, busy, .. }) = &mut self.dialog else {
                    return Task::none();
                };
                query.clone_from(&text);
                *busy = true;
                let core = self.core.clone();
                // Only what is still there after a pause in typing is looked up.
                let wait = Duration::from_millis(if text.is_empty() { 0 } else { 220 });
                let find = async move {
                    tokio::time::sleep(wait).await;
                    (text.clone(), core.search(text).await)
                };
                return Task::perform(find, |(query, hits)| Message::Hits(query, hits));
            }
            Message::Hits(of, found) => {
                if let Some(Dialog::Search { query, hits, picked, busy, .. }) = &mut self.dialog
                    && *query == of
                {
                    (*hits, *picked, *busy) = (found, 0, false);
                }
            }
            Message::Pick(at) => {
                if let Some(Dialog::Search { picked, .. }) = &mut self.dialog {
                    *picked = at;
                }
                return self.update(Message::PickCurrent);
            }
            Message::PickCurrent => {
                let Some(Dialog::Search { hits, picked, into, .. }) = &self.dialog else {
                    return Task::none();
                };
                let Some(hit) = hits.get(*picked).cloned() else { return Task::none() };
                let name = symbols::tidy(&hit.symbol, &hit.name).to_owned();
                let stock = Stock { symbol: hit.symbol, name };
                if let Some(list) = *into {
                    self.dialog = None;
                    return self.add(Some(list), stock);
                }
                return self.go(Page::Stock(stock));
            }
            Message::Star(stock) => {
                if self.is_starred(&stock.symbol) {
                    return Task::perform(
                        self.core.clone().remove(None, stock.symbol),
                        Message::Changed,
                    );
                }
                return self.add(None, stock);
            }
            Message::Remove(stock) => {
                let list = self.current_list().map(|list| list.id);
                return Task::perform(
                    self.core.clone().remove(list, stock.symbol),
                    Message::Changed,
                );
            }
            Message::Changed(Ok(())) => return self.load_lists(),
            Message::Changed(Err(problem)) => {
                let text = self.explain(problem);
                return self.tell(text, false);
            }
            Message::Draft(draft) => {
                let first = !matches!(self.dialog, Some(Dialog::Alert(_)));
                self.dialog = Some(Dialog::Alert(draft));
                if first {
                    // Typing replaces the price that is offered.
                    return focus(FIELD).chain(select_all(FIELD));
                }
            }
            Message::SetAlert => {
                let Some(Dialog::Alert(draft)) = &mut self.dialog else { return Task::none() };
                let price = draft.price.trim().replace(',', ".").parse::<f64>().ok();
                let wish = match price.filter(|price| price.is_finite() && *price > 0.0) {
                    _ if draft.average => Wish::Average(draft.side, draft.period),
                    Some(price) => Wish::Price(draft.side, price),
                    None => {
                        draft.problem = Some("Errors.alertPrice");
                        return Task::none();
                    }
                };
                let set = self.core.clone().set_alert(draft.stock.symbol.clone(), wish);
                return Task::perform(set, Message::AlertSet);
            }
            Message::AlertSet(Ok(())) => {
                self.dialog = None;
                // One that is already met goes off at once.
                let check = Task::perform(self.core.clone().check_alerts(), Message::Checked);
                return Task::batch([self.load_alerts(), check]);
            }
            Message::AlertSet(Err(why)) => {
                if let Some(Dialog::Alert(Draft { problem, .. })) = &mut self.dialog {
                    *problem = Some(why);
                }
            }
            Message::DeleteAlert(id) => {
                let delete = self.core.clone().delete_alert(id);
                return Task::perform(delete, Message::Changed).chain(self.load_alerts());
            }
            Message::NewList(name) => {
                let first = !matches!(self.dialog, Some(Dialog::NewList { .. }));
                self.dialog = Some(Dialog::NewList { name, problem: None });
                if first {
                    return focus(FIELD);
                }
            }
            Message::CreateList => {
                let Some(Dialog::NewList { name, .. }) = &self.dialog else { return Task::none() };
                let create = self.core.clone().create_list(name.clone());
                return Task::perform(create, Message::ListCreated);
            }
            Message::ListCreated(Ok(id)) => {
                self.dialog = None;
                self.list = Some(id);
                return self.load_lists();
            }
            Message::ListCreated(Err(why)) => {
                if let Some(Dialog::NewList { problem, .. }) = &mut self.dialog {
                    *problem = Some(why);
                }
            }
            Message::AskDelete(id) => self.dialog = Some(Dialog::DeleteList(id)),
            Message::DeleteList(id) => {
                self.dialog = None;
                self.list = None;
                return Task::perform(self.core.clone().delete_list(id), Message::Changed);
            }
            Message::Close => self.dialog = None,
            Message::Visit(url) => {
                if url.starts_with("https://")
                    && let Err(error) = open::that_detached(&url)
                {
                    eprintln!("could not open {url}: {error}");
                }
            }
            Message::Told(text, good) => return self.tell(text, good),
            Message::Forget(id) => {
                if self.notice.as_ref().is_some_and(|(shown, ..)| *shown == id) {
                    self.notice = None;
                }
            }
            Message::Nothing => {}
        }
        Task::none()
    }

    fn add(&mut self, list: Option<i64>, stock: Stock) -> Task<Message> {
        Task::perform(self.core.clone().add(list, stock.symbol, stock.name), Message::Changed)
    }

    /// Why something wasn't done, in words.
    pub fn explain(&self, problem: Refusal) -> String {
        use rustystock::lists::{MAX_ACTIVE_ALERTS, MAX_LISTS, MAX_SYMBOLS};
        let most = match problem {
            "Errors.listLimit" => MAX_LISTS,
            "Errors.alertLimit" => MAX_ACTIVE_ALERTS,
            _ => MAX_SYMBOLS,
        };
        let name = match &self.dialog {
            Some(Dialog::NewList { name, .. }) => name.trim().to_owned(),
            _ => String::new(),
        };
        self.lang.f(problem, &[("max", most.into()), ("name", name.into())])
    }

    /// Alerts went off: say which, email them, and light up the taskbar when the window isn't in
    /// front.
    fn went_off(&mut self) -> Task<Message> {
        let (core, lang) = (self.core.clone(), self.lang);
        let known: Vec<i64> = self
            .alerts
            .iter()
            .filter(|alert| alert.triggered.is_some())
            .map(|alert| alert.id)
            .collect();
        let told = Task::future(core.clone().alerts()).then(move |alerts| {
            let new = |alert: &&Alert| alert.triggered.is_some() && !known.contains(&alert.id);
            let new: Vec<Alert> = alerts.iter().filter(new).cloned().collect();
            let list = Task::done(Message::Alerts(alerts));
            let Some(first) = new.first() else { return list };
            let text = |key| say(lang, key).replace("{symbol}", symbols::short(&first.symbol));
            let (good, bad) = (text("wentOff"), text("notMailed"));
            let mail = Task::perform(core.clone().write_home(new, lang), move |sent| {
                if sent { Message::Nothing } else { Message::Told(bad.clone(), false) }
            });
            Task::batch([list, Task::done(Message::Told(good, true)), mail])
        });
        if self.focused {
            return told;
        }
        let urgent = Some(window::UserAttention::Critical);
        Task::batch([told, window::request_user_attention(self.window, urgent)])
    }

    // ---- windows ----

    /// Takes the size of the page, and shows things as large as suits it.
    fn fit(&mut self, size: Size) {
        // A minimized window can report no size at all.
        if size.width < 1.0 || size.height < 1.0 {
            return;
        }
        let window = size * self.zoom;
        self.zoom = zoom_for(window, self.settings.zoom);
        self.size = window * (1.0 / self.zoom);
        self.chart.set_scale(self.scale * self.zoom);
    }

    /// After a change of zoom, asks how large the page is now: a size on its way could still have
    /// been in the old units.
    fn fit_again(&self, before: f32) -> Task<Message> {
        if self.zoom == before {
            return Task::none();
        }
        let window = self.window;
        Task::done(()).then(move |()| window::size(window)).map(Message::Sized)
    }

    fn set_zoom(&mut self, zoom: Zoom) -> Task<Message> {
        let now = self.zoom;
        self.settings.zoom = match zoom {
            Zoom::In => ZOOMS.into_iter().find(|step| *step > now + 0.01).or(Some(now)),
            Zoom::Out => ZOOMS.into_iter().rev().find(|step| *step < now - 0.01).or(Some(now)),
            Zoom::Usual => None,
        };
        self.fit(self.size);
        self.save();
        self.fit_again(now)
    }

    fn open_keys(&mut self) -> Task<Message> {
        self.dialog = None;
        if let Some(id) = self.panel.window {
            return Task::batch([window::minimize(id, false), window::gain_focus(id)]);
        }
        // No larger than the window it comes from, which is known to fit on the screen.
        let size = |(width, height): (f32, f32)| {
            Size::new(width.min(self.size.width * 0.95), height.min(self.size.height * 0.95))
        };
        let (id, opened) = open(size(panel::SIZE), size(panel::LEAST) * self.zoom, self.zoom);
        self.panel.window = Some(id);
        self.panel.fill(&self.keys);
        opened.map(|_| Message::Nothing).chain(self.panel.begin())
    }

    fn on_window(&mut self, id: window::Id, event: window::Event) -> Task<Message> {
        let before = self.zoom;
        match event {
            window::Event::Focused => {
                self.focused = true;
                return self.refresh();
            }
            window::Event::Unfocused => self.focused = false,
            // The rest is about the window of the keys, or an earlier one of them.
            window::Event::CloseRequested if id != self.window => return window::close(id),
            window::Event::Closed if self.panel.window == Some(id) => self.panel.forget(),
            _ if id != self.window => {}
            window::Event::Opened { size, .. } | window::Event::Resized(size) => {
                self.fit(size);
                return self.fit_again(before);
            }
            window::Event::Rescaled(scale) => {
                self.scale = scale;
                self.chart.set_scale(self.scale * self.zoom);
            }
            window::Event::CloseRequested => {
                let size = self.size * self.zoom;
                if size.width >= LEAST.width && size.height >= LEAST.height {
                    (self.settings.width, self.settings.height) = (size.width, size.height);
                }
                self.save();
                return iced::exit();
            }
            _ => {}
        }
        Task::none()
    }

    fn on_key(&mut self, id: window::Id, key: Key) -> Task<Message> {
        if id != self.window {
            return match key {
                Key::Escape => window::close(id),
                Key::Tab(true) => focus_next(),
                Key::Tab(false) => focus_previous(),
                Key::Zoom(zoom) => self.set_zoom(zoom),
                _ => Task::none(),
            };
        }
        match key {
            Key::Tab(_) => {}
            Key::Zoom(zoom) => return self.set_zoom(zoom),
            Key::Keys => return self.open_keys(),
            Key::Typed(text) => {
                if let Some(Dialog::Search { query, .. }) = &self.dialog {
                    return self.update(Message::Query(format!("{query}{text}")));
                }
            }
            Key::Search => return self.update(Message::Search(None)),
            Key::Escape => self.dialog = None,
            Key::Up | Key::Down => {
                if let Some(Dialog::Search { hits, picked, .. }) = &mut self.dialog
                    && !hits.is_empty()
                {
                    let step = if matches!(key, Key::Up) { hits.len() - 1 } else { 1 };
                    *picked = (*picked + step) % hits.len();
                }
            }
            Key::Back => return self.update(Message::Back),
            Key::Refresh => {
                (self.index_at, self.courses_at, self.charted.at) = (None, None, None);
                return self.refresh();
            }
            Key::Page(at) => {
                let pages = [Page::Markets, Page::Heatmap, Page::Lists, Page::Alerts];
                return self.go(pages[at].clone());
            }
        }
        Task::none()
    }
}

/// What today's change is counted from. For coins that is a day ago, not the last close.
pub fn before(listing: &Listing) -> f64 {
    listing.price - listing.change
}

/// The shortcuts, and what the window itself has to say.
fn hear(event: Event, status: event::Status, id: window::Id) -> Option<Message> {
    let typing = status == event::Status::Captured;
    match event {
        Event::Window(window::Event::RedrawRequested(_)) => None,
        Event::Window(event) => Some(Message::Window(id, event)),
        Event::Mouse(iced::mouse::Event::ButtonPressed(iced::mouse::Button::Back)) => {
            Some(Message::Key(id, Key::Back))
        }
        Event::Keyboard(keyboard::Event::KeyPressed {
            key, physical_key, modifiers, text, ..
        }) => {
            // By where the key is, or Ctrl+K is not to be had on an Arabic keyboard.
            let letter = key.to_latin(physical_key).filter(|_| modifiers.command());
            let key = match key.as_ref() {
                _ if letter == Some('k') => Key::Search,
                _ if letter == Some('r') => Key::Refresh,
                keyboard::Key::Character("+" | "=") if modifiers.command() => Key::Zoom(Zoom::In),
                keyboard::Key::Character("-") if modifiers.command() => Key::Zoom(Zoom::Out),
                keyboard::Key::Character("0") if modifiers.command() => Key::Zoom(Zoom::Usual),
                keyboard::Key::Character(",") if modifiers.command() => Key::Keys,
                keyboard::Key::Named(Named::Tab) => Key::Tab(!modifiers.shift()),
                keyboard::Key::Named(Named::Escape) => Key::Escape,
                keyboard::Key::Named(Named::ArrowUp) => Key::Up,
                keyboard::Key::Named(Named::ArrowDown) => Key::Down,
                keyboard::Key::Named(Named::F5) => Key::Refresh,
                keyboard::Key::Named(Named::ArrowLeft) if modifiers.alt() => Key::Back,
                keyboard::Key::Character("/") if !typing => Key::Search,
                keyboard::Key::Character(digit @ ("1" | "2" | "3" | "4"))
                    if modifiers.command() =>
                {
                    Key::Page(digit.parse::<usize>().ok()? - 1)
                }
                _ if typing || modifiers.command() || modifiers.alt() => return None,
                _ => {
                    let text = text.filter(|text| !text.contains(char::is_control))?;
                    Key::Typed(text.to_string())
                }
            };
            Some(Message::Key(id, key))
        }
        _ => None,
    }
}
