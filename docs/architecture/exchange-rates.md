# Exchange-rate hint

Decision D-48 (owner, 2026-11-24; idea 1 of `docs/__arch__/ideas.md`). Under the amount being
entered the terminal shows what it comes to in other currencies, for example

```text
≈ 24,94 USD · 22,96 EUR · 24.691,36 ARS · 142,45 BRL
Aproximado · BCU · 15:00
```

The rates only inform the customer. No amount sent to the gateway, no payment, no decision and no
audit event depends on them; the real rate of a card payment is the issuer's. That is why the
line says "approximate", names the source and the time, and disappears when the rates are old.

## How it works

```text
rates file (operator, cron job, bank feed)
        │ read at most once a minute, checked
        ▼
gateway: ExchangeRateBook ──GET /api/v1/exchange-rates (mTLS, nonce)──▶ terminal: ExchangeRateFeed
        │ refused when older than max_age_hours                          │ every 15 min, retry 1 min,
        ▼                                                                ▼ dropped at validUntil
503 → the terminal shows nothing                     amount screen: ExchangeHintLine (setting on)
```

### Gateway

- `services/gateway/src/exchange_rates.rs` holds the whole server side: the settings, the table
  and its rules, the `RateSource` trait, `FileRateSource`, the cache (`ExchangeRateBook`) and the
  route. Tests: `exchange_rates_tests.rs`.
- Off unless configured; then the route does not exist (`404`):

  | Variable                                         | Meaning                                                 |
  | ------------------------------------------------ | ------------------------------------------------------- |
  | `FACEPAY_GATEWAY__EXCHANGE_RATES__FILE`          | the JSON table, read again every minute                 |
  | `FACEPAY_GATEWAY__EXCHANGE_RATES__MAX_AGE_HOURS` | 1 to 168, default 26: older tables are no longer served |

- The table (`deploy/exchange-rates/rates.example.json`; its source says it is an example):

  ```json
  {
    "source": "BCU",
    "asOf": "2026-11-24T15:00:00Z",
    "base": "UYU",
    "rates": [{ "currency": "USD", "rate": "40.10" }]
  }
  ```

  A rate is how many units of `base` one unit of `currency` costs, as decimal text. The gateway
  refuses a table with a wrong code, the base among the rates, a currency twice, a rate that is not
  a positive decimal (at most 15 + 10 digits), more than 16 rates, an empty source or a time more
  than five minutes ahead. A refused or unreadable file keeps the table already held; a table
  older than the maximum age is never served.
- The route needs a registered terminal, a request id, a nonce and a timestamp, like every
  terminal route, and counts against the terminal's rate limit. Contract:
  `contracts/openapi/terminal-v1.yaml`, `exchangeRates`. Metric label: `route="exchange_rates"`.
- Another source (the Central Bank of Uruguay, the partner bank's feed) is another
  `RateSource`; nothing else changes. Until then a cron job can write the file.

### Terminal

- `mobile-app/app/src/main/java/com/company/pos/fx/` holds the whole terminal side:
  - `ExchangeRateSource.kt` — the Retrofit interface, the DTOs and their check against the
    contract, `GatewayExchangeRateSource` (any doubt is "no table");
  - `ExchangeRateTable.kt` — the table and the conversion: `BigDecimal` only, through the base
    currency, rounded half up to two decimals, at most four currencies, nothing for a zero amount,
    an expired table or a currency without a rate (RUB, the conventional unit);
  - `ExchangeRateFeed.kt` — refresh every 15 minutes, retry after one, the table dropped at its
    `validUntil` even when the gateway cannot be reached;
  - `ExchangeHintLine.kt` — the two lines under the amount, in the number style of the language.
- Tests: `mobile-app/app/src/test/java/com/company/pos/fx/`.
- The setting "Approximate amount in other currencies" (`TerminalSettings.showExchangeHint`, on by
  default, saved as `show_exchange_hint`) switches the line off.

## Removing or replacing it

Every place outside the two feature folders carries the comment "exchange-rate hint (D-48)" or
the names below. To remove the feature:

1. Gateway: delete `services/gateway/src/exchange_rates.rs` and `exchange_rates_tests.rs`; in
   `lib.rs` the two `mod` lines, the `pub use exchange_rates::…` lines, the `exchange_rates` field
   of `ServiceConfig`, its check in `validate_settings` and the `.with_exchange_rates(…)` call;
   in `service.rs` the `exchange_rates` field and `with_exchange_rates`; in `router.rs` the merge
   of the route; in `metrics.rs` the `ExchangeRates` route.
2. Contract: the `/api/v1/exchange-rates` path, the `Information` tag and the `ExchangeRates` /
   `ExchangeRate` schemas in `contracts/openapi/terminal-v1.yaml`; `deploy/exchange-rates/`.
3. Terminal: delete the `fx` package and its tests; in `di/AppContainer.kt` the `exchangeRates`
   property (keep `apiClient`); in `ui/terminal/TerminalHost.kt` the `repeatOnLifecycle` block and
   the `exchangeRates =` argument; in `TerminalRoute.kt` and `TerminalApp.kt` the
   `exchangeRates` parameter, `NO_EXCHANGE_RATES` and the `belowAmount` argument (the
   `belowAmount` slot of `AmountEntryScreen` may stay, it is generic).
4. Setting: `showExchangeHint` in `domain/TerminalSettings.kt`, its key in
   `data/settings/SettingsStore.kt`, `setExchangeHint` in `TerminalViewModel.kt`, `onExchangeHint`
   and the toggle row in `ui/settings/SettingsSheet.kt`, the strings `settings_exchange_hint` and
   `fx_caption` in the three `strings.xml`.
5. Documents: this file, D-48 in `docs/__arch__/open-questions.md`, the line in
   `docs/architecture/overview.md`.

To replace only the source of the rates, implement `RateSource` in the gateway; to change only
the look, edit `ExchangeHintLine.kt`.
