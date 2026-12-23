//! TradingView's Lightweight Charts, without a browser. The library runs in QuickJS, a script
//! engine of about a megabyte. `chart/host.js` gives it the few browser parts it asks for, and
//! writes down what it draws. This module sends it the mouse and paints what was written down.

use crate::theme;
use iced::{
    Color, Element, Event, Fill, Pixels, Point, Rectangle, Renderer, Size, Theme, Vector,
    alignment, mouse,
    widget::{
        canvas::{
            self, Cache, Frame, Geometry, LineCap, LineDash, LineJoin, Path, Stroke, gradient,
        },
        stack,
        text::LineHeight,
    },
    window,
};
use rquickjs::{Context, Function, Runtime};
use serde::Serialize;
use serde_json::Value;
use std::time::Instant;

#[derive(Serialize, Clone, Copy, Debug, PartialEq)]
pub struct Bar {
    pub time: i64,
    pub open: f64,
    pub high: f64,
    pub low: f64,
    pub close: f64,
    pub volume: f64,
}

/// One value for each bar, none before there is enough to go by.
pub type Values = Vec<Option<f64>>;

#[derive(Serialize)]
pub struct Line {
    pub values: Values,
    pub color: &'static str,
    pub width: u8,
    pub bars: bool,
}

#[derive(Serialize)]
pub struct Pane {
    pub lines: Vec<Line>,
    pub levels: Vec<f64>,
}

#[derive(Serialize)]
pub struct Shown<'a> {
    pub bars: &'a [Bar],
    pub months: Vec<String>,
    pub intraday: bool,
    pub candles: bool,
    pub volume: bool,
    pub rising: bool,
    pub precision: usize,
    pub up: &'static str,
    pub down: &'static str,
    pub lines: Vec<Line>,
    pub panes: Vec<Pane>,
    /// The first bar to show. The ones before it are there to scroll to.
    pub from: usize,
    /// Stay where the reader has scrolled to.
    pub keep: bool,
}

#[derive(Debug, Clone)]
pub enum Input {
    Size(Size),
    Pointer(&'static str, Point),
    Wheel(Point, Vector),
}

enum Paint {
    Color(Color),
    Gradient(Point, Point, Vec<(f32, Color)>),
}

enum Step {
    Rect(Paint, Rectangle),
    /// With the box around it.
    Fill(Paint, Path, Rectangle),
    Stroke(Paint, Path, f32, LineCap, LineJoin, Vec<f32>),
    Text {
        color: Color,
        text: String,
        at: Point,
        size: f32,
        x: alignment::Horizontal,
        y: alignment::Vertical,
        bold: bool,
    },
}

/// One of the library's canvases.
struct Layer {
    id: u64,
    area: Rectangle,
    /// Over the others, for the crosshair and its labels.
    above: bool,
    steps: Vec<Step>,
    drawing: Cache,
}

pub struct Chart {
    context: Context,
    // Dropped after the context, which belongs to it.
    _runtime: Runtime,
    started: Instant,
    layers: Vec<Layer>,
    pub size: Size,
    scale: f32,
    /// Milliseconds until the library wants to run again.
    due: Option<f64>,
    pub hovered: Option<usize>,
    /// Whether the pointer was last seen over it.
    pointed: bool,
    /// Where each pane starts, from the top.
    pub panes: Vec<f32>,
}

type Failure = Box<dyn std::error::Error>;

impl Chart {
    pub fn new() -> Result<Self, Failure> {
        let runtime = Runtime::new()?;
        runtime.set_memory_limit(48 << 20);
        let context = Context::full(&runtime)?;
        context.with(|js| -> Result<(), Failure> {
            let run = |name: &str, source: &str| {
                js.eval::<(), _>(source).map_err(|_| format!("{name}: {}", problem(&js)))
            };
            js.globals().set("measure_", Function::new(js.clone(), theme::text_width)?)?;
            run("host.js", include_str!("../chart/host.js"))?;
            run(
                "lightweight-charts",
                include_str!("../chart/lightweight-charts.standalone.production.js"),
            )?;
            run("chart.js", include_str!("../chart/chart.js"))?;
            Ok(())
        })?;
        Ok(Self {
            context,
            _runtime: runtime,
            started: Instant::now(),
            layers: vec![],
            size: Size::ZERO,
            scale: 1.0,
            due: None,
            hovered: None,
            pointed: false,
            panes: vec![],
        })
    }

    fn run(&mut self, source: &str) {
        self.context.with(|js| {
            if js.eval::<(), _>(source).is_err() {
                eprintln!("chart: {}", problem(&js));
            }
        });
        self.tick();
    }

    pub fn show(&mut self, shown: &Shown) {
        let data = serde_json::to_string(shown).expect("plain numbers");
        // As a string literal, which is also how JSON writes one.
        let text = serde_json::to_string(&data).expect("a string");
        self.run(&format!("app.show({text})"));
        self.context.with(|js| js.run_gc());
    }

    /// The window's pixels for each of ours, so lines stay sharp.
    pub fn set_scale(&mut self, scale: f32) {
        self.scale = scale;
        self.run(&format!("host.scale({scale})"));
    }

    pub fn input(&mut self, input: Input) {
        match input {
            Input::Size(size) => {
                self.size = size;
                self.run(&format!("app.size({}, {})", size.width.floor(), size.height.floor()));
            }
            Input::Pointer(kind, at) => {
                self.pointed = kind != "leave";
                self.run(&format!("host.pointer('{kind}', {}, {})", at.x, at.y));
            }
            Input::Wheel(at, by) => self.run(&format!(
                "host.pointer('wheel', {}, {}, {{ deltaX: {}, deltaY: {}, deltaMode: 0 }})",
                at.x, at.y, -by.x, -by.y
            )),
        }
    }

    pub fn is_moving(&self) -> bool {
        self.due.is_some()
    }

    pub fn tick(&mut self) {
        // What the library left for later, as a browser would run between two events.
        self.context.with(|js| {
            if let Err(error) = js.drain_jobs() {
                eprintln!("chart: {error}");
            }
        });
        let now = self.started.elapsed().as_secs_f64() * 1000.0;
        let answer = self.context.with(|js| -> rquickjs::Result<(f64, String, i64, String)> {
            let due: f64 = js.eval(format!("host.tick({now})"))?;
            Ok((due, js.eval("host.drawn()")?, js.eval("app.hovered()")?, js.eval("app.panes()")?))
        });
        let Ok((due, drawn, hovered, panes)) = answer else {
            return self.context.with(|js| eprintln!("chart: {}", problem(&js)));
        };
        self.due = (due >= 0.0).then_some(due);
        self.hovered = usize::try_from(hovered).ok();
        self.panes = serde_json::from_str(&panes).unwrap_or_default();
        let mut before = std::mem::take(&mut self.layers);
        let canvases = serde_json::from_str::<Vec<Value>>(&drawn).unwrap_or_default();
        let layers = canvases.iter().map(|canvas| {
            let area = Rectangle::new(
                Point::new(number(&canvas["x"]), number(&canvas["y"])),
                Size::new(number(&canvas["width"]), number(&canvas["height"])),
            );
            let id = canvas["id"].as_u64().unwrap_or_default();
            // Unchanged ones keep their drawing, so only what moved is painted again.
            if canvas["log"].is_null()
                && let Some(at) = before.iter().position(|layer| layer.id == id)
            {
                return Layer { area, ..before.swap_remove(at) };
            }
            let steps = steps(&canvas["log"], 1.0 / self.scale);
            Layer { id, area, above: canvas["above"] == true, steps, drawing: Cache::new() }
        });
        self.layers = layers.collect();
    }

    pub fn view<'a, Message: 'a>(
        &'a self,
        send: impl Fn(Input) -> Message + 'a,
        // Whether the mouse wheel zooms.
        wheel: bool,
    ) -> Element<'a, Message> {
        // Text is painted after shapes within one of these, so the labels over it need their own.
        let above = canvas::Canvas::new(Above(self)).width(Fill).height(Fill);
        stack![
            canvas::Canvas::new(Surface { chart: self, send, wheel }).width(Fill).height(Fill),
            above
        ]
        .into()
    }
}

fn problem(js: &rquickjs::Ctx) -> String {
    let caught = js.catch();
    caught.as_exception().map_or_else(|| format!("{caught:?}"), |error| error.to_string())
}

// ---- reading what was drawn ----

fn number(value: &Value) -> f32 {
    value.as_f64().unwrap_or_default() as f32
}

/// White and black by name, "#rgb", "#rrggbb", "#rrggbbaa", "rgb(…)" and "rgba(…)", which is all the library writes.
fn color(text: &str, alpha: f32) -> Color {
    let parsed = if text.starts_with('#') {
        text.parse::<Color>().ok()
    } else {
        let inside = text.split_once('(').and_then(|(_, rest)| rest.strip_suffix(')'));
        let parts: Vec<f32> = inside
            .unwrap_or_default()
            .split(',')
            .filter_map(|part| part.trim().parse().ok())
            .collect();
        match parts[..] {
            [r, g, b] => Some(Color::from_rgb(r / 255.0, g / 255.0, b / 255.0)),
            [r, g, b, a] => Some(Color::from_rgba(r / 255.0, g / 255.0, b / 255.0, a)),
            _ => None,
        }
    };
    let parsed = parsed.or(match text {
        "white" => Some(Color::WHITE),
        "black" => Some(Color::BLACK),
        _ => None,
    });
    parsed.unwrap_or(Color::TRANSPARENT).scale_alpha(alpha)
}

fn paint(value: &Value, unit: f32) -> Paint {
    if let Some(text) = value[0].as_str() {
        return Paint::Color(color(text, number(&value[1])));
    }
    let point = |x: usize| Point::new(number(&value[0][x]) * unit, number(&value[0][x + 1]) * unit);
    let stops = value[1].as_array().into_iter().flatten();
    let stops = stops.map(|stop| {
        (number(&stop[0]), color(stop[1].as_str().unwrap_or_default(), number(&value[2])))
    });
    Paint::Gradient(point(0), point(2), stops.collect())
}

fn path(steps: &Value, unit: f32) -> Path {
    Path::new(|path| {
        for step in steps.as_array().into_iter().flatten() {
            let n = |at: usize| number(&step[at]) * unit;
            let point = |at: usize| Point::new(n(at), n(at + 1));
            match step[0].as_str().unwrap_or_default() {
                "M" => path.move_to(point(1)),
                "L" => path.line_to(point(1)),
                "C" => path.bezier_curve_to(point(1), point(3), point(5)),
                "A" => path.circle(point(1), n(3)),
                "T" => path.arc_to(point(1), point(3), n(5)),
                "R" => path.rounded_rectangle(point(1), Size::new(n(3), n(4)), n(5).into()),
                "Z" => path.close(),
                _ => {}
            }
        }
    })
}

/// The box around a path of straight lines and round corners.
fn around(steps: &Value, unit: f32) -> Rectangle {
    let (mut from, mut to) = (Point::new(f32::MAX, f32::MAX), Point::new(f32::MIN, f32::MIN));
    let mut reach = |x: f32, y: f32| {
        from = Point::new(from.x.min(x), from.y.min(y));
        to = Point::new(to.x.max(x), to.y.max(y));
    };
    for step in steps.as_array().into_iter().flatten() {
        let n = |at: usize| number(&step[at]) * unit;
        match step[0].as_str() {
            Some("M" | "L") => reach(n(1), n(2)),
            Some("R") => {
                reach(n(1), n(2));
                reach(n(1) + n(3), n(2) + n(4));
            }
            _ => {}
        }
    }
    Rectangle::new(from, Size::new((to.x - from.x).max(0.0), (to.y - from.y).max(0.0)))
}

fn steps(log: &Value, unit: f32) -> Vec<Step> {
    let mut steps: Vec<Step> = vec![];
    for step in log.as_array().into_iter().flatten().filter_map(|step| read(step, unit)) {
        // A label's box covers the numbers under it.
        if let Step::Fill(Paint::Color(color), _, area) = &step
            && color.a == 1.0
        {
            let area = area.expand(3.0);
            steps.retain(|step| !matches!(step, Step::Text { at, .. } if area.contains(*at)));
        }
        steps.push(step);
    }
    steps
}

fn read(step: &Value, unit: f32) -> Option<Step> {
    let n = |at: usize| number(&step[at]) * unit;
    Some(match step[0].as_str()? {
        "rect" => {
            let at = Point::new(n(2).min(n(2) + n(4)), n(3).min(n(3) + n(5)));
            Step::Rect(paint(&step[1], unit), Rectangle::new(at, Size::new(n(4).abs(), n(5).abs())))
        }
        "fill" => Step::Fill(paint(&step[1], unit), path(&step[2], unit), around(&step[2], unit)),
        "stroke" => {
            let cap = match step[4].as_str() {
                Some("round") => LineCap::Round,
                Some("square") => LineCap::Square,
                _ => LineCap::Butt,
            };
            let join = if step[5] == "round" { LineJoin::Round } else { LineJoin::Miter };
            let dash = step[6].as_array()?.iter().map(|part| number(part) * unit).collect();
            Step::Stroke(paint(&step[1], unit), path(&step[2], unit), n(3), cap, join, dash)
        }
        "text" => {
            let Paint::Color(color) = paint(&step[1], unit) else { return None };
            Step::Text {
                color,
                text: step[2].as_str()?.to_owned(),
                at: Point::new(n(3), n(4)),
                size: n(5),
                x: match step[6].as_str()? {
                    "center" => alignment::Horizontal::Center,
                    "right" | "end" => alignment::Horizontal::Right,
                    _ => alignment::Horizontal::Left,
                },
                y: match step[7].as_str()? {
                    "middle" => alignment::Vertical::Center,
                    "top" | "hanging" => alignment::Vertical::Top,
                    _ => alignment::Vertical::Bottom,
                },
                bold: step[8] == true,
            }
        }
        _ => return None,
    })
}

// ---- painting ----

fn style(paint: &Paint) -> canvas::Style {
    match paint {
        Paint::Color(color) => canvas::Style::Solid(*color),
        Paint::Gradient(from, to, stops) => {
            let gradient =
                stops.iter().fold(gradient::Linear::new(*from, *to), |all, (at, color)| {
                    all.add_stop(*at, *color)
                });
            canvas::Style::Gradient(canvas::Gradient::Linear(gradient))
        }
    }
}

fn fill(paint: &Paint) -> canvas::Fill {
    canvas::Fill { style: style(paint), ..canvas::Fill::default() }
}

impl Chart {
    fn paint(&self, above: bool, renderer: &Renderer) -> Vec<Geometry> {
        let layers = self.layers.iter().filter(|layer| layer.above == above);
        layers
            .map(|layer| {
                layer.drawing.draw_with_bounds(renderer, layer.area, |frame| {
                    frame.translate(Vector::new(layer.area.x, layer.area.y));
                    layer.draw(frame);
                })
            })
            .collect()
    }
}

impl Layer {
    fn draw(&self, frame: &mut Frame) {
        for step in &self.steps {
            match step {
                Step::Rect(paint, area) => {
                    frame.fill_rectangle(area.position(), area.size(), fill(paint))
                }
                Step::Fill(paint, path, _) => frame.fill(path, fill(paint)),
                Step::Stroke(paint, path, width, line_cap, line_join, dash) => frame.stroke(
                    path,
                    Stroke {
                        style: style(paint),
                        width: *width,
                        line_cap: *line_cap,
                        line_join: *line_join,
                        line_dash: LineDash { segments: dash, offset: 0 },
                    },
                ),
                Step::Text { color, text, at, size, x, y, bold } => {
                    let mut at = *at;
                    if *x == alignment::Horizontal::Center {
                        // Text isn't cut at the edge, so a date there is moved inside or left out.
                        let half = theme::text_width(text.clone(), (*size).into()) as f32 / 2.0;
                        if !(0.0..=self.area.width).contains(&at.x) {
                            continue;
                        }
                        at.x = at.x.min(self.area.width - half).max(half);
                    }
                    let mut content = text.clone();
                    let height = size * 1.3;
                    // A single centered line that reads from the right ends up at infinity in
                    // iced 0.14, and one of two lines doesn't.
                    if text.contains(|c| ('\u{590}'..='\u{8ff}').contains(&c)) {
                        content.push_str("\n ");
                        at.y += match y {
                            alignment::Vertical::Top => 0.0,
                            alignment::Vertical::Center => height / 2.0,
                            alignment::Vertical::Bottom => height,
                        };
                    }
                    frame.fill_text(canvas::Text {
                        content,
                        position: at,
                        line_height: LineHeight::Absolute(height.into()),
                        color: *color,
                        size: Pixels(*size),
                        font: if *bold { theme::BOLD } else { theme::SANS },
                        align_x: (*x).into(),
                        align_y: *y,
                        ..canvas::Text::default()
                    });
                }
            }
        }
    }
}

struct Above<'a>(&'a Chart);

impl<Message> canvas::Program<Message> for Above<'_> {
    type State = ();

    fn draw(
        &self,
        _: &(),
        renderer: &Renderer,
        _: &Theme,
        _: Rectangle,
        _: mouse::Cursor,
    ) -> Vec<Geometry> {
        self.0.paint(true, renderer)
    }
}

struct Surface<'a, F> {
    chart: &'a Chart,
    send: F,
    wheel: bool,
}

#[derive(Default)]
struct Pointer {
    held: bool,
    clicked: Option<(Instant, Point)>,
}

impl<Message, F: Fn(Input) -> Message> canvas::Program<Message> for Surface<'_, F> {
    type State = Pointer;

    fn update(
        &self,
        state: &mut Pointer,
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<canvas::Action<Message>> {
        let send = |input| Some(canvas::Action::publish((self.send)(input)));
        let at = cursor.position().map(|at| Point::new(at.x - bounds.x, at.y - bounds.y));
        match event {
            Event::Window(window::Event::RedrawRequested(_))
                if bounds.size() != self.chart.size =>
            {
                send(Input::Size(bounds.size()))
            }
            Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                if cursor.is_over(bounds) || state.held {
                    send(Input::Pointer("move", at?))
                } else if self.chart.pointed {
                    send(Input::Pointer("leave", Point::ORIGIN))
                } else {
                    None
                }
            }
            Event::Mouse(mouse::Event::CursorLeft) if self.chart.pointed => {
                send(Input::Pointer("leave", Point::ORIGIN))
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
                if cursor.is_over(bounds) =>
            {
                state.held = true;
                Some(
                    canvas::Action::publish((self.send)(Input::Pointer("down", at?))).and_capture(),
                )
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) if state.held => {
                state.held = false;
                let at = at?;
                let again = state.clicked.is_some_and(|(when, place)| {
                    when.elapsed().as_millis() < 450 && place.distance(at) < 5.0
                });
                state.clicked = (!again).then(|| (Instant::now(), at));
                send(Input::Pointer(if again { "double" } else { "up" }, at))
            }
            Event::Mouse(mouse::Event::WheelScrolled { delta })
                if self.wheel && cursor.is_over(bounds) =>
            {
                let by = match *delta {
                    mouse::ScrollDelta::Lines { x, y } => Vector::new(x * 100.0, y * 100.0),
                    mouse::ScrollDelta::Pixels { x, y } => Vector::new(x, y),
                };
                Some(canvas::Action::publish((self.send)(Input::Wheel(at?, by))).and_capture())
            }
            _ => None,
        }
    }

    fn draw(
        &self,
        _: &Pointer,
        renderer: &Renderer,
        _: &Theme,
        _: Rectangle,
        _: mouse::Cursor,
    ) -> Vec<Geometry> {
        self.chart.paint(false, renderer)
    }

    fn mouse_interaction(
        &self,
        state: &Pointer,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        match cursor.is_over(bounds) {
            _ if state.held => mouse::Interaction::Grabbing,
            true => mouse::Interaction::Crosshair,
            false => mouse::Interaction::default(),
        }
    }
}
