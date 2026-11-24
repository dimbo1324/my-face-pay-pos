/// The currency registry: the only place on the server that names currencies. One line is one
/// currency; deleting the line removes the currency from the gateway, the payment adapter, the
/// simulator and the store, and the compiler points at anything (a test, a demo) that still
/// names it. The database and the contracts check only the shape of a code.
///
/// Columns: ISO 4217 alphabetic code, ISO 4217 numeric code (field 49 of ISO 8583), digits of
/// the minor unit, and the opening balance of a demo account in the bank simulator, in minor
/// units.
macro_rules! currencies {
    ($($variant:ident => $code:literal, $numeric:literal, $digits:literal, $opening:literal;)+) => {
        /// A currency a payment may be made in; see the registry above.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub enum Currency {
            $($variant,)+
        }

        impl Currency {
            /// Every registered currency, in registry order.
            pub const ALL: &'static [Self] = &[$(Self::$variant,)+];

            const fn entry(self) -> CurrencyEntry {
                match self {
                    $(Self::$variant => CurrencyEntry {
                        code: $code,
                        numeric: $numeric,
                        minor_digits: $digits,
                        demo_opening_minor: $opening,
                    },)+
                }
            }
        }
    };
}

currencies! {
    Uyu => "UYU", 858, 2, 5_000_000;
    Usd => "USD", 840, 2, 100_000;
    Rub => "RUB", 643, 2, 10_000_000;
    // The conventional unit ("у.е.") for a market none of the above covers: ISO 4217 "XXX",
    // the code for "no currency". A real processor will refuse it.
    ConventionalUnit => "XXX", 999, 2, 100_000;
}

#[derive(Debug, Clone, Copy)]
struct CurrencyEntry {
    code: &'static str,
    numeric: u16,
    minor_digits: u8,
    demo_opening_minor: i64,
}

impl Currency {
    /// The registered currency with this ISO 4217 alphabetic code, exactly as written.
    pub fn parse(code: &str) -> Option<Self> {
        Self::ALL
            .iter()
            .copied()
            .find(|currency| currency.code() == code)
    }

    pub const fn code(self) -> &'static str {
        self.entry().code
    }

    /// ISO 4217 numeric code, as ISO 8583 sends it in field 49.
    pub const fn numeric(self) -> u16 {
        self.entry().numeric
    }

    /// Digits after the decimal point: amounts are integers of minor units.
    pub const fn minor_digits(self) -> u8 {
        self.entry().minor_digits
    }

    /// The balance a payer's demo account opens with in the bank simulator, in minor units.
    pub const fn demo_opening_balance_minor(self) -> i64 {
        self.entry().demo_opening_minor
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use facepay_platform::testing::TestLogging;

    #[test]
    fn every_currency_round_trips_through_its_code() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        for currency in Currency::ALL {
            assert_eq!(Currency::parse(currency.code()), Some(*currency));
        }
    }

    #[test]
    fn codes_and_numbers_are_unique_and_well_formed() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let mut codes: Vec<_> = Currency::ALL
            .iter()
            .map(|currency| currency.code())
            .collect();
        let mut numbers: Vec<_> = Currency::ALL
            .iter()
            .map(|currency| currency.numeric())
            .collect();

        codes.sort_unstable();
        codes.dedup();
        numbers.sort_unstable();
        numbers.dedup();

        assert_eq!(codes.len(), Currency::ALL.len());
        assert_eq!(numbers.len(), Currency::ALL.len());
        assert!(codes.iter().all(|code| {
            code.len() == 3 && code.chars().all(|character| character.is_ascii_uppercase())
        }));
        assert!(numbers.iter().all(|number| *number <= 999));
    }

    #[test]
    fn the_rouble_and_the_conventional_unit_are_registered() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        assert_eq!(Currency::parse("RUB"), Some(Currency::Rub));
        assert_eq!(Currency::Rub.numeric(), 643);
        assert_eq!(Currency::parse("XXX"), Some(Currency::ConventionalUnit));

        for invalid in ["", "rub", "USD ", " USD", "EUR", "840"] {
            assert_eq!(Currency::parse(invalid), None, "{invalid:?}");
        }
    }

    #[test]
    fn demo_opening_balances_are_not_negative() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        assert!(
            Currency::ALL
                .iter()
                .all(|currency| currency.demo_opening_balance_minor() >= 0)
        );
    }
}
