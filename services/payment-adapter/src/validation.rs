use facepay_proto::facepay::payments::v1::SaleRequest;
use facepay_store::Currency;
use facepay_store::NewPayment;
use sha2::Digest;
use sha2::Sha256;
use std::fmt::Write;
use uuid::Uuid;

/// A sale request that passed every check. The terminal's amount and currency are taken as
/// they are; nothing here, or anywhere in the adapter, derives them from identification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ValidSale {
    tenant_id: Uuid,
    terminal_id: Uuid,
    user_id: Uuid,
    idempotency_key: String,
    amount_minor: i64,
    currency: Currency,
    merchant_reference: Option<String>,
}

impl ValidSale {
    const MAX_REFERENCE_CHARS: usize = 64;

    const MAX_KEY_CHARS: usize = 64;

    /// `None` when any field is missing, malformed or out of range.
    pub(crate) fn parse(request: &SaleRequest) -> Option<Self> {
        let key = request.idempotency_key.as_str();
        let reference = request.merchant_reference.as_str();

        if key.is_empty()
            || key.len() > Self::MAX_KEY_CHARS
            || !key
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
            || request.amount_minor <= 0
            || reference.chars().count() > Self::MAX_REFERENCE_CHARS
            || reference.chars().any(char::is_control)
        {
            return None;
        }

        Some(Self {
            tenant_id: Uuid::parse_str(&request.tenant_id).ok()?,
            terminal_id: Uuid::parse_str(&request.terminal_id).ok()?,
            user_id: Uuid::parse_str(&request.user_id).ok()?,
            idempotency_key: key.to_owned(),
            amount_minor: request.amount_minor,
            currency: Currency::parse(&request.currency)?,
            merchant_reference: (!reference.is_empty()).then(|| reference.to_owned()),
        })
    }

    /// SHA-256, lower-case hex, over every field except the idempotency key. Fields are
    /// length-prefixed so two different requests cannot produce the same input.
    pub(crate) fn fingerprint(&self) -> String {
        let mut hasher = Sha256::new();
        let reference = self.merchant_reference.as_deref().unwrap_or_default();

        for field in [
            self.tenant_id.to_string(),
            self.terminal_id.to_string(),
            self.user_id.to_string(),
            self.amount_minor.to_string(),
            self.currency.code().to_owned(),
            reference.to_owned(),
        ] {
            hasher.update((field.len() as u64).to_be_bytes());
            hasher.update(field.as_bytes());
        }

        hasher
            .finalize()
            .iter()
            .fold(String::with_capacity(64), |mut hex, byte| {
                let _ = write!(hex, "{byte:02x}");

                hex
            })
    }

    pub(crate) fn into_new_payment(
        self,
        id: Uuid,
    ) -> NewPayment {
        NewPayment {
            id,
            request_hash: self.fingerprint(),
            tenant_id: self.tenant_id,
            terminal_id: self.terminal_id,
            user_id: self.user_id,
            idempotency_key: self.idempotency_key,
            amount_minor: self.amount_minor,
            currency: self.currency,
            merchant_reference: self.merchant_reference,
            trace: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use facepay_platform::testing::TestLogging;

    const TENANT: &str = "00000000-0000-0000-0000-000000000001";
    const TERMINAL: &str = "00000000-0000-0000-0000-000000000002";
    const USER: &str = "00000000-0000-0000-0000-000000000003";

    fn valid_request() -> SaleRequest {
        SaleRequest {
            envelope: None,
            tenant_id: TENANT.to_owned(),
            terminal_id: TERMINAL.to_owned(),
            user_id: USER.to_owned(),
            idempotency_key: "key-1_OK".to_owned(),
            amount_minor: 1_500,
            currency: "UYU".to_owned(),
            merchant_reference: String::new(),
        }
    }

    #[test]
    fn amount_minor_must_be_strictly_positive_across_i64_boundaries() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        for invalid in [0, -1, -1_500, i64::MIN] {
            let request = SaleRequest {
                amount_minor: invalid,
                ..valid_request()
            };

            assert_eq!(ValidSale::parse(&request), None, "amount={invalid}");
        }

        for valid in [1, 1_500, i64::MAX] {
            let request = SaleRequest {
                amount_minor: valid,
                ..valid_request()
            };
            let parsed = ValidSale::parse(&request).expect("positive amount parses");

            assert_eq!(parsed.into_new_payment(Uuid::nil()).amount_minor, valid);
        }
    }

    #[test]
    fn every_registered_currency_is_accepted_and_unregistered_or_wrong_case_is_refused() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        for currency in Currency::ALL {
            let request = SaleRequest {
                currency: currency.code().to_owned(),
                ..valid_request()
            };
            let parsed = ValidSale::parse(&request).expect("registered currency parses");

            assert_eq!(parsed.into_new_payment(Uuid::nil()).currency, *currency);
        }

        for bad in ["EUR", "uyu", "usd", "rub", "xxx", "", "UYU ", " UYU", "858"] {
            let request = SaleRequest {
                currency: bad.to_owned(),
                ..valid_request()
            };

            assert_eq!(ValidSale::parse(&request), None, "currency={bad:?}");
        }
    }

    #[test]
    fn merchant_reference_respects_the_64_char_utf8_limit_and_refuses_control_chars() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let empty = ValidSale::parse(&valid_request()).expect("empty reference");

        assert_eq!(empty.into_new_payment(Uuid::nil()).merchant_reference, None);

        for good in ["a".repeat(64), "€".repeat(64), "я".repeat(64)] {
            let request = SaleRequest {
                merchant_reference: good.clone(),
                ..valid_request()
            };
            let parsed = ValidSale::parse(&request).expect("64 chars accepted");

            assert_eq!(
                parsed.into_new_payment(Uuid::nil()).merchant_reference,
                Some(good)
            );
        }

        for bad in [
            "a".repeat(65),
            "€".repeat(65),
            "line1\nline2".to_owned(),
            "cr\rhere".to_owned(),
            "nul\0byte".to_owned(),
            "tab\there".to_owned(),
            "\x1b[31mred".to_owned(),
            "del\x7fchar".to_owned(),
            "next\u{0085}line".to_owned(),
        ] {
            let request = SaleRequest {
                merchant_reference: bad.clone(),
                ..valid_request()
            };

            assert_eq!(ValidSale::parse(&request), None, "reference={bad:?}");
        }
    }

    #[test]
    fn idempotency_key_requires_1_to_64_safe_ascii_characters() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        for good in ["k".to_owned(), "A0_-".repeat(16)] {
            let request = SaleRequest {
                idempotency_key: good,
                ..valid_request()
            };

            assert!(ValidSale::parse(&request).is_some());
        }

        for bad in [
            String::new(),
            "a".repeat(65),
            "has space".to_owned(),
            "dot.key".to_owned(),
            "slash/key".to_owned(),
            "colon:key".to_owned(),
            "ключ".to_owned(),
            "key\n1".to_owned(),
        ] {
            let request = SaleRequest {
                idempotency_key: bad.clone(),
                ..valid_request()
            };

            assert_eq!(ValidSale::parse(&request), None, "key={bad:?}");
        }
    }

    #[test]
    fn malformed_uuids_in_tenant_terminal_or_user_are_refused() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let broken = [
            SaleRequest {
                tenant_id: String::new(),
                ..valid_request()
            },
            SaleRequest {
                tenant_id: "not-a-uuid".to_owned(),
                ..valid_request()
            },
            SaleRequest {
                terminal_id: String::new(),
                ..valid_request()
            },
            SaleRequest {
                terminal_id: "not-a-uuid".to_owned(),
                ..valid_request()
            },
            SaleRequest {
                user_id: String::new(),
                ..valid_request()
            },
            SaleRequest {
                user_id: "not-a-uuid".to_owned(),
                ..valid_request()
            },
        ];

        for request in broken {
            assert_eq!(ValidSale::parse(&request), None, "{request:?}");
        }
    }

    #[test]
    fn fingerprint_ignores_idempotency_key_and_changes_with_every_other_field() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let base = ValidSale::parse(&valid_request()).unwrap().fingerprint();

        assert_eq!(base.len(), 64);
        assert!(
            base.bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        );

        let same_other_key = ValidSale::parse(&SaleRequest {
            idempotency_key: "another-key".to_owned(),
            ..valid_request()
        })
        .unwrap()
        .fingerprint();

        assert_eq!(base, same_other_key);

        let variants = [
            SaleRequest {
                tenant_id: "00000000-0000-0000-0000-000000000099".to_owned(),
                ..valid_request()
            },
            SaleRequest {
                terminal_id: "00000000-0000-0000-0000-000000000099".to_owned(),
                ..valid_request()
            },
            SaleRequest {
                user_id: "00000000-0000-0000-0000-000000000099".to_owned(),
                ..valid_request()
            },
            SaleRequest {
                amount_minor: 1_501,
                ..valid_request()
            },
            SaleRequest {
                currency: "USD".to_owned(),
                ..valid_request()
            },
            SaleRequest {
                merchant_reference: "order-1".to_owned(),
                ..valid_request()
            },
        ];

        for variant in variants {
            let hash = ValidSale::parse(&variant).unwrap().fingerprint();

            assert_ne!(hash, base, "variant must change fingerprint: {variant:?}");
        }
    }
}
