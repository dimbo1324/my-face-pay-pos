# Источники: что проект берёт извне

Реестр внешних материалов проекта: модели, библиотеки, инфраструктура, инструменты и стандарты —
со ссылкой на первоисточник и кратким описанием того, что там лежит и зачем это нам. Составлено
2026-11-24 по `models-storage/models.json`, `Cargo.toml`, `mobile-app/gradle/libs.versions.toml`,
`docker-compose.yml` и Dockerfile-ам в `deploy/docker/`.

Точные версии здесь не повторяются: они в файлах, перечисленных выше, и меняются чаще этого
документа. Лицензии моделей и правило их выбора (D-32) — в `models-storage/README.md`; лицензии
крейтов проверяет `cargo xtask deny` по `deny.toml`. При добавлении новой зависимости или модели
допишите строку сюда.

## 1. Модели распознавания лица

| Что                                    | Ссылка                                                                       | Что там и зачем нам                                                                                                                                                                                           |
| -------------------------------------- | ---------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| OpenCV Zoo                             | https://github.com/opencv/opencv_zoo                                         | Каталог готовых ONNX-моделей OpenCV с лицензиями и описаниями. Отсюда берутся YuNet и SFace (`models-storage/models.json`).                                                                                   |
| YuNet                                  | https://github.com/opencv/opencv_zoo/tree/main/models/face_detection_yunet   | Лёгкий детектор лица (MIT). На терминале ищет лицо в кадре камеры, на сервере — лицо на фото при регистрации через банк.                                                                                      |
| SFace                                  | https://github.com/opencv/opencv_zoo/tree/main/models/face_recognition_sface | Модель эмбеддинга лица, вектор 128 чисел (Apache-2.0 в OpenCV Zoo). Сервер (`biometric-worker`) считает по ней эталонный вектор для поиска.                                                                   |
| SFace, автор                           | https://github.com/zhongyy/SFace                                             | Исходный репозиторий автора модели и статья; лицензионного файла нет, поэтому решает лицензия OpenCV Zoo (см. `models-storage/README.md`).                                                                    |
| Silent-Face-Anti-Spoofing (MiniVision) | https://github.com/minivision-ai/Silent-Face-Anti-Spoofing                   | Модели проверки живости MiniFASNet V2 и V1SE (Apache-2.0), веса PyTorch `.pth`. Берутся с закреплённого коммита `b6d5f04`, конвертируются в ONNX (`models-storage/convert_to_onnx.py`) и работают на сервере. |
| AuraFace                               | https://huggingface.co/fal/AuraFace-v1                                       | Альтернативная модель эмбеддинга, записана в реестре лицензий как запасной вариант; сейчас не используется.                                                                                                   |

## 2. Запуск моделей

| Что          | Ссылка                                                           | Что там и зачем нам                                                                                                                  |
| ------------ | ---------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------ |
| ONNX         | https://onnx.ai, https://github.com/onnx/onnx                    | Открытый формат нейросетей. Все модели проекта хранятся в нём; пакет `onnx` нужен при конвертации MiniFASNet.                        |
| ONNX Runtime | https://onnxruntime.ai, https://github.com/microsoft/onnxruntime | Движок запуска ONNX от Microsoft. На терминале (`onnxruntime-android`) запускает YuNet и лёгкую живость; использует XNNPACK для ARM. |
| tract        | https://github.com/sonos/tract                                   | Движок ONNX на чистом Rust от Sonos. На сервере (`biometric-worker`) запускает SFace, YuNet и MiniFASNet без нативных библиотек.     |
| PyTorch      | https://pytorch.org, https://download.pytorch.org/whl/cpu        | Нужен только разработчику: чтобы один раз переконвертировать веса MiniFASNet из `.pth` в ONNX. В продукт не входит.                  |
| OpenCV       | https://github.com/opencv/opencv                                 | Библиотека компьютерного зрения; в коде не используется, но YuNet и SFace — её модели, и их описание препроцессинга — оттуда.        |

## 3. Инфраструктура сервера

| Что           | Ссылка                                                                                                                                                                                                                      | Что там и зачем нам                                                                                              |
| ------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------- |
| NATS          | https://nats.io, https://github.com/nats-io/nats-server                                                                                                                                                                     | Шина сообщений между сервисами: запрос-ответ и JetStream (события аудита, хранилища ключей одноразовых номеров). |
| Qdrant        | https://qdrant.tech, https://github.com/qdrant/qdrant                                                                                                                                                                       | Векторная база: хранит эмбеддинги лиц и ищет похожие (1:N).                                                      |
| PostgreSQL    | https://www.postgresql.org                                                                                                                                                                                                  | Основная база: терминалы, люди (под псевдонимами), шаблоны, платежи, журнал аудита.                              |
| Prometheus    | https://prometheus.io, https://github.com/prometheus/prometheus                                                                                                                                                             | Сбор метрик сервисов и правила алертов (`deploy/observability/`).                                                |
| Grafana       | https://grafana.com/oss/grafana, https://github.com/grafana/grafana                                                                                                                                                         | Дашборды поверх метрик (`deploy/observability/grafana/`).                                                        |
| Distroless    | https://github.com/GoogleContainerTools/distroless                                                                                                                                                                          | Минимальный базовый образ без оболочки для контейнеров сервисов: меньше поверхность атаки.                       |
| Образы Docker | https://hub.docker.com/_/nats, https://hub.docker.com/_/postgres, https://hub.docker.com/r/qdrant/qdrant, https://hub.docker.com/r/prom/prometheus, https://hub.docker.com/r/grafana/grafana, https://hub.docker.com/_/rust | Официальные образы, из которых собирается и запускается стенд (`docker-compose*.yml`, `deploy/docker/`).         |

## 4. Rust: основные крейты

Полный список с версиями — `Cargo.toml`, раздел `[workspace.dependencies]`; страница любого крейта
— `https://crates.io/crates/<имя>`.

| Крейт                                         | Ссылка                                                                                                      | Зачем                                                                               |
| --------------------------------------------- | ----------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------- |
| tokio                                         | https://tokio.rs, https://github.com/tokio-rs/tokio                                                         | Асинхронный рантайм всех сервисов.                                                  |
| axum, tower, tower-http                       | https://github.com/tokio-rs/axum, https://github.com/tower-rs/tower, https://github.com/tower-rs/tower-http | HTTP-сервер gateway (API терминала, банка, админки), таймауты, слои.                |
| rustls, tokio-rustls                          | https://github.com/rustls/rustls                                                                            | TLS 1.3 и mTLS на чистом Rust; OpenSSL в проекте запрещён (`deny.toml`).            |
| rcgen, x509-parser, p12-keystore              | https://github.com/rustls/rcgen, https://github.com/rusticata/x509-parser                                   | Выпуск и разбор сертификатов (`cargo xtask pki`), контейнеры `.p12` для терминалов. |
| async-nats                                    | https://github.com/nats-io/nats.rs                                                                          | Клиент NATS.                                                                        |
| prost, prost-build                            | https://github.com/tokio-rs/prost                                                                           | Protobuf-контракты между сервисами (`proto/`).                                      |
| sqlx                                          | https://github.com/launchbadge/sqlx                                                                         | Доступ к PostgreSQL и миграции (`db/`).                                             |
| qdrant-client                                 | https://github.com/qdrant/rust-client                                                                       | Клиент Qdrant.                                                                      |
| serde, serde_json                             | https://serde.rs                                                                                            | JSON и конфигурация.                                                                |
| figment                                       | https://github.com/SergioBenitez/Figment                                                                    | Настройки сервисов из переменных `FACEPAY_*` и TOML.                                |
| tracing, tracing-subscriber, tracing-appender | https://github.com/tokio-rs/tracing                                                                         | Структурированные логи в `out/logs/`.                                               |
| prometheus-client                             | https://github.com/prometheus/client_rust                                                                   | Метрики сервисов.                                                                   |
| image                                         | https://github.com/image-rs/image                                                                           | Декодирование JPEG/PNG (фото при регистрации, контекстный кадр).                    |
| sha2, hmac, bcrypt, zeroize                   | https://github.com/RustCrypto                                                                               | Контрольные суммы моделей, подписи, ключи API банка, затирание секретов в памяти.   |
| thiserror, anyhow                             | https://github.com/dtolnay/thiserror, https://github.com/dtolnay/anyhow                                     | Ошибки библиотек и утилит.                                                          |
| time, uuid                                    | https://github.com/time-rs/time, https://github.com/uuid-rs/uuid                                            | Время в RFC 3339, идентификаторы.                                                   |
| ureq                                          | https://github.com/algesten/ureq                                                                            | HTTP-клиент gateway для API курсов валют (rustls + ring, без OpenSSL).              |
| testcontainers                                | https://github.com/testcontainers/testcontainers-rs                                                         | Сквозные тесты против настоящих NATS и PostgreSQL в Docker.                         |

## 5. Android-приложение

Полный список с версиями — `mobile-app/gradle/libs.versions.toml`.

| Что                                  | Ссылка                                                                                                  | Зачем                                                                |
| ------------------------------------ | ------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------- |
| Kotlin, Coroutines                   | https://kotlinlang.org, https://github.com/Kotlin/kotlinx.coroutines                                    | Язык приложения и асинхронность.                                     |
| Jetpack Compose, Material 3          | https://developer.android.com/develop/ui/compose                                                        | Весь интерфейс терминала.                                            |
| CameraX                              | https://developer.android.com/media/camera/camerax                                                      | Камера: превью и кадры для анализа.                                  |
| AndroidX Lifecycle, Activity         | https://developer.android.com/jetpack/androidx/releases/lifecycle                                       | Жизненный цикл экрана, ViewModel.                                    |
| Retrofit, OkHttp                     | https://github.com/square/retrofit, https://github.com/square/okhttp                                    | HTTPS-клиент к gateway, mTLS, закрепление сертификатов.              |
| ONNX Runtime Android                 | https://onnxruntime.ai/docs/get-started/with-java.html                                                  | Запуск моделей на терминале (см. раздел 2).                          |
| Timber                               | https://github.com/JakeWharton/timber                                                                   | Логи приложения.                                                     |
| Manrope                              | https://github.com/google/fonts/tree/main/ofl/manrope                                                   | Шрифт интерфейса (SIL OFL 1.1, `mobile-app/THIRD_PARTY_NOTICES.md`). |
| JUnit 4, Robolectric, MockK, Turbine | https://junit.org/junit4, https://robolectric.org, https://mockk.io, https://github.com/cashapp/turbine | Юнит-тесты и тесты экранов без устройства.                           |
| Gradle, Android Gradle Plugin        | https://gradle.org, https://developer.android.com/build                                                 | Сборка приложения.                                                   |

## 6. Инструменты разработки и проверки

| Что            | Ссылка                                             | Зачем                                                 |
| -------------- | -------------------------------------------------- | ----------------------------------------------------- |
| Rust, rustup   | https://www.rust-lang.org, https://rustup.rs       | Компилятор и закреплённый nightly для форматирования. |
| cargo-nextest  | https://nexte.st                                   | Запуск Rust-тестов в гейте.                           |
| cargo-deny     | https://github.com/EmbarkStudios/cargo-deny        | Проверка уязвимостей и лицензий зависимостей.         |
| buf            | https://buf.build, https://github.com/bufbuild/buf | Линт и форматирование Protobuf.                       |
| dprint         | https://dprint.dev                                 | Форматирование Markdown, TOML, YAML, JSON.            |
| ktlint         | https://pinterest.github.io/ktlint                 | Стиль Kotlin.                                         |
| Kover          | https://github.com/Kotlin/kotlinx-kover            | Покрытие Kotlin-кода тестами.                         |
| Docker         | https://www.docker.com                             | Стенд, сквозные тесты, нагрузочный тест.              |
| GitHub Actions | https://docs.github.com/actions                    | CI (`.github/workflows/`).                            |

## 7. Стандарты, спецификации и внешние системы

| Что                            | Ссылка                                                                                                    | Зачем                                                                                                                                                               |
| ------------------------------ | --------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| OpenAPI 3.1                    | https://spec.openapis.org/oas/v3.1.0                                                                      | Формат контрактов HTTP API (`contracts/openapi/`).                                                                                                                  |
| Protocol Buffers               | https://protobuf.dev                                                                                      | Формат сообщений между сервисами (`proto/`).                                                                                                                        |
| ISO 4217                       | https://www.iso.org/iso-4217-currency-codes.html                                                          | Коды валют (`UYU`, `USD`, `XXX`), в том числе в подсказке курса.                                                                                                    |
| ISO 8583                       | https://www.iso.org/standard/31628.html                                                                   | Банковские сообщения карточных операций; будущая связь с процессингом SM3000 (D-22, вопрос 39).                                                                     |
| RFC 3339                       | https://www.rfc-editor.org/rfc/rfc3339                                                                    | Формат времени в API и логах.                                                                                                                                       |
| TLS 1.3 (RFC 8446)             | https://www.rfc-editor.org/rfc/rfc8446                                                                    | Шифрование канала терминал — gateway (mTLS).                                                                                                                        |
| ExchangeRate-API (open access) | https://www.exchangerate-api.com/docs/free, https://open.er-api.com/v6/latest/UYU                         | Бесплатный источник курсов для подсказки на терминале (D-48): без ключа, раз в сутки, нужна подпись «Rates By Exchange Rate API», перераспространять данные нельзя. |
| Центральный банк Уругвая (BCU) | https://www.bcu.gub.uy                                                                                    | Официальные курсы валют — один из возможных источников для подсказки курса (D-48); выбор источника — вопрос к Владу.                                                |
| SM3000, API процессинга v2     | `docs/__arch__/reference/2026-11-21-sm3000-api-v2/`, `docs/__arch__/reference/2026-11-21-sm3000-iso8583/` | Материалы заказчика о процессинге; внешней публичной ссылки нет.                                                                                                    |
