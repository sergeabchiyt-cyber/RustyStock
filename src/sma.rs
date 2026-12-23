//! Moving averages for price alerts. Ported from OpenStock's `lib/sma.ts`.

use serde::{Deserialize, Serialize};

pub const PERIODS: [u32; 4] = [20, 50, 100, 200];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum Side {
    Above,
    Below,
}

impl Side {
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "ABOVE" => Some(Self::Above),
            "BELOW" => Some(Self::Below),
            _ => None,
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Self::Above => "ABOVE",
            Self::Below => "BELOW",
        }
    }
}

/// The mean of the last `period` closes, once there are that many.
pub fn sma(closes: &[f64], period: u32) -> Option<f64> {
    let period = period as usize;
    let last = closes.len().checked_sub(period).filter(|_| period > 0)?;
    Some(closes[last..].iter().sum::<f64>() / period as f64)
}

/// Which side of the average a price is on. Exactly on it is neither.
pub fn side_of(price: f64, average: f64) -> Option<Side> {
    if price > average {
        Some(Side::Above)
    } else if price < average {
        Some(Side::Below)
    } else {
        None
    }
}

/// The last check saw the price on the other side and this one sees it on the alert's side. A
/// price already past the average when the alert is set waits for the next cross.
pub fn has_crossed(wanted: Side, last: Option<Side>, price: f64, average: f64) -> bool {
    last.is_some_and(|last| last != wanted) && side_of(price, average) == Some(wanted)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn averages_the_last_closes() {
        assert_eq!(sma(&[100.0, 1.0, 2.0, 3.0], 3), Some(2.0));
        assert_eq!(sma(&[1.0, 2.0], 3), None);
        assert_eq!(sma(&[1.0], 0), None);
    }

    #[test]
    fn fires_only_on_a_cross_towards_the_alerts_side() {
        use Side::{Above, Below};
        assert!(has_crossed(Above, Some(Below), 11.0, 10.0));
        assert!(!has_crossed(Above, Some(Above), 11.0, 10.0), "already past it");
        assert!(!has_crossed(Above, None, 11.0, 10.0), "nothing to compare with yet");
        assert!(!has_crossed(Above, Some(Below), 10.0, 10.0), "on the line");
        assert!(!has_crossed(Below, Some(Below), 11.0, 10.0), "the other way");
    }
}
