//! Small pictures: icons, company logos, a day's course, ranges and the trend dial.

use crate::theme;
use iced::{
    Color, Element, Fill, Length, Point, Rectangle, Renderer, Size, Theme, Vector, mouse,
    widget::{
        canvas::{
            self, Cache, Frame, Geometry, LineCap, LineJoin, Path, Stroke, gradient, path::Arc,
        },
        center, image, svg, text,
    },
};
use rustystock::web;
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    f32::consts::PI,
};

macro_rules! icons {
    ($($name:ident = $file:literal),* $(,)?) => {
        #[derive(Clone, Copy, Debug, PartialEq)]
        pub enum Icon { $($name),* }

        impl Icon {
            fn source(self) -> &'static [u8] {
                match self { $(Self::$name => include_bytes!(concat!("../icons/", $file, ".svg"))),* }
            }
        }
    };
}

icons! {
    Back = "arrow-left", Leave = "arrow-up-right", Bell = "bell", BellRing = "bell-ring",  Markets = "layout-dashboard",
    Heatmap = "layout-grid", AddList = "list-plus",  Plus = "plus",  Search = "search", Star = "star", StarFull = "star-full",
    Trash = "trash-2", Offline = "wifi-off", Close = "x", Key = "key-round", Show = "eye", Hide = "eye-off",
    Paste = "clipboard-paste", Sparkles = "sparkles", Lock = "lock", Mail = "mail", Filings = "landmark",
    Talk = "message-circle", News = "newspaper", Company = "building-2",
}

pub fn icon<'a, M: 'a>(icon: Icon, size: f32, color: Color) -> Element<'a, M> {
    svg(svg::Handle::from_memory(icon.source()))
        .width(size)
        .height(size)
        .style(move |_, _| svg::Style { color: Some(color) })
        .into()
}

pub fn mark<'a, M: 'a>(size: f32) -> Element<'a, M> {
    svg(svg::Handle::from_memory(include_bytes!("../../assets/logo.svg").as_slice()))
        .width(size)
        .height(size)
        .into()
}

// ---- logos ----

/// Pixels across a decoded logo. Enough for the largest place it is shown, on a sharp screen.
const LOGO: u32 = 88;

thread_local! {
    static LOGOS: RefCell<HashMap<&'static str, Option<image::Handle>>> = RefCell::default();
}

/// A bitmap logo on its plate, with round corners.
fn decode(bytes: &[u8], light: bool) -> Option<image::Handle> {
    use ::image::{ImageFormat, Rgba, imageops};
    let found = ::image::load_from_memory_with_format(bytes, ImageFormat::WebP).ok()?.into_rgba8();
    let mut logo = imageops::resize(&found, LOGO, LOGO, imageops::FilterType::Lanczos3);
    let plate = if light { [0xf4, 0xf2, 0xec, 0xff] } else { [0, 0, 0, 0] };
    let radius = LOGO as f32 * 0.2;
    for (x, y, pixel) in logo.enumerate_pixels_mut() {
        let mut under = Rgba(plate);
        ::image::Pixel::blend(&mut under, pixel);
        // How far outside the round corner's circle this pixel is.
        let inset = |at: u32| {
            let at = at as f32 + 0.5;
            (radius - at).max(at - (LOGO as f32 - radius)).max(0.0)
        };
        let edge = (radius - inset(x).hypot(inset(y)) + 0.5).clamp(0.0, 1.0);
        under.0[3] = (f32::from(under.0[3]) * edge) as u8;
        *pixel = under;
    }
    Some(image::Handle::from_rgba(LOGO, LOGO, logo.into_raw()))
}

/// A company's logo, or its first letter on a color of its own.
pub fn logo<'a, M: 'a>(symbol: &str, name: &str, size: f32) -> Element<'a, M> {
    if let Some((file, light)) = web::logo_file(symbol)
        && let Some(bytes) = web::asset(&format!("logos/{file}"))
    {
        if file.ends_with(".svg") {
            let drawing =
                svg(svg::Handle::from_memory(bytes)).width(size * 0.94).height(size * 0.94);
            let plate = if light { iced::color!(0xf4f2ec) } else { Color::TRANSPARENT };
            return center(drawing)
                .width(size)
                .height(size)
                .style(theme::plate(plate, size))
                .into();
        }
        let known = LOGOS
            .with_borrow_mut(|all| all.entry(file).or_insert_with(|| decode(bytes, light)).clone());
        if let Some(handle) = known {
            return image(handle).width(size).height(size).into();
        }
    }
    const PLATES: [Color; 6] = [
        iced::color!(0x2b4a43),
        iced::color!(0x4a3a2b),
        iced::color!(0x35405c),
        iced::color!(0x4c3350),
        iced::color!(0x3d4a2b),
        iced::color!(0x523434),
    ];
    let name = if name.trim().is_empty() { symbol } else { name.trim() };
    let letter = name.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default();
    let plate = PLATES[symbol.bytes().map(usize::from).sum::<usize>() % PLATES.len()];
    let letter = text(letter).size(size * 0.46).font(theme::BOLD).color(theme::INK);
    center(letter).width(size).height(size).style(theme::plate(plate, size)).into()
}

// ---- drawings ----

/// Keeps a drawing until what it shows changes, so it isn't painted again for nothing.
#[derive(Default)]
pub struct Kept {
    drawing: Cache,
    of: Cell<u64>,
}

impl Kept {
    pub fn draw(
        &self,
        of: u64,
        renderer: &Renderer,
        size: Size,
        draw: impl FnOnce(&mut Frame),
    ) -> Geometry {
        if self.of.replace(of) != of {
            self.drawing.clear();
        }
        self.drawing.draw(renderer, size, draw)
    }
}

/// A number that changes with what is shown.
pub fn print(values: impl IntoIterator<Item = f64>) -> u64 {
    values.into_iter().fold(0xcbf2_9ce4_8422_2325, |all: u64, value| {
        (all ^ value.to_bits()).wrapping_mul(0x0100_0000_01b3).rotate_left(17)
    })
}

/// The day's course, colored by where it stands against yesterday's close.
pub struct Spark<'a> {
    values: &'a [f64],
    /// Yesterday's close, as a dashed line.
    base: Option<f64>,
    filled: bool,
}

pub fn spark<'a, M: 'a>(
    values: &'a [f64],
    base: Option<f64>,
    filled: bool,
    width: impl Into<Length>,
    height: f32,
) -> Element<'a, M> {
    canvas::Canvas::new(Spark { values, base, filled }).width(width).height(height).into()
}

impl<M> canvas::Program<M> for Spark<'_> {
    type State = Kept;

    fn draw(
        &self,
        kept: &Kept,
        renderer: &Renderer,
        _: &Theme,
        bounds: Rectangle,
        _: mouse::Cursor,
    ) -> Vec<Geometry> {
        let (Some(first), Some(last)) = (self.values.first(), self.values.last()) else {
            return vec![];
        };
        if self.values.len() < 2 {
            return vec![];
        }
        let of = print(self.values.iter().copied().chain(self.base));
        vec![kept.draw(of, renderer, bounds.size(), |frame| {
            let (width, height) = (frame.width(), frame.height());
            let color = theme::trend(last - self.base.unwrap_or(*first));
            let all = || self.values.iter().copied().chain(self.base);
            let (low, high) =
                all().fold((f64::MAX, f64::MIN), |(low, high), v| (low.min(v), high.max(v)));
            let y = |value: f64| {
                let share = if high > low { (value - low) / (high - low) } else { 0.5 };
                2.0 + (1.0 - share as f32) * (height - 4.0)
            };
            let step = width / (self.values.len() - 1) as f32;
            let points = || {
                self.values
                    .iter()
                    .enumerate()
                    .map(|(i, value)| Point::new(i as f32 * step, y(*value)))
            };
            if self.filled {
                let area = Path::new(|path| {
                    path.move_to(Point::new(0.0, height));
                    points().for_each(|at| path.line_to(at));
                    path.line_to(Point::new(width, height));
                    path.close();
                });
                let fade = gradient::Linear::new(Point::ORIGIN, Point::new(0.0, height))
                    .add_stop(0.0, color.scale_alpha(0.24))
                    .add_stop(1.0, color.scale_alpha(0.0));
                frame.fill(&area, canvas::Gradient::Linear(fade));
            }
            if let Some(base) = self.base {
                let dash = Stroke {
                    line_dash: canvas::LineDash { segments: &[2.0, 3.0], offset: 0 },
                    ..Stroke::default().with_color(theme::LINE_STRONG)
                };
                frame.stroke(
                    &Path::line(Point::new(0.0, y(base)), Point::new(width, y(base))),
                    dash,
                );
            }
            let line = Path::new(|path| {
                points()
                    .enumerate()
                    .for_each(|(i, at)| if i == 0 { path.move_to(at) } else { path.line_to(at) });
            });
            let stroke =
                Stroke::default().with_color(color).with_width(1.6).with_line_join(LineJoin::Round);
            frame.stroke(&line, stroke.with_line_cap(LineCap::Round));
        })]
    }
}

/// Where the price is between a low and a high.
pub struct Between(f32);

pub fn between<'a, M: 'a>(low: f64, price: f64, high: f64) -> Element<'a, M> {
    let share = if high > low { ((price - low) / (high - low)).clamp(0.0, 1.0) } else { 0.5 };
    canvas::Canvas::new(Between(share as f32)).width(Fill).height(10).into()
}

impl<M> canvas::Program<M> for Between {
    type State = Kept;

    fn draw(
        &self,
        kept: &Kept,
        renderer: &Renderer,
        _: &Theme,
        bounds: Rectangle,
        _: mouse::Cursor,
    ) -> Vec<Geometry> {
        vec![kept.draw(print([f64::from(self.0)]), renderer, bounds.size(), |frame| {
            let middle = frame.height() / 2.0;
            let at = 4.0 + self.0 * (frame.width() - 8.0);
            let bar = |to: f32| {
                Path::rounded_rectangle(
                    Point::new(0.0, middle - 1.5),
                    Size::new(to, 3.0),
                    1.5.into(),
                )
            };
            frame.fill(&bar(frame.width()), theme::LINE_STRONG);
            frame.fill(&bar(at), theme::BRAND.scale_alpha(0.55));
            frame.fill(&Path::circle(Point::new(at, middle), 4.0), theme::INK);
        })]
    }
}

/// Which way the averages and oscillators lean, from -1 to 1, on a dial.
pub struct Dial(f64);

pub fn dial<'a, M: 'a>(lean: f64) -> Element<'a, M> {
    canvas::Canvas::new(Dial(lean)).width(168).height(92).into()
}

impl<M> canvas::Program<M> for Dial {
    type State = Kept;

    fn draw(
        &self,
        kept: &Kept,
        renderer: &Renderer,
        _: &Theme,
        bounds: Rectangle,
        _: mouse::Cursor,
    ) -> Vec<Geometry> {
        vec![kept.draw(print([self.0]), renderer, bounds.size(), |frame| {
            let middle = Point::new(frame.width() / 2.0, frame.height() - 8.0);
            let radius = frame.width() / 2.0 - 8.0;
            let lean = self.0.clamp(-1.0, 1.0) as f32;
            // Five parts, as many as there are words for the trend.
            let here = ((lean + 1.0) / 2.0 * 5.0).min(4.0) as usize;
            let colors = [theme::DOWN, theme::DOWN, theme::FAINT, theme::UP, theme::UP];
            for (part, color) in colors.into_iter().enumerate() {
                let from = PI + PI * (part as f32 / 5.0) + 0.025;
                let arc = Path::new(|path| {
                    path.arc(Arc {
                        center: middle,
                        radius,
                        start_angle: iced::Radians(from),
                        end_angle: iced::Radians(from + PI / 5.0 - 0.05),
                    });
                });
                let color = if part == here { color } else { color.scale_alpha(0.2) };
                frame.stroke(&arc, Stroke::default().with_color(color).with_width(9.0));
            }
            let angle = PI + PI * (lean + 1.0) / 2.0;
            let tip = middle + Vector::new(angle.cos(), angle.sin()) * (radius - 14.0);
            let needle = Stroke::default()
                .with_color(theme::INK)
                .with_width(2.5)
                .with_line_cap(LineCap::Round);
            frame.stroke(&Path::line(middle, tip), needle);
            frame.fill(&Path::circle(middle, 5.0), theme::INK);
        })]
    }
}
