//! A processor for demos that behaves like a bank with test accounts. It is compiled only with
//! the `simulator` feature and only in debug builds, and every reference it hands out starts
//! with [`SIMULATED_PREFIX`], so a simulated payment cannot pass for a real one.
//!
//! Every payer has one demo account per currency, opened with the configured balance on the
//! first sale. A sale debits the account or is declined for insufficient funds; the payment id
//! is the idempotency key, so a repeated sale gets the recorded answer and never debits twice;
//! a void credits the amount back once. Two demo switches stay for scripted scenes: minor
//! units ending in 77 are declined for an exceeded limit, ending in 99 the sale is debited but
//! "not answered", so only a status query reveals it. The ledger lives in memory and is lost on
//! restart; the `payments` table keeps the adapter's own record of every payment.
//!
//! It is the processor of the MVP demo (decision D-30) until the customer's processing is
//! reached over ISO 8583 host to host (D-22) by its own implementation of the trait.

use crate::PaymentProcessor;
use crate::SaleOrder;
use crate::SaleVerdict;
use crate::SimulatorConfig;
use crate::StatusQuery;
use crate::StatusVerdict;
use crate::VoidOrder;
use crate::VoidVerdict;
use crate::clock::Clock;
use crate::clock::SystemClock;
use crate::utc::UtcInstant;
use async_trait::async_trait;
use facepay_store::Currency;
use facepay_store::PaymentReason;
use std::collections::BTreeMap;
use std::collections::HashMap;
use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::Mutex;
use std::time::SystemTime;
use uuid::Uuid;

pub const SIMULATED_PREFIX: &str = "SIMULATED:";

/// Operations the journal keeps; older ones are dropped.
const JOURNAL_LENGTH: usize = 1_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Approved,
    Declined(PaymentReason),
    Voided,
}

#[derive(Debug, Clone, Copy)]
struct Payment {
    payer: Uuid,
    currency: Currency,
    amount_minor: i64,
    state: State,
    /// The demo switch that holds back the answer of an approved sale.
    unanswered: bool,
}

/// One balance per registered currency.
#[derive(Debug, Clone)]
struct Account {
    balances: BTreeMap<Currency, i64>,
}

impl Account {
    fn balance(
        &mut self,
        currency: Currency,
    ) -> &mut i64 {
        self.balances.entry(currency).or_insert(0)
    }
}

/// What the simulated bank did, as its journal records it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Operation {
    Sale,
    Decline(PaymentReason),
    Void,
}

impl Operation {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Sale => "sale",
            Self::Decline(_) => "decline",
            Self::Void => "void",
        }
    }

    pub const fn reason(self) -> Option<PaymentReason> {
        match self {
            Self::Decline(reason) => Some(reason),
            Self::Sale | Self::Void => None,
        }
    }
}

/// One line of the journal: when, the operation, its payment and payer, and the balance of
/// the payer's account in that currency before and after it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JournalEntry {
    pub at: SystemTime,
    pub payment_id: Uuid,
    pub payer: Uuid,
    pub operation: Operation,
    pub currency: Currency,
    pub amount_minor: i64,
    pub balance_before_minor: i64,
    pub balance_after_minor: i64,
}

/// The balances of one payer's demo account, one per registered currency in registry order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountSnapshot {
    pub payer: Uuid,
    pub balances: Vec<(Currency, i64)>,
}

/// A consistent copy of the latest part of the ledger, taken under one lock.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LedgerSnapshot {
    /// The latest operations, newest first.
    pub operations: Vec<JournalEntry>,
    /// The payers of `operations`, the most recently active first.
    pub accounts: Vec<AccountSnapshot>,
    /// Operations the journal holds in all.
    pub journal_length: usize,
}

/// A read-only view of a ledger for the bank screen.
pub trait LedgerView: Send + Sync + std::fmt::Debug + 'static {
    /// At most `operations` operations and `accounts` accounts; `None` when the ledger is
    /// unusable.
    fn snapshot(
        &self,
        operations: usize,
        accounts: usize,
    ) -> Option<LedgerSnapshot>;
}

#[derive(Debug)]
struct Bank {
    payments: HashMap<Uuid, Payment>,
    accounts: HashMap<Uuid, Account>,
    journal: VecDeque<JournalEntry>,
}

#[derive(Debug)]
pub struct SimulatedProcessor {
    opening: SimulatorConfig,
    clock: Arc<dyn Clock>,
    bank: Mutex<Bank>,
}

impl SimulatedProcessor {
    pub fn new(opening: SimulatorConfig) -> Self {
        Self {
            opening,
            clock: Arc::new(SystemClock),
            bank: Mutex::new(Bank {
                payments: HashMap::new(),
                accounts: HashMap::new(),
                journal: VecDeque::new(),
            }),
        }
    }

    /// Stamps the journal with `clock` instead of the system clock.
    #[must_use]
    pub fn with_clock(
        mut self,
        clock: Arc<dyn Clock>,
    ) -> Self {
        self.clock = clock;

        self
    }

    fn reference(payment_id: Uuid) -> String {
        format!("{SIMULATED_PREFIX}{payment_id}")
    }

    /// The last operations, oldest first.
    pub fn journal(&self) -> Vec<JournalEntry> {
        self.bank
            .lock()
            .map(|bank| bank.journal.iter().copied().collect())
            .unwrap_or_default()
    }

    /// The balance of a payer's demo account; the opening balance before the first sale.
    pub fn balance(
        &self,
        payer: Uuid,
        currency: Currency,
    ) -> Option<i64> {
        let bank = self.bank.lock().ok()?;
        let mut account = bank
            .accounts
            .get(&payer)
            .cloned()
            .unwrap_or_else(|| self.opened());

        Some(*account.balance(currency))
    }

    fn opened(&self) -> Account {
        Account {
            balances: Currency::ALL
                .iter()
                .map(|currency| (*currency, self.opening.opening_balance_minor(*currency)))
                .collect(),
        }
    }

    fn verdict(
        payment_id: Uuid,
        payment: &Payment,
    ) -> SaleVerdict {
        match payment.state {
            State::Approved if payment.unanswered => SaleVerdict::Unknown,
            State::Approved | State::Voided => SaleVerdict::Approved {
                processor_reference: Self::reference(payment_id),
            },
            State::Declined(reason) => SaleVerdict::Declined {
                reason,
                processor_reference: Some(Self::reference(payment_id)),
            },
        }
    }

    fn write(
        bank: &mut Bank,
        entry: JournalEntry,
    ) {
        tracing::info!(
            payment_id = %entry.payment_id,
            operation = entry.operation.name(),
            reason = entry.operation.reason().map(PaymentReason::as_str),
            currency = entry.currency.code(),
            amount_minor = entry.amount_minor,
            balance_before_minor = entry.balance_before_minor,
            balance_after_minor = entry.balance_after_minor,
            at = %UtcInstant::new(entry.at).rfc3339(),
            "simulated bank operation"
        );

        if bank.journal.len() == JOURNAL_LENGTH {
            bank.journal.pop_front();
        }

        bank.journal.push_back(entry);
    }

    fn settle(
        &self,
        bank: &mut Bank,
        order: &SaleOrder,
    ) -> Payment {
        let account = bank
            .accounts
            .entry(order.user_id)
            .or_insert_with(|| self.opened());
        let balance = account.balance(order.currency);
        let balance_before_minor = *balance;
        let mut payment = Payment {
            payer: order.user_id,
            currency: order.currency,
            amount_minor: order.amount_minor,
            state: State::Approved,
            unanswered: order.amount_minor % 100 == 99,
        };
        let operation = if order.amount_minor % 100 == 77 {
            payment.state = State::Declined(PaymentReason::LimitExceeded);

            Operation::Decline(PaymentReason::LimitExceeded)
        } else if *balance < order.amount_minor {
            payment.state = State::Declined(PaymentReason::InsufficientFunds);

            Operation::Decline(PaymentReason::InsufficientFunds)
        } else {
            *balance -= order.amount_minor;

            Operation::Sale
        };
        let balance_after_minor = *balance;

        Self::write(
            bank,
            JournalEntry {
                at: self.clock.now(),
                payment_id: order.payment_id,
                payer: order.user_id,
                operation,
                currency: order.currency,
                amount_minor: order.amount_minor,
                balance_before_minor,
                balance_after_minor,
            },
        );

        payment
    }
}

impl LedgerView for SimulatedProcessor {
    fn snapshot(
        &self,
        operations: usize,
        accounts: usize,
    ) -> Option<LedgerSnapshot> {
        let Ok(bank) = self.bank.lock() else {
            tracing::error!("the simulated ledger is unusable; no snapshot");

            return None;
        };
        let latest: Vec<JournalEntry> = bank
            .journal
            .iter()
            .rev()
            .take(operations)
            .copied()
            .collect();
        let mut payers: Vec<Uuid> = Vec::new();

        for entry in &latest {
            if payers.len() == accounts {
                break;
            }

            if !payers.contains(&entry.payer) {
                payers.push(entry.payer);
            }
        }

        let accounts = payers
            .into_iter()
            .map(|payer| {
                let account = bank
                    .accounts
                    .get(&payer)
                    .cloned()
                    .unwrap_or_else(|| self.opened());

                AccountSnapshot {
                    payer,
                    balances: Currency::ALL
                        .iter()
                        .map(|currency| {
                            (
                                *currency,
                                account.balances.get(currency).copied().unwrap_or(0),
                            )
                        })
                        .collect(),
                }
            })
            .collect();

        Some(LedgerSnapshot {
            operations: latest,
            accounts,
            journal_length: bank.journal.len(),
        })
    }
}

#[async_trait]
impl PaymentProcessor for SimulatedProcessor {
    #[tracing::instrument(skip_all, fields(payment_id = %order.payment_id))]
    async fn sale(
        &self,
        order: &SaleOrder,
    ) -> SaleVerdict {
        tracing::warn!("simulated processor in use: no money moves");

        let Ok(mut bank) = self.bank.lock() else {
            tracing::error!("the simulated ledger is unusable; the sale is unknown");

            return SaleVerdict::Unknown;
        };

        if let Some(recorded) = bank.payments.get(&order.payment_id) {
            return Self::verdict(order.payment_id, recorded);
        }

        let payment = self.settle(&mut bank, order);

        bank.payments.insert(order.payment_id, payment);

        Self::verdict(order.payment_id, &payment)
    }

    #[tracing::instrument(skip_all, fields(payment_id = %order.payment_id))]
    async fn void(
        &self,
        order: &VoidOrder,
    ) -> VoidVerdict {
        let Ok(mut bank) = self.bank.lock() else {
            tracing::error!("the simulated ledger is unusable; the void is unknown");

            return VoidVerdict::Unknown;
        };
        let Some(mut payment) = bank.payments.get(&order.payment_id).copied() else {
            // A reference this simulator handed out before a restart: its ledger is gone, the
            // void is accepted so the demo can go on.
            return if order
                .processor_reference
                .as_deref()
                .is_some_and(|reference| reference.starts_with(SIMULATED_PREFIX))
            {
                VoidVerdict::Voided
            } else {
                VoidVerdict::Unknown
            };
        };

        match payment.state {
            State::Voided => VoidVerdict::Voided,
            State::Declined(_) => VoidVerdict::Refused,
            State::Approved => {
                let account = bank
                    .accounts
                    .entry(payment.payer)
                    .or_insert_with(|| self.opened());
                let balance = account.balance(payment.currency);
                let balance_before_minor = *balance;

                *balance += payment.amount_minor;

                let balance_after_minor = *balance;

                payment.state = State::Voided;
                bank.payments.insert(order.payment_id, payment);
                Self::write(
                    &mut bank,
                    JournalEntry {
                        at: self.clock.now(),
                        payment_id: order.payment_id,
                        payer: payment.payer,
                        operation: Operation::Void,
                        currency: payment.currency,
                        amount_minor: payment.amount_minor,
                        balance_before_minor,
                        balance_after_minor,
                    },
                );

                VoidVerdict::Voided
            }
        }
    }

    #[tracing::instrument(skip_all, fields(payment_id = %query.payment_id))]
    async fn status(
        &self,
        query: &StatusQuery,
    ) -> StatusVerdict {
        let Ok(bank) = self.bank.lock() else {
            tracing::error!("the simulated ledger is unusable; the status is unknown");

            return StatusVerdict::Unknown;
        };

        match bank
            .payments
            .get(&query.payment_id)
            .map(|payment| payment.state)
        {
            Some(State::Approved) => StatusVerdict::Approved {
                processor_reference: Self::reference(query.payment_id),
            },
            Some(State::Declined(reason)) => StatusVerdict::Declined { reason },
            Some(State::Voided) => StatusVerdict::Voided,
            None => StatusVerdict::NotFound,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicU64;
    use std::sync::atomic::Ordering;

    const PAYER: Uuid = Uuid::from_u128(0x1f9c_2b7a_4d5e_4f60_8a71_92b3_c4d5_e6f7);

    fn bank() -> SimulatedProcessor {
        SimulatedProcessor::new(SimulatorConfig {
            opening_balances_minor: BTreeMap::from([
                ("uyu".to_owned(), 10_000),
                ("USD".to_owned(), 500),
            ]),
            ..SimulatorConfig::default()
        })
    }

    fn sale(
        payment: u128,
        amount_minor: i64,
        currency: Currency,
    ) -> SaleOrder {
        SaleOrder {
            payment_id: Uuid::from_u128(payment),
            tenant_id: Uuid::from_u128(1),
            terminal_id: Uuid::from_u128(2),
            user_id: PAYER,
            amount_minor,
            currency,
            merchant_reference: None,
            trace: None,
        }
    }

    fn void(payment: u128) -> VoidOrder {
        VoidOrder {
            payment_id: Uuid::from_u128(payment),
            processor_reference: None,
        }
    }

    fn status(payment: u128) -> StatusQuery {
        StatusQuery {
            payment_id: Uuid::from_u128(payment),
            processor_reference: None,
        }
    }

    #[tokio::test]
    async fn a_sale_within_the_balance_is_approved_and_debited() {
        let bank = bank();

        assert!(matches!(
            bank.sale(&sale(10, 4_000, Currency::Uyu)).await,
            SaleVerdict::Approved { processor_reference } if processor_reference.starts_with(SIMULATED_PREFIX)
        ));
        assert_eq!(bank.balance(PAYER, Currency::Uyu), Some(6_000));
        assert_eq!(bank.balance(PAYER, Currency::Usd), Some(500));
    }

    #[tokio::test]
    async fn a_sale_above_the_balance_is_declined_and_debits_nothing() {
        let bank = bank();

        bank.sale(&sale(10, 8_000, Currency::Uyu)).await;

        assert!(matches!(
            bank.sale(&sale(11, 3_000, Currency::Uyu)).await,
            SaleVerdict::Declined {
                reason: PaymentReason::InsufficientFunds,
                ..
            }
        ));
        assert_eq!(bank.balance(PAYER, Currency::Uyu), Some(2_000));
    }

    #[tokio::test]
    async fn a_repeated_sale_gets_the_same_answer_and_never_debits_twice() {
        let bank = bank();
        let first = bank.sale(&sale(10, 4_000, Currency::Uyu)).await;
        let again = bank.sale(&sale(10, 4_000, Currency::Uyu)).await;

        assert_eq!(first, again);
        assert_eq!(bank.balance(PAYER, Currency::Uyu), Some(6_000));
        assert_eq!(bank.journal().len(), 1);
    }

    #[tokio::test]
    async fn a_void_credits_the_amount_back_once() {
        let bank = bank();

        bank.sale(&sale(10, 4_000, Currency::Uyu)).await;

        assert_eq!(bank.void(&void(10)).await, VoidVerdict::Voided);
        assert_eq!(bank.void(&void(10)).await, VoidVerdict::Voided);
        assert_eq!(bank.balance(PAYER, Currency::Uyu), Some(10_000));
        assert_eq!(bank.status(&status(10)).await, StatusVerdict::Voided);
    }

    #[tokio::test]
    async fn a_declined_sale_cannot_be_voided_and_an_unknown_one_is_unknown() {
        let bank = bank();

        bank.sale(&sale(10, 20_000, Currency::Uyu)).await;

        assert_eq!(bank.void(&void(10)).await, VoidVerdict::Refused);
        assert_eq!(bank.void(&void(99)).await, VoidVerdict::Unknown);
        assert_eq!(
            bank.void(&VoidOrder {
                payment_id: Uuid::from_u128(98),
                processor_reference: Some(format!("{SIMULATED_PREFIX}before-a-restart")),
            })
            .await,
            VoidVerdict::Voided
        );
    }

    #[tokio::test]
    async fn status_follows_the_ledger() {
        let bank = bank();

        bank.sale(&sale(10, 1_000, Currency::Uyu)).await;
        bank.sale(&sale(11, 90_000, Currency::Uyu)).await;

        assert!(matches!(
            bank.status(&status(10)).await,
            StatusVerdict::Approved { .. }
        ));
        assert_eq!(
            bank.status(&status(11)).await,
            StatusVerdict::Declined {
                reason: PaymentReason::InsufficientFunds
            }
        );
        assert_eq!(bank.status(&status(12)).await, StatusVerdict::NotFound);
    }

    #[tokio::test]
    async fn the_demo_switches_decline_for_a_limit_and_hold_back_an_answer() {
        let bank = bank();

        assert!(matches!(
            bank.sale(&sale(10, 177, Currency::Uyu)).await,
            SaleVerdict::Declined {
                reason: PaymentReason::LimitExceeded,
                ..
            }
        ));
        assert_eq!(
            bank.sale(&sale(11, 199, Currency::Uyu)).await,
            SaleVerdict::Unknown
        );
        assert_eq!(
            bank.sale(&sale(11, 199, Currency::Uyu)).await,
            SaleVerdict::Unknown
        );
        assert!(matches!(
            bank.status(&status(11)).await,
            StatusVerdict::Approved { .. }
        ));
        assert_eq!(bank.balance(PAYER, Currency::Uyu), Some(9_801));
    }

    #[tokio::test]
    async fn currencies_and_payers_have_their_own_accounts() {
        let bank = bank();
        let mut other = sale(11, 300, Currency::Uyu);

        other.user_id = Uuid::from_u128(7);
        bank.sale(&sale(10, 400, Currency::Usd)).await;
        bank.sale(&other).await;

        assert_eq!(bank.balance(PAYER, Currency::Usd), Some(100));
        assert_eq!(bank.balance(PAYER, Currency::Uyu), Some(10_000));
        assert_eq!(bank.balance(Uuid::from_u128(7), Currency::Uyu), Some(9_700));
    }

    /// Starts at 2026-11-21T14:03:12Z and moves one second forward on every reading.
    #[derive(Debug)]
    struct SteppingClock(AtomicU64);

    impl Clock for SteppingClock {
        fn now_unix(&self) -> i64 {
            i64::try_from(self.0.fetch_add(1, Ordering::SeqCst)).unwrap_or(0)
        }
    }

    fn stamped_bank() -> SimulatedProcessor {
        bank().with_clock(Arc::new(SteppingClock(AtomicU64::new(1_795_269_792))))
    }

    #[tokio::test]
    async fn every_journal_entry_carries_its_instant_payer_and_balances_before_and_after() {
        facepay_platform::testing::TestLogging::install(env!("CARGO_CRATE_NAME"));

        let bank = stamped_bank();

        bank.sale(&sale(10, 4_000, Currency::Uyu)).await;
        bank.sale(&sale(11, 9_000, Currency::Uyu)).await;
        bank.void(&void(10)).await;

        let journal = bank.journal();

        assert_eq!(
            journal
                .iter()
                .map(|entry| (
                    UtcInstant::new(entry.at).readable(),
                    entry.payer,
                    entry.balance_before_minor,
                    entry.balance_after_minor,
                ))
                .collect::<Vec<_>>(),
            vec![
                ("2026-11-21 14:03:12 UTC".to_owned(), PAYER, 10_000, 6_000),
                ("2026-11-21 14:03:13 UTC".to_owned(), PAYER, 6_000, 6_000),
                ("2026-11-21 14:03:14 UTC".to_owned(), PAYER, 6_000, 10_000),
            ]
        );
    }

    #[tokio::test]
    async fn a_snapshot_is_newest_first_bounded_and_lists_the_recent_payers() {
        facepay_platform::testing::TestLogging::install(env!("CARGO_CRATE_NAME"));

        let bank = stamped_bank();
        let mut other = sale(12, 300, Currency::Usd);

        other.user_id = Uuid::from_u128(7);
        bank.sale(&sale(10, 1_000, Currency::Uyu)).await;
        bank.sale(&sale(11, 2_000, Currency::Uyu)).await;
        bank.sale(&other).await;

        let snapshot = bank.snapshot(2, 10).unwrap();

        assert_eq!(snapshot.journal_length, 3);
        assert_eq!(
            snapshot
                .operations
                .iter()
                .map(|entry| entry.payment_id)
                .collect::<Vec<_>>(),
            vec![Uuid::from_u128(12), Uuid::from_u128(11)]
        );
        assert_eq!(
            snapshot
                .accounts
                .iter()
                .map(|account| account.payer)
                .collect::<Vec<_>>(),
            vec![Uuid::from_u128(7), PAYER]
        );
        assert_eq!(snapshot.accounts[1].balances.len(), Currency::ALL.len());
        assert_eq!(snapshot.accounts[1].balances[0], (Currency::Uyu, 7_000));
        assert_eq!(bank.snapshot(3, 1).unwrap().accounts.len(), 1);
        assert_eq!(bank.snapshot(0, 10).unwrap().accounts, Vec::new());
    }

    #[tokio::test]
    async fn the_journal_records_every_operation_with_the_balance_after_it() {
        let bank = bank();

        bank.sale(&sale(10, 4_000, Currency::Uyu)).await;
        bank.sale(&sale(11, 9_000, Currency::Uyu)).await;
        bank.void(&void(10)).await;

        let journal = bank.journal();

        assert_eq!(
            journal
                .iter()
                .map(|entry| (entry.operation, entry.balance_after_minor))
                .collect::<Vec<_>>(),
            vec![
                (Operation::Sale, 6_000),
                (Operation::Decline(PaymentReason::InsufficientFunds), 6_000),
                (Operation::Void, 10_000),
            ]
        );
    }

    fn overriding(
        code: &str,
        balance: i64,
    ) -> SimulatorConfig {
        SimulatorConfig {
            opening_balances_minor: BTreeMap::from([(code.to_owned(), balance)]),
            ..SimulatorConfig::default()
        }
    }

    #[test]
    fn a_negative_or_unknown_opening_balance_is_refused() {
        assert_eq!(SimulatorConfig::default().validate(), Ok(()));
        assert_eq!(overriding("rub", 0).validate(), Ok(()));
        assert_eq!(
            overriding("UYU", -1).validate(),
            Err(crate::ConfigError::BadSimulator)
        );
        assert_eq!(
            overriding("EUR", 100).validate(),
            Err(crate::ConfigError::BadSimulator)
        );
    }

    #[test]
    fn every_registered_currency_opens_with_its_registry_balance_unless_overridden() {
        let config = overriding("rub", 777);

        for currency in Currency::ALL {
            let expected = if *currency == Currency::Rub {
                777
            } else {
                currency.demo_opening_balance_minor()
            };

            assert_eq!(config.opening_balance_minor(*currency), expected);
        }
    }

    #[tokio::test]
    async fn roubles_and_conventional_units_are_charged_from_their_own_balances() {
        facepay_platform::testing::TestLogging::install(env!("CARGO_CRATE_NAME"));

        let bank = SimulatedProcessor::new(SimulatorConfig::default());

        assert!(matches!(
            bank.sale(&sale(10, 150_000, Currency::Rub)).await,
            SaleVerdict::Approved { .. }
        ));
        assert!(matches!(
            bank.sale(&sale(11, 2_500, Currency::ConventionalUnit))
                .await,
            SaleVerdict::Approved { .. }
        ));
        assert_eq!(
            bank.balance(PAYER, Currency::Rub),
            Some(Currency::Rub.demo_opening_balance_minor() - 150_000)
        );
        assert_eq!(
            bank.balance(PAYER, Currency::ConventionalUnit),
            Some(Currency::ConventionalUnit.demo_opening_balance_minor() - 2_500)
        );
        assert_eq!(
            bank.balance(PAYER, Currency::Usd),
            Some(Currency::Usd.demo_opening_balance_minor())
        );
    }

    #[tokio::test]
    async fn exact_balance_depletion_leaves_zero_and_next_minor_unit_declines() {
        facepay_platform::testing::TestLogging::install(env!("CARGO_CRATE_NAME"));

        let bank = bank();

        assert!(matches!(
            bank.sale(&sale(10, 10_000, Currency::Uyu)).await,
            SaleVerdict::Approved { .. }
        ));
        assert_eq!(bank.balance(PAYER, Currency::Uyu), Some(0));
        assert!(matches!(
            bank.sale(&sale(11, 1, Currency::Uyu)).await,
            SaleVerdict::Declined {
                reason: PaymentReason::InsufficientFunds,
                ..
            }
        ));
        assert_eq!(bank.balance(PAYER, Currency::Uyu), Some(0));

        let zero_bank = SimulatedProcessor::new(overriding("UYU", 0));

        assert!(matches!(
            zero_bank.sale(&sale(12, 1, Currency::Uyu)).await,
            SaleVerdict::Declined {
                reason: PaymentReason::InsufficientFunds,
                ..
            }
        ));
        assert_eq!(zero_bank.balance(PAYER, Currency::Uyu), Some(0));
    }

    #[tokio::test]
    async fn i64_max_balance_and_repeated_voids_never_overflow_or_double_credit() {
        facepay_platform::testing::TestLogging::install(env!("CARGO_CRATE_NAME"));

        let bank = SimulatedProcessor::new(overriding("UYU", i64::MAX));

        assert!(matches!(
            bank.sale(&sale(10, i64::MAX, Currency::Uyu)).await,
            SaleVerdict::Approved { .. }
        ));
        assert_eq!(bank.balance(PAYER, Currency::Uyu), Some(0));
        assert_eq!(bank.void(&void(10)).await, VoidVerdict::Voided);
        assert_eq!(bank.balance(PAYER, Currency::Uyu), Some(i64::MAX));
        assert_eq!(bank.void(&void(10)).await, VoidVerdict::Voided);
        assert_eq!(bank.void(&void(10)).await, VoidVerdict::Voided);
        assert_eq!(bank.balance(PAYER, Currency::Uyu), Some(i64::MAX));
        assert_eq!(
            bank.journal().len(),
            2,
            "repeated voids must not write extra credits"
        );

        let mut second_payer = sale(11, 1_000, Currency::Uyu);

        second_payer.user_id = Uuid::from_u128(99);
        assert!(matches!(
            bank.sale(&second_payer).await,
            SaleVerdict::Approved { .. }
        ));
        assert_eq!(
            bank.balance(second_payer.user_id, Currency::Uyu),
            Some(i64::MAX - 1_000)
        );
        assert_eq!(bank.void(&void(11)).await, VoidVerdict::Voided);
        assert_eq!(bank.void(&void(11)).await, VoidVerdict::Voided);
        assert_eq!(
            bank.balance(second_payer.user_id, Currency::Uyu),
            Some(i64::MAX)
        );
    }

    #[tokio::test]
    async fn journal_ring_buffer_caps_at_journal_length_and_evicts_oldest() {
        facepay_platform::testing::TestLogging::install(env!("CARGO_CRATE_NAME"));

        let bank = SimulatedProcessor::new(overriding("UYU", 2_000));
        let total = u128::try_from(JOURNAL_LENGTH + 5).unwrap();

        for id in 1..=total {
            assert!(matches!(
                bank.sale(&sale(id, 1, Currency::Uyu)).await,
                SaleVerdict::Approved { .. }
            ));
        }

        let journal = bank.journal();

        assert_eq!(journal.len(), JOURNAL_LENGTH);
        assert_eq!(journal[0].payment_id, Uuid::from_u128(6));
        assert_eq!(
            journal[JOURNAL_LENGTH - 1].payment_id,
            Uuid::from_u128(total)
        );
        assert_eq!(bank.snapshot(5, 5).unwrap().journal_length, JOURNAL_LENGTH);
        assert_eq!(bank.balance(PAYER, Currency::Uyu), Some(995));
    }

    #[tokio::test]
    async fn demo_switches_respect_insufficient_funds_and_void_credits_unanswered_sale() {
        facepay_platform::testing::TestLogging::install(env!("CARGO_CRATE_NAME"));

        let low = SimulatedProcessor::new(overriding("UYU", 100));

        assert!(matches!(
            low.sale(&sale(10, 199, Currency::Uyu)).await,
            SaleVerdict::Declined {
                reason: PaymentReason::InsufficientFunds,
                ..
            }
        ));
        assert!(matches!(
            low.sale(&sale(11, 177, Currency::Uyu)).await,
            SaleVerdict::Declined {
                reason: PaymentReason::LimitExceeded,
                ..
            }
        ));
        assert_eq!(low.balance(PAYER, Currency::Uyu), Some(100));

        let bank = bank();

        assert_eq!(
            bank.sale(&sale(12, 199, Currency::Uyu)).await,
            SaleVerdict::Unknown
        );
        assert_eq!(bank.balance(PAYER, Currency::Uyu), Some(9_801));
        assert_eq!(bank.void(&void(12)).await, VoidVerdict::Voided);
        assert_eq!(bank.balance(PAYER, Currency::Uyu), Some(10_000));
        assert_eq!(bank.status(&status(12)).await, StatusVerdict::Voided);
    }

    #[tokio::test]
    async fn concurrent_sales_never_overdraw_and_same_payment_id_debits_once() {
        facepay_platform::testing::TestLogging::install(env!("CARGO_CRATE_NAME"));

        let bank = Arc::new(SimulatedProcessor::new(overriding("UYU", 1_000)));
        let mut tasks = Vec::new();

        for id in 1_u128..=20 {
            let bank = Arc::clone(&bank);

            tasks.push(tokio::spawn(async move {
                bank.sale(&sale(id, 100, Currency::Uyu)).await
            }));
        }

        let mut approved = 0_usize;
        let mut declined = 0_usize;

        for task in tasks {
            match task.await.unwrap() {
                SaleVerdict::Approved { .. } => approved += 1,
                SaleVerdict::Declined {
                    reason: PaymentReason::InsufficientFunds,
                    ..
                } => declined += 1,
                other => panic!("unexpected verdict: {other:?}"),
            }
        }

        assert_eq!((approved, declined), (10, 10));
        assert_eq!(bank.balance(PAYER, Currency::Uyu), Some(0));

        let second_payer = Uuid::from_u128(42);
        let mut duplicate_tasks = Vec::new();

        for _ in 0..10 {
            let bank = Arc::clone(&bank);

            duplicate_tasks.push(tokio::spawn(async move {
                let mut order = sale(999, 250, Currency::Uyu);

                order.user_id = second_payer;
                bank.sale(&order).await
            }));
        }

        for task in duplicate_tasks {
            assert_eq!(
                task.await.unwrap(),
                SaleVerdict::Approved {
                    processor_reference: format!("{SIMULATED_PREFIX}{}", Uuid::from_u128(999)),
                }
            );
        }

        assert_eq!(bank.balance(second_payer, Currency::Uyu), Some(750));
    }
}
