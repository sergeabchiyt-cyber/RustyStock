//! The window for the keys to other services.

use crate::{
    App, Message,
    art::{Icon, icon},
    keys::{self, Field, Keys, Service, Trouble, Writer},
    theme,
    view::{View, dot, strong, thin, words},
    words::say,
};
use iced::{
    Alignment, Fill, Padding, Task, clipboard,
    widget::{
        Row, button, container,
        operation::{focus, move_cursor_to_end},
        row, rule, scrollable, space, text, text_input,
    },
    window,
};
use std::collections::HashMap;

pub const SIZE: (f32, f32) = (820.0, 580.0);
pub const LEAST: (f32, f32) = (700.0, 480.0);

pub struct Panel {
    pub window: Option<window::Id>,
    chosen: Service,
    writer: Writer,
    typed: Keys,
    /// Keys are dots until somebody wants to see them.
    shown: bool,
    states: HashMap<Service, State>,
}

/// How the last try went.
enum State {
    Checking,
    Works,
    Trouble(Trouble),
}

#[derive(Debug, Clone)]
pub enum Did {
    Choose(Service),
    Write(Writer),
    Type(&'static str, String),
    Paste(&'static str),
    Show,
    Save,
    Checked(Service, Keys, Result<(), Trouble>),
    Remove,
}

impl Panel {
    pub fn new() -> Self {
        Self {
            window: None,
            chosen: Service::Finnhub,
            writer: Writer::Gemini,
            typed: Keys::new(),
            shown: false,
            states: HashMap::new(),
        }
    }

    /// Before it opens: the fields hold what is in use.
    pub fn fill(&mut self, keys: &Keys) {
        self.typed.clone_from(keys);
        self.writer = Writer::of(keys);
        self.shown = false;
        self.states.clear();
    }

    /// Nothing typed stays behind in a window that is closed.
    pub fn forget(&mut self) {
        self.window = None;
        self.typed.clear();
    }

    /// Puts the cursor in the first field.
    pub fn begin(&self) -> Task<Message> {
        let first = self.chosen.fields(self.writer)[0].key;
        focus(first).chain(move_cursor_to_end(first))
    }
}

impl App {
    pub fn on_panel(&mut self, did: Did) -> Task<Message> {
        let panel = &mut self.panel;
        let chosen = panel.chosen;
        match did {
            Did::Choose(service) => {
                panel.chosen = service;
                panel.shown = false;
                return panel.begin();
            }
            Did::Write(writer) => {
                panel.writer = writer;
                panel.states.remove(&Service::Ai);
                return panel.begin();
            }
            Did::Type(key, value) => {
                panel.typed.insert(key.to_owned(), value);
                if !matches!(panel.states.get(&chosen), Some(State::Checking)) {
                    panel.states.remove(&chosen);
                }
            }
            Did::Paste(key) => {
                return clipboard::read().map(move |text| match text {
                    Some(text) => Message::Panel(Did::Type(key, text.trim().to_owned())),
                    None => Message::Nothing,
                });
            }
            Did::Show => panel.shown = !panel.shown,
            Did::Save => {
                if matches!(panel.states.get(&chosen), Some(State::Checking)) {
                    return Task::none();
                }
                match chosen.take(&panel.typed, panel.writer) {
                    Err(why) => {
                        panel.states.insert(chosen, State::Trouble(why));
                    }
                    Ok(new) => {
                        panel.states.insert(chosen, State::Checking);
                        return Task::perform(chosen.check(new.clone(), self.lang), move |found| {
                            Message::Panel(Did::Checked(chosen, new.clone(), found))
                        });
                    }
                }
            }
            Did::Checked(service, new, found) => {
                let passing = found.as_ref().is_err_and(Trouble::is_passing);
                let mut state = found.map_or_else(State::Trouble, |()| State::Works);
                let mut change = Task::none();
                if passing || matches!(state, State::Works) {
                    match keys::keep(&self.folder, &mut self.keys, service, &new) {
                        Ok(()) => change = self.use_keys(),
                        Err(why) => state = State::Trouble(why),
                    }
                }
                self.panel.states.insert(service, state);
                return change;
            }
            Did::Remove => {
                match keys::keep(&self.folder, &mut self.keys, chosen, &Keys::new()) {
                    Ok(()) => {
                        for name in chosen.names() {
                            panel.typed.remove(name);
                        }
                        panel.states.remove(&chosen);
                        return self.use_keys();
                    }
                    Err(why) => panel.states.insert(chosen, State::Trouble(why)),
                };
            }
        }
        Task::none()
    }

    // ---- what it looks like ----

    pub fn panel(&self) -> View<'_> {
        let divider = rule::vertical(1).style(theme::separator);
        let window = [self.services(), divider.into(), self.service(self.panel.chosen)];
        self.line(window).align_y(Alignment::Start).into()
    }

    fn services(&self) -> View<'_> {
        let head = self.lines([
            strong(self.say("keys"), 19.0).into(),
            words(self.say("keysNote"), 12.5, theme::FAINT).line_height(1.45).into(),
        ]);
        let rows = Service::ALL.map(|service| {
            let here = service == self.panel.chosen;
            let on = service.is_on(&self.keys);
            let [name, short, ..] = service.words();
            let color = if here { theme::BRAND } else { theme::FAINT };
            let label = self.lines([
                text(self.say(name)).size(14).font(theme::MEDIUM).into(),
                words(self.say(short), 12.0, theme::FAINT).into(),
            ]);
            let items = [
                icon(sign(service), 18.0, color),
                label.spacing(3).width(Fill).into(),
                dot(if on { theme::BRAND } else { theme::LINE_STRONG }),
            ];
            let row = button(self.line(items).spacing(12)).padding([9, 10]).width(Fill);
            row.style(theme::nav(here)).on_press(Message::Panel(Did::Choose(service))).into()
        });
        let kept = if cfg!(windows) { "keptWindows" } else { "keptFile" };
        let kept = [
            icon(Icon::Lock, 14.0, theme::FAINT),
            container(words(self.say(kept), 12.0, theme::FAINT).line_height(1.45))
                .width(Fill)
                .align_x(self.start())
                .into(),
        ];
        let side = self.lines([
            container(head.spacing(5)).padding([0, 10]).into(),
            self.lines(rows).spacing(2).into(),
            space::vertical().into(),
            container(self.line(kept).align_y(Alignment::Start).spacing(9)).padding([0, 10]).into(),
        ]);
        let side = side.spacing(16).padding([20, 12]).width(270).height(Fill);
        container(side).style(theme::side).into()
    }

    fn service(&self, service: Service) -> View<'_> {
        let panel = &self.panel;
        let [name, _, what, note] = service.words();
        let on = service.is_on(&self.keys);
        let state = if on {
            container(words(self.say("on"), 12.0, theme::UP)).style(theme::chip(theme::BRAND_SOFT))
        } else {
            container(words(self.say("off"), 12.0, theme::MUTED)).style(theme::chip(theme::HOVER))
        };
        let mut head = vec![strong(self.say(name), 19.0).into(), state.padding([3, 8]).into()];
        if let Some(link) = service.link(panel.writer) {
            let word = if service == Service::Email { "getPassword" } else { "getKey" };
            let label =
                [text(self.say(word)).size(13).into(), icon(Icon::Leave, 13.0, theme::MUTED)];
            let get = button(self.line(label).spacing(6)).padding([6, 11]).style(theme::ghost);
            head.push(space::horizontal().into());
            head.push(get.on_press(Message::Visit(link.into())).into());
        }

        let mut page = vec![
            self.line(head).spacing(11).into(),
            words(self.say(what), 14.0, theme::MUTED).line_height(1.5).into(),
        ];
        if service == Service::Ai {
            let writers = Writer::ALL.map(|writer| {
                let choice = button(text(writer.name(self.lang)).size(13)).padding([6, 12]);
                choice
                    .style(theme::pill(writer == panel.writer))
                    .on_press(Message::Panel(Did::Write(writer)))
                    .into()
            });
            page.push(self.line(writers).spacing(7).into());
        }
        let fields = service.fields(panel.writer);
        let mut fields = fields.iter().map(|field| self.field(field));
        if service == Service::Email {
            // Two beside each other, so all six fit.
            let mut rows = vec![];
            while let Some(first) = fields.next() {
                let pair = std::iter::once(first).chain(fields.next());
                let pair = pair.map(|field| container(field).width(Fill).into());
                rows.push(self.line(pair.collect::<Vec<_>>()).spacing(14).into());
            }
            page.push(self.lines(rows).spacing(13).into());
        } else {
            page.push(self.lines(fields).spacing(13).into());
        }
        page.push(words(self.say(note), 12.5, theme::FAINT).line_height(1.5).into());

        let checking = matches!(panel.states.get(&service), Some(State::Checking));
        let save = if service == Service::Email { "saveSend" } else { "saveCheck" };
        let save = button(text(self.say(save)).size(13).font(theme::MEDIUM)).padding([9, 16]);
        let save = save.on_press_maybe((!checking).then_some(Message::Panel(Did::Save)));
        let mut buttons = vec![save.style(theme::primary).into()];
        if on {
            let remove = button(text(self.say("switchOff")).size(13)).padding([9, 14]);
            let remove = remove.style(theme::ghost).on_press(Message::Panel(Did::Remove));
            buttons.push(remove.into());
        }
        page.push(self.line(buttons).spacing(9).into());
        if let Some(state) = panel.states.get(&service) {
            let (told, color) = self.told(service, state);
            page.push(words(told, 13.0, color).line_height(1.5).into());
        }
        let page = self.lines(page).spacing(17).padding(Padding::from([20, 26])).width(Fill);
        scrollable(page).style(theme::scroll).direction(thin()).width(Fill).height(Fill).into()
    }

    fn field(&self, field: &'static Field) -> View<'_> {
        let hidden = field.secret && !self.panel.shown;
        let typed = self.panel.typed.get(field.key).map_or("", String::as_str);
        let input = text_input(field.example, typed)
            .id(field.key)
            .secure(hidden)
            .on_input(|text| Message::Panel(Did::Type(field.key, text)))
            .on_submit(Message::Panel(Did::Save))
            .size(14)
            .padding(Padding::from([9, 11]).right(if field.secret { 74.0 } else { 11.0 }))
            .style(theme::input);
        // Addresses and keys read from the left in every language.
        let input: View = if field.secret {
            let small = |sign, did| {
                button(icon(sign, 15.0, theme::FAINT))
                    .padding(7)
                    .style(theme::plain)
                    .on_press(Message::Panel(did))
            };
            let eye = if self.panel.shown { Icon::Hide } else { Icon::Show };
            let tools = row![small(Icon::Paste, Did::Paste(field.key)), small(eye, Did::Show)];
            let tools = Row::new().push(space::horizontal()).push(tools.spacing(2));
            let tools = container(tools).padding(Padding::ZERO.right(5)).center_y(Fill);
            iced::widget::stack![input, tools].into()
        } else {
            input.into()
        };
        let label = words(self.say(field.label), 13.0, theme::MUTED);
        self.lines([label.into(), input]).spacing(6).width(Fill).into()
    }

    fn told(&self, service: Service, state: &State) -> (String, iced::Color) {
        let name = self.say(service.words()[0]);
        let trouble = match state {
            State::Checking => return (self.say("checking").to_owned(), theme::MUTED),
            State::Works if service == Service::Email => {
                let to = self.keys.get("ALERT_EMAIL").map_or("", String::as_str);
                return (self.say("mailWorks").replace("{to}", to), theme::UP);
            }
            State::Works => return (self.say("works").to_owned(), theme::UP),
            State::Trouble(trouble) => trouble,
        };
        let color = if trouble.is_passing() { theme::MUTED } else { theme::DOWN };
        let field = |key, field| self.say(key).replace("{field}", self.say(field));
        let told = match trouble {
            Trouble::Missing(label) => field("missing", label),
            Trouble::Wrong(label) => field("wrong", label),
            Trouble::Refused => self.say("refused").replace("{name}", self.named(service, name)),
            Trouble::Busy => self.say("busy").replace("{name}", self.named(service, name)),
            Trouble::Unreachable => {
                self.say("unreachable").replace("{name}", self.named(service, name))
            }
            Trouble::Odd(why) => self.say("odd").replace("{why}", why),
            Trouble::NotKept(why) => self.say("notKept").replace("{why}", why),
        };
        (told, color)
    }

    /// Who answered: for AI and filings, not the name of the extra.
    fn named(&self, service: Service, name: &'static str) -> &'static str {
        match service {
            Service::Ai if self.panel.writer != Writer::Other => self.panel.writer.name(self.lang),
            Service::Sec => "SEC",
            Service::Ai => say(self.lang, "aiService"),
            _ => name,
        }
    }
}

fn sign(service: Service) -> Icon {
    match service {
        Service::Finnhub => Icon::Company,
        Service::Sec => Icon::Filings,
        Service::Adanos => Icon::Talk,
        Service::Alphai => Icon::News,
        Service::Email => Icon::Mail,
        Service::Ai => Icon::Sparkles,
    }
}
