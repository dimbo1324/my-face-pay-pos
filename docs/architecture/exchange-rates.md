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
free internet API (ExchangeRate-API)  or  a JSON file someone keeps
        │ asked hourly (a file: every minute), every value checked
        ▼
gateway: ExchangeRateBook ── daily history, 30 days (file) ── plausibility check
        │ answer: live while fresh → else 30-day average → else built-in reference values
        ▼
GET /api/v1/exchange-rates (mTLS, nonce)  ──▶  terminal: ExchangeRateFeed → ExchangeHintLine
```

### Gateway

- The server side is three files: `services/gateway/src/exchange_rates.rs` (settings, table and
  its rules, `RateSource`, `FileRateSource`, the book with its fallbacks, the route),
  `exchange_rates_live.rs` (the internet source) and `exchange_rates_history.rs` (daily history,
  average, plausibility, built-in reference values). Tests: `exchange_rates_tests.rs`,
  `exchange_rates_live_tests.rs`.
- Off unless configured; then the route does not exist (`404`). Exactly one of `URL` and `FILE`:

  | Variable (`FACEPAY_GATEWAY__EXCHANGE_RATES__…`) | Meaning                                                                                      |
  | ----------------------------------------------- | -------------------------------------------------------------------------------------------- |
  | `URL`                                           | an HTTPS API in the format of ExchangeRate-API, e.g. `https://open.er-api.com/v6/latest/UYU` |
  | `FILE`                                          | instead of `URL`: a JSON table someone keeps current, read every minute                      |
  | `BASE`                                          | the currency every rate is quoted in, default `UYU` (the URL must ask for it)                |
  | `CURRENCIES`                                    | taken from the API, in the order shown, default `USD,EUR,ARS,BRL` (at most 16)               |
  | `REFRESH_MINUTES`                               | how often the API is asked, 15 to 1440, default 60                                           |
  | `MAX_AGE_HOURS`                                 | 1 to 168, default 26: a live table older than this gives way to the average                  |
  | `HISTORY_FILE`                                  | where the daily values are kept; without it they live in memory only                         |
  | `BUILTIN_FALLBACK`                              | show the built-in reference values when nothing else is known, default `true`                |

- **The internet source.** ExchangeRate-API's open access endpoint: no key, updated once a day,
  commercial use allowed, caching allowed; it asks to be called at most hourly and requires the
  attribution "Rates By Exchange Rate API" (the terminal shows "ExchangeRate-API" as the source of
  every live rate) and forbids redistributing the data (we only display converted amounts). Its
  answer gives units of each currency per one unit of the base; the gateway inverts them. Every
  value is checked: the call succeeded, the base is the one asked for, the time is not ahead of the
  clock, each rate is a finite number between 10⁻⁹ and 10⁹; a currency the API lacks is left out.
  HTTP client: `ureq` (rustls with ring, no OpenSSL), 10 s timeout, answers over 256 KiB cut.
  Any API returning the same JSON can be named by `URL`; another format is another `RateSource`.
- **History and plausibility.** Every table taken is the value of its day (a later one replaces
  the earlier); 30 days are kept, in `HISTORY_FILE` when set (written next to it and renamed, so a
  crash never leaves half a file). Once three days are known, a new table with a rate more than
  twice above or below its 30-day average is refused as implausible and the previous one stays.
- **Fallbacks, in order**, and the answer's `kind` says which:
  1. `live` — the last table taken, while younger than `MAX_AGE_HOURS`;
  2. `average` — the mean of the daily values of the last 30 days, valid 30 days from the newest;
  3. `reference` — values built into the code (UYU base, taken from ExchangeRate-API on
     2026-11-24), only when nothing else is known and `BUILTIN_FALLBACK` is on;
  4. otherwise `503`, and the terminal shows nothing.

  The average is a plain mean, not an extrapolation: exchange rates move like a random walk, and a
  trend projected forward adds error while claiming to be current.
- A failed or refused read keeps what was held and is tried again after the usual interval. The
  route needs a registered terminal, a request id, a nonce and a timestamp, like every terminal
  route. Contract: `contracts/openapi/terminal-v1.yaml`, `exchangeRates`. Metric label:
  `route="exchange_rates"`.
- The file format (`deploy/exchange-rates/rates.example.json`):

  ```json
  {
    "source": "BCU",
    "asOf": "2026-11-24T15:00:00Z",
    "base": "UYU",
    "rates": [{ "currency": "USD", "rate": "40.10" }]
  }
  ```

  A rate is how many units of `base` one unit of `currency` costs, as decimal text.

### Terminal

- `mobile-app/app/src/main/java/com/company/pos/fx/` holds the whole terminal side:
  - `ExchangeRateSource.kt` — the Retrofit interface, the DTOs and their check against the
    contract, `GatewayExchangeRateSource` (any doubt is "no table");
  - `ExchangeRateTable.kt` — the table and the conversion: `BigDecimal` only, through the base
    currency, rounded half up to two decimals, at most four currencies, nothing for a zero amount,
    an expired table or a currency without a rate (RUB, the conventional unit);
  - `ExchangeRateFeed.kt` — refresh every 15 minutes, retry after one, the table dropped at its
    `validUntil` even when the gateway cannot be reached;
  - `ExchangeHintLine.kt` — the two lines under the amount, in the number style of the language;
    the caption names the source and the time of live rates, or says "30-day average" or
    "reference values".
- Tests: `mobile-app/app/src/test/java/com/company/pos/fx/`.
- The setting "Approximate amount in other currencies" (`TerminalSettings.showExchangeHint`, on by
  default, saved as `show_exchange_hint`) switches the line off.

## Removing or replacing it

Every place outside the two feature folders carries the comment "exchange-rate hint (D-48)" or
the names below. To remove the feature:

1. Gateway: delete `services/gateway/src/exchange_rates*.rs` (five files) and the `ureq`
   dependency (`Cargo.toml` of the workspace and of the gateway); in `lib.rs` the `mod` lines, the `pub use exchange_rates::…` lines, the `exchange_rates` field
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
   and the toggle row in `ui/settings/SettingsSheet.kt`, the strings `settings_exchange_hint`,
   `fx_caption`, `fx_caption_average` and `fx_caption_reference` in the three `strings.xml`.
5. Documents: this file, D-48 in `docs/__arch__/open-questions.md`, the line in
   `docs/architecture/overview.md`.

To replace only the source of the rates, set another `URL` of the same format or implement
`RateSource` in the gateway; to change only the look, edit `ExchangeHintLine.kt`.
