//! Amounts of money: whole numbers of the smallest unit with a currency code
//! (docs/plan.md section 5.5). No floating point; arithmetic that could overflow is an error.

use crate::error::{Error, Result};

/// The two currencies an account can hold. Both have two minor digits (cents).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Currency {
    Usd,
    Eur,
}

impl Currency {
    /// The ISO 4217 code: `"USD"` or `"EUR"`.
    pub fn code(self) -> &'static str {
        match self {
            Currency::Usd => "USD",
            Currency::Eur => "EUR",
        }
    }

    /// The currency of an ISO 4217 code, exactly as `code` writes it; anything else is
    /// `money.unknown_currency`.
    pub fn from_code(code: &str) -> Result<Currency> {
        match code {
            "USD" => Ok(Currency::Usd),
            "EUR" => Ok(Currency::Eur),
            _ => Err(Error::UnknownCurrency),
        }
    }
}

/// An amount in the smallest unit of its currency. Positive raises an account's balance,
/// negative lowers it (docs/plan.md section 5.5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Money {
    pub minor: i64,
    pub currency: Currency,
}

impl Money {
    /// The sum of two amounts in one currency; `money.currency_mismatch` for two currencies,
    /// `money.overflow` when the sum does not fit.
    pub fn checked_add(self, other: Money) -> Result<Money> {
        if self.currency != other.currency {
            return Err(Error::CurrencyMismatch);
        }
        let minor = self
            .minor
            .checked_add(other.minor)
            .ok_or(Error::AmountOverflow)?;
        Ok(Money {
            minor,
            currency: self.currency,
        })
    }

    /// The amount with the other sign; `money.overflow` for the one value that has none.
    pub fn checked_neg(self) -> Result<Money> {
        let minor = self.minor.checked_neg().ok_or(Error::AmountOverflow)?;
        Ok(Money {
            minor,
            currency: self.currency,
        })
    }
}

/// The sum of amounts in minor units; `money.overflow` as soon as a partial sum does not fit.
pub fn checked_sum(amounts: impl IntoIterator<Item = i64>) -> Result<i64> {
    amounts.into_iter().try_fold(0i64, |sum, minor| {
        sum.checked_add(minor).ok_or(Error::AmountOverflow)
    })
}

/// Minor units as decimal text with two fraction digits and a leading `-` when negative:
/// `-1234` is `"-12.34"`, `5` is `"0.05"`. Never panics, `i64::MIN` included.
pub fn decimal_text(minor: i64) -> String {
    let size = minor.unsigned_abs();
    let sign = if minor < 0 { "-" } else { "" };
    format!("{sign}{}.{:02}", size / 100, size % 100)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overflow_is_an_error_never_a_wrap() {
        let usd = |minor| Money {
            minor,
            currency: Currency::Usd,
        };
        assert_eq!(
            usd(i64::MAX).checked_add(usd(1)).unwrap_err().code(),
            "money.overflow"
        );
        assert_eq!(
            usd(i64::MIN).checked_neg().unwrap_err().code(),
            "money.overflow"
        );
        assert_eq!(
            checked_sum([i64::MAX, 1]).unwrap_err().code(),
            "money.overflow"
        );
        assert_eq!(
            usd(1)
                .checked_add(Money {
                    minor: 1,
                    currency: Currency::Eur
                })
                .unwrap_err()
                .code(),
            "money.currency_mismatch"
        );
        assert_eq!(
            Currency::from_code("GBP").unwrap_err().code(),
            "money.unknown_currency"
        );
    }

    #[test]
    fn currency_codes_round_trip() {
        for currency in [Currency::Usd, Currency::Eur] {
            assert_eq!(Currency::from_code(currency.code()).unwrap(), currency);
        }
        assert_eq!(
            Currency::from_code("usd").unwrap_err().code(),
            "money.unknown_currency"
        );
    }

    #[test]
    fn decimal_text_pads_and_signs() {
        for (minor, text) in [
            (-1234, "-12.34"),
            (5, "0.05"),
            (-5, "-0.05"),
            (0, "0.00"),
            (i64::MIN, "-92233720368547758.08"),
        ] {
            assert_eq!(decimal_text(minor), text);
        }
    }
}
