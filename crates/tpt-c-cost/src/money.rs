// Copyright (c) TPT Solutions
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Monetary amounts with currency-aware arithmetic.
//!
//! Amounts are stored as exact integer **micro-units** (1 millionth of the
//! major unit), so sums and differences never accumulate binary floating-point
//! error. `f64` appears only at the edges: [`Money::new`] and [`Money::scaled`]
//! accept floats (rounding to the nearest micro-unit), and [`Money::amount`]
//! returns a display view.

use serde::{Deserialize, Serialize};

use crate::CostError;

/// Micro-units per major unit (six decimal places of precision).
const MICROS_PER_UNIT: i64 = 1_000_000;
/// Number of decimal places represented by one micro-unit.
const SCALE_DIGITS: u32 = 6;

/// A monetary amount in a specific ISO 4217 currency.
///
/// Arithmetic carries the currency; mismatched currencies are rejected rather
/// than silently combined.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Money {
    /// Exact magnitude in micro-units (1e-6 of the major unit).
    micros: i64,
    /// ISO 4217 currency code (e.g. `USD`).
    currency: String,
}

impl Money {
    /// Build an amount in `currency` from a major-unit float (e.g. dollars).
    ///
    /// The value is rounded to the nearest micro-unit. NaN becomes zero and
    /// out-of-range values saturate, following Rust's float-to-int casts.
    pub fn new(amount: f64, currency: impl Into<String>) -> Self {
        Self::from_micros((amount * MICROS_PER_UNIT as f64).round() as i64, currency)
    }

    /// Build an amount directly from micro-units (1e-6 of the major unit).
    pub fn from_micros(micros: i64, currency: impl Into<String>) -> Self {
        Self {
            micros,
            currency: currency.into(),
        }
    }

    /// A zero amount in `currency`.
    pub fn zero(currency: impl Into<String>) -> Self {
        Self::from_micros(0, currency)
    }

    /// The exact magnitude in micro-units (1e-6 of the major unit).
    pub fn micros(&self) -> i64 {
        self.micros
    }

    /// The magnitude in the major unit as a float.
    ///
    /// This is a lossy display view for reporting; keep arithmetic on [`Money`]
    /// values, not on this float.
    pub fn amount(&self) -> f64 {
        self.micros as f64 / MICROS_PER_UNIT as f64
    }

    /// The currency code.
    pub fn currency(&self) -> &str {
        &self.currency
    }

    /// Round to `decimals` places, half away from zero.
    ///
    /// Values with `decimals >= 6` are returned unchanged.
    pub fn rounded(self, decimals: u32) -> Self {
        if decimals >= SCALE_DIGITS {
            return self;
        }
        let divisor = 10_i64.pow(SCALE_DIGITS - decimals);
        let quotient = self.micros / divisor;
        let remainder = (self.micros % divisor).abs();
        let rounded = if remainder * 2 >= divisor {
            quotient + self.micros.signum()
        } else {
            quotient
        };
        Self::from_micros(rounded * divisor, self.currency)
    }

    /// Add two amounts, requiring the same currency.
    pub fn checked_add(&self, other: Money) -> Result<Money, CostError> {
        self.ensure_same_currency(&other)?;
        let micros = self
            .micros
            .checked_add(other.micros)
            .ok_or(CostError::AmountOverflow)?;
        Ok(Money::from_micros(micros, self.currency.clone()))
    }

    /// Subtract two amounts, requiring the same currency.
    pub fn checked_sub(&self, other: Money) -> Result<Money, CostError> {
        self.ensure_same_currency(&other)?;
        let micros = self
            .micros
            .checked_sub(other.micros)
            .ok_or(CostError::AmountOverflow)?;
        Ok(Money::from_micros(micros, self.currency.clone()))
    }

    /// Scale by a dimensionless factor (e.g. a quantity or a percentage).
    ///
    /// The product is rounded to the nearest micro-unit.
    pub fn scaled(&self, factor: f64) -> Money {
        Money::from_micros(
            (self.micros as f64 * factor).round() as i64,
            self.currency.clone(),
        )
    }

    fn ensure_same_currency(&self, other: &Money) -> Result<(), CostError> {
        if self.currency != other.currency {
            return Err(CostError::CurrencyMismatch {
                lhs: self.currency.clone(),
                rhs: other.currency.clone(),
            });
        }
        Ok(())
    }
}

impl std::ops::Add for Money {
    type Output = Money;
    /// # Panics
    ///
    /// Panics if the operands have different currencies; use
    /// [`Money::checked_add`] to get an error instead.
    #[allow(clippy::expect_used)] // operator traits cannot return `Result`
    fn add(self, rhs: Money) -> Money {
        self.checked_add(rhs)
            .expect("Money::Add requires matching currencies")
    }
}

impl std::ops::Sub for Money {
    type Output = Money;
    /// # Panics
    ///
    /// Panics if the operands have different currencies; use
    /// [`Money::checked_sub`] to get an error instead.
    #[allow(clippy::expect_used)] // operator traits cannot return `Result`
    fn sub(self, rhs: Money) -> Money {
        self.checked_sub(rhs)
            .expect("Money::Sub requires matching currencies")
    }
}

impl std::ops::Mul<f64> for Money {
    type Output = Money;
    fn mul(self, rhs: f64) -> Money {
        self.scaled(rhs)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_currency_adds() {
        let a = Money::new(10.0, "USD");
        let b = Money::new(5.0, "USD");
        assert_eq!((a + b).amount(), 15.0);
    }

    #[test]
    fn mismatch_rejected() {
        let a = Money::new(10.0, "USD");
        let b = Money::new(5.0, "EUR");
        assert!(a.checked_add(b).is_err());
    }

    #[test]
    fn rounding() {
        assert_eq!(Money::new(2.345, "USD").rounded(2).amount(), 2.35);
        assert_eq!(Money::new(-2.345, "USD").rounded(2).amount(), -2.35);
        assert_eq!(Money::new(2.344, "USD").rounded(2).amount(), 2.34);
    }

    #[test]
    fn sums_are_exact_in_micros() {
        // 0.1 + 0.2 is 0.30000000000000004 in f64; micro-units keep it exact.
        let total = Money::new(0.1, "USD") + Money::new(0.2, "USD");
        assert_eq!(total.micros(), 300_000);
        assert_eq!(total, Money::new(0.3, "USD"));
    }

    #[test]
    fn many_small_additions_do_not_drift() {
        let mut total = Money::zero("USD");
        for _ in 0..10_000 {
            total = total + Money::new(0.01, "USD");
        }
        assert_eq!(total.micros(), 100_000_000);
    }

    #[test]
    fn overflow_is_an_error() {
        let big = Money::from_micros(i64::MAX, "USD");
        assert_eq!(
            big.checked_add(Money::from_micros(1, "USD")),
            Err(CostError::AmountOverflow)
        );
    }
}
