//! Colors, type and the look of every control, from OpenStock's design.

use iced::{
    Background, Border, Color, Font, Theme, color, font,
    theme::Palette,
    widget::{button, container, rule, scrollable, text_input},
};
use std::sync::LazyLock;

pub const PAGE: Color = color!(0x080705);
pub const SIDE: Color = color!(0x0e0d0b);
pub const CARD: Color = color!(0x1f1e1a);
pub const HOVER: Color = color!(0x292823);
pub const LINE: Color = color!(0x32312c);
pub const LINE_STRONG: Color = color!(0x47463f);
pub const INK: Color = color!(0xefeeea);
pub const MUTED: Color = color!(0xb8b6b0);
pub const FAINT: Color = color!(0x9d9b94);
pub const BRAND: Color = color!(0x47d9bb);
pub const BRAND_SOFT: Color = color!(0x21352d);
pub const UP: Color = BRAND;
/// On the brand color.
pub const PAPER_INK: Color = color!(0x06120f);
pub const DOWN: Color = color!(0xf4796f);
pub const DOWN_SOFT: Color = color!(0x3d2723);

pub const SANS: Font = Font::with_name("Inter");
pub const MEDIUM: Font = Font { weight: font::Weight::Medium, ..SANS };
pub const BOLD: Font = Font { weight: font::Weight::Semibold, ..SANS };
pub const MONO: Font = Font::with_name("JetBrains Mono");

pub const FONTS: [&[u8]; 7] = [
    include_bytes!("../fonts/Inter-Regular.ttf"),
    include_bytes!("../fonts/Inter-Medium.ttf"),
    include_bytes!("../fonts/Inter-SemiBold.ttf"),
    include_bytes!("../fonts/JetBrainsMono-Regular.ttf"),
    include_bytes!("../fonts/IBMPlexSansArabic-Regular.ttf"),
    include_bytes!("../fonts/IBMPlexSansArabic-Medium.ttf"),
    include_bytes!("../fonts/IBMPlexSansArabic-SemiBold.ttf"),
];

/// How wide the chart's own labels are, which the chart needs to know before they are drawn.
pub fn text_width(text: String, size: f64) -> f64 {
    static INTER: LazyLock<ttf_parser::Face> =
        LazyLock::new(|| ttf_parser::Face::parse(FONTS[0], 0).expect("Inter"));
    let em = INTER.units_per_em();
    let wide = |c: char| match INTER.glyph_index(c) {
        Some(glyph) => INTER.glyph_hor_advance(glyph).unwrap_or_default(),
        // Arabic is in another font. The marks that set its direction have no width.
        None if ('\u{200b}'..='\u{206f}').contains(&c) => 0,
        None => em / 2,
    };
    let units: u32 = text.chars().map(wide).map(u32::from).sum();
    f64::from(units) * size / f64::from(em)
}

/// The text, cut short with an ellipsis when it is wider than its place.
pub fn fit(text: &str, size: f32, width: f32) -> String {
    let wide = |text: &str| text_width(text.to_owned(), size.into()) as f32 > width;
    if !wide(text) {
        return text.to_owned();
    }
    let mut short: String = text.to_owned();
    while short.pop().is_some() {
        let tried = format!("{}…", short.trim_end());
        if !wide(&tried) {
            return tried;
        }
    }
    String::new()
}

pub fn theme() -> Theme {
    Theme::custom(
        "RustyStock",
        Palette {
            background: PAGE,
            text: INK,
            primary: BRAND,
            success: UP,
            warning: color!(0xe9b44c),
            danger: DOWN,
        },
    )
}

pub fn trend(change: f64) -> Color {
    if change < 0.0 { DOWN } else { UP }
}

fn line(color: Color, radius: f32) -> Border {
    Border { color, width: 1.0, radius: radius.into() }
}

fn filled(color: Color, border: Border) -> container::Style {
    container::Style { background: Some(color.into()), border, ..container::Style::default() }
}

pub fn card(_: &Theme) -> container::Style {
    filled(CARD, line(LINE, 10.0))
}

/// Behind a set of choices.
pub fn well(_: &Theme) -> container::Style {
    filled(PAGE.scale_alpha(0.6), line(LINE, 7.0))
}

pub fn side(_: &Theme) -> container::Style {
    filled(SIDE, Border::default())
}

pub fn chip(background: Color) -> impl Fn(&Theme) -> container::Style {
    move |_| filled(background, Border { radius: 5.0.into(), ..Border::default() })
}

/// Behind a logo, with corners to its size.
pub fn plate(color: Color, size: f32) -> impl Fn(&Theme) -> container::Style {
    move |_| filled(color, Border { radius: (size * 0.2).into(), ..Border::default() })
}

// No shadow: this renderer paints one outside the part it redraws, so they pile up.
pub fn dialog(_: &Theme) -> container::Style {
    filled(CARD, line(LINE_STRONG, 12.0))
}

pub fn shade(_: &Theme) -> container::Style {
    filled(PAGE.scale_alpha(0.78), Border::default())
}

pub fn separator(_: &Theme) -> rule::Style {
    rule::Style { color: LINE, radius: 0.0.into(), fill_mode: rule::FillMode::Full, snap: true }
}

fn pressable(
    status: button::Status,
    rest: Option<Color>,
    over: Color,
    text: Color,
    border: Border,
) -> button::Style {
    let background = match status {
        button::Status::Hovered | button::Status::Pressed => Some(over),
        _ => rest,
    };
    button::Style {
        background: background.map(Background::Color),
        text_color: if status == button::Status::Disabled { text.scale_alpha(0.45) } else { text },
        border,
        ..button::Style::default()
    }
}

pub fn primary(_: &Theme, status: button::Status) -> button::Style {
    let rest = if status == button::Status::Disabled { BRAND.scale_alpha(0.4) } else { BRAND };
    pressable(
        status,
        Some(rest),
        color!(0x68e6cc),
        color!(0x06120f),
        Border { radius: 7.0.into(), ..Border::default() },
    )
}

pub fn ghost(_: &Theme, status: button::Status) -> button::Style {
    pressable(status, Some(HOVER), LINE, INK, line(LINE_STRONG, 7.0))
}

pub fn plain(_: &Theme, status: button::Status) -> button::Style {
    pressable(status, None, HOVER, MUTED, Border { radius: 7.0.into(), ..Border::default() })
}

pub fn link(_: &Theme, status: button::Status) -> button::Style {
    let text = if status == button::Status::Hovered { INK } else { FAINT };
    pressable(status, None, Color::TRANSPARENT, text, Border::default())
}

/// A choice among several, such as a market or a range.
pub fn pill(chosen: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| match chosen {
        true => pressable(
            status,
            Some(BRAND_SOFT),
            BRAND_SOFT,
            BRAND,
            line(BRAND.scale_alpha(0.42), 7.0),
        ),
        false => pressable(status, None, HOVER, MUTED, line(LINE, 7.0)),
    }
}

pub fn segment(chosen: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| match chosen {
        true => pressable(
            status,
            Some(BRAND),
            BRAND,
            color!(0x06120f),
            Border { radius: 5.0.into(), ..Border::default() },
        ),
        false => {
            pressable(status, None, LINE, FAINT, Border { radius: 5.0.into(), ..Border::default() })
        }
    }
}

pub fn nav(chosen: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let border = Border { radius: 7.0.into(), ..Border::default() };
        if chosen {
            pressable(status, Some(HOVER), HOVER, INK, border)
        } else {
            pressable(status, None, CARD, MUTED, border)
        }
    }
}

/// A row of a table, or a tile, that can be opened.
pub fn row(_: &Theme, status: button::Status) -> button::Style {
    pressable(status, None, HOVER, INK, Border { radius: 6.0.into(), ..Border::default() })
}

pub fn tile(chosen: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    let edge = if chosen { BRAND.scale_alpha(0.55) } else { LINE };
    move |_, status| pressable(status, Some(CARD), HOVER, INK, line(edge, 10.0))
}

/// A button that looks like a field to type in.
pub fn field(_: &Theme, status: button::Status) -> button::Style {
    pressable(status, Some(PAGE), CARD, FAINT, line(LINE, 7.0))
}

pub fn input(_: &Theme, status: text_input::Status) -> text_input::Style {
    let focused = matches!(status, text_input::Status::Focused { .. });
    text_input::Style {
        background: PAGE.into(),
        border: line(if focused { BRAND } else { LINE_STRONG }, 7.0),
        icon: FAINT,
        placeholder: FAINT.scale_alpha(0.75),
        value: INK,
        selection: BRAND.scale_alpha(0.35),
    }
}

pub fn bare_input(theme: &Theme, status: text_input::Status) -> text_input::Style {
    text_input::Style {
        background: Color::TRANSPARENT.into(),
        border: Border::default(),
        ..input(theme, status)
    }
}

pub fn scroll(theme: &Theme, status: scrollable::Status) -> scrollable::Style {
    let mut style = scrollable::default(theme, status);
    let thumb = match status {
        scrollable::Status::Active { .. } => LINE,
        _ => LINE_STRONG,
    };
    for rail in [&mut style.vertical_rail, &mut style.horizontal_rail] {
        rail.background = None;
        rail.scroller.background = thumb.into();
        rail.scroller.border = Border { radius: 4.0.into(), ..Border::default() };
    }
    style
}
