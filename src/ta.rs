//! Technical indicators. Every function returns one value per input bar, with `None`
//! where there isn't enough history yet.

use crate::market::Candle;
use serde::Serialize;

pub type Line = Vec<Option<f64>>;

pub fn sma(values: &[f64], period: usize) -> Line {
    let mut sum = 0.0;
    values
        .iter()
        .enumerate()
        .map(|(i, value)| {
            sum += value;
            if i >= period {
                sum -= values[i - period];
            }
            (i + 1 >= period).then(|| sum / period as f64)
        })
        .collect()
}

/// Smooths with weight `alpha`, seeded by the simple average of the first `period` values.
fn smooth(values: &[f64], period: usize, alpha: f64) -> Line {
    let mut out = vec![None; values.len()];
    if period == 0 || values.len() < period {
        return out;
    }
    let mut current = values[..period].iter().sum::<f64>() / period as f64;
    out[period - 1] = Some(current);
    for i in period..values.len() {
        current += alpha * (values[i] - current);
        out[i] = Some(current);
    }
    out
}

pub fn ema(values: &[f64], period: usize) -> Line {
    smooth(values, period, 2.0 / (period as f64 + 1.0))
}

/// Runs `f` on the part of `line` that has values, and puts the result back in place.
fn on_tail(line: &Line, f: impl Fn(&[f64]) -> Line) -> Line {
    let start = line.iter().take_while(|v| v.is_none()).count();
    let tail: Vec<f64> = line[start..].iter().map(|v| v.unwrap_or(0.0)).collect();
    let mut out = vec![None; start];
    out.extend(f(&tail));
    out
}

pub fn rsi(values: &[f64], period: usize) -> Line {
    if values.len() < 2 {
        return vec![None; values.len()];
    }
    let moves: Vec<f64> = values.windows(2).map(|w| w[1] - w[0]).collect();
    let alpha = 1.0 / period as f64;
    let gains = smooth(&moves.iter().map(|m| m.max(0.0)).collect::<Vec<_>>(), period, alpha);
    let losses = smooth(&moves.iter().map(|m| (-m).max(0.0)).collect::<Vec<_>>(), period, alpha);
    std::iter::once(None)
        .chain(gains.into_iter().zip(losses).map(|(gain, loss)| {
            let (gain, loss) = (gain?, loss?);
            Some(match (gain, loss) {
                (g, l) if g == 0.0 && l == 0.0 => 50.0,
                (_, 0.0) => 100.0,
                (g, l) => 100.0 - 100.0 / (1.0 + g / l),
            })
        }))
        .collect()
}

pub struct Macd {
    pub line: Line,
    pub signal: Line,
    pub histogram: Line,
}

pub fn macd(values: &[f64], fast: usize, slow: usize, signal: usize) -> Macd {
    let line: Line =
        ema(values, fast).into_iter().zip(ema(values, slow)).map(|(f, s)| Some(f? - s?)).collect();
    let signal = on_tail(&line, |tail| ema(tail, signal));
    let histogram = line.iter().zip(&signal).map(|(l, s)| Some((*l)? - (*s)?)).collect();
    Macd { line, signal, histogram }
}

pub struct Band {
    pub upper: Line,
    pub middle: Line,
    pub lower: Line,
}

pub fn bollinger(values: &[f64], period: usize, width: f64) -> Band {
    let middle = sma(values, period);
    let deviation: Line = middle
        .iter()
        .enumerate()
        .map(|(i, mean)| {
            let mean = (*mean)?;
            let window = &values[i + 1 - period..=i];
            let variance = window.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / period as f64;
            Some(variance.sqrt() * width)
        })
        .collect();
    let shift = |sign: f64| {
        middle.iter().zip(&deviation).map(|(m, d)| Some((*m)? + sign * (*d)?)).collect()
    };
    Band { upper: shift(1.0), lower: shift(-1.0), middle }
}

/// Slow stochastic: %K smoothed over `smooth_k` bars, %D the average of %K over `d` bars.
pub fn stochastic(candles: &[Candle], period: usize, smooth_k: usize, d: usize) -> (Line, Line) {
    let raw: Line = (0..candles.len())
        .map(|i| {
            let window = candles.get((i + 1).checked_sub(period)?..=i)?;
            let high = window.iter().map(|c| c.h).fold(f64::MIN, f64::max);
            let low = window.iter().map(|c| c.l).fold(f64::MAX, f64::min);
            Some(if high > low { 100.0 * (candles[i].c - low) / (high - low) } else { 50.0 })
        })
        .collect();
    let k = on_tail(&raw, |tail| sma(tail, smooth_k));
    let d = on_tail(&k, |tail| sma(tail, d));
    (k, d)
}

pub fn atr(candles: &[Candle], period: usize) -> Line {
    let ranges: Vec<f64> = candles
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let previous = if i == 0 { c.c } else { candles[i - 1].c };
            c.h.max(previous) - c.l.min(previous)
        })
        .collect();
    smooth(&ranges, period, 1.0 / period as f64)
}

/// Volume-weighted average price, starting again whenever `session` changes.
pub fn vwap_sessions(candles: &[Candle], session: impl Fn(&Candle) -> i64) -> Line {
    let (mut money, mut volume, mut current) = (0.0, 0.0, None);
    candles
        .iter()
        .map(|c| {
            let id = session(c);
            if current != Some(id) {
                (money, volume, current) = (0.0, 0.0, Some(id));
            }
            money += c.typical() * c.v;
            volume += c.v;
            (volume > 0.0).then(|| money / volume)
        })
        .collect()
}

/// Volume-weighted average price over the last `period` bars.
pub fn vwap_rolling(candles: &[Candle], period: usize) -> Line {
    (0..candles.len())
        .map(|i| {
            let window = candles.get((i + 1).checked_sub(period)?..=i)?;
            let volume: f64 = window.iter().map(|c| c.v).sum();
            let money: f64 = window.iter().map(|c| c.typical() * c.v).sum();
            (volume > 0.0).then(|| money / volume)
        })
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Lean {
    Up,
    Flat,
    Down,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Trend {
    StrongDown,
    Down,
    Mixed,
    Up,
    StrongUp,
}

#[derive(Debug, Clone, Serialize)]
pub struct Reading {
    pub name: String,
    pub value: f64,
    pub lean: Lean,
}

#[derive(Debug, Clone, Serialize)]
pub struct Technicals {
    pub averages: Vec<Reading>,
    pub oscillators: Vec<Reading>,
    pub trend: Trend,
    pub up: usize,
    pub flat: usize,
    pub down: usize,
}

/// Reads daily bars against their moving averages and four oscillators.
/// Describes what the price has done; it isn't a recommendation.
pub fn technicals(candles: &[Candle]) -> Option<Technicals> {
    let closes: Vec<f64> = candles.iter().map(|c| c.c).collect();
    let price = *closes.last()?;
    let last = |line: Line| line.last().copied().flatten();
    let versus = |a: f64, b: f64| {
        if a > b {
            Lean::Up
        } else if a < b {
            Lean::Down
        } else {
            Lean::Flat
        }
    };

    let mut averages = Vec::new();
    for period in [10, 20, 50, 100, 200] {
        for (name, line) in [("SMA", sma(&closes, period)), ("EMA", ema(&closes, period))] {
            if let Some(value) = last(line) {
                averages.push(Reading {
                    name: format!("{name} {period}"),
                    value,
                    lean: versus(price, value),
                });
            }
        }
    }

    let mut oscillators = Vec::new();
    let mut read = |name: &str, value: Option<f64>, lean: &dyn Fn(f64) -> Lean| {
        if let Some(value) = value {
            oscillators.push(Reading { name: name.into(), value, lean: lean(value) });
        }
    };
    let extremes = |low: f64, high: f64| {
        move |v: f64| {
            if v < low {
                Lean::Up
            } else if v > high {
                Lean::Down
            } else {
                Lean::Flat
            }
        }
    };
    read("RSI 14", last(rsi(&closes, 14)), &extremes(30.0, 70.0));
    read("Stochastic 14, 3, 3", last(stochastic(candles, 14, 3, 3).0), &extremes(20.0, 80.0));
    read("MACD 12, 26, 9", last(macd(&closes, 12, 26, 9).histogram), &|v| versus(v, 0.0));
    let momentum = closes.len().checked_sub(11).map(|i| price - closes[i]);
    read("Momentum 10", momentum, &|v| versus(v, 0.0));

    let count = |lean: Lean| averages.iter().chain(&oscillators).filter(|r| r.lean == lean).count();
    let (up, flat, down) = (count(Lean::Up), count(Lean::Flat), count(Lean::Down));
    if averages.is_empty() {
        return None;
    }
    let score = (up as f64 - down as f64) / (up + flat + down) as f64;
    let trend = match score {
        s if s >= 0.6 => Trend::StrongUp,
        s if s >= 0.2 => Trend::Up,
        s if s > -0.2 => Trend::Mixed,
        s if s > -0.6 => Trend::Down,
        _ => Trend::StrongDown,
    };
    Some(Technicals { averages, oscillators, trend, up, flat, down })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: Option<f64>, b: f64) {
        let a = a.expect("a value");
        assert!((a - b).abs() < 0.01, "{a} is not {b}");
    }

    fn bars(closes: &[f64]) -> Vec<Candle> {
        closes
            .iter()
            .enumerate()
            .map(|(i, &c)| Candle {
                t: i as i64 * 86_400,
                o: c,
                h: c + 1.0,
                l: c - 1.0,
                c,
                v: 100.0,
            })
            .collect()
    }

    #[test]
    fn sma_waits_for_a_full_window() {
        assert_eq!(sma(&[1.0, 2.0, 3.0, 4.0], 3), [None, None, Some(2.0), Some(3.0)]);
        assert_eq!(sma(&[1.0], 3), [None]);
    }

    #[test]
    fn ema_is_seeded_with_the_average() {
        let line = ema(&[1.0, 2.0, 3.0, 4.0, 5.0], 3);
        assert_eq!(&line[..2], &[None, None]);
        close(line[2], 2.0);
        close(line[3], 3.0);
        close(line[4], 4.0);
    }

    /// The worked example in Wilder's method that StockCharts publishes for RSI(14).
    #[test]
    fn rsi_matches_a_published_example() {
        let closes = [
            44.3389, 44.0902, 44.1497, 43.6124, 44.3278, 44.8264, 45.0955, 45.4245, 45.8433,
            46.0826, 45.8931, 46.0328, 45.6140, 46.2820, 46.2820, 46.0028, 46.0328, 46.4116,
            46.2222, 45.6439,
        ];
        let line = rsi(&closes, 14);
        assert!(line[13].is_none());
        close(line[14], 70.53);
        close(line[15], 66.32);
        close(line[19], 57.97);
    }

    #[test]
    fn rsi_edges() {
        let rising: Vec<f64> = (0..20).map(f64::from).collect();
        close(rsi(&rising, 14)[19], 100.0);
        close(rsi(&[5.0; 20], 14)[19], 50.0);
        assert!(rsi(&[], 14).is_empty());
    }

    #[test]
    fn macd_signal_starts_after_the_line() {
        let values: Vec<f64> = (0..60).map(|i| f64::from(i) * 2.0).collect();
        let result = macd(&values, 12, 26, 9);
        assert!(result.line[24].is_none() && result.line[25].is_some());
        assert!(result.signal[32].is_none() && result.signal[33].is_some());
        // On a straight line the two averages settle a constant distance apart.
        close(result.line[59], 14.0);
        close(result.histogram[59], 0.0);
    }

    #[test]
    fn bollinger_uses_the_population_deviation() {
        let band = bollinger(&[2.0, 4.0, 4.0, 4.0, 5.0, 5.0, 7.0, 9.0], 8, 2.0);
        close(band.middle[7], 5.0);
        close(band.upper[7], 9.0);
        close(band.lower[7], 1.0);
    }

    #[test]
    fn stochastic_and_atr() {
        let candles = bars(&(0..30).map(f64::from).collect::<Vec<_>>());
        let (k, d) = stochastic(&candles, 14, 3, 3);
        assert!(k[14].is_none() && k[15].is_some() && d[16].is_none() && d[17].is_some());
        close(k[29], 100.0 * 14.0 / 15.0);
        close(atr(&candles, 14)[29], 2.0);
    }

    #[test]
    fn vwap_restarts_each_session() {
        let mut candles = bars(&[10.0, 20.0, 30.0]);
        candles[1].v = 300.0;
        let line = vwap_sessions(&candles, |c| c.t / (2 * 86_400));
        close(line[0], 10.0);
        close(line[1], 17.5);
        close(line[2], 30.0);
        close(vwap_rolling(&candles, 2)[1], 17.5);
    }

    #[test]
    fn trend_follows_the_price() {
        let up: Vec<f64> = (0..250).map(|i| 100.0 + f64::from(i)).collect();
        let down: Vec<f64> = up.iter().rev().copied().collect();
        assert_eq!(technicals(&bars(&up)).unwrap().trend, Trend::StrongUp);
        assert_eq!(technicals(&bars(&down)).unwrap().trend, Trend::StrongDown);
        assert!(technicals(&bars(&[1.0, 2.0])).is_none());
    }
}
