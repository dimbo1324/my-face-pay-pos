# Единая операторская веб-консоль FacePay POS (`web/console/` + `services/log-terminal/`)

Живое руководство разработчика и оператора по архитектуре, рабочим пространствам, горячим клавишам, API-контрактам, Domain CLI и запуску веб-консоли FacePay POS.

---

## 1. Назначение и архитектура

Веб-консоль объединяет в одном React/TypeScript-приложении (`web/console/`) четыре инженерных и эксплуатационных контура, работающих поверх локального Rust-бэкенда `services/log-terminal`:

```text
Браузер (web/console, React 19 + Vite + Zustand + @xyflow/react + Shiki)
  ├── HTTP REST + SSE (/api/v1/*)  ──▶ services/log-terminal (127.0.0.1:8086)
  │     ├── LogStore + FlowCorrelator ──▶ out/{logs,stand,reports}/**
  │     ├── Health / Metrics Scraper  ──▶ /health/{live,ready} + /metrics (6 сервисов) + Prometheus
  │     └── Fleet BFF                 ──▶ /admin/v1/tenants/{tid}/terminals (mTLS) + LogStore
  └── WebSocket (/ws/v1/cli)       ──▶ crates/facepay-admin (AdminEngine + ExecutionPolicy + safety.rs)
                                        └── без системного shell; только белый список команд clap
```

### Ключевые принципы безопасности

- **Только loopback (`127.0.0.1:8086`):** каждый запрос проходит `LoopbackSecurity` (`Host` не loopback → `421 Misdirected Request`), строгий `Content-Security-Policy` (`default-src 'none'; script-src 'self'; style-src 'self' 'unsafe-inline'; font-src 'self'; img-src 'self' data:; connect-src 'self'; frame-ancestors 'none'`).
- **Защита от CSWSH:** WebSocket `/ws/v1/cli` дополнительно проверяет заголовок `Origin` (`403 Forbidden` на любой не-loopback origin).
- **Нет системного OS Shell (PTY):** в продакшене и в самой консоли системный shell отсутствует (`modules.pty = false`). Токенизатор `facepay_admin::engine::tokenize_command_line` отклоняет любые неэкранированные метасимволы shell (`;`, `|`, `&`, `` ` ``, `$(`, `>`, `<`).
- **Редактирование чувствительных данных:** `Redactor` вырезает пароли, ключи, токены, ПДн и сырые биометрические поля до попадания в память и браузер. История Domain CLI в `localStorage` автоматически отбрасывает строки, содержащие `--key`, `password`, `token`, `secret`, `AGE-SECRET-KEY`.
- **Fail-closed подтверждения (`safety.rs`):** в веб-режиме флаг `--yes` заблокирован (`allow_skip_confirm = false`); любая мутация требует интерактивного подтверждения через WebSocket с 30-секундным таймером, а необратимые команды (`terminals revoke`, `users erase`, `payments void`) — ввода точного 8-символьного префикса ID цели.

---

## 2. Как запустить и открыть консоль

### Вариант 1: Готовая сборка через Rust-сервис (основной способ)

```powershell
# 1. Собрать фронтенд в встроенные ресурсы services/log-terminal/src/ui/dist
$env:VITE_OUT_DIR = "../../services/log-terminal/src/ui/dist"
pnpm --dir web/console run build
Remove-Item Env:VITE_OUT_DIR

# 2. Запустить локальный сервер консоли (откроется на http://127.0.0.1:8086)
cargo xtask log-terminal
```

### Вариант 2: Режим разработки с горячей перезагрузкой (HMR)

```powershell
# Терминал 1 — бэкенд на 127.0.0.1:8086
cargo xtask log-terminal

# Терминал 2 — Vite dev-сервер на http://127.0.0.1:5174 (проксирует /api и /ws на :8086)
pnpm --dir web/console run dev
```

### Переменные окружения бэкенда (`services/log-terminal`)

| Переменная                                                                                                                        | Назначение                                                                                                                                                                     | По умолчанию            |
| --------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ----------------------- |
| `FACEPAY_LOG_TERMINAL__BIND_ADDRESS`                                                                                              | Адрес прослушивания HTTP/WS                                                                                                                                                    | `127.0.0.1:8086`        |
| `FACEPAY_LOG_TERMINAL__OUT_DIRECTORY`                                                                                             | Каталог логов и отчётов                                                                                                                                                        | `out`                   |
| `FACEPAY_LOG_TERMINAL__ENABLED`                                                                                                   | Включить сбор логов при старте                                                                                                                                                 | `true`                  |
| `FACEPAY_LOG_TERMINAL__POLL_INTERVAL_MS`                                                                                          | Интервал сканирования файлов (мс, мин. 150)                                                                                                                                    | `750`                   |
| `FACEPAY_LOG_TERMINAL__PROMETHEUS_URL`                                                                                            | URL Prometheus для `/api/v1/metrics/alerts`                                                                                                                                    | не задан                |
| `FACEPAY_LOG_TERMINAL__GRAFANA_URL`                                                                                               | Ссылка на Grafana в шапке и Overview                                                                                                                                           | `http://127.0.0.1:3000` |
| `FACEPAY_ADMIN__URL`, `FACEPAY_ADMIN__CA_FILE`, `FACEPAY_ADMIN__CERT_FILE`, `FACEPAY_ADMIN__KEY_FILE`, `FACEPAY_ADMIN__TENANT_ID` | Подключение Domain CLI и Fleet к `/admin/v1` гейтвея по TLS 1.3 mTLS (опционально; без них работают локальные команды, `health`, `--dry-run` и наблюдение терминалов из логов) | не заданы               |

---

## 3. Пять круговых рабочих пространств (Orbital Command Deck)

Вся консоль работает в режиме `100vw × 100vh` без вертикальной прокрутки страницы: переключение между 5 модулями идёт по **бесконечному 360° горизонтальному кольцу** (крайние крылья, нижний орбитальный компас, колесо мыши вне списков, перетаскивание или клавиши `1`–`5` / `←` / `→`).

### `01 · Overview & Health KPIs` — Сводка здоровья и виджеты

- **Режим Executive Dashboard:**
  - 4 живые KPI-карточки со спарклайнами (здоровые сервисы, коррелированные цепочки и p90, платежи и зависшие операции, ошибки/предупреждения и отказы liveness).
  - Инфографики на чистом SVG с плавным морфингом (`SplineAreaChart` со скраббингом, `ConcentricRings`, `DonutChart`) и лента активных алертов Prometheus.
  - Нижняя шторка `SplitPaneCurtain`: матрица здоровья сервисов слева (клик открывает логи сервиса) + последние алерты и свежие цепочки запросов справа.
  - Кнопки быстрого действия: симуляция `happy_payment`, переход в Logs / Pipeline / Grafana.
- **Режим Spatial Widget Board (`12×7`):** переключатель в шапке открывает свободную пространственную сетку из 6 перетаскиваемых и масштабируемых виджетов с верхним доком свёрнутых капсул, 8-сторонним ресайзом с автосжатием соседей и кнопками «Сброс макета» / «Развернуть все» / «Свернуть все».

### `02 · Logs & Traces` — Логи, водопад трассировок и файлы

Три встроенных подрежима в одном пространстве:

- **Log Terminal:**
  - Неограниченное число вкладок (`+ New tab`), режим разделённого экрана (`Split screen` через `SplitPaneCurtain`), виртуализированный список на 6000 записей (`@tanstack/react-virtual`).
  - Фильтры на вкладку: категория (8 категорий `out/`), сервис (включая алиас `storage` = `qdrant` + `postgres`), минимальный уровень (`ALL`, `ERROR`, `WARN+`, `INFO+`, `DEBUG+`, `TRACE+`), поиск по подстроке и `/regex/flags` с безопасной подсветкой совпадений, фильтр закладок (`★`).
  - Управление потоком: **Pause / Resume** (счётчик накопленных записей `+N` без потери событий), **Auto-scroll**, экспорт отфильтрованных записей в `jsonl`, `json`, `csv` (с защитой от formula injection) и `log`.
  - Клик по любой строке открывает **Log Inspector Drawer** с 13 метаполями, структурированными полями, быстрыми фильтрами и подсветкой JSON через **Shiki**.
- **Traces & Waterfall:** список коррелированных цепочек `request_id` + пропорциональная диаграмма водопада по каждому шагу (клик по шагу открывает логи сервиса) + кнопка воспроизведения в Pipeline + подгрузка всех логов трассы.
- **Files Explorer:** таблица обнаруженных файлов в `out/` с фильтрами по категориям, поиском, размером/числом строк и кнопками «Открыть в логах» / «Экспорт JSONL».

### `03 · Live Pipeline & Topology` — Интерактивная топология и симуляция

- Интерактивный граф на **`@xyflow/react`** из 9 узлов архитектуры: `android-pos` → `gateway` → `nats` → `biometric-worker` / `identity-service` → `qdrant` & `postgres` → `payment-adapter` → `audit-service`.
- Каждый узел отображает статус, число обработанных запросов, среднюю и p90-задержку, счётчики ошибок и предупреждений; клик по узлу открывает его логи.
- **Панель симуляции:** запуск сценариев `happy_payment`, `spoof_blocked`, `enrollment`, `bank_decline` и очистка симулированных записей (`Clear Simulated`), плюс пошаговая анимация прохождения выбранной трассы по рёбрам графа.

### `04 · Fleet & Terminals` — Флот Android POS-терминалов

- Таблица терминалов из `/api/v1/fleet/terminals` с фильтрами по статусу (`active`, `blocked`, `revoked`, `observed`) и поиском.
- Если mTLS-учётка `/admin/v1` не настроена локально, консоль честно сообщает об этом и отображает терминалы, обнаруженные в живых логах (`source: logs_inferred`).
- Правая панель инспектора: копируемый отпечаток mTLS-сертификата, флаг `canEnroll`, счётчики запросов/ошибок и средней задержки, блок аппаратной телеметрии POS (заряд, температура, свободная RAM, версия APK, камера — готов к приёму heartbeat).
- **Безопасные быстрые действия:** просмотр логов терминала и переходы `Block` / `Unblock` / `Revoke`, которые открывают рабочее пространство **Domain CLI** с предзаполненной командой `facepay-admin` — все мутации проходят строго через `safety.rs` и аудит.

### `05 · Domain CLI` — Защищённая доменная консоль поверх `facepay-admin`

- Подключается по WebSocket `/ws/v1/cli` с индикатором состояния и автопереподключением (`1 → 2 → 5 → 15 с`, без автоповтора оборвавшихся мутаций).
- **Левая сворачиваемая панель схемы (`cli/schema`):** автогенерируемое дерево команд `clap` с бейджами риска (`READ` / `MUT` / `CONFIRM`) и пометкой эндпоинтов, ещё не реализованных на gateway.
- **Центральная область вывода:** блочная группировка команд (`execId`, код выхода, длительность в мс, кнопка `Copy`) и встроенная интерактивная **карточка подтверждения `safety.rs`** с 30-секундным таймером и проверкой 8-символьного ID цели.
- **Нижняя управляемая строка ввода:** автодополнение по `Tab` из `/api/v1/cli/schema`, тумблер `--dry-run`, история `↑`/`↓` (до 200 записей с очисткой секретов), `Ctrl+L` и `Ctrl+C`.
- **Нижняя сворачиваемая панель `Logs Tail`:** параллельный живой поток логов с паузой и очисткой прямо под консолью.

---

## 4. Горячие клавиши и персонализация

| Клавиша                  | Действие                                                                              |
| ------------------------ | ------------------------------------------------------------------------------------- |
| `Ctrl+K` / `⌘K`          | Открыть Command Palette (переход к экранам, темам, языкам, симуляциям и командам CLI) |
| `←` / `→`                | Шаг влево / вправо по круговому пространству (вне полей ввода)                        |
| `1` – `5`                | Мгновенный переход к рабочему пространству `01`–`05` по кратчайшему пути кольца       |
| `M`                      | Открыть / закрыть карту всех 5 рабочих пространств                                    |
| `Esc`                    | Закрыть активное модальное окно / инспектор / карту / отменить подтверждение CLI      |
| `Tab` (в Domain CLI)     | Автодополнение команд и флагов по `/api/v1/cli/schema`                                |
| `↑` / `↓` (в Domain CLI) | Навигация по истории команд (с фильтрацией секретов)                                  |
| `Ctrl+L` (в Domain CLI)  | Очистить экран вывода консоли                                                         |
| `Ctrl+C` (в Domain CLI)  | Отменить активный запрос подтверждения `safety.rs`                                    |
| Двойной клик по шторке   | Сбросить пропорции `SplitPaneCurtain` на `50 / 50`                                    |

### Настройки (правая панель `Settings` в верхней панели)

- **6 тем оформления:** 4 тёмные (`Carbon Emerald`, `Cobalt Core`, `Tokyo Night`, `Amber Foundry`) и 2 светлые (`Daylight Engineering`, `Slate Frost`) + 3 акцентных бренда (`Emerald`, `Cobalt`, `Amber`).
- **3 языка интерфейса:** English (`en`), Русский (`ru`), Español Uruguay (`es-UY`, аутентичный voseo).
- **Шрифты и типографика:** выбор моноширинного шрифта, размер `11.5–17.5 px`, переключение блочного режима вывода CLI. Все шрифты (`Inter`, `JetBrains Mono`) вшиты через Fontsource для 100% офлайн-работы.
- **Управление логированием:** глобальный тумблер захвата (`POST /api/v1/toggle`), переключение уровня логов `off` / `important` / `all` для контуров `Local + Docker`, `Local`, `Docker`, список зарегистрированных парсеров и живой JSON ответа `GET /api/v1/capabilities`.

---

## 5. Справочник HTTP / SSE / WebSocket API (`services/log-terminal`)

| Метод и маршрут                         | Назначение                                                                                                                     |
| --------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------ |
| `GET /` и `GET /assets/{*path}`         | Встроенный production-бандл `web/console/` (HTML, JS, CSS, WOFF2, SVG)                                                         |
| `GET /health/live`, `GET /health/ready` | Проверка готовности самой консоли                                                                                              |
| `GET /api/v1/status`                    | Сводка состояния: `enabled`, уровни логов, счётчики категорий/сервисов, активные трассы, парсеры                               |
| `POST /api/v1/toggle`                   | Включить / поставить на паузу сбор логов (`{ "enabled": true \| false }`)                                                      |
| `GET /api/v1/logs`                      | Запрос логов с фильтрами `category`, `service`, `level`, `min_level=true`, `request_id`, `search`, `file`, `limit`, `after_id` |
| `GET /api/v1/stream`                    | SSE-поток событий `entries`, `simulation`, `cleared` (keep-alive 10 с)                                                         |
| `GET /api/v1/traces`                    | Список коррелированных трасс и граф топологии `TopologyGraph`                                                                  |
| `GET /api/v1/traces/{request_id}`       | Детали конкретной трассы и все её записи логов                                                                                 |
| `GET /api/v1/files`                     | Реестр обнаруженных файлов логов и отчётов в `out/`                                                                            |
| `GET /api/v1/export`                    | Выгрузка логов с фильтрами в форматах `jsonl`, `json`, `csv`, `log`                                                            |
| `GET` / `POST /api/v1/log-level`        | Чтение и смена уровня логов (`off` \| `important` \| `all`) в области `local` \| `docker` \| `both`                            |
| `POST /api/v1/simulate`                 | Генерация демо-трассы (`happy_payment`, `spoof_blocked`, `enrollment`, `bank_decline`, `clear`)                                |
| `POST /api/v1/simulate/clear`           | Очистка симулированных записей (с проверкой loopback `Origin`)                                                                 |
| `GET /api/v1/capabilities`              | Режим окружения, ОС хоста, доступные модули, статус mTLS Admin API и URL Grafana                                               |
| `GET /api/v1/cli/schema`                | Автогенерируемое дерево команд и флагов `facepay-admin` из `clap`                                                              |
| `GET /ws/v1/cli`                        | WebSocket-канал Domain CLI (`exec`, `confirm`, `cancel` ↔ `started`, `chunk`, `prompt`, `exit`)                                |
| `GET /api/v1/health/services`           | Параллельный опрос `/health/{live,ready}` и `/metrics` всех сервисов + сводные KPI                                             |
| `GET /api/v1/metrics/alerts`            | Прокси активных алертов Prometheus (`alerts.yml`)                                                                              |
| `GET /api/v1/fleet/terminals`           | Реестр POS-терминалов из `/admin/v1` (mTLS), обогащённый активностью и задержками из `LogStore`                                |

---

## 6. Команды Domain CLI (`facepay-admin`)

В веб-консоли доступны все команды `facepay-admin` с соблюдением политики безопасности `ExecutionPolicy::WebConsole` (запрещены флаги подмены URL/TLS-ключей, произвольной записи в ФС `--out`/`--output`, произвольного SSRF `--target`, произвольного `--local-dir` и обхода подтверждения `--yes`):

| Группа                         | Примеры команд                                                                                                                                                                                    | Доступность                                                                                    |
| ------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------- |
| **Здоровье и справка**         | `health`, `docs`, `--help`, `terminals --help`                                                                                                                                                    | Работают всегда (включая локальный режим без mTLS)                                             |
| **Предпросмотр (`--dry-run`)** | `terminals block <UUID> --reason "check" --dry-run`                                                                                                                                               | Работают всегда, не отправляют HTTP-запросов                                                   |
| **Локальный уровень логов**    | `log-level get --local-dir out/logs`, `log-level set all --local-dir out/logs --reason "debug"`                                                                                                   | Разрешены только в пределах `out/logs`                                                         |
| **Терминалы (`/admin/v1`)**    | `terminals list`, `terminals show <UUID>`, `terminals register ...`, `terminals block <UUID> --reason "..."`, `terminals unblock <UUID> --reason "..."`, `terminals revoke <UUID> --reason "..."` | При настроенном mTLS (`FACEPAY_ADMIN__*`); `revoke` требует ввод 8-символьного ID              |
| **Пользователи (`/admin/v1`)** | `users find <UUID>`, `users erase <UUID> --reason "..."`                                                                                                                                          | При настроенном mTLS; `erase` требует ввод 8-символьного ID                                    |
| **Платежи (`/admin/v1`)**      | `payments status <UUID> --terminal <TID>`, `payments void <UUID> --terminal <TID> --reason "..."`                                                                                                 | При настроенном mTLS; `void` требует ввод 8-символьного ID                                     |
| **Планируемые на gateway**     | `payments stuck`, `audit verify`, `audit export`, `thresholds`, удалённый `log-level`                                                                                                             | Помечены в схеме как `gatewayImplemented: false` до реализации эндпоинтов в `services/gateway` |
