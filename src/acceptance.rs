use serde::{Deserialize, Serialize};

pub const PAIRS: usize = 5;
const MIN_WINS: usize = 4;
const MIN_SAVING_PERCENT: u128 = 5;
const MAX_MAD_PERCENT: u128 = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Decision {
    Accept,
    Reject,
    Inconclusive,
}

#[derive(Debug, Clone, Copy, Deserialize, Serialize)]
pub struct Pair {
    pub baseline_ns: u64,
    pub candidate_ns: u64,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct Round {
    pub pairs: [Pair; PAIRS],
    pub baseline_median_ns: u64,
    pub candidate_median_ns: u64,
    pub baseline_mad_percent: f64,
    pub wins: usize,
    pub speedup: f64,
    pub saving_percent: f64,
}

fn median(mut values: [u64; PAIRS]) -> u64 {
    values.sort_unstable();
    values[PAIRS / 2]
}

impl Round {
    // The runner rejects zero-duration samples before constructing a round.
    pub fn measure(pairs: [Pair; PAIRS]) -> Self {
        let baseline = median(pairs.map(|p| p.baseline_ns));
        let candidate = median(pairs.map(|p| p.candidate_ns));
        let mad = median(pairs.map(|p| p.baseline_ns.abs_diff(baseline)));
        Self {
            pairs,
            baseline_median_ns: baseline,
            candidate_median_ns: candidate,
            baseline_mad_percent: 100.0 * mad as f64 / baseline as f64,
            wins: pairs
                .iter()
                .filter(|p| p.candidate_ns < p.baseline_ns)
                .count(),
            speedup: baseline as f64 / candidate as f64,
            saving_percent: 100.0 * (1.0 - candidate as f64 / baseline as f64),
        }
    }

    pub fn verdict(&self) -> (Decision, &'static str) {
        if self.baseline_mad_percent > MAX_MAD_PERCENT as f64 {
            (
                Decision::Inconclusive,
                "baseline median absolute deviation exceeded 3%",
            )
        } else if u128::from(self.candidate_median_ns) * 100
            > u128::from(self.baseline_median_ns) * (100 - MIN_SAVING_PERCENT)
        {
            (
                Decision::Reject,
                "median runtime fell by less than 5% or increased",
            )
        } else if self.wins < MIN_WINS {
            (
                Decision::Inconclusive,
                "candidate won fewer than four of five pairs",
            )
        } else {
            (
                Decision::Accept,
                "output matched and the candidate met both performance thresholds",
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn measure(a: [u64; PAIRS], b: [u64; PAIRS]) -> Round {
        Round::measure(std::array::from_fn(|i| Pair {
            baseline_ns: a[i],
            candidate_ns: b[i],
        }))
    }

    #[test]
    fn includes_the_exact_saving_and_win_boundaries() {
        let round = measure([100; 5], [95, 95, 100, 95, 95]);
        assert_eq!(round.wins, 4);
        assert_eq!(round.verdict().0, Decision::Accept);
        assert_eq!(measure([100; 5], [96; 5]).verdict().0, Decision::Reject);
        assert_eq!(measure([100; 5], [120; 5]).verdict().0, Decision::Reject);
    }

    #[test]
    fn requires_consistency_even_for_a_large_median_gain() {
        let round = measure([100; 5], [50, 100, 50, 100, 50]);
        assert_eq!(round.speedup, 2.0);
        assert_eq!(round.saving_percent, 50.0);
        assert_eq!(round.verdict().0, Decision::Inconclusive);
    }

    #[test]
    fn robust_to_one_outlier_but_stops_on_noise() {
        let ok = measure([97, 103, 100, 99, 10000], [50; 5]);
        assert_eq!(ok.baseline_mad_percent, 3.0);
        assert_eq!(ok.verdict().0, Decision::Accept);
        let noisy = measure([96, 104, 90, 100, 101], [50; 5]);
        assert_eq!(noisy.baseline_mad_percent, 4.0);
        assert_eq!(noisy.verdict().0, Decision::Inconclusive);
    }
}
