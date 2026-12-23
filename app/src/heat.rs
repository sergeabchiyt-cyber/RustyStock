//! The heatmap: every company a tile as large as its market value, colored by its day. The
//! layout is a squarified treemap (Bruls, Huizing and van Wijk).

use crate::{
    art::{Kept, print},
    theme,
};
use iced::{
    Color, Element, Event, Fill, Pixels, Point, Rectangle, Renderer, Size, Theme, alignment, mouse,
    widget::{
        canvas::{self, Frame, Geometry, Path, Stroke},
        text::Alignment,
    },
};

#[derive(Debug, Clone, Copy, PartialEq)]
struct Rect {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

/// Lays `weights` out inside `area`, keeping tiles as close to square as possible.
/// Weights must be positive and sorted from largest to smallest.
fn squarify(weights: &[f64], area: Rect) -> Vec<Rect> {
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

#[derive(Debug, Clone, PartialEq)]
pub struct Tile {
    pub symbol: String,
    pub name: String,
    /// What to print on it.
    pub label: String,
    pub value: Option<f64>,
    pub percent: f64,
}

pub struct Group {
    pub name: String,
    pub tiles: Vec<Tile>,
}

/// Red to green, full at `scale` percent.
fn heat(percent: f64, scale: f64) -> Color {
    let (calm, up, down) = (iced::color!(0x33322d), iced::color!(0x18977d), iced::color!(0xb8493f));
    let share = ((percent.abs() / scale).min(1.0) as f32).powf(0.8);
    let to = if percent < 0.0 { down } else { up };
    let mix = |from: f32, to: f32| from + (to - from) * share;
    Color::from_rgb(mix(calm.r, to.r), mix(calm.g, to.g), mix(calm.b, to.b))
}

/// The sizes of letters on tiles. Every size of a letter is kept as a picture once drawn, which
/// with a size for each tile would be thousands.
const SIZES: [f32; 14] =
    [7.5, 8.5, 9.5, 10.5, 11.5, 12.5, 14.0, 15.5, 17.0, 19.0, 21.0, 24.0, 27.0, 30.0];

/// The largest of these that is no larger than `size`, if any.
fn letters(size: f32) -> Option<f32> {
    SIZES.into_iter().rev().find(|step| *step <= size)
}

const GAP: f64 = 1.0;
const HEADING: f64 = 20.0;

pub struct Heat<'a, F> {
    groups: &'a [Group],
    scale: f64,
    /// How many of the window's pixels one of ours is.
    pixel: f32,
    send: F,
}

/// What the mouse did, with the tile's symbol.
#[derive(Debug, Clone)]
pub enum Did {
    Over(Option<Tile>),
    Open(Tile),
}

pub fn view<'a, M: 'a>(
    groups: &'a [Group],
    scale: f64,
    pixel: f32,
    send: impl Fn(Did) -> M + 'a,
) -> Element<'a, M> {
    canvas::Canvas::new(Heat { groups, scale, pixel, send }).width(Fill).height(Fill).into()
}

#[derive(Default)]
pub struct State {
    drawing: Kept,
    over: Option<(usize, usize)>,
}

impl<F> Heat<'_, F> {
    /// Each group's place, and its tiles' places in the same order as the tiles.
    fn places(&self, size: Size) -> Vec<(Rect, Vec<Rect>)> {
        // Without market values, as for currencies, every tile is the same size.
        let sized = self
            .groups
            .iter()
            .flat_map(|group| &group.tiles)
            .all(|tile| tile.value.is_some_and(|value| value > 0.0));
        // Plain market values would leave the small companies unreadable; this softens the range.
        let weight = |tile: &Tile| if sized { tile.value.unwrap_or(1.0).powf(0.7) } else { 1.0 };
        let weights: Vec<Vec<f64>> =
            self.groups.iter().map(|group| group.tiles.iter().map(weight).collect()).collect();
        let whole = Rect { x: 0.0, y: 0.0, w: size.width.into(), h: size.height.into() };

        // Largest first, which the layout needs, and back to the order given.
        let arrange = |weights: &[f64], area: Rect| {
            let mut order: Vec<usize> = (0..weights.len()).collect();
            order.sort_by(|a, b| weights[*b].total_cmp(&weights[*a]));
            let sorted: Vec<f64> = order.iter().map(|at| weights[*at]).collect();
            let mut places = vec![area; weights.len()];
            for (at, place) in order.into_iter().zip(squarify(&sorted, area)) {
                places[at] = place;
            }
            places
        };
        let sums: Vec<f64> = weights.iter().map(|all| all.iter().sum()).collect();
        let areas = arrange(&sums, whole);
        areas
            .into_iter()
            .zip(&weights)
            .map(|(area, weights)| {
                let inner = Rect {
                    x: area.x + 2.0,
                    y: area.y + HEADING,
                    w: (area.w - 4.0).max(0.0),
                    h: (area.h - HEADING - 3.0).max(0.0),
                };
                (area, arrange(weights, inner))
            })
            .collect()
    }

    fn under(&self, bounds: Rectangle, cursor: mouse::Cursor) -> Option<(usize, usize)> {
        let at = cursor.position_in(bounds)?;
        let (x, y) = (f64::from(at.x), f64::from(at.y));
        self.places(bounds.size()).iter().enumerate().find_map(|(group, (_, tiles))| {
            let tile = tiles
                .iter()
                .position(|t| x >= t.x && x < t.x + t.w && y >= t.y && y < t.y + t.h)?;
            Some((group, tile))
        })
    }

    fn draw_tile(&self, frame: &mut Frame, tile: &Tile, place: Rect) {
        let (w, h) = ((place.w - GAP).max(0.5) as f32, (place.h - GAP).max(0.5) as f32);
        let corner = Point::new(place.x as f32, place.y as f32);
        let radius = if w.min(h) > 24.0 { 3.0 } else { 0.0 };
        frame.fill(
            &Path::rounded_rectangle(corner, Size::new(w, h), radius.into()),
            heat(tile.percent, self.scale),
        );

        let wide = theme::text_width(tile.label.clone(), 1.0) as f32;
        let Some(size) = letters((w * 0.78 / wide.max(0.5)).min(h * 0.38)) else {
            return;
        };
        let change = rustystock::numbers::percent(tile.percent);
        let small =
            (size * 0.62).max(8.5).min(w * 0.86 / theme::text_width(change.clone(), 1.06) as f32);
        let small = letters(small).filter(|_| h > size * 2.4);
        let middle = Point::new(corner.x + w / 2.0, corner.y + h / 2.0);
        let mut write = |content: String, y: f32, size: f32, alpha: f32| {
            // On a whole pixel, for the same reason.
            let height = size * 1.3;
            let top = ((y - height / 2.0) * self.pixel).round() / self.pixel;
            frame.fill_text(canvas::Text {
                content,
                position: Point::new(middle.x, top),
                color: Color::WHITE.scale_alpha(alpha),
                size: Pixels(size),
                font: theme::BOLD,
                align_x: Alignment::Center,
                align_y: alignment::Vertical::Top,
                line_height: Pixels(height).into(),
                ..canvas::Text::default()
            });
        };
        write(
            tile.label.clone(),
            if small.is_some() { middle.y - size * 0.45 } else { middle.y },
            size,
            1.0,
        );
        if let Some(small) = small {
            write(change, middle.y + size * 0.62, small, 0.82);
        }
    }
}

impl<M, F: Fn(Did) -> M> canvas::Program<M> for Heat<'_, F> {
    type State = State;

    fn update(
        &self,
        state: &mut State,
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<canvas::Action<M>> {
        let tile = |(group, tile): (usize, usize)| self.groups.get(group)?.tiles.get(tile).cloned();
        match event {
            Event::Mouse(mouse::Event::CursorMoved { .. } | mouse::Event::CursorLeft) => {
                let over = self.under(bounds, cursor);
                if std::mem::replace(&mut state.over, over) == over {
                    return None;
                }
                Some(canvas::Action::publish((self.send)(Did::Over(over.and_then(tile)))))
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let tile = tile(self.under(bounds, cursor)?)?;
                Some(canvas::Action::publish((self.send)(Did::Open(tile))).and_capture())
            }
            _ => None,
        }
    }

    fn draw(
        &self,
        state: &State,
        renderer: &Renderer,
        _: &Theme,
        bounds: Rectangle,
        _: mouse::Cursor,
    ) -> Vec<Geometry> {
        let tiles = || self.groups.iter().flat_map(|group| &group.tiles);
        let of = print(tiles().flat_map(|tile| {
            [tile.percent, tile.value.unwrap_or_default(), tile.label.len() as f64]
        }));
        let places = self.places(bounds.size());
        let map = state.drawing.draw(of, renderer, bounds.size(), |frame| {
            for (group, (area, tiles)) in self.groups.iter().zip(&places) {
                let name = theme::fit(&group.name, 11.0, area.w as f32 - 8.0);
                frame.fill_text(canvas::Text {
                    content: name,
                    position: Point::new(area.x as f32 + 4.0, area.y as f32 + 11.0),
                    color: theme::MUTED,
                    size: Pixels(11.0),
                    font: theme::MEDIUM,
                    align_y: alignment::Vertical::Center,
                    ..canvas::Text::default()
                });
                for (tile, place) in group.tiles.iter().zip(tiles) {
                    self.draw_tile(frame, tile, *place);
                }
            }
        });
        let mut all = vec![map];
        if let Some(place) =
            state.over.and_then(|(group, tile)| places.get(group)?.1.get(tile).copied())
        {
            let mut frame = Frame::new(renderer, bounds.size());
            let corner = Point::new(place.x as f32 + 0.5, place.y as f32 + 0.5);
            let size = Size::new(
                (place.w - GAP - 1.0).max(1.0) as f32,
                (place.h - GAP - 1.0).max(1.0) as f32,
            );
            let edge = Path::rounded_rectangle(corner, size, 3.0.into());
            frame.stroke(&edge, Stroke::default().with_color(theme::INK).with_width(1.5));
            all.push(frame.into_geometry());
        }
        all
    }

    fn mouse_interaction(
        &self,
        state: &State,
        _: Rectangle,
        _: mouse::Cursor,
    ) -> mouse::Interaction {
        if state.over.is_some() {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::default()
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
    fn heat_goes_from_red_to_green() {
        assert!(heat(-3.0, 3.0).r > heat(-3.0, 3.0).g);
        assert!(heat(3.0, 3.0).g > heat(3.0, 3.0).r);
        assert_eq!(heat(9.0, 3.0), heat(3.0, 3.0));
        assert_eq!(heat(0.0, 3.0), iced::color!(0x33322d));
    }
}
