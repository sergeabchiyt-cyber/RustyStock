//! The market heatmap: a squarified treemap (Bruls, Huizing and van Wijk) drawn as SVG.

use crate::{format, i18n::Lang, market::Quote, web::stock_url};
use maud::{Markup, html};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

/// Lays `weights` out inside `area`, keeping tiles as close to square as possible.
/// Weights must be positive and sorted from largest to smallest.
pub fn squarify(weights: &[f64], area: Rect) -> Vec<Rect> {
    let total: f64 = weights.iter().sum();
    if total <= 0.0 || area.w <= 0.0 || area.h <= 0.0 {
        return vec![Rect { w: 0.0, h: 0.0, ..area }; weights.len()];
    }
    let scale = area.w * area.h / total;
    let sizes: Vec<f64> = weights.iter().map(|w| w * scale).collect();
    let mut out = Vec::with_capacity(sizes.len());
    let mut free = area;
    let mut rest = &sizes[..];
    while !rest.is_empty() {
        let side = free.w.min(free.h);
        let mut count = 1;
        while count < rest.len() && worst(&rest[..=count], side) <= worst(&rest[..count], side) {
            count += 1;
        }
        let (row, after) = rest.split_at(count);
        let depth = row.iter().sum::<f64>() / side;
        let mut offset = 0.0;
        for size in row {
            let length = size / depth;
            out.push(if free.w >= free.h {
                Rect { x: free.x, y: free.y + offset, w: depth, h: length }
            } else {
                Rect { x: free.x + offset, y: free.y, w: length, h: depth }
            });
            offset += length;
        }
        if free.w >= free.h {
            free.x += depth;
            free.w = (free.w - depth).max(f64::MIN_POSITIVE);
        } else {
            free.y += depth;
            free.h = (free.h - depth).max(f64::MIN_POSITIVE);
        }
        rest = after;
    }
    out
}

/// The least square tile of a row laid along `side`.
fn worst(row: &[f64], side: f64) -> f64 {
    let sum: f64 = row.iter().sum();
    let max = row.iter().copied().fold(f64::MIN, f64::max);
    let min = row.iter().copied().fold(f64::MAX, f64::min);
    (side * side * max / (sum * sum)).max(sum * sum / (side * side * min))
}

pub struct Tiles<'a> {
    pub name: Option<&'static str>,
    pub quotes: Vec<&'a Quote>,
}

/// Which of the nine heat colours a move gets, from -4 to 4.
pub fn heat(change_pct: f64, full_scale: f64) -> i32 {
    (change_pct / full_scale * 4.0).round().clamp(-4.0, 4.0) as i32
}

fn heat_class(level: i32) -> String {
    match level {
        0 => "heat0".into(),
        up if up > 0 => format!("heatu{up}"),
        down => format!("heatd{}", -down),
    }
}

/// Ticker without its exchange suffix, which every tile in a market shares.
fn short(symbol: &str) -> &str {
    let base = symbol.split_once('.').map_or(symbol, |(base, _)| base);
    base.strip_suffix("=X").or_else(|| base.strip_suffix("-USD")).unwrap_or(base)
}

pub fn render(
    lang: Lang,
    groups: &[Tiles],
    (width, height): (f64, f64),
    full_scale: f64,
    label: &str,
    class: &str,
) -> Markup {
    // Without market caps (currencies, or a degraded feed) every tile is the same size.
    let sized =
        groups.iter().flat_map(|g| &g.quotes).all(|q| q.market_cap.is_some_and(|cap| cap > 0.0));
    // Raw market caps would leave the small companies unreadable; this softens the range.
    let weight = |q: &Quote| if sized { q.market_cap.unwrap_or(1.0).powf(0.62) } else { 1.0 };

    let mut groups: Vec<(f64, _, Vec<_>)> = groups
        .iter()
        .filter(|g| !g.quotes.is_empty())
        .map(|g| {
            let mut tiles: Vec<_> = g.quotes.iter().map(|q| (weight(q), *q)).collect();
            tiles.sort_by(|a, b| b.0.total_cmp(&a.0));
            (tiles.iter().map(|t| t.0).sum(), g.name, tiles)
        })
        .collect();
    groups.sort_by(|a, b| b.0.total_cmp(&a.0));

    let whole = Rect { x: 0.0, y: 0.0, w: width, h: height };
    let sizes: Vec<f64> = groups.iter().map(|g| g.0).collect();
    let areas = squarify(&sizes, whole);

    html! {
        svg class={ "treemap " (class) } viewBox=(format!("0 0 {width} {height}")) role="group" aria-label=(label) direction="ltr" {
            @for ((_, name, tiles), area) in groups.iter().zip(areas) {
                @let header = if name.is_some() { 19.0 } else { 0.0 };
                @let inner = Rect {
                    x: area.x + 1.5,
                    y: area.y + header,
                    w: (area.w - 3.0).max(0.0),
                    h: (area.h - header - 1.5).max(0.0),
                };
                @if let Some(name) = name {
                    @if area.w > name.chars().count() as f64 * 6.6 + 6.0 {
                        text class="tm-group" x=(px(area.x + 3.0)) y=(px(area.y + 13.5)) { (name) }
                    }
                }
                @let weights: Vec<f64> = tiles.iter().map(|t| t.0).collect();
                @for ((_, quote), tile) in tiles.iter().zip(squarify(&weights, inner)) {
                    (render_tile(lang, quote, tile, full_scale))
                }
            }
        }
    }
}

fn px(value: f64) -> String {
    format!("{value:.1}")
}

/// Roughly how wide text is in Archivo, as a multiple of its size.
fn text_width(text: &str) -> f64 {
    text.chars()
        .map(|c| match c {
            'M' | 'W' | '%' => 0.95,
            'G' | 'O' | 'Q' => 0.8,
            'I' | '.' | ',' | '-' => 0.33,
            '0'..='9' | 'F' | 'J' | 'L' | 'T' | '+' | '\u{2212}' => 0.63,
            _ => 0.73,
        })
        .sum()
}

fn render_tile(lang: Lang, quote: &Quote, tile: Rect, full_scale: f64) -> Markup {
    let name = short(&quote.symbol);
    let change = format::percent(lang, quote.change_pct);
    // Pick the largest type that fits the tile, or leave it to the tooltip.
    let by_width = (tile.w - 8.0) / text_width(name).max(1.7);
    let size = by_width.min(tile.h * 0.36).min(30.0);
    let (cx, cy) = (tile.x + tile.w / 2.0, tile.y + tile.h / 2.0);
    let small = (size * 0.62).max(9.0).min((tile.w - 8.0) / text_width(&change));
    let two_lines = size >= 11.0 && small >= 9.0 && tile.h > size + small + 8.0;
    html! {
        a href=(stock_url(&quote.symbol)) aria-label=(format!("{} {}", quote.name, change)) {
            title { (quote.name) " " (change) }
            rect class=(heat_class(heat(quote.change_pct, full_scale)))
                x=(px(tile.x + 0.75)) y=(px(tile.y + 0.75))
                width=(px((tile.w - 1.5).max(0.0))) height=(px((tile.h - 1.5).max(0.0))) {}
            @if two_lines {
                text class="tm-name" x=(px(cx)) y=(px(cy - small * 0.18)) font-size=(px(size)) { (name) }
                text class="tm-move" x=(px(cx)) y=(px(cy + small * 1.12)) font-size=(px(small)) { (change) }
            } @else if size >= 8.0 {
                text class="tm-name" x=(px(cx)) y=(px(cy + size * 0.35)) font-size=(px(size)) { (name) }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AREA: Rect = Rect { x: 0.0, y: 0.0, w: 600.0, h: 400.0 };

    #[test]
    fn tiles_fill_the_area_in_proportion() {
        let weights = [6.0, 6.0, 4.0, 3.0, 2.0, 2.0, 1.0];
        let tiles = squarify(&weights, AREA);
        for (weight, tile) in weights.iter().zip(&tiles) {
            assert!((tile.w * tile.h - weight * 10_000.0).abs() < 0.5);
            assert!(tile.x >= -0.01 && tile.x + tile.w <= 600.01);
            assert!(tile.y >= -0.01 && tile.y + tile.h <= 400.01);
        }
    }

    #[test]
    fn tiles_do_not_overlap() {
        let tiles = squarify(&[9.0, 5.0, 4.0, 4.0, 3.0, 1.0, 1.0, 0.5], AREA);
        for (i, a) in tiles.iter().enumerate() {
            for b in &tiles[i + 1..] {
                let w = (a.x + a.w).min(b.x + b.w) - a.x.max(b.x);
                let h = (a.y + a.h).min(b.y + b.h) - a.y.max(b.y);
                assert!(w < 0.01 || h < 0.01, "{a:?} overlaps {b:?}");
            }
        }
    }

    #[test]
    fn odd_input_is_harmless() {
        assert!(squarify(&[], AREA).is_empty());
        assert_eq!(squarify(&[1.0], AREA), [AREA]);
        assert_eq!(squarify(&[0.0, 0.0], AREA).len(), 2);
    }

    #[test]
    fn heat_is_clamped() {
        assert_eq!([-9.0, -0.2, 0.0, 1.5, 9.0].map(|c| heat(c, 3.0)), [-4, 0, 0, 2, 4]);
    }

    #[test]
    fn suffixes_are_dropped_on_tiles() {
        assert_eq!(
            ["SAP.DE", "BRK-B", "BTC-USD", "EURUSD=X"].map(short),
            ["SAP", "BRK-B", "BTC", "EURUSD"]
        );
    }
}
