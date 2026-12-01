// Copyright (c) TPT Solutions
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Compensated summation for quantity aggregation.
//!
//! Summing thousands of `f64` quantities (lengths, areas, volumes) with a plain
//! loop loses low-order bits at each addition. [`KahanSum`] keeps a running
//! compensation term, and [`NeumaierSum`] also handles the case where the next
//! term is larger than the running sum. Both are deterministic: the result depends
//! only on the order of the inputs.
//!
//! Money is not summed with these helpers. `tpt_c_cost::Money` stores exact
//! micro-units, which are integers, so its sums are exact.

/// Kahan (compensated) summation.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct KahanSum {
    sum: f64,
    compensation: f64,
}

impl KahanSum {
    /// An empty sum.
    pub fn new() -> Self {
        Self::default()
    }

    /// Add one term.
    pub fn add(&mut self, value: f64) {
        let y = value - self.compensation;
        let t = self.sum + y;
        self.compensation = (t - self.sum) - y;
        self.sum = t;
    }

    /// The running total.
    pub fn value(&self) -> f64 {
        self.sum
    }

    /// Sum an iterator of values.
    pub fn sum_iter<I: IntoIterator<Item = f64>>(values: I) -> f64 {
        let mut s = KahanSum::new();
        for v in values {
            s.add(v);
        }
        s.value()
    }
}

/// Neumaier's improvement on Kahan summation. It stays accurate when a term is
/// larger in magnitude than the running sum, for example `1 + 1e100 - 1e100`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct NeumaierSum {
    sum: f64,
    compensation: f64,
}

impl NeumaierSum {
    /// An empty sum.
    pub fn new() -> Self {
        Self::default()
    }

    /// Add one term.
    pub fn add(&mut self, value: f64) {
        let t = self.sum + value;
        if self.sum.abs() >= value.abs() {
            self.compensation += (self.sum - t) + value;
        } else {
            self.compensation += (value - t) + self.sum;
        }
        self.sum = t;
    }

    /// The running total, including the compensation term.
    pub fn value(&self) -> f64 {
        self.sum + self.compensation
    }

    /// Sum an iterator of values.
    pub fn sum_iter<I: IntoIterator<Item = f64>>(values: I) -> f64 {
        let mut s = NeumaierSum::new();
        for v in values {
            s.add(v);
        }
        s.value()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kahan_beats_naive_summation_on_many_small_terms() {
        // One million additions of 0.1: the exact sum of the stored doubles is
        // within a fraction of a unit in the last place of 100_000.
        let n = 1_000_000;
        let naive: f64 = (0..n).map(|_| 0.1f64).sum();
        let kahan = KahanSum::sum_iter((0..n).map(|_| 0.1f64));
        let exact = 0.1f64 * n as f64;
        assert!((kahan - exact).abs() < (naive - exact).abs());
        assert!(
            (kahan - exact).abs() < 1e-6,
            "kahan error {}",
            kahan - exact
        );
    }

    #[test]
    fn neumaier_handles_a_large_term_that_swamps_the_others() {
        // Naive and plain Kahan both return 0 here; Neumaier recovers the 2.
        let values = [1.0, 1e100, 1.0, -1e100];
        let naive: f64 = values.iter().sum();
        assert_eq!(naive, 0.0);
        assert_eq!(NeumaierSum::sum_iter(values), 2.0);
    }

    #[test]
    fn summation_is_deterministic_for_the_same_order() {
        let values: Vec<f64> = (1..=1000).map(|i| 1.0 / f64::from(i)).collect();
        let a = KahanSum::sum_iter(values.iter().copied());
        let b = KahanSum::sum_iter(values.iter().copied());
        assert_eq!(a.to_bits(), b.to_bits());
    }
}
