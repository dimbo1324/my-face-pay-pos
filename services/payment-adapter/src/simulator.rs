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
//! It is the processor of the MVP demo (decision D-30). After the MVP the SM3000 customer's
//! terminals send ISO 8583 to the processing themselves (D-53); a processing reached host to
//! host gets its own implementation of the trait.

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

const DEMO_SWITCH_MODULUS: i64 = 100;

const DEMO_UNANSWERED_SUFFIX: i64 = 99;

const DEMO_LIMIT_EXCEEDED_SUFFIX: i64 = 77;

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
            unanswered: order.amount_minor % DEMO_SWITCH_MODULUS == DEMO_UNANSWERED_SUFFIX,
        };
        let operation = if order.amount_minor % DEMO_SWITCH_MODULUS == DEMO_LIMIT_EXCEEDED_SUFFIX {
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
#[path = "simulator_tests.rs"]
mod tests;
