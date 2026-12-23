//! What the keys add to a stock's page: filings, sentiment, scored news and summaries.

use crate::{
    App, Message, Page,
    art::{Icon, icon},
    theme,
    view::{View, digits, strong, words},
};
use chrono::Utc;
use iced::{
    Alignment, Color, Fill, Shrink, Task,
    widget::{button, column, container, rule, space, text},
};
use rustystock::{
    market::{
        adanos::{Insight, Sentiment, Source},
        alphai::Story,
        edgar,
    },
    numbers,
    tickers::{self, Ticker, index_label},
};

#[derive(Default)]
pub struct Extras {
    /// `Some(None)` when the SEC didn't answer.
    facts: Option<Option<Box<edgar::Company>>>,
    sentiment: Option<Sentiment>,
    stories: Vec<Story>,
    pub summary: Summary,
}

#[derive(Default)]
pub enum Summary {
    #[default]
    None,
    Writing,
    Written(String),
    Failed,
}

#[derive(Debug, Clone)]
pub enum Extra {
    Facts(Option<Box<edgar::Company>>),
    Sentiment(Option<Sentiment>),
    Stories(Vec<Story>),
    Summary(Option<String>),
}

impl App {
    /// Asks for whatever there is a key for.
    pub fn load_extras(&mut self) -> Task<Message> {
        self.extras = Extras::default();
        let Page::Stock(stock) = &self.page else { return Task::none() };
        let (core, symbol) = (&self.core, stock.symbol.clone());
        let mut tasks = vec![];
        if let Some(ticker) = tickers::find(&symbol).filter(|_| core.has_facts()) {
            let of = symbol.clone();
            tasks.push(Task::perform(core.clone().facts(ticker.cik.clone()), move |found| {
                Message::Extra(of.clone(), Extra::Facts(found.map(Box::new)))
            }));
        }
        if core.has_sentiment(&symbol) {
            let of = symbol.clone();
            tasks.push(Task::perform(core.clone().sentiment(symbol.clone()), move |found| {
                Message::Extra(of.clone(), Extra::Sentiment(found))
            }));
        }
        if core.has_stories(&symbol) {
            let of = symbol.clone();
            tasks.push(Task::perform(core.clone().stories(symbol), move |found| {
                Message::Extra(of.clone(), Extra::Stories(found))
            }));
        }
        Task::batch(tasks)
    }

    /// `of` is what the news on the page is about, which on a stock's page is the stock.
    pub fn on_extra(&mut self, of: &str, extra: Extra) {
        if of != self.news_of {
            return;
        }
        match extra {
            Extra::Facts(found) => self.extras.facts = Some(found),
            Extra::Sentiment(found) => self.extras.sentiment = found,
            Extra::Stories(found) => self.extras.stories = found,
            // Not one that is no longer awaited, which could be in another language.
            Extra::Summary(found) => {
                if !matches!(self.extras.summary, Summary::Writing) {
                    return;
                }
                self.extras.summary = found.map_or(Summary::Failed, Summary::Written);
            }
        }
    }

    pub fn summarize(&mut self) -> Task<Message> {
        if self.news.is_empty() || matches!(self.extras.summary, Summary::Writing) {
            return Task::none();
        }
        self.extras.summary = Summary::Writing;
        let about = match &self.page {
            Page::Stock(stock) => stock.name.clone(),
            _ => format!("the {} market", self.market().name),
        };
        let of = self.news_of.clone();
        let ask = self.core.clone().summary(about, self.news.clone(), self.lang);
        Task::perform(ask, move |found| Message::Extra(of.clone(), Extra::Summary(found)))
    }

    // ---- what it looks like ----

    /// The button on the news card. Nothing without a key.
    pub fn summarize_button(&self) -> Option<View<'_>> {
        if !self.core.has_writer() || self.news.is_empty() {
            return None;
        }
        let label =
            [icon(Icon::Sparkles, 13.0, theme::BRAND), text(self.say("summarize")).size(12).into()];
        let ask = button(self.line(label).spacing(6)).padding([4, 9]).style(theme::ghost);
        Some(ask.on_press(Message::Summarize).into())
    }

    pub fn summary(&self) -> Option<View<'_>> {
        let note = |key, color| words(self.say(key), 13.0, color).into();
        let body: View = match &self.extras.summary {
            Summary::None => return None,
            Summary::Writing => note("writing", theme::MUTED),
            Summary::Failed => note("noSummary", theme::DOWN),
            Summary::Written(written) => self
                .lines([
                    words(written.as_str(), 14.0, theme::INK).line_height(1.5).into(),
                    words(self.say("byAi"), 12.0, theme::FAINT).into(),
                ])
                .spacing(8)
                .width(Fill)
                .into(),
        };
        Some(container(body).padding([11, 13]).width(Fill).style(theme::well).into())
    }

    pub fn facts_card(&self) -> Option<View<'_>> {
        let Page::Stock(stock) = &self.page else { return None };
        let ticker = tickers::find(&stock.symbol).filter(|_| self.core.has_facts())?;
        let all = button(text(self.say("StockSections.allFilings")).size(12)).padding([4, 9]);
        let all = all.style(theme::ghost).on_press(Message::Visit(edgar::browse_url(&ticker.cik)));
        let body = self.lines(self.facts_of(ticker)).spacing(11).width(Fill);
        let body = container(body).padding([0, 6]);
        Some(self.card(self.say("StockSections.factsTitle"), Some(all.into()), body))
    }

    fn facts_of<'a>(&'a self, ticker: &'a Ticker) -> Vec<View<'a>> {
        let mut facts = vec![];
        // Long answers go on a line of their own, so nothing is cut off beside its name.
        let mut add = |key: &'static str, value: String| {
            if value.is_empty() {
                return;
            }
            let name = words(self.say(key), 13.0, theme::FAINT);
            let long = value.chars().count() > 18;
            let value = words(value, 13.0, theme::INK);
            facts.push(if long {
                self.lines([name.into(), value.into()]).spacing(3).into()
            } else {
                self.line([name.into(), space::horizontal().into(), value.into()]).into()
            });
        };
        let indexes: Vec<&str> = ticker.indexes.iter().map(|id| index_label(id)).collect();
        add("StockSections.sector", ticker.sector.clone());
        add("StockSections.industry", ticker.sub_industry.clone());
        add("StockSections.index", indexes.join(", "));
        let company = match &self.extras.facts {
            Some(Some(company)) => company,
            waiting => {
                let key = if waiting.is_some() { "StockSections.edgarDown" } else { "loading" };
                facts.push(words(self.say(key), 13.0, theme::FAINT).line_height(1.45).into());
                return facts;
            }
        };
        let ends = company.fiscal_year_end;
        add(
            "StockSections.fiscalYear",
            ends.map(|(month, day)| numbers::month_day(self.lang, month, day)).unwrap_or_default(),
        );
        add("StockSections.incorporated", company.state.clone());
        for (key, filing) in [
            ("StockSections.annual", &company.annual),
            ("StockSections.quarterly", &company.quarterly),
        ] {
            let Some(filing) = filing else { continue };
            let filed = filing.filed.parse();
            let filed = filed
                .map_or_else(|_| filing.filed.clone(), |day| numbers::short_date(self.lang, day));
            let label = [
                words(format!("{}, {filed}", filing.form), 13.0, theme::BRAND).into(),
                icon(Icon::Leave, 13.0, theme::BRAND),
            ];
            let open = button(self.line(label).spacing(5)).padding(0).style(theme::link);
            let open = open.on_press(Message::Visit(filing.url.clone()));
            let name = words(self.say(key), 13.0, theme::FAINT);
            facts.push(self.lines([name.into(), open.into()]).spacing(3).into());
        }
        facts
    }

    pub fn sentiment_card(&self) -> Option<View<'_>> {
        let found = self.extras.sentiment.as_ref()?;
        let score = |value: Option<f64>, unit: &str| {
            value.map_or_else(|| "–".into(), |value| format!("{}{unit}", numbers::fixed(value, 1)))
        };
        let head = [
            ("StockSentiment.avgBuzz", score(Some(found.buzz), "/100")),
            ("StockSentiment.bullishAvg", score(found.bullish, "%")),
        ];
        let head = head.map(|(name, value)| {
            self.lines([
                words(self.say(name), 12.0, theme::FAINT).into(),
                strong(value, 17.0).into(),
            ])
            .spacing(4)
            .width(Fill)
            .into()
        });
        let color = match found.alignment {
            "bullishAlignment" => theme::UP,
            "bearishAlignment" | "wideDivergence" => theme::DOWN,
            _ => theme::MUTED,
        };
        let key = format!("StockSentiment.alignment.{}", found.alignment);
        let agree = words(self.lang.find(&key).unwrap_or_default(), 13.0, color);
        let sources = found.sources.iter().map(|source| self.source(source));
        let body = self.lines([
            self.line(head).spacing(10).into(),
            agree.into(),
            rule::horizontal(1).style(theme::separator).into(),
            self.lines(sources).spacing(11).width(Fill).into(),
            words(self.say("StockPage.sentimentSub"), 12.0, theme::FAINT).into(),
        ]);
        let body = container(body.spacing(12).width(Fill)).padding([0, 6]);
        Some(self.card(self.say("StockPage.sentimentTitle"), None, body))
    }

    fn source<'a>(&'a self, source: &'a Insight) -> View<'a> {
        let (name, metric) = match source.source {
            Source::News => {
                (self.say("StockSentiment.newsSource"), "StockSentiment.metric.mentions")
            }
            Source::Polymarket => (source.source.label(), "StockSentiment.metric.trades"),
            other => (other.label(), "StockSentiment.metric.mentions"),
        };
        let count = numbers::compact(source.count);
        let count = self.lang.f(metric, &[("value", count.into()), ("count", source.count.into())]);
        let mood = match (source.bullish, source.trend) {
            (Some(bullish), _) => {
                let share = numbers::fixed(bullish, 0);
                self.lang.f("StockSentiment.bullPct", &[("pct", share.into())])
            }
            (None, Some(trend)) => {
                let key = format!("StockSentiment.trend.{trend}");
                self.lang.find(&key).unwrap_or(trend).to_owned()
            }
            (None, None) => self.say("StockSentiment.noTrend").to_owned(),
        };
        let color = match source.bullish {
            Some(share) if share >= 55.0 => theme::UP,
            Some(share) if share <= 45.0 => theme::DOWN,
            _ => theme::MUTED,
        };
        let who = self.lines([
            words(name, 13.0, theme::INK).font(theme::MEDIUM).into(),
            words(count, 12.0, theme::FAINT).into(),
        ]);
        let numbers_ = column![
            digits(numbers::fixed(source.buzz, 1), 13.0, theme::INK),
            words(mood, 12.0, color)
        ];
        let numbers_ = numbers_.spacing(2).align_x(self.end());
        self.line([who.spacing(2).into(), space::horizontal().into(), numbers_.into()]).into()
    }

    pub fn stories_card(&self) -> Option<View<'_>> {
        if self.extras.stories.is_empty() {
            return None;
        }
        let stories = self.extras.stories.iter().map(|story| self.story(story));
        let body = self.lines(stories).spacing(1).width(Fill);
        let sub = words(self.say("StockPage.alphaiNewsSub"), 12.0, theme::FAINT);
        Some(self.card(self.say("StockPage.alphaiNewsTitle"), Some(sub.into()), body))
    }

    fn story<'a>(&'a self, story: &'a Story) -> View<'a> {
        let score = self.lang.f("AlphaiNews.relevanceValue", &[("score", story.relevance.into())]);
        let (color, back) = if story.relevance >= 7 {
            (theme::UP, theme::BRAND_SOFT)
        } else {
            (theme::MUTED, theme::HOVER)
        };
        let score = container(digits(score, 12.0, color)).padding([4, 7]).style(theme::chip(back));
        let mut about: Vec<View> =
            vec![words(story.title.as_str(), 13.5, theme::INK).line_height(1.4).into()];
        let mood: Option<(&str, Color)> = story.sentiment.map(|mood| match mood {
            "positive" => ("AlphaiNews.sentiment.positive", theme::UP),
            "negative" => ("AlphaiNews.sentiment.negative", theme::DOWN),
            _ => ("AlphaiNews.sentiment.neutral", theme::MUTED),
        });
        if let Some(impact) = &story.impact {
            about.push(words(impact.as_str(), 12.5, theme::MUTED).line_height(1.4).into());
        }
        let mut under = story.source.clone();
        if let Some(at) = story.published {
            under += &format!(" · {}", numbers::ago(self.lang, Utc::now().timestamp() - at));
        }
        if story.outlets > 1 {
            let outlets = self.lang.f("AlphaiNews.outlets", &[("count", story.outlets.into())]);
            under += &format!(" · {outlets}");
        }
        let mut last: Vec<View> = vec![];
        if let Some((key, color)) = mood {
            last.push(words(self.lang.find(key).unwrap_or(key), 12.0, color).into());
        }
        last.push(words(under, 12.0, theme::FAINT).into());
        about.push(self.line(last).spacing(8).into());
        // Stories are in English, so they keep their own direction.
        let about = iced::widget::Column::with_children(about).spacing(4).width(Fill);
        let items = [score.width(Shrink).into(), about.into()];
        let row = self.line(items).align_y(Alignment::Start).spacing(12);
        let row = button(row).padding([8, 6]).width(Fill).style(theme::row);
        row.on_press(Message::Visit(story.url.clone())).into()
    }
}
