# Аудит 05 — инфраструктура, развёртывание, CI/CD, цепочка поставки, xtask

## 1. Шапка

- **Область:** Docker Compose (базовый, `secure`, `secure.bank`), `deploy/**` (Dockerfile, NATS, PostgreSQL, бэкапы, наблюдаемость), `.github/**`, `.githooks/**`, `xtask/**`, корневые конфиги (`Cargo.toml`, `deny.toml`, `clippy.toml`, `rustfmt.toml`, `rust-toolchain.toml`, `.cargo/config.toml`, `.config/nextest.toml`, `dprint.json`, `.gitignore`, `.gitattributes`, `.editorconfig`, `SECURITY.md`, `.dockerignore`), миграция `20261109100000_service_roles`, `deploy/postgres/init/10-facepay-roles.sh`, `crates/facepay-platform/src/{config,secret,tls,telemetry}.rs`, `models-storage/fetch_models.py` и `models.json`.
- **Дата аудита:** 2026-11-15 (время выполнения около 16:00–17:00 −03:00).
- **Состояние репозитория.** Локальный `main` = `16597a8` (2026-11-15T16:05:28-03:00, «docs(audit): add schema image and general output documentation»), на 1 коммит впереди `origin/main` = `df24f37` (2026-11-10T16:04:38-03:00). Новый коммит появился во время аудита. Он добавляет только `audit/**` и в проверяемую область не входит.
- **Что прочитано:**
  - `audit/input/FACEPAY_POS_PROJECT.md`, разделы 1, 2.6, 4.4–4.5, 5.3–5.4, 9.2–9.5, 10, 12, 14, 15, 17, 20.7;
  - схема `audit/input/схема.jpg` (файла `Gemini_Generated_Image_*.jpg` нет, схема лежит под этим именем);
  - `docs/architecture/secure-deployment.md`, `pki.md`, `backup-restore.md`, `observability.md`;
  - `README.md`, `demo/README.md`;
  - `.ai/project/11-commands.md`, `.ai/project/16-command-reference.md`;
  - фрагменты `threat-model.md` (J4, J5, A1, A8);
  - фрагменты `crates/facepay-store/src/qdrant.rs` и `contracts/openapi/admin-v1.yaml`.
- **Метод:** только чтение (Read/Grep/Glob, `git log/show/branch/worktree/for-each-ref`, `ls`, `wc`). Docker, compose, cargo, сборки и gate не запускались.
- **Ограничения:**
  - Файл `.env.example` прочитать нельзя: его закрывает deny-правило среды. Выводы о его содержимом сделаны косвенно, по `docker-compose.yml`, `xtask/src/database.rs` (там `DEVELOPMENT_URL` с паролем `change-me-local-only`) и CI (`--env-file .env.example`). Помечены как подозрение.
  - Ни одно утверждение о поведении в рантайме не проверялось запуском. Метки: «**проверено чтением**» и «**подозрение, требует проверки запуском**».
  - Существование версий образов и инструментов не проверялось: оценивалась только внутренняя согласованность.

## 2. Краткий итог

Защищённый профиль (`docker-compose.secure.yml`) спроектирован грамотно:

- TLS 1.3 на всех внутренних связях;
- отдельный пользователь NATS со списком subjects и отдельная роль PostgreSQL у каждого сервиса;
- секреты передаются файлами, а не переменными;
- бэкапы шифруются age, а восстановление проверяемое.

**Слабое место — путь от репозитория до чистого Linux-хоста заказчика.** Его никто не проходил целиком (это признано в `secure-deployment.md:487-489`). Проход упирается в пять вещей:

1. на хосте нужен Rust: `db-migrate`, `audit-verify` и симулятор процессинга без cargo не запустить;
2. права на ключи: `pki` пишет `0600`, а сервисы работают под uid 65532 — на Linux они, скорее всего, не прочитают свои ключи; на Windows и Docker Desktop это не проявляется;
3. нет единого runbook и нет оверлея для админ-канала, через который регистрируется терминал;
4. базовый профиль описан в README как «Getting started» и в шапке compose — как «demo stand», хотя публикует анонимный NATS, PostgreSQL и Qdrant на всех интерфейсах;
5. логи пишутся дважды без ограничения объёма, с уровнем `debug` по умолчанию — это прямо противоречит просьбе заказчика.

В CI/CD:

- `release.yml` не публикует `payment-adapter` и образ бэкапов;
- образы закреплены по тегу, а не по дайджесту;
- SBOM и сканирования образов нет;
- тесты алертов (`promtool`) нигде не запускаются.

Ни одной находки уровня Critical в текущем состоянии нет. OPS-01 становится критической, если базовый профиль окажется на хосте заказчика: тогда кропы лиц читает любой узел офисной сети.

### Сводная таблица

| ID     | Важность | Заголовок                                                                                                 | Демо                  | Можно сейчас |
| ------ | -------- | --------------------------------------------------------------------------------------------------------- | --------------------- | ------------ |
| OPS-01 | High     | Небезопасный базовый профиль подаётся как «getting started» и «demo stand»                                | обязательно до демо   | да           |
| OPS-02 | High     | Ключи `0600` от `pki` нечитаемы для сервисов (uid 65532) на Linux-хосте                                   | обязательно до демо   | да           |
| OPS-03 | High     | Для работы на хосте нужен Rust: миграции, `audit-chain`, симулятор; нет пути через реестр или офлайн      | обязательно до демо   | да           |
| OPS-04 | High     | Нет сквозного runbook; админ-канал не включён ни одним оверлеем; много ручных шагов                       | обязательно до демо   | да           |
| OPS-05 | Medium   | Логи: два приёмника, Docker json-file без ротации, `facepay=debug` по умолчанию, идентификаторы людей     | обязательно до демо   | да           |
| OPS-06 | Medium   | Prometheus и Grafana на всех интерфейсах в secure-профиле; пароль Grafana в env; AGPL                     | обязательно до демо   | да           |
| OPS-07 | Medium   | Наблюдаемость: скрейп Qdrant сломан в secure, нет инфраструктурных метрик, Alertmanager и `promtool`      | желательно до демо    | да           |
| OPS-08 | Medium   | Нет усиления контейнеров: `read_only`, `cap_drop`, лимиты, healthcheck сервисов, сегментация сети         | желательно до демо    | да           |
| OPS-09 | Medium   | Образы по тегу (distroless — плавающий тег), нет SBOM, сканирования и подписи; Dependabot не видит ARG    | после демо, до пилота | да           |
| OPS-10 | Medium   | Сбой бэкапа оставляет открытый снапшот векторов на диске Qdrant                                           | желательно до демо    | да           |
| OPS-11 | Medium   | Восстановление перезаписывает живые коллекции Qdrant до «промоута» PostgreSQL                             | после демо, до пилота | да           |
| OPS-12 | Medium   | `release.yml`: 4 образа из 5, нет образа бэкапа, нет gate перед релизом, debug-APK                        | желательно до демо    | да           |
| OPS-13 | Medium   | Процессинг на стенде не развёртывается: NATS только на loopback, нет моста ISO 8583, симулятор вне образа | обязательно до демо   | нет (Q-44)   |
| OPS-14 | Medium   | Путь регистрации в демо: страница банка требует `demo`-сборку, а Dockerfile её не собирает                | обязательно до демо   | нет (Q-14)   |
| OPS-15 | Medium   | `pki server --force` меняет ключ, а значит и пин; IP SAN не протестирован                                 | желательно до демо    | да           |
| OPS-16 | Medium   | Закрытые ключи трёх CA лежат рядом с ключами сервисов и попадают на стенд                                 | желательно до демо    | да           |
| OPS-17 | Medium   | Время: окно anti-replay 60 с, но про NTP на хосте и терминале ничего нет                                  | обязательно до демо   | да           |
| OPS-18 | Medium   | Хранение в покое: векторы, БД и NATS лежат открытыми, нет ответа на «безопасное хранение»                 | обязательно до демо   | частично     |
| OPS-19 | Low      | Стоимость CI на бесплатных раннерах: 5 полных Rust-сборок и CodeQL на каждый PR                           | можно не делать       | да           |
| OPS-20 | Low      | dprint через `curl \| sh`, плагины dprint без контрольных сумм, first-party actions по тегу               | после демо, до пилота | да           |
| OPS-21 | Low      | Нет gitleaks, нет проверки зависимостей Gradle, нет напоминания по RUSTSEC-исключению                     | после демо, до пилота | да           |
| OPS-22 | Low      | Gate на Windows: ktlint падает с JVM-ошибкой loopback, а среда не исправляется и не распознаётся          | желательно до демо    | да           |
| OPS-23 | Low      | JetStream без лимитов хранилища и памяти; `max_payload` 8 МБ                                              | после демо, до пилота | да           |
| OPS-24 | Low      | `pg_hba`: `all` базы для сервисных ролей, `local trust`                                                   | после демо, до пилота | да           |
| OPS-25 | Low      | Пробелы в `.gitignore` и `.dockerignore` (`*.env`, `*.age`, `*.dump`, ключи); права на `.env`             | желательно до демо    | да           |
| OPS-26 | Low      | Точные версии apk (`curl=8.23.0-r0`) сломают сборку образа бэкапа после обновления Alpine                 | желательно до демо    | да           |
| OPS-27 | Low      | xtask: обход пути в `android-logs`, бесконечные транскрипты, `doctor` не различает роли машины            | можно не делать       | да           |
| OPS-28 | Low      | Гигиена: 5 висящих веток Dependabot, мёртвый locked worktree, коммит `audit/` прямо в `main`              | желательно до демо    | да           |
| OPS-29 | Low      | Расхождения документации: порты, «четыре сервиса», шаги PKI в README, `0600` против `0644`                | желательно до демо    | да           |
| OPS-30 | Info     | Усиление хоста и ClamAV: исключения, firewall с цепочкой `DOCKER-USER`                                    | обязательно до демо   | да           |

Итого: Critical 0, High 4, Medium 14, Low 11, Info 1.

## 3. Находки

### OPS-01. Небезопасный базовый профиль подаётся как «getting started» и «demo stand»

1. **ID:** OPS-01.
2. **Важность:** High. Становится Critical, если профиль запущен на хосте заказчика.
3. **Категория:** security, deployability.
4. **Где:**
   - `docker-compose.yml:1` («Local development and demo stand»);
   - `docker-compose.yml:47-49` (NATS `4222`, `8222` на `0.0.0.0`);
   - `docker-compose.yml:61-63` (Qdrant `6333`, `6334`);
   - `docker-compose.yml:73-74` (PostgreSQL `5432`);
   - `docker-compose.yml:102-193` (порты health 8080–8084);
   - `deploy/nats/nats.conf:1-10` (нет `authorization` и `tls`, `http_port: 8222`);
   - `README.md:56` (`docker compose --env-file .env.example --profile app up -d --build`).
5. **Доказательства:** проверено чтением. Шапка файла честно предупреждает «DEVELOPMENT ONLY» (`docker-compose.yml:8-12`), но строка 1 и README направляют именно в этот профиль. `docker compose up` без `-f` всегда берёт базовый профиль. Пароль по умолчанию из `.env.example` — подозрение: `.env.example` не прочитан, но `xtask/src/database.rs:6` ссылается на `change-me-local-only`.
6. **Проблема.** Если хост заказчика поднять по README, то любой узел офисной сети:
   - подписывается анонимно на `facepay.biometrics.v1.extract` и получает кропы лиц;
   - видит в `:8222/connz` и `/subsz` всех клиентов и все subjects;
   - читает или выгружает векторы через REST Qdrant без ключа;
   - заходит в PostgreSQL с примерным паролем.

   Порты, которые публикует Docker, обходят правила UFW и firewalld в цепочке INPUT. Это известное поведение Docker, на хосте нужно проверить. Значит, «включу firewall на хосте» от этого не защищает.
7. **Как исправить:**
   - В базовом файле публиковать все порты только на `127.0.0.1` (`"127.0.0.1:4222:4222"` и так далее). Удобство на ноутбуке разработчика не теряется.
   - Строку 1 заменить на «Local development stand. NEVER on a shared network or a customer host».
   - В README убрать `--env-file .env.example` из «Getting started». Для стенда указать путь secure-профиля.
   - На хосте заказчика положить в `.env` строку `COMPOSE_FILE=docker-compose.yml:docker-compose.secure.yml`: Compose читает её из `.env`, и тогда обычный `docker compose up` уже защищённый.
   - Дополнительно добавить в xtask или `bootstrap.sh` (OPS-04) проверку: отказ стартовать, если в `.env` остались значения `change-me` или `replace-with`.
8. **Почему важно.** Демо должно показать «безопасное хранение и передачу». Достаточно одной ошибки оператора, чтобы получить утечку биометрии по LAN — у заказчика, который живёт по PCI DSS.
9. **Если не исправить.** Реальный риск утечки кропов и векторов в офисе заказчика, и провал главного тезиса демо.
10. **Демо:** обязательно до демо.
11. **Можно сейчас:** да.

### OPS-02. Ключи `0600` от `pki` нечитаемы для сервисов (uid 65532) на Linux

1. **ID:** OPS-02.
2. **Важность:** High.
3. **Категория:** deployability.
4. **Где:**
   - `xtask/src/pki.rs:325-340` (`create_private`, режим `0o600`);
   - `xtask/src/pki.rs:865-867` (ключ сервиса пишется через `write_secret`);
   - `deploy/docker/rust-service.Dockerfile:49` (`USER nonroot`, uid 65532);
   - `docker-compose.secure.yml:167-262` (bind-монтирование `server-*.key`);
   - `docs/architecture/secure-deployment.md:97-101` (ключи «must be world-readable (0644) or owned by that uid»);
   - `docs/architecture/pki.md:7-9` (ключи пишутся «owner-only»).
5. **Доказательства:** код и требование проверены чтением. Сам отказ при старте — подозрение, требует проверки запуском. `TlsClientConfig::validate` (`tls.rs:105`) вернёт `Unreadable`, и сервис упадёт, следуя принципу fail closed. Шаги Bring-up (`secure-deployment.md:22-55`) не содержат `chown` или `chmod`. На Windows и Docker Desktop bind-монтирование выглядит доступным для всех, поэтому у владельца проблема не проявляется. NATS, Qdrant и PostgreSQL здесь, вероятно, не затронуты: их образы стартуют от root, а PostgreSQL копирует ключ через `install`.
6. **Проблема.** На чистом Linux-хосте пять Rust-сервисов будут перезапускаться по кругу (`restart: unless-stopped`). Документы друг другу противоречат: pki.md говорит `0600`, secure-deployment.md — `0644`. Совет `0644` вреден: ключ становится читаемым для любого пользователя хоста.
7. **Как исправить:**
   - Быстро — шаг runbook: `sudo chown 65532:65532 out/pki/server-{gateway,identity-service,biometric-worker,audit-service,payment-adapter,bank}.key && sudo chmod 0400 …`. Ключи NATS, Qdrant и PostgreSQL оставить root:root `0600`.
   - Правильно — `cargo xtask pki server <name> --owner-uid 65532`, только для Unix: `std::os::unix::fs::chown`, без root не выйдет; или отдельная подкоманда `pki export-host <dir>` (см. OPS-16), которая раскладывает файлы с нужными владельцами.
   - Альтернатива — init-шаг как у PostgreSQL: копировать ключ в tmpfs с нужным владельцем. В distroless оболочки нет, поэтому это отдельный одноразовый контейнер, что сложнее.
   - Заменить в secure-deployment.md совет `0644` на `chown 65532`.
8. **Почему важно.** Стенд не поднимется в первый же день у заказчика, а причина неочевидна.
9. **Если не исправить.** Часы отладки на хосте заказчика и соблазн «chmod 644 всё».
10. **Демо:** обязательно до демо.
11. **Можно сейчас:** да.

### OPS-03. Для работы на хосте нужен Rust: миграции, `audit-chain`, симулятор; нет пути через реестр или офлайн

1. **ID:** OPS-03.
2. **Важность:** High.
3. **Категория:** deployability, missing feature.
4. **Где:**
   - `xtask/src/database.rs:29-45` (нужны `sqlx` CLI и cargo);
   - `xtask/src/audit_chain.rs:36-48` (`cargo run -p audit-service --bin audit-chain`);
   - `deploy/docker/rust-service.Dockerfile:29-30,40` (копируется только `target/release/${SERVICE}`, бинарь `audit-chain` в образ не попадает, хотя `services/audit-service/src/bin/audit-chain.rs` существует);
   - `docker-compose.yml:179-181` (симулятор только через `cargo run … --features simulator`);
   - `docker-compose.yml:85-90` и далее (`image: facepay/<svc>:dev` без переменной реестра);
   - `.github/workflows/release.yml:26` (см. OPS-12).
5. **Доказательства:** проверено чтением. Кроме того, `pki`, `backup` и `restore` в документации запускаются только через `cargo xtask`, хотя `backup` и `restore` — это тонкие обёртки над `docker compose run` (`xtask/src/backup.rs:108-114,408-444`).
6. **Проблема.** Чтобы пройти полный путь на хосте, нужны:
   - rustup, toolchain 1.99.1 и `sqlx-cli`;
   - доступ в интернет к crates.io, Docker Hub и apt;
   - 5 полных release-сборок с LTO прямо на хосте.

   Ставить toolchain на сервер заказчика — плохая практика, к тому же лишний софт в зоне PCI. В банковский контур без интернета так не попасть. Показ проверки цепочки аудита («безопасное хранение») без cargo невозможен.
7. **Как исправить:**
   - **Миграции.** Добавить маленький бинарь `facepay-migrate` (crate `services/migrate`) с `sqlx::migrate!("../../db/migrations")`. Он читает `DATABASE_URL` из файла-секрета и умеет `run` и `revert`. В compose — одноразовый сервис `migrate` (`profiles: ["tools"]`, `restart: "no"`, секрет `postgres_migrator_password`, `PGSSLMODE` с проверкой). Запуск: `docker compose --profile tools run --rm migrate`. Временный путь — запуск с ноутбука через `ssh -L 5432:127.0.0.1:5432`.
   - **Аудит.** В Dockerfile при `SERVICE=audit-service` дополнительно копировать `target/release/audit-chain`. Проще — всегда копировать все бинари пакета в `/usr/local/bin/`. Запуск: `docker compose run --rm --entrypoint /usr/local/bin/audit-chain audit-service verify` с ролью-владельцем.
   - **Образы.** Во всех сервисах писать `image: ${FACEPAY_IMAGE_PREFIX:-facepay}/<svc>:${FACEPAY_IMAGE_TAG:-dev}`. Тогда тот же compose работает с `ghcr.io/...:<версия>` без `--build`.
   - **Офлайн-пакет.** В `release.yml` собирать `docker save` всех образов, включая `nats`, `qdrant`, `postgres` и `backup`, в `facepay-images-<tag>.tar.zst` и публиковать рядом `SHA256SUMS`. На хосте: `docker load` и `docker compose up` без сборки.
   - В runbook описать, какие xtask-команды выполняются на ноутбуке (`pki`), а какие — на хосте через `docker compose`.
8. **Почему важно.** Это прямой ответ на вопрос «может ли один человек поднять стенд за день». Сейчас — только если на хосте есть интернет и Rust.
9. **Если не исправить.** Долгая сборка (порядок десятков минут и несколько ГБ RAM, оценка) на хосте заказчика, лишний софт в зоне PCI, нет пути в контур банка.
10. **Демо:** обязательно до демо (как минимум миграции и `audit-chain` без cargo, переменная образа).
11. **Можно сейчас:** да.

### OPS-04. Нет сквозного runbook; админ-канал не включён ни одним оверлеем; много ручных шагов

1. **ID:** OPS-04.
2. **Важность:** High.
3. **Категория:** deployability, docs drift, missing feature.
4. **Где:**
   - `docs/architecture/secure-deployment.md:20-55` (Bring-up) и `:134-137` («The compose overlays do not enable the listener; mount the certificates and set the variables in your own overlay»);
   - `README.md:64-76` (после `pki init` сразу `up`, без `pki server …`);
   - `docker-compose.yml:138,145` (SHA моделей вручную копируются в `.env`);
   - `models-storage/models.json:5,10`;
   - `deploy/secure.env.example:22` (нужен `nats server passwd`, то есть NATS CLI);
   - `docs/architecture/pki.md:103-120` (тенант создаётся непонятно кем).
5. **Доказательства:** проверено чтением. В админ-API нет создания тенанта: `contracts/openapi/admin-v1.yaml` описывает только `/admin/v1/tenants/{tenantId}/terminals…`. Тенант создаётся только SQL-ом от суперпользователя — так это сделано в e2e-тестах, в документации шага нет. Сам путь Bring-up помечен как не пройденный целиком (`secure-deployment.md:487-489`).
6. **Проблема.** От нуля до «терминал подключён» нужно примерно 30 ручных действий:
   - 9–10 команд `pki server` с правильными SAN, включая IP хоста в офисной сети для `gateway`;
   - около 12 случайных секретов и 5 bcrypt-хешей;
   - перенос SHA-256 моделей в `.env`;
   - права на ключи (OPS-02);
   - миграции (OPS-03);
   - тенант;
   - собственный оверлей для админ-канала (`ADMIN__*`, сертификат сервера, `admin-ca.crt`, список операторов);
   - регистрация терминала;
   - сборка APK с адресом и пинами;
   - импорт `.p12`;
   - smoke-тест.

   Единого документа нет, и README вводит в заблуждение.
7. **Как исправить:**
   - **`deploy/demo/bootstrap.sh`** (POSIX sh, идемпотентный, Linux):
     - генерирует недостающие секреты в `.env` (`umask 077`, `openssl rand -hex 32`, `openssl rand -base64 32`);
     - считает bcrypt через закреплённый по дайджесту образ с NATS CLI (например `natsio/nats-box`; наличие команды `nats server passwd` в нём проверить);
     - подставляет `FACEPAY_MODEL_SHA256` и `FACEPAY_DETECTOR_MODEL_SHA256` из `models-storage/models.json` через `jq`;
     - выставляет `COMPOSE_FILE` (OPS-01);
     - проверяет `out/pki` по списку файлов и их владельцев.
   - **`docker-compose.secure.admin.yml`:**
     - `FACEPAY_GATEWAY__ADMIN__BIND_ADDRESS: 0.0.0.0:8444`;
     - порт `127.0.0.1:8444:8444` (доступ через SSH-туннель);
     - монтирование `server-admin.crt|.key` и `admin-ca.crt`;
     - список операторов в `credentials.toml` через `configs`.
   - **Вариант `pki server-all --san <ip> --san <dns>`**, который выпускает весь набор с именами сервисов и `localhost`.
   - **Документ `docs/architecture/demo-runbook.md`** по черновику из раздела (c). README ссылается на него.
8. **Почему важно.** Демо ставит один человек, в офисе заказчика, с ограниченным временем.
9. **Если не исправить.** Ошибки в SAN, хешах и правах на месте, а регистрация терминала уйдёт в SQL от суперпользователя без аудита (это B4 в модели угроз).
10. **Демо:** обязательно до демо.
11. **Можно сейчас:** да. Значения SAN — после того как станет известен IP хоста (Q-32).

### OPS-05. Логи: два приёмника, json-file без ротации, `debug` по умолчанию, идентификаторы людей

1. **ID:** OPS-05.
2. **Важность:** Medium.
3. **Категория:** observability, security (PII), reliability.
4. **Где:**
   - `docker-compose.yml:32` (`FACEPAY_LOG__FILTER: ${FACEPAY_LOG__FILTER:-info,facepay=debug}`);
   - `crates/facepay-platform/src/config.rs:101-103` (то же значение по умолчанию, `retained_files: 14`);
   - `crates/facepay-platform/src/telemetry.rs:41-65` (файл: суточная ротация без ограничения размера, `FmtSpan::CLOSE`, список спанов, номер строки, имя потока; консоль в stderr с тем же фильтром);
   - `deploy/docker/rust-service.Dockerfile:44` (`CONSOLE_FORMAT=json`);
   - во всех compose-файлах нет блока `logging:` (поиск по `logging:` и `max-size` пуст).
5. **Доказательства:** проверено чтением. Каждое событие пишется дважды:
   - в `./out/logs/docker/services/<svc>/<svc>.<date>.jsonl` — 14 файлов, у каждого размер не ограничен;
   - в `/var/lib/docker/containers/*-json.log` — драйвер `json-file` по умолчанию без ротации, если её не настроили в `daemon.json` хоста.

   В логах есть идентификаторы пользователей, шаблонов и терминалов (`FACEPAY_POS_PROJECT.md` §14.3). Их хранение в Docker-логах ничем не ограничено.
6. **Проблема и оценка объёма.** Оценка, требует замера. На один платёж через все сервисы — порядка 10–30 JSON-строк по 0,7–1,5 КБ на один приёмник, то есть 10–45 КБ.
   - **Демо** (сотни запросов): десятки МБ, некритично.
   - **Пилот** (300 терминалов × 200 оплат в день): 0,6–2,7 ГБ в сутки на приёмник, вдвое больше с Docker, за 14 дней — десятки ГБ.
   - Сервис, который падает на конфигурации, перезапускается по кругу и каждый раз пишет bootstrap — ещё один источник роста.

   Это прямо противоречит просьбе «не копить лишних логов».
7. **Как исправить** (журнал аудита живёт в PostgreSQL и потоке `AUDIT`, сокращение логов его не затрагивает):
   - в `x-facepay-service` добавить `logging: {driver: local, options: {max-size: "10m", max-file: "3"}}` и такой же якорь `x-logging` для nats, qdrant, postgres, prometheus, grafana и backup;
   - по умолчанию ставить `FACEPAY_LOG__FILTER=info` (debug — только явно на ноутбуке);
   - в secure-профиле добавить `FACEPAY_LOG__RETAINED_FILES=7`; переменная существует через figment как `log.retained_files` — проверить запуском;
   - в коде: отдельный фильтр для консоли (например `log.console_filter`, по умолчанию `warn`), чтобы stderr контейнера не дублировал файл; и ограничение размера файла (у `tracing-appender` есть только ротация по времени — проверить, иначе внешний `logrotate` с `copytruncate`);
   - записать в runbook: срок хранения логов N дней, логи хранятся отдельно от журнала аудита.
8. **Почему важно.** Это требование заказчика, плюс риск забить диск единственного узла с PostgreSQL и Qdrant на нём.
9. **Если не исправить.** Переполнение диска на пилоте и хранение идентификаторов дольше заявленного.
10. **Демо:** обязательно до демо (это одна правка compose; показать заказчику ограниченную ротацию).
11. **Можно сейчас:** да.

### OPS-06. Prometheus и Grafana на всех интерфейсах в secure-профиле; пароль Grafana в env; AGPL

1. **ID:** OPS-06.
2. **Важность:** Medium.
3. **Категория:** security.
4. **Где:**
   - `docker-compose.yml:245-246,259-260` (`"9090:9090"`, `"3000:3000"`);
   - `docker-compose.secure.yml` эти порты не переопределяет;
   - `docker-compose.yml:256-257` (`GF_SECURITY_ADMIN_USER` по умолчанию `admin`, пароль из env);
   - `secure-deployment.md:481-482` признаёт это.
5. **Доказательства:** проверено чтением. Prometheus без аутентификации отдаёт по сети все метрики и цели. Пароль Grafana виден в `docker inspect`, в отличие от остальных секретов secure-профиля.
6. **Проблема.**
   - Операционные данные (частота отказов liveness, нагрузка) открыты всей офисной сети.
   - Вход в Grafana по паролю, известному всем, кто видит `.env`.
   - Grafana под AGPL-3.0 при поставке в составе продукта (`FACEPAY_POS_PROJECT.md` §5.3).
7. **Как исправить:**
   - в `docker-compose.secure.yml` добавить `prometheus: ports: !override ["127.0.0.1:9090:9090"]` и `grafana: ports: !override ["127.0.0.1:3000:3000"]`; показывать через `ssh -L 3000:127.0.0.1:3000` или прямо на экране хоста;
   - `GF_SECURITY_ADMIN_PASSWORD__FILE: /run/secrets/grafana_admin_password` (Grafana поддерживает суффикс `__FILE`) плюс compose-секрет;
   - `GF_SECURITY_ADMIN_USER` задать явно, не `admin`;
   - `GF_ANALYTICS_REPORTING_ENABLED=false`, `GF_ANALYTICS_CHECK_FOR_UPDATES=false` — нет исходящих соединений;
   - для поставки в банк держать запасной вариант без AGPL (UI Prometheus или Perses, см. §5.3).
8. **Почему важно.** Хорошо смотрится на демо как «нам нечего скрывать», но только на loopback.
9. **Если не исправить.** Открытая панель в сети заказчика — замечание на любом PCI-подобном осмотре.
10. **Демо:** обязательно до демо.
11. **Можно сейчас:** да. AGPL — вопрос юриста, после демо.

### OPS-07. Наблюдаемость: скрейп Qdrant сломан в secure, нет инфраструктурных метрик, Alertmanager и `promtool`

1. **ID:** OPS-07.
2. **Важность:** Medium.
3. **Категория:** observability.
4. **Где:**
   - `deploy/observability/prometheus.yml:17-20` (`qdrant:6333` без `scheme: https` и ключа);
   - `docker-compose.secure.yml:62-65` (TLS Qdrant включён);
   - `deploy/observability/alerts.yml:8` (`up{job=~"facepay-.*"}`);
   - `deploy/observability/alerts_test.yml` (поиск `promtool` по репозиторию находит только `observability.md`: ни CI, ни gate его не запускают).
5. **Доказательства:**
   - Расхождение схемы http и https проверено чтением. Что скрейп падает (`up{job="qdrant"}=0`) — подозрение, требует проверки запуском. Алерт этого не заметит: регулярное выражение не включает `qdrant`.
   - Целей для NATS, PostgreSQL и хоста нет: ни экспортеров, ни мониторинга диска.
   - Alertmanager нет, правила срабатывают «в никуда». Это признано в §14.2.
6. **Проблема.** На единственном узле главные риски — это диск (логи, JetStream, Qdrant) и падение NATS или PostgreSQL. Ни то, ни другое не видно.
7. **Как исправить:**
   - **Qdrant:** `scheme: https`, `tls_config: {ca_file: /etc/prometheus/ca.crt}`, `authorization: {type: Bearer, credentials_file: /etc/prometheus/qdrant_api_key}`. Что Qdrant принимает `Authorization: Bearer`, проверить запуском. Либо для демо убрать задание `qdrant`.
   - **Алерт** `FacepayDependencyDown` на `up{job=~"qdrant|nats|postgres"} == 0`.
   - **Экспортеры** (по одному, с закреплённой версией): `prometheus-nats-exporter` (видит `127.0.0.1:8222` только изнутри контейнера NATS — нужен sidecar в его сетевом пространстве: `network_mode: service:nats`), `postgres_exporter` под ролью `pg_monitor`, `node_exporter` для диска. Для демо достаточно `node_exporter` и алерта «диск заполнен на 80 %».
   - **CI:** в job `compose` добавить шаг `docker run --rm -v "$PWD/deploy/observability:/etc/prometheus:ro" --entrypoint promtool prom/prometheus:v3.16.0 test rules /etc/prometheus/alerts_test.yml`, а также `check config`.
   - **Alertmanager** — после ответа на Q-39.
8. **Почему важно.** На демо дашборды без данных Qdrant и без «здоровья» инфраструктуры выглядят слабо.
9. **Если не исправить.** Тихая деградация на пилоте; правила алертов, которые никто не проверял, со временем ломаются.
10. **Демо:** желательно до демо.
11. **Можно сейчас:** да. Маршрутизация алертов заблокирована Q-39.

### OPS-08. Нет усиления контейнеров, лимитов, healthcheck сервисов и сегментации сети

1. **ID:** OPS-08.
2. **Важность:** Medium.
3. **Категория:** security, reliability.
4. **Где:** все три compose-файла. Поиск по `read_only|cap_drop|security_opt|no-new-privileges|mem_limit|resources:|pids|logging:|networks:` ничего не находит. `healthcheck` есть только у nats и postgres (`docker-compose.yml:53,77`, `docker-compose.secure.yml:50`).
5. **Доказательства:** проверено чтением. Сделано хорошо: non-root (distroless `nonroot`, backup `65532`), модели монтируются `:ro`, нет секретов в образах. Чего не хватает:
   - read-only rootfs;
   - `cap_drop: [ALL]`;
   - `security_opt: [no-new-privileges:true]`;
   - лимиты памяти, CPU и pids (worker на тяжёлом фото может съесть RAM всего узла);
   - healthcheck Rust-сервисов: в distroless нет `wget` и `curl`;
   - у Qdrant `depends_on: service_started`;
   - все контейнеры, включая Grafana и backup, в одной плоской сети.
6. **Проблема.** Нет эшелонирования: при компрометации одного контейнера доступно всё остальное; OOM одного сервиса роняет весь узел.
7. **Как исправить:**
   - якорь `x-hardening: &hardening {read_only: true, cap_drop: [ALL], security_opt: ["no-new-privileges:true"], pids_limit: 256, tmpfs: ["/tmp:size=16m,mode=1777"]}` для 5 Rust-сервисов (лог-каталог уже bind-монтируется) и для backup (у него `/work` и так tmpfs);
   - `mem_limit` (например worker 1g, остальные 256m — подобрать замером) и `cpus`;
   - для nats, postgres и qdrant — только `no-new-privileges` и лимиты: их entrypoint требует записи;
   - healthcheck: добавить в `facepay-platform` подкоманду `service --healthcheck` (HTTP GET `127.0.0.1:8080/health/ready`, выход 0 или 1), в compose `test: ["CMD","/usr/local/bin/service","--healthcheck"]`; Qdrant — `wget` на `/readyz`, если в образе он есть, иначе оставить как есть;
   - сети: `bus` (nats и сервисы), `data` (`internal: true`: postgres, qdrant, identity, audit, payment, gateway, backup), `edge` (gateway), `ops` (prometheus и сервисы, grafana и prometheus).
8. **Почему важно.** Банк с PCI DSS посмотрит compose; это дешёвые и видимые меры.
9. **Если не исправить.** Замечания на ревью у заказчика и один OOM, который роняет стенд во время демо.
10. **Демо:** желательно до демо.
11. **Можно сейчас:** да.

### OPS-09. Образы по тегу, нет SBOM, сканирования и подписи; Dependabot не видит ARG

1. **ID:** OPS-09.
2. **Важность:** Medium.
3. **Категория:** supply chain.
4. **Где:**
   - `deploy/docker/rust-service.Dockerfile:7,9` (`FROM rust:${RUST_VERSION}-slim-trixie`) и `:32` (`gcr.io/distroless/cc-debian13:nonroot` — плавающий тег без версии);
   - `:18-20` (`apt-get install protobuf-compiler` без версии);
   - `deploy/docker/backup.Dockerfile:9,11,17` (`FROM ${POSTGRES_IMAGE}`);
   - `docker-compose.yml:45,60,68,243,253` (все по тегу);
   - `.github/dependabot.yml:25-33`.
5. **Доказательства:** закрепление по тегу проверено чтением. Это признано в threat-model J4 и в §10.4. Что Dependabot не обновляет `FROM` с ARG — подозрение, требует проверки: сравнить с PR Dependabot по docker. Висящая ветка `dependabot/docker_compose/grafana/grafana-13.3.0` показывает, что compose он видит. Синхронность `RUST_VERSION=1.99.1` и `rust-toolchain.toml` держится только руками. `cargo-auditable`, SBOM, Trivy или Grype и cosign отсутствуют; есть только `attest-build-provenance` в release.
6. **Проблема.** Подмена или тихое изменение базового образа (`nonroot` меняется при каждом обновлении distroless); у заказчика нечем подтвердить состав образов.
7. **Как исправить:**
   - закрепить все `FROM` и `image:` по дайджесту в форме `name:tag@sha256:…` — Dependabot умеет обновлять дайджесты;
   - в Dockerfile убрать ARG из `FROM` (литеральный `rust:1.99.1-slim-trixie@sha256:…`) и добавить в CI проверку совпадения с `rust-toolchain.toml`: одна строка `grep` в job `compose` или тест в xtask;
   - `cargo install cargo-auditable` в builder и `cargo auditable build`, чтобы сканеры видели зависимости бинаря;
   - в CI job `images` добавить Trivy (бинарь с закреплённой версией и проверкой контрольной суммы или action по SHA) с `--severity CRITICAL,HIGH --exit-code 1 --ignore-unfixed`;
   - Syft создаёт SBOM в CycloneDX как артефакт релиза; `cosign sign` keyless (`id-token: write` уже выдан).
8. **Почему важно.** Будущий аудит заказчика и банков обязательно спросит SBOM и сканы.
9. **Если не исправить.** Невоспроизводимые сборки; на аудите нет ответа о составе.
10. **Демо:** после демо, до пилота. Дайджесты можно сделать сразу.
11. **Можно сейчас:** да.

### OPS-10. Сбой бэкапа оставляет открытый снапшот векторов на диске Qdrant

1. **ID:** OPS-10.
2. **Важность:** Medium.
3. **Категория:** security (биометрия в покое).
4. **Где:** `deploy/backup/facepay-backup:55-73` (`POST …/snapshots` → `GET … | encrypt` → `DELETE`); `deploy/backup/facepay-backup-lib.sh:55` (ловушка `trap` удаляет только `${WORK}`).
5. **Доказательства:** путь отказа проверен чтением. Скрипт работает с `set -eu` и `pipefail`, поэтому если `age`, `curl` или `jq` упадут между созданием и удалением, снапшот останется в Qdrant. Где именно Qdrant хранит снапшоты (по умолчанию `./snapshots` внутри контейнера, вне тома `qdrant-data`) — подозрение, требует проверки запуском.
6. **Проблема.**
   - Скрипт гарантирует, что открытые данные бэкапа лежат только в tmpfs (`facepay-backup:204-205`), но для снапшота Qdrant эта гарантия не действует.
   - Сам снапшот — это открытая копия всех векторов коллекции.
   - Ежедневный цикл (`facepay-backup-loop`) при повторяющемся сбое (например, пустой `FACEPAY_BACKUP_AGE_RECIPIENTS`) не дойдёт до этой точки. А сбой `age` при записи на переполненный диск — дойдёт.
7. **Как исправить:**
   - запоминать `SNAPSHOT_TO_DELETE` и в `trap … EXIT` вызывать `qdrant DELETE …?wait=true || true`;
   - в начале каждого запуска перечислять `GET /collections/<c>/snapshots` и удалять всё, что осталось;
   - в secure-профиле задать `QDRANT__STORAGE__SNAPSHOTS_PATH` на отдельный том или tmpfs (размер коллекции учесть);
   - добавить `shellcheck` скриптов в CI: сейчас только `sh -n` в `backup.Dockerfile:15`.
8. **Почему важно.** Нарушается собственный инвариант «векторы только в Qdrant, бэкапы только зашифрованные».
9. **Если не исправить.** Незашифрованный дамп всех лиц на диске — молча, до следующего успешного запуска.
10. **Демо:** желательно до демо, если бэкапы показываются.
11. **Можно сейчас:** да.

### OPS-11. Восстановление перезаписывает живые коллекции Qdrant до «промоута» PostgreSQL

1. **ID:** OPS-11.
2. **Важность:** Medium.
3. **Категория:** reliability, security.
4. **Где:**
   - `deploy/backup/facepay-restore:222-239` (`snapshots/upload?priority=snapshot` прямо в целевую коллекцию) и `:458-463` (порядок шагов);
   - `docs/architecture/backup-restore.md:159-161` («a restore that failed at any earlier step leaves no database under the target name»).
5. **Доказательства:** проверено чтением. Обещание про «нет базы под целевым именем» верно только при пустой цели. С `--replace` старая база живёт до шага `promote`, а Qdrant уже содержит векторы из снапшота, включая векторы стёртых позже людей. Удаляются они только на шаге `reconcile_vectors`. Кроме того, `facepay-restore` не проверяет, что `/work` — это tmpfs, хотя `facepay-backup` проверяет (`facepay-backup:204`). Расшифрованный снапшот пишется в `${WORK}/snapshot`.
6. **Проблема.** Если восстановление падает между шагами 5 и 6, в Qdrant остаются векторы стёртых людей, а PostgreSQL — старый. Запрет на работающие сервисы (`xtask/src/backup.rs:238-259`) действует только при запуске через xtask.
7. **Как исправить:**
   - восстанавливать в `<collection>__restore`, а на шаге `promote` переключать через алиасы коллекций Qdrant (identity-service должен обращаться по алиасу) либо удалять и переименовывать;
   - добавить в `facepay-restore` ту же проверку tmpfs;
   - в документе честно описать поведение при `--replace`;
   - запрет на работающие сервисы перенести внутрь скрипта: проверять `pg_stat_activity` по именам ролей сервисов.
8. **Почему важно.** «Удаление реализовано, включая резервные копии» — один из тезисов приватности (§11).
9. **Если не исправить.** После частичного сбоя восстановления лица стёртых людей снова доступны для поиска.
10. **Демо:** после демо, до пилота.
11. **Можно сейчас:** да.

### OPS-12. `release.yml`: 4 образа из 5, нет образа бэкапа, нет gate перед релизом, debug-APK

1. **ID:** OPS-12.
2. **Важность:** Medium.
3. **Категория:** deployability, supply chain.
4. **Где:**
   - `.github/workflows/release.yml:26` (`service: [gateway, identity-service, biometric-worker, audit-service]` — нет `payment-adapter`), `:7-9` (триггер — только тег), `:81-90` (`assembleDebug`);
   - сравнить с `ci.yml:129` (там пять сервисов).
5. **Доказательства:** проверено чтением. Образ `facepay/backup` не публикуется. Job `images` в release не зависит от успешного gate (`needs` нет): тег можно поставить на любой коммит. Пакеты GHCR приватного репозитория на хосте потребуют `docker login` с токеном (подозрение: видимость пакетов не проверена).
6. **Проблема.** Релиз несамодостаточен: стек из реестра собрать нельзя. Debug-APK под видом релиза (threat-model J5).
7. **Как исправить:**
   - добавить в матрицу `payment-adapter` и отдельный шаг для `backup` (`context: deploy/backup`, `file: deploy/docker/backup.Dockerfile`);
   - добавить job `gate` (`uses: ./.github/workflows/ci.yml` через `workflow_call`) и `needs: gate` для публикации;
   - публиковать офлайн-пакет (OPS-03);
   - APK называть `…-debug-demo.apk` и в описании релиза писать «не для production».
8. **Почему важно.** Без этого путь «из реестра на хост» не работает.
9. **Если не исправить.** Сборка на хосте (OPS-03) остаётся единственным путём.
10. **Демо:** желательно до демо.
11. **Можно сейчас:** да.

### OPS-13. Процессинг на стенде не развёртывается

1. **ID:** OPS-13.
2. **Важность:** Medium.
3. **Категория:** deployability, missing feature.
4. **Где:**
   - `docker-compose.secure.yml:43-44` (NATS только на `127.0.0.1:4222`);
   - `deploy/nats/nats.secure.conf:40-47` (`verify: true` — клиентский сертификат от CA сервисов обязателен) и `:188-202` (пользователь процессинга закомментирован);
   - `docker-compose.yml:179-185` (режим `bank`; симулятор только через `cargo run`);
   - на схеме «Мост ISO 8583» нарисован внутри контура, но в репозитории нет ни сервиса, ни образа, ни compose-записи для него.
5. **Доказательства:** проверено чтением.
6. **Проблема.** Процессинг заказчика (C, ISO 8583, host-to-host) не может подключиться к NATS стенда: порт закрыт, нужен сертификат от нашего CA сервисов, пользователь не заведён. Если процессинг не готов к демо, запасной путь через симулятор работает только с cargo на хосте и только с debug-сборкой. Сквозной сценарий «сумма → лицо → списание» на стенде не собрать.
7. **Как исправить:**
   - после Q-44 добавить `docker-compose.secure.processor.yml`: публикация `4222` на IP офисной сети, если процессинг ходит в наш NATS; раскомментированный пользователь `bank-processor`; выпуск ему клиентского сертификата (лучше отдельный CA, по аналогии с терминалами);
   - либо, если нужен мост ISO 8583, отдельный сервис-адаптер в compose;
   - на время до спецификации — образ `payment-adapter-demo` с `--features simulator`, явно помеченный и не публикуемый в релизе, только если модель угроз это допускает (A8: симулятор только в debug). Решение принимает владелец.
8. **Почему важно.** Оплата — главный сценарий демо (§17.2, шаг 8).
9. **Если не исправить.** Демо оплаты не состоится или будет собрано вручную на месте.
10. **Демо:** обязательно до демо (если показывается оплата).
11. **Можно сейчас:** нет. Блокируют Q-44, Q-07…Q-12. Можно сейчас подготовить оверлей-шаблон.

### OPS-14. Путь регистрации в демо: страница банка требует `demo`-сборку, а Dockerfile её не собирает

1. **ID:** OPS-14.
2. **Важность:** Medium.
3. **Категория:** deployability.
4. **Где:**
   - `demo/README.md` (страница отдаётся только при cargo-фиче `demo`);
   - `docs/architecture/threat-model.md:196` (A8: «`demo` feature fails to compile in release»);
   - `deploy/docker/rust-service.Dockerfile:29` (`cargo build --release`, без аргумента фич);
   - `deploy/postgres`: роль `facepay_gateway` не может менять `can_enroll` (`secure-deployment.md:316-321`).
5. **Доказательства:** проверено чтением. Альтернатива из §17.2, шаг 3 — режим оператора на терминале (`can_enroll`). Он задаётся только при регистрации: через `POST` админ-API (а админ-канал не включён ни одним оверлеем, OPS-04) или SQL-ом суперпользователя.
6. **Проблема.** Ни один из двух путей регистрации в демо не собирается штатными средствами развёртывания.
7. **Как исправить:**
   - выбрать по Q-14 режим `can_enroll`, потому что он не требует debug-образа;
   - регистрировать демо-терминал через админ-оверлей с `canEnroll: true`;
   - путь `demo/bank-app` оставить для локального показа с ноутбука.
8. **Почему важно.** Регистрация — первый шаг демо (§17.3).
9. **Если не исправить.** Импровизация с SQL на месте.
10. **Демо:** обязательно до демо.
11. **Можно сейчас:** нет (Q-14). Админ-оверлей — да.

### OPS-15. `pki server --force` меняет ключ, а значит и пин; IP SAN не протестирован

1. **ID:** OPS-15.
2. **Важность:** Medium.
3. **Категория:** reliability, security.
4. **Где:**
   - `xtask/src/pki.rs:569-584` (`sign` всегда вызывает `KeyPair::generate()`);
   - `:630-636` (пин считается по SPKI);
   - `:51` (SAN по умолчанию: только `localhost`, `127.0.0.1`, `::1`);
   - `xtask/src/pki/tests.rs` (теста на IP SAN нет).
5. **Доказательства:** проверено чтением. Срок действия листовых сертификатов — 365 дней, ротация «by hand with `--force`» (`pki.md:137`).
6. **Проблема.**
   - Любой перевыпуск сертификата gateway — например, чтобы добавить IP хоста или через год — меняет пин. Release-терминалы с пином перестают подключаться, пока не обновлён APK.
   - Запасного пина нет.
   - IP SAN `rcgen` разбирает из строки — подозрение, что работает. Без теста ошибка всплывёт только на устройстве.
7. **Как исправить:**
   - флаг `pki server <name> --reuse-key`: читать существующий `.key` через `KeyPair::from_pem` и подписывать с ним;
   - в APK закреплять два пина: действующий ключ и запасной ключ, сгенерированный заранее и хранимый офлайн;
   - тест в `pki/tests.rs`: `--san 192.168.1.50` даёт `GeneralName::IPAddress`;
   - в `pki show` выводить предупреждение о сроке, если до конца меньше 30 дней.
8. **Почему важно.** Терминал в офисе заказчика, повторная поездка дорога.
9. **Если не исправить.** После смены IP или DNS стенда терминал «отваливается» без понятной причины.
10. **Демо:** желательно до демо. Для debug-сборки, где доверяют `ca.crt`, менее критично — проверить у аудитора 04.
11. **Можно сейчас:** да.

### OPS-16. Закрытые ключи трёх CA лежат рядом с ключами сервисов и попадают на стенд

1. **ID:** OPS-16.
2. **Важность:** Medium.
3. **Категория:** security.
4. **Где:**
   - `xtask/src/pki.rs:226-232` (всё лежит в одном `out/pki/`);
   - `:818-842` (ключи CA пишутся рядом с остальными);
   - `docker-compose.secure.yml` монтирует из `./out/pki/`;
   - `pki.rs:344-363` (на Windows ошибка `icacls` молча игнорируется через `let _ =`; при отсутствии `USERNAME` права наследуются от каталога).
5. **Доказательства:** проверено чтением.
6. **Проблема.**
   - Естественный путь «скопировать `out/pki` на хост» переносит `terminal-ca.key` и `admin-ca.key` на стенд. С ключом терминального CA можно выпустить терминал, с ключом админского — администратора. Админа ещё нужно внести в список операторов, но и это делается тем, у кого есть доступ к хосту.
   - Пароли `.p12` лежат рядом с самими `.p12`.
7. **Как исправить:**
   - выпускать сертификаты на ноутбуке владельца;
   - добавить `pki export-host <dir>`, который копирует только `ca.crt`, `terminal-ca.crt`, `admin-ca.crt`, `server-*.crt|.key` (с владельцами из OPS-02) и никогда не копирует `*-ca.key`, `*.p12`, `*.password`;
   - на Windows ошибку `icacls` выводить как предупреждение, а не глотать;
   - в runbook: ключи CA — офлайн (зашифрованный USB) и вне репозитория.
8. **Почему важно.** Терминальный CA — корень доверия к кассам.
9. **Если не исправить.** Компрометация хоста стенда даёт выпуск «своих» терминалов.
10. **Демо:** желательно до демо.
11. **Можно сейчас:** да.

### OPS-17. Время: окно anti-replay 60 с, но про NTP на хосте и терминале ничего нет

1. **ID:** OPS-17.
2. **Важность:** Medium.
3. **Категория:** reliability.
4. **Где:**
   - `docker-compose.secure.yml:145` (`TIMESTAMP_WINDOW_SECONDS` по умолчанию 60);
   - `FACEPAY_POS_PROJECT.md` §10.2 («окно времени 60 секунд по часам gateway»), Q-32 («синхронизация времени» — без ответа);
   - в `docs/architecture/*` нет ни одного шага про NTP.
5. **Доказательства:** проверено чтением. Поведение терминала NEW9220 в офисной сети без интернета — подозрение, требует проверки.
6. **Проблема.** Расхождение часов терминала и хоста больше 60 с означает отказ каждого запроса. Касса без SIM и с закрытым выходом в интернет может держать неверное время.
7. **Как исправить:**
   - на хосте `chrony` с источником NTP заказчика; `chronyc tracking` в runbook;
   - при отсутствии внешнего источника — `allow <подсеть офиса>`, хост раздаёт время;
   - на терминале — проверить в настройках, при необходимости `adb shell settings put global ntp_server <ip хоста>` (поддержку на NEW9220 проверить);
   - в smoke-тесте смотреть метрику `facepay_gateway_admission_refusals_total{reason=…}`, есть ли там причина по времени; если нет — сравнивать по логам gateway.
8. **Почему важно.** Стенд «не работает» без видимой причины в день демо.
9. **Если не исправить.** Ложные отказы на демо.
10. **Демо:** обязательно до демо.
11. **Можно сейчас:** да (runbook). Источник NTP заказчика — Q-32.

### OPS-18. Хранение в покое: векторы, БД и NATS лежат открытыми — нет ответа на «безопасное хранение»

1. **ID:** OPS-18.
2. **Важность:** Medium.
3. **Категория:** security, missing feature.
4. **Где:**
   - `docker-compose.yml:273-278` (именованные тома `nats-data`, `qdrant-data`, `postgres-data` без шифрования);
   - `secure-deployment.md:471` («There is no encryption at rest»);
   - `FACEPAY_POS_PROJECT.md` §10.4.4 (шифрование векторов на уровне приложения — в планах).
5. **Доказательства:** проверено чтением.
6. **Проблема.** Демо обязано показать «безопасное хранение». Сейчас есть сильные элементы:
   - псевдонимы;
   - раздельное хранение Qdrant и PostgreSQL;
   - TLS везде;
   - роли с минимальными правами;
   - журнал аудита с цепочкой хешей;
   - шифрованные бэкапы.

   Но любой, кто снимет диск или получит root на хосте, прочитает векторы.
7. **Как исправить:**
   - **Реалистичный ответ к демо:** LUKS2 (dm-crypt) на разделе с `/var/lib/docker` (`data-root` в `/etc/docker/daemon.json`) и с каталогом бэкапов. Ключ — passphrase при загрузке или TPM2 (`systemd-cryptenroll --tpm2-device=auto`). Это стандартный ответ PCI DSS для данных в покое на одном узле.
   - **После демо — защита на уровне приложения:** ключевое ортогональное преобразование эмбеддингов на тенант — «cancelable biometrics», подход из ISO/IEC 24745. Сохраняет косинусную близость, поэтому поиск в Qdrant работает без изменений. Ключ хранится вне Qdrant: OpenBao или HSM. Утечка базы без ключа даёт неинтерпретируемые векторы, отзыв делается сменой ключа и перерегистрацией. Это изменение в worker и identity, а не в инфраструктуре; оно требует решения владельца и калибровки.
   - На демо показать: зашифрованный том (`lsblk -f`), `pg_hba` только `hostssl`, отказ анонимного подключения к NATS, `audit-chain verify`, зашифрованный файл бэкапа.
8. **Почему важно.** Это прямой пункт состава демо.
9. **Если не исправить.** На вопрос «а если украдут сервер?» нет ответа.
10. **Демо:** обязательно до демо (LUKS и сценарий показа).
11. **Можно сейчас:** частично. Runbook и сценарий — да. LUKS требует доступа к хосту (Q-28, Q-30).

### OPS-19. Стоимость CI на бесплатных раннерах

1. **ID:** OPS-19.
2. **Важность:** Low.
3. **Категория:** maintainability.
4. **Где:**
   - `.github/workflows/ci.yml:122-157` (job `images`: 5 параллельных полных release-сборок с LTO на каждый PR);
   - `deploy/docker/rust-service.Dockerfile:26-27` (`--mount=type=cache` не экспортируется в `cache-to: type=gha`, поэтому каждая job компилирует с нуля);
   - `.github/workflows/codeql.yml:3-8,25-31` (3 языка на каждый PR и push, результаты — только артефакт, `codeql.yml:55-58`);
   - `ci.yml:36` (gate до 45 минут).
5. **Доказательства:** структура проверена чтением. Расход минут — подозрение, требует проверки по биллингу. Порядок величины: 1 gate, 5 образов, 3 CodeQL и compose — до примерно 200–400 runner-минут на один PR. Приватный репозиторий на бесплатном плане (2000 минут в месяц) исчерпает лимит за 5–10 PR.
6. **Проблема.** CI остановится по лимиту как раз перед демо.
7. **Как исправить:**
   - один builder-stage, который собирает все бинари одним `cargo build --release --workspace --bins`, плюс 5 тонких runtime-stage (`--target runtime-gateway` и так далее) и одна job с `docker buildx bake`;
   - job `images` запускать только на `main`, тегах и при изменении `deploy/**`, `Cargo.lock`, `services/**`;
   - CodeQL — по расписанию и на `main`, не на каждый PR, пока результаты не загружаются в code scanning.
8. **Почему важно.** Бюджет и скорость обратной связи.
9. **Если не исправить.** Красный CI по лимиту минут.
10. **Демо:** можно не делать (если лимит не упрётся).
11. **Можно сейчас:** да.

### OPS-20. dprint через `curl | sh`, плагины dprint без контрольных сумм, first-party actions по тегу

1. **ID:** OPS-20.
2. **Важность:** Low.
3. **Категория:** supply chain.
4. **Где:**
   - `.github/workflows/ci.yml:70-73` (`curl -fsSL https://dprint.dev/install.sh | sh`);
   - `dprint.json:36-42` (URL плагинов без `@<sha256>`);
   - `ci.yml:4-5,37,75,82,108` (`actions/*`, `gradle/*`, `docker/*` по мажорному тегу).
5. **Доказательства:** проверено чтением. Сторонние actions закреплены по SHA. Политика «first-party по тегу» осознанная (комментарий `ci.yml:4-5`). Издателя `android-actions/setup-android` стоит отдельно оценить: это не GitHub и не Google.
6. **Проблема.** Скрипт установки и плагины WASM исполняются в CI с доступом к коду. Изменение на стороне dprint.dev попадёт в сборку незамеченным.
7. **Как исправить:**
   - скачивать бинарь dprint конкретной версии из GitHub Releases и проверять `sha256sum -c`;
   - в `dprint.json` писать плагины в форме `"https://plugins.dprint.dev/json-0.25.2.wasm@<sha256>"` (dprint поддерживает контрольную сумму после `@` — проверить на используемой версии);
   - first-party actions закрепить по SHA с комментарием версии; Dependabot для actions уже включён и обновит их.
8. **Почему важно.** Конвейер сборки — актив в модели угроз (§10.3).
9. **Если не исправить.** Остаточный риск цепочки поставки на CI.
10. **Демо:** после демо, до пилота.
11. **Можно сейчас:** да.

### OPS-21. Нет gitleaks, нет проверки зависимостей Gradle, нет напоминания по RUSTSEC-исключению

1. **ID:** OPS-21.
2. **Важность:** Low.
3. **Категория:** supply chain.
4. **Где:**
   - `deny.toml:13-15` (исключение RUSTSEC-2026-0440, пересмотр 2027-02-01);
   - `mobile-app/gradle/` (нет `verification-metadata.xml`; есть только `distributionSha256Sum` для обёртки — это хорошо);
   - `.github/workflows/*` и `.githooks/*` — секрет-сканера нет.
5. **Доказательства:** проверено чтением. Само исключение обосновано: dev-зависимость через `testcontainers`, не попадает в образы. Но `cargo-deny` не умеет истекать по дате, и о сроке никто не напомнит. `cargo-deny advisories` уже закрывает задачу `cargo-audit`, отдельный `cargo-audit` не нужен. `cargo-vet` для MVP избыточен. История git чиста от ключей и `.env` — по данным ведущего.
6. **Проблема.** Секрет, случайно закоммиченный в будущем, обнаружится поздно. Зависимости Android не проверяются по хешам.
7. **Как исправить:**
   - gitleaks: бинарь с закреплённой версией и проверкой контрольной суммы в CI (`gitleaks git --redact`) и в `pre-push` по диапазону коммитов;
   - `./gradlew --write-verification-metadata sha256 help`, затем закоммитить `gradle/verification-metadata.xml`;
   - тест в xtask, который падает после 2027-02-01, пока исключение в `deny.toml` на месте. Это не ослабление, а напоминание.
8. **Почему важно.** Будущий аудит кода (Q-33) начнёт именно с этого.
9. **Если не исправить.** Пункты, которые отметит любой аудитор.
10. **Демо:** после демо, до пилота.
11. **Можно сейчас:** да.

### OPS-22. Gate на Windows: ktlint падает с JVM-ошибкой loopback, а среда не исправляется и не распознаётся

1. **ID:** OPS-22.
2. **Важность:** Low.
3. **Категория:** maintainability.
4. **Где:**
   - `xtask/src/formatter.rs:53-58,190-210` (ktlint вызывается через `gradlew` без своего окружения);
   - `xtask/src/gate.rs:53-64` (быстрый gate включает «formatting» вместе с Kotlin);
   - `xtask/src/doctor.rs:107-112` (`JAVA_TOOL_OPTIONS` не проверяется);
   - `.ai/project/16-command-reference.md`, раздел Windows notes (ручной обход через `JAVA_TOOL_OPTIONS=-Djdk.net.unixdomain.tmpdir=…`).
5. **Доказательства:** проверено чтением. По данным ведущего, быстрый gate 2026-11-14T21:56:46Z упал только на этом.
6. **Проблема.** Известная проблема среды требует ручного шага, `doctor` её не видит, а в отчёте gate она выглядит как ошибка форматирования. Перед пушем есть соблазн использовать `--no-verify`.
7. **Как исправить** (без ослабления проверки):
   - в `Formatter::gradle` на Windows, если `JAVA_TOOL_OPTIONS` не задана, передавать через `Invocation::env` значение `-Djdk.net.unixdomain.tmpdir=<короткий ASCII-путь>`, например `%LOCALAPPDATA%\facepay\jdk-uds` (создать каталог);
   - при совпадении вывода со строкой «Unable to establish loopback connection» писать в отчёт отдельную ошибку «environment: JVM AF_UNIX tmpdir» с подсказкой; шаг при этом остаётся проваленным;
   - в `doctor` пробовать запуск `java` с UDS или хотя бы показывать `JAVA_TOOL_OPTIONS`;
   - пропуск Kotlin в `--quick`, если нет изменений в `mobile-app/`, — это ослабление; только по решению владельца (`.ai/universal/08-rules-evolution.md`).
8. **Почему важно.** Хуки — главный локальный рубеж качества.
9. **Если не исправить.** Регулярные обходы хуков.
10. **Демо:** желательно до демо.
11. **Можно сейчас:** да.

### OPS-23. JetStream без лимитов; `max_payload` 8 МБ

1. **ID:** OPS-23.
2. **Важность:** Low.
3. **Категория:** reliability.
4. **Где:**
   - `deploy/nats/nats.secure.conf:38,49-51` (`max_payload: 8MB`; `jetstream { store_dir: /data }` без `max_file_store` и `max_memory_store`);
   - лимиты подключений и подписок не заданы.
5. **Доказательства:** проверено чтением. По умолчанию JetStream может занять большую долю диска и памяти узла; точные значения по умолчанию не проверялись. Поток `AUDIT` хранится 365 дней (`secure-deployment.md:403`), а ограничение по байтам в документе не названо (подозрение). 8 МБ — верхняя граница, которую NATS ещё рекомендует. Фото банка — 4 МиБ, worker принимает 5 МиБ (`docker-compose.secure.bank.yml:24-25`), поэтому запас есть и значения согласованы.
6. **Проблема.** На общем с PostgreSQL и Qdrant диске нет защиты от разрастания JetStream.
7. **Как исправить:**
   - `jetstream { store_dir: /data, max_file_store: 2GB, max_memory_store: 256MB }`;
   - `max_connections: 512`;
   - для `AUDIT` задать `max_bytes` в коде создания потока;
   - алерт на заполнение диска (OPS-07).
8. **Почему важно.** Единственный узел.
9. **Если не исправить.** Риск заполнения диска на пилоте.
10. **Демо:** после демо, до пилота.
11. **Можно сейчас:** да.

### OPS-24. `pg_hba`: `all` базы для сервисных ролей, `local trust`

1. **ID:** OPS-24.
2. **Важность:** Low.
3. **Категория:** security.
4. **Где:**
   - `deploy/postgres/pg_hba.secure.conf:20-22`;
   - `deploy/postgres/init/10-facepay-roles.sh:80-84` (CONNECT отозван только у целевой базы).
5. **Доказательства:** проверено чтением. Сервисные роли могут подключаться к базе `postgres`: у PUBLIC там остаётся CONNECT. Строка `local trust` задокументирована как граница доверия.
6. **Проблема.** Это меньше минимальных прав, чем заявлено, но эксплуатационный эффект мал.
7. **Как исправить:**
   - в строках `hostssl` вместо `all` указать `${POSTGRES_DB}`: файл статичен, поэтому литерал `facepay` или генерация при init;
   - отдельной строкой разрешить `facepay_migrator` к `postgres` — это нужно для восстановления;
   - `REVOKE CONNECT ON DATABASE postgres FROM PUBLIC`;
   - включить `clientcert=verify-full` (сертификаты уже несут `clientAuth`);
   - `log_connections=on` для следа доступа.
8. **Почему важно.** Аргумент для PCI-подобного ревью.
9. **Если не исправить.** Мелкое замечание на аудите.
10. **Демо:** после демо, до пилота.
11. **Можно сейчас:** да.

### OPS-25. Пробелы в `.gitignore` и `.dockerignore`; права на `.env`

1. **ID:** OPS-25.
2. **Важность:** Low.
3. **Категория:** security.
4. **Где:**
   - `.gitignore:43-51` (игнорируются `.env` и `.env.*`, но не `*.env`, например `deploy/secure.env`; нет `*.age`, `*.dump`, `*.snapshot`, `*.password`, `erasures*.jsonl`);
   - `.dockerignore:1-17` (нет `*.key`, `*.pem`, `*.p12`, `secrets/`, `audit/`);
   - отсутствующие каталоги `доп инфо` упоминаются в `.dockerignore:13` и `dprint.json:34`.
5. **Доказательства:** проверено чтением. Каталог `out/` (а значит `out/pki` и `out/backups`) игнорируется везде — хорошо. `COPY . .` (`rust-service.Dockerfile:24`) кладёт в builder-слой всё, что не исключено. В финальный образ это не попадает, но остаётся в кеше сборки хоста.
6. **Проблема.**
   - Файл секретов, названный по аналогии с `secure.env.example`, не будет проигнорирован.
   - Ключ, положенный вне `out/`, окажется в слоях сборки.
   - Права на `.env` на хосте нигде не требуются.
7. **Как исправить:**
   - в `.gitignore` добавить `*.env`, `!*.env.example`, `*.age`, `*.dump`, `*.snapshot`, `*.password`;
   - в `.dockerignore` — `**/*.key`, `**/*.pem`, `**/*.p12`, `**/*.pfx`, `secrets`, `audit`, `**/*.env`;
   - в runbook: `chmod 600 .env`, владелец — оператор;
   - удалить упоминания несуществующего каталога.
8. **Почему важно.** Дешёвая защита от человеческой ошибки.
9. **Если не исправить.** Риск случайного коммита или сборки с секретом.
10. **Демо:** желательно до демо.
11. **Можно сейчас:** да.

### OPS-26. Точные ревизии apk сломают сборку образа бэкапа

1. **ID:** OPS-26.
2. **Важность:** Low.
3. **Категория:** reliability.
4. **Где:** `deploy/docker/backup.Dockerfile:23` (`apk add --no-cache age=1.3.2-r1 curl=8.23.0-r0 jq=1.8.2-r0`).
5. **Доказательства:** строка проверена чтением. Что Alpine удаляет старые ревизии пакетов из репозитория при обновлении — общее поведение; на конкретных версиях требует проверки запуском.
6. **Проблема.** После выхода исправления безопасности в `curl` образ бэкапа перестанет собираться (`cargo xtask backup` вызывает `run --build`), и это может случиться в неделю демо. Одновременно точная ревизия не даёт получать исправления безопасности.
7. **Как исправить:**
   - закрепить сам `postgres:18.6-alpine` по дайджесту (OPS-09), а apk-версии ограничить по major и minor (`curl~=8.23`) или не закреплять;
   - либо собрать образ один раз и хранить его в реестре или офлайн-пакете.
8. **Почему важно.** Сборка на хосте в неудачный день.
9. **Если не исправить.** Внезапная поломка `backup`.
10. **Демо:** желательно до демо.
11. **Можно сейчас:** да.

### OPS-27. xtask: обход пути в `android-logs`, бесконечные транскрипты, `doctor` без ролей

1. **ID:** OPS-27.
2. **Важность:** Low.
3. **Категория:** security, maintainability.
4. **Где:**
   - `xtask/src/android_logs.rs:50-63` (имя файла из `adb shell ls` проверяется только по расширению `.jsonl`, затем идёт `directory.join(name)` — имя `../../x.jsonl` пишет за пределы `out/logs/android`; на устройстве аргументы `adb shell` склеиваются в командную строку);
   - `xtask/src/workspace.rs:24-41` (каждый вызов создаёт транскрипт в `out/logs/xtask/`, очистки нет, хуки создают по три файла на коммит и пуш);
   - `xtask/src/doctor.rs:15-106` (buf, dprint и JDK обязательны даже на машине оператора стенда).
5. **Доказательства:** проверено чтением. `Shell` не использует оболочку (`Command::new` с аргументами), так что на хосте инъекции нет. Секреты в командную строку не попадают: `DATABASE_URL` передаётся через `env`, а `Invocation::fmt` печатает только аргументы.
6. **Проблема.** Это мелочи, но устройство считается недоверенным (§10.1).
7. **Как исправить:**
   - отбрасывать имена, где есть `/`, `\` или `..` (требовать `Path::new(name).file_name() == Some(name)`);
   - хранить N последних транскриптов на команду;
   - `doctor --role host`, где проверяются только docker, compose, openssl и jq.
8. **Почему важно.** Гигиена.
9. **Если не исправить.** Минимальный риск.
10. **Демо:** можно не делать.
11. **Можно сейчас:** да.

### OPS-28. Гигиена репозитория: висящие ветки, мёртвый worktree, коммит в `main`

1. **ID:** OPS-28.
2. **Важность:** Low.
3. **Категория:** maintainability.
4. **Где:** `git branch -a`, `git worktree list --porcelain`, `git log`.
5. **Доказательства:** проверено чтением.
   - **Удалённые ветки Dependabot (5):**
     - `rust-ac005e981b` (2026-11-12T21:17:25Z);
     - `rust-b4b9710862` (2026-11-09T01:33:09Z);
     - `docker_compose/grafana/grafana-13.3.0` (2026-11-05T20:55:48Z);
     - `github_actions/taiki-e/install-action-2.90.3` (2026-11-12T21:15:27Z);
     - `gradle/mobile-app/android-9e83dfd68b` (2026-11-12T21:16:40Z).
   - **Worktree** `.claude/worktrees/agent-a0682e962118109ef` числится `locked` на `feat/s11-admin-api` (`5f1b223`, 2026-11-09T22:56:09-03:00), но каталога на диске нет. Локальная ветка `feat/s11-admin-api` уже слита в `main`.
   - **Коммит в `main`:** `16597a8` (2026-11-15T16:05:28-03:00) добавлен прямо в `main` (нарушение `.ai/universal/01-workflow.md`). В нём `audit/input/FACEPAY_POS_PROJECT.md` — имя руководителя заказчика и устные коммерческие условия — и JPG на 2 МБ. Коммит пока не отправлен.
6. **Проблема.**
   - Обновления зависимостей (в том числе Grafana с 2026-11-05) не применены.
   - Мёртвый worktree мешает удалить ветку.
   - Конфиденциальные заметки о заказчике попадут на сервер вместе с кодом, который потом увидит аудитор кода.
7. **Как исправить:**
   - разобрать PR Dependabot или закрыть их; задать `open-pull-requests-limit` и `cooldown`;
   - `git worktree unlock` по пути worktree, затем `git worktree prune` и `git branch -d feat/s11-admin-api`;
   - решение владельца: держать `audit/` вне git или в отдельной ветке; если вне — `git reset --soft HEAD~1` до пуша (выполняет владелец).
8. **Почему важно.** Чистое состояние перед показом и будущим аудитом.
9. **Если не исправить.** Накопление дрейфа зависимостей и случайная публикация внутренних заметок.
10. **Демо:** желательно до демо.
11. **Можно сейчас:** да (решение владельца по `audit/`).

### OPS-29. Расхождения документации

1. **ID:** OPS-29.
2. **Важность:** Low.
3. **Категория:** docs drift.
4. **Где:**
   - `.ai/project/16-command-reference.md`, раздел Local infrastructure («+ the four services»; в списке портов нет payment-adapter 8084, терминального 8443, банковского 8090);
   - `.ai/project/11-commands.md` (в каталоге нет `pki`, `backup`, `restore`, `audit-verify`, `audit-export`, хотя они есть в `xtask/src/main.rs:31-50`);
   - `README.md:28` (в `crates/` указаны только два crate из пяти) и `:70-76` (`pki init` → `up` без `pki server`);
   - `docker-compose.yml:21` и `14-logging.md` («logs to ./out/logs/docker/»; фактически пишется в `out/logs/docker/services/<svc>/`, см. `telemetry.rs:37`);
   - `pki.md:7-9` против `secure-deployment.md:97-99` (`0600` против `0644`);
   - `backup-restore.md:159-161` (OPS-11).
5. **Доказательства:** проверено чтением.
6. **Проблема.** Тот, кто приходит в проект, получает неверные порты и шаги. Это противоречит `.ai/universal/08-rules-evolution.md` («A rule is factually false»).
7. **Как исправить:** поправить модули `.ai/project/11` и `16` (с записью в `.ai/CHANGELOG.md` и `sync-agents`), README и указанные документы — одной задачей вместе с OPS-04.
8. **Почему важно.** Документы — источник истины для ассистентов.
9. **Если не исправить.** Повторяющиеся ошибки развёртывания.
10. **Демо:** желательно до демо.
11. **Можно сейчас:** да.

### OPS-30. Усиление хоста и ClamAV для демо-стенда

1. **ID:** OPS-30.
2. **Важность:** Info.
3. **Категория:** security, docs (runbook).
4. **Где:** в репозитории нет документа об усилении хоста. `FACEPAY_POS_PROJECT.md` §2.6 говорит, что заказчик использует ClamAV.
5. **Доказательства:** проверено чтением (отсутствие документа).
6. **Проблема.**
   - Сканирование ClamAV в момент обращения к файлам по `/var/lib/docker` (тома PostgreSQL, Qdrant, JetStream) может замедлить базы или поместить их файлы в карантин — подозрение, зависит от настройки.
   - Firewall хоста с Docker нужно настраивать через цепочку `DOCKER-USER`.
   - Нет требований к SSH и обновлениям.
7. **Как исправить:** раздел runbook «Хост»:
   - Debian или Ubuntu LTS;
   - вход по SSH только ключом, без root;
   - `unattended-upgrades`;
   - nftables/iptables с правилами в `DOCKER-USER`: из офисной подсети разрешены только 8443 (терминалы) и при необходимости 22;
   - `chrony` (OPS-17);
   - LUKS (OPS-18);
   - `daemon.json`: `{"log-driver":"local","log-opts":{"max-size":"10m","max-file":"3"},"no-new-privileges":true,"live-restore":true}`;
   - ClamAV: плановое сканирование `/home`, `/tmp`, `/opt/facepay` (исключая `out/backups` — там шифротекст) и исключение каталогов данных Docker из сканирования при доступе;
   - образы проверять Trivy (OPS-09), а не ClamAV.
8. **Почему важно.** Заказчик проверит хост по своим правилам.
9. **Если не исправить.** Конфликт с антивирусом заказчика.
10. **Демо:** обязательно до демо (runbook).
11. **Можно сейчас:** да.

## 4. Итоговые разделы

### (a) Что сделано хорошо

**Секреты и доступ в secure-профиле:**

- Секреты не попадают в окружение и в `docker inspect`: `configs.content` и `secrets.environment`. `env_file: !reset`, чтобы `.env` не разливался по контейнерам (`docker-compose.secure.yml:13-31`).
- У каждого сервиса свой пользователь NATS со списками разрешений. Входящие ответы изолированы через `_INBOX_<user>`, `allow_responses` с `max: 1`. Остаточные риски честно описаны (`nats.secure.conf:9-30`), права проверяются e2e-тестом на настоящем NATS.
- Роли PostgreSQL выдают права на уровне колонок, без DELETE и DDL. Права выданы в функции, которую вызывает миграция. Init-скрипт отключает логирование выражений, чтобы пароль не попал в лог (`10-facepay-roles.sh:43-46`).
- TLS 1.3 на всех внутренних связях; `pg_hba` только `hostssl` и SCRAM.
- Три раздельных CA (сервисы, терминалы, администраторы), есть тесты, что цепочки не пересекаются. Ключи `0600`, пароль `.p12` никогда не печатается.

**Бэкапы:**

- Шифрование age на открытый ключ; закрытый ключ никогда не лежит на хосте. Отказ при закрытом ключе в списке получателей.
- tmpfs обязателен; манифест с SHA-256; каталог `.partial` переименовывается только в конце; `flock` против параллельных запусков.
- Восстановление повторно применяет стирания из журналов более новых бэкапов — редкая для MVP зрелость.

**Сборка и CI:**

- Образы multi-stage, distroless `nonroot`, `--locked`, без моделей и секретов, модели монтируются `:ro` и проверяются по SHA-256.
- CI вызывает `cargo xtask gate` и не дублирует логику; `out/` загружается всегда; `permissions` минимальны и выдаются по job; сторонние actions закреплены по SHA.
- Проверяется `docker compose config` всех оверлеев; есть smoke-тест образов и бэкапа.

**Прочее:**

- `cargo-deny` с запретом openssl, неизвестных реестров и git-источников. Единственное исключение по уязвимостям обосновано и имеет дату пересмотра.
- Метрики без меток с персональными данными; правила алертов со своими тестами; дашборды согласованы с именами метрик (сверено — расхождений нет).
- `Shell` в xtask не использует оболочку, секреты передаются только через env.
- Честный раздел «What is still insecure» в `secure-deployment.md`.

### (b) Кандидаты на удаление или «не делать для MVP»

1. Упоминания несуществующего каталога `доп инфо` в `.dockerignore:13` и `dprint.json:34` — удалить.
2. `deploy/observability/alerts_test.yml` — либо подключить к CI (OPS-07), либо удалить: сейчас эти тесты никто не запускает.
3. Вызов CodeQL на каждый PR при `upload: never` — оставить только расписание и `main` (OPS-19).
4. Для демо **не разворачивать и не показывать** (код сохранить):
   - `docker-compose.secure.bank.yml` — если регистрация идёт через `can_enroll`;
   - сверку платежей;
   - экспорт аудита в WORM;
   - ежедневный цикл `backup` — достаточно одного ручного бэкапа и одного проверенного восстановления;
   - профиль `observability` целиком — если нет времени на OPS-06 и OPS-07; показать `/metrics` через `curl` на loopback.
5. Из четырёх дашбордов на демо показывать один: **«FacePay / Gateway»**. В нём исходы идентификации, отказы допуска и сбои TLS-рукопожатий: видно, как не допускается клиент без сертификата. Отказы liveness при атаке фото показать с дашборда «Biometrics», либо собрать один демо-дашборд из 4–5 панелей обоих.
6. Висящие ветки Dependabot и мёртвый worktree (OPS-28).
7. Публикация debug-APK в `release.yml` как «релиз» — переименовать или убрать до появления ключа подписи.

### (c) Черновик «Runbook: развёртывание демо-стенда на хосте заказчика»

Допущения: один Linux-сервер (Debian 13 или Ubuntu 24.04 LTS) в офисе заказчика; один терминал NEW9220 в той же сети; выход в интернет на время установки есть. Если выхода нет — см. шаг 0.3. Хост `H`, IP в офисной сети `H_IP`, DNS-имя `H_DNS`, если есть.

**0. Подготовка на ноутбуке владельца (Windows, Rust есть)**

0.1. `cargo xtask gate` зелёный, тег версии. Существует.

0.2. PKI (существует, кроме экспорта):

- `cargo xtask pki init`;
- для `nats`, `postgres`, `qdrant`, `identity-service`, `biometric-worker`, `audit-service`, `payment-adapter`: `cargo xtask pki server <name> --san <name> --san localhost` (имя compose-сервиса обязательно в SAN);
- `cargo xtask pki server gateway --san H_IP --san H_DNS --san gateway --san localhost`;
- `cargo xtask pki server admin --san localhost`;
- `cargo xtask pki terminal pos-01`;
- `cargo xtask pki admin <оператор>`;
- `cargo xtask pki pin out/pki/server-gateway.crt` — пин для APK.
- Копировать на хост только публичные сертификаты и ключи серверов, без `*-ca.key`. **НЕТ — нужно сделать:** `pki export-host` (OPS-16), `pki server-all` (OPS-04), `--reuse-key` (OPS-15).

0.3. Образы. Сейчас: сборка на хосте (`--build`). **НЕТ — нужно сделать:** переменная `FACEPAY_IMAGE_PREFIX`/`FACEPAY_IMAGE_TAG` в compose, публикация всех образов и офлайн-пакет `docker save` с `SHA256SUMS` (OPS-03, OPS-12).

0.4. APK: `./gradlew assembleDebug` в `mobile-app/` с адресом `https://H_IP:8443` и пинами; как передаются адрес и пины в debug-сборке — уточнить у аудитора 04. Существует частично.

**1. Хост**

1.1. Пользователь `facepay`, SSH только по ключу, `unattended-upgrades`. **НЕТ — нужно сделать:** описание (OPS-30).

1.2. LUKS2 на разделе с `/var/lib/docker` и `/opt/facepay`. **НЕТ — нужно сделать** (OPS-18; нужен доступ к хосту, Q-28/Q-30).

1.3. `chrony` с NTP заказчика; `chronyc tracking` — расхождение меньше 1 с. При необходимости `allow <подсеть>` для терминала. **НЕТ — нужно сделать** (OPS-17).

1.4. Docker Engine и Compose ≥ 2.24 (требование из `secure-deployment.md:65-67`). `/etc/docker/daemon.json`: `log-driver local`, `max-size 10m`, `max-file 3`, `no-new-privileges`, `live-restore`. **НЕТ — нужно сделать** в документах (OPS-05, OPS-30).

1.5. Firewall: цепочка `DOCKER-USER` разрешает из офисной сети только `tcp/8443` (и `22` для администратора), остальное закрыто. **НЕТ — нужно сделать** (OPS-01, OPS-30).

1.6. ClamAV: исключить каталоги данных Docker из сканирования при доступе (OPS-30).

**2. Код и секреты**

2.1. Клонировать репозиторий или распаковать архив релиза в `/opt/facepay`. Существует.

2.2. Скопировать `out/pki/` с ноутбука; `sudo chown 65532:65532 out/pki/server-{gateway,admin,identity-service,biometric-worker,audit-service,payment-adapter}.key && sudo chmod 0400 …`. **НЕТ — нужно сделать** в документах (OPS-02).

2.3. `cp .env.example .env`; дописать переменные из `deploy/secure.env.example`; заменить все заглушки:

- пароли — `openssl rand -hex 32`;
- `FACEPAY_ENROLLMENT_DIGEST_KEY` — `openssl rand -base64 32`;
- `QDRANT_API_KEY`;
- bcrypt-хеши NATS — `nats server passwd -p '<пароль>'` (нужен NATS CLI или образ с ним);
- `GRAFANA_ADMIN_PASSWORD`.

Затем `chmod 600 .env` и строка `COMPOSE_FILE=docker-compose.yml:docker-compose.secure.yml`. Источник: `secure-deployment.md`. **НЕТ — нужно сделать:** `deploy/demo/bootstrap.sh` (OPS-04), `chmod` и `COMPOSE_FILE` в документах (OPS-01, OPS-25).

2.4. Модели: `python3 -I models-storage/fetch_models.py` (проверяет SHA-256) и перенос двух SHA в `.env` (`FACEPAY_MODEL_SHA256`, `FACEPAY_DETECTOR_MODEL_SHA256`). Существует; перенос вручную (OPS-04). Офлайн — скопировать `models-storage/cache/`.

**3. Инфраструктура и схема**

3.1. `docker compose up -d nats postgres qdrant` — роли PostgreSQL создаются при первом старте. Существует.

3.2. Миграции от `facepay_migrator` по TLS. Сейчас только `cargo xtask db-migrate` с `DATABASE_URL=…sslmode=verify-full&sslrootcert=out/pki/ca.crt` — нужен Rust и `sqlx-cli` на хосте либо туннель `ssh -L 5432:127.0.0.1:5432 H` с ноутбука. **НЕТ — нужно сделать:** одноразовый сервис `migrate` в compose (OPS-03).

3.3. Тенант: `docker compose exec postgres psql -U "$POSTGRES_USER" -d "$POSTGRES_DB" -c "INSERT INTO tenants (name) VALUES ('Demo') RETURNING id"`. **НЕТ — нужно сделать** в документах (OPS-04).

3.4. Коллекцию Qdrant создаёт identity-service при первом обращении (`facepay-store/src/qdrant.rs:66-84`). Ручной шаг не нужен.

**4. Сервисы**

4.1. `docker compose --profile app up -d --build`. Существует; сборка на хосте (OPS-03). Признак успеха — health `curl -s http://127.0.0.1:808{0..4}/health/ready`. Healthcheck в compose — **НЕТ** (OPS-08).

4.2. Админ-канал. **НЕТ — нужно сделать:** `docker-compose.secure.admin.yml` на `127.0.0.1:8444` с `admin-ca.crt` и списком операторов (OPS-04).

4.3. Наблюдаемость (по желанию): `docker compose --profile observability up -d` только после перевода портов на loopback (OPS-06); просмотр через `ssh -L 3000:127.0.0.1:3000`.

4.4. Процессинг. **НЕТ** — зависит от Q-44 (OPS-13).

**5. Терминал**

5.1. Регистрация: `POST /admin/v1/tenants/{tenantId}/terminals` с отпечатком из `pki terminal`, меткой и `canEnroll: true` для демо-оператора (OPS-14). Это возможно только после шага 4.2. Запасной путь — `INSERT` из `pki.md:113-116` от суперпользователя, без аудита.

5.2. Установка: `adb install -r app-debug.apk`; импорт `terminal-pos-01.p12` с паролем из `.p12.password` (передать отдельным каналом). Процедура описана в `docs/architecture/terminal-dev-certificate.md` (файл существует, здесь не читался).

5.3. Время терминала: расхождение с `H` не больше нескольких секунд (OPS-17).

**6. Smoke-тест**

6.1. С офисного ПК: `curl -v https://H_IP:8443/` без клиентского сертификата — рукопожатие отклонено. С `curl --cert … --key …` от терминала — ответ API. Анонимно `nats sub '>' -s nats://H_IP:4222` — отказ (порт закрыт). **НЕТ — нужно сделать:** скрипт `deploy/demo/smoke.sh`.

6.2. На терминале: регистрация человека → узнавание → отказ на фото с телефона. Отказ на фото зависит от модели liveness (блокер 1, §1.3).

6.3. Аудит: `audit-chain verify`. Сейчас только `cargo xtask audit-verify`. **НЕТ — нужно сделать:** бинарь в образе (OPS-03).

6.4. Бэкап (по желанию): `FACEPAY_BACKUP_AGE_RECIPIENTS=age1…` в `.env`; `docker compose --profile backup run --rm --build backup facepay-backup` (что и вызывает `cargo xtask backup`); показать `*.age` и `manifest.json`. Перед этим исправить OPS-10.

**7. После демо**

7.1. Остановить стек: `docker compose down`, тома сохраняются.

7.2. Ключи CA и закрытый ключ age остаются офлайн.

7.3. Логи: `out/logs/docker/` ограничены ротацией (OPS-05). При необходимости удалить по регламенту хранения.

### (d) Топ-10 действий

1. **OPS-01.** Порты базового профиля на `127.0.0.1`; убрать `--env-file .env.example` и слова «demo stand»; на хосте `COMPOSE_FILE` с secure-оверлеем в `.env`.
2. **OPS-02.** Владелец ключей сервисов — uid 65532, `0400`: шаг runbook сейчас, флаг в `pki` позже; исправить совет `0644`.
3. **OPS-03.** Одноразовый сервис `migrate` без cargo и `audit-chain` в образе audit-service; переменная префикса и тега образов.
4. **OPS-04 и OPS-14.** Оверлей `docker-compose.secure.admin.yml`, `bootstrap.sh` (секреты, bcrypt, SHA моделей, проверка `out/pki`), документ `demo-runbook.md` по разделу (c).
5. **OPS-05.** `logging: local 10m×3` для всех контейнеров, `FACEPAY_LOG__FILTER=info` по умолчанию, меньше файлов на хранении. Явно сообщить заказчику: журнал аудита — в PostgreSQL, отдельно от логов.
6. **OPS-06.** Prometheus и Grafana на loopback в secure-профиле, пароль Grafana через `__FILE`.
7. **OPS-17 и OPS-18.** NTP на хосте и терминале; LUKS для данных Docker; сценарий показа «безопасного хранения».
8. **OPS-12.** `release.yml`: добавить `payment-adapter` и `backup`, `needs: gate`, офлайн-пакет образов.
9. **OPS-10 и OPS-08.** Удаление осиротевшего снапшота Qdrant по ловушке; усиление Rust-контейнеров (`read_only`, `cap_drop`, `no-new-privileges`, лимиты) и healthcheck-подкоманда.
10. **OPS-07 и OPS-09.** Исправить скрейп Qdrant и запускать `promtool test rules` в CI; закрепить образы по дайджесту и убрать точные ревизии apk (OPS-26).
