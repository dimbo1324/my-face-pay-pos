# Стек проекта

Реестр всего, что проект берёт извне: языки, инструменты, библиотеки, модели, сервисы и внешние
API — название, используемая версия, сайт (откуда скачать) и исходники.

**Обязанность каждого ассистента и разработчика** (правило в `internal/ai/project/13-progress-tracking.md`):
подключили новый язык, инструмент, библиотеку, модуль, фреймворк, модель, образ или внешний API —
добавьте строку сюда; обновили версию или убрали — исправьте строку. Только эти четыре колонки, без
описаний. Источник версий — файлы проекта: `rust-toolchain.toml`, `Cargo.toml`
(`[workspace.dependencies]`), `mobile-app/gradle/libs.versions.toml`,
`mobile-app/gradle/wrapper/gradle-wrapper.properties`, `web/console/package.json`,
`docker-compose*.yml`, `deploy/docker/`, `.github/workflows/ci.yml`,
`models-storage/models.json`. Лицензии моделей —
`models-storage/README.md`, лицензии крейтов проверяет `cargo xtask deny`.

Сверено с файлами проекта 2026-12-03.

## Языки и платформы

| Название                   | Версия                                             | Сайт                                    | Исходники                                   |
| -------------------------- | -------------------------------------------------- | --------------------------------------- | ------------------------------------------- |
| Rust                       | 1.99.1; форматирование nightly-2026-11-05          | https://www.rust-lang.org/tools/install | https://github.com/rust-lang/rust           |
| Kotlin                     | 2.4.21                                             | https://kotlinlang.org                  | https://github.com/JetBrains/kotlin         |
| Java (JDK, Temurin)        | 25 (байт-код приложения — 21)                      | https://adoptium.net                    | https://github.com/adoptium/temurin-build   |
| Android SDK                | compileSdk/targetSdk 37, minSdk 29                 | https://developer.android.com/studio    | https://android.googlesource.com            |
| Python                     | 3.14.7 (скрипты моделей, сборка презентаций)       | https://www.python.org/downloads        | https://github.com/python/cpython           |
| Bash (Git Bash на Windows) | системный                                          | https://git-scm.com/downloads           | https://git.savannah.gnu.org/cgit/bash.git  |
| Protocol Buffers (protoc)  | из пакета ОС (`protobuf-compiler`)                 | https://protobuf.dev                    | https://github.com/protocolbuffers/protobuf |
| TypeScript / Node.js       | TypeScript 7.0.2, Node.js >=20.11 (`web/console/`) | https://www.typescriptlang.org          | https://github.com/microsoft/TypeScript     |

## Инструменты сборки и проверки

| Название              | Версия  | Сайт                                       | Исходники                                            |
| --------------------- | ------- | ------------------------------------------ | ---------------------------------------------------- |
| Cargo, rustup         | с Rust  | https://rustup.rs                          | https://github.com/rust-lang/cargo                   |
| cargo-nextest         | 0.9.151 | https://nexte.st                           | https://github.com/nextest-rs/nextest                |
| cargo-deny            | 0.20.2  | https://embarkstudios.github.io/cargo-deny | https://github.com/EmbarkStudios/cargo-deny          |
| buf                   | 1.75.0  | https://buf.build                          | https://github.com/bufbuild/buf                      |
| dprint                | 0.64.3  | https://dprint.dev                         | https://github.com/dprint/dprint                     |
| pnpm                  | 12.23.0 | https://pnpm.io                            | https://github.com/pnpm/pnpm                         |
| Vite                  | 8.4.0   | https://vite.dev                           | https://github.com/vitejs/vite                       |
| Biome                 | 2.6.9   | https://biomejs.dev                        | https://github.com/biomejs/biome                     |
| Vitest                | 5.1.2   | https://vitest.dev                         | https://github.com/vitest-dev/vitest                 |
| Playwright            | 1.65.1  | https://playwright.dev                     | https://github.com/microsoft/playwright              |
| Gradle                | 9.9.3   | https://gradle.org/install                 | https://github.com/gradle/gradle                     |
| Android Gradle Plugin | 9.5.3   | https://developer.android.com/build        | https://android.googlesource.com/platform/tools/base |
| ktlint                | 1.8.0   | https://pinterest.github.io/ktlint         | https://github.com/pinterest/ktlint                  |
| Kover                 | 0.9.11  | https://kotlin.github.io/kotlinx-kover     | https://github.com/Kotlin/kotlinx-kover              |
| Android Studio        | текущая | https://developer.android.com/studio       | —                                                    |
| Docker                | текущая | https://www.docker.com/get-started         | https://github.com/moby/moby                         |
| Git                   | текущая | https://git-scm.com/downloads              | https://github.com/git/git                           |
| GitHub Actions        | —       | https://docs.github.com/actions            | —                                                    |
| GitHub CLI (`gh`)     | текущая | https://cli.github.com                     | https://github.com/cli/cli                           |

## Сборка презентаций брифинга (`internal/docs/briefing/tooling/`)

| Название                   | Версия  | Сайт                                    | Исходники                                 |
| -------------------------- | ------- | --------------------------------------- | ----------------------------------------- |
| Pillow                     | 13.0.0  | https://python-pillow.org               | https://github.com/python-pillow/Pillow   |
| NumPy                      | 2.5.5   | https://numpy.org                       | https://github.com/numpy/numpy            |
| python-pptx                | 1.0.2   | https://python-pptx.readthedocs.io      | https://github.com/scanny/python-pptx     |
| lxml                       | 6.2.1   | https://lxml.de                         | https://github.com/lxml/lxml              |
| imageio-ffmpeg (и ffmpeg)  | 0.8.2   | https://pypi.org/project/imageio-ffmpeg | https://github.com/imageio/imageio-ffmpeg |
| Lucide (`lucide-static`)   | 1.86.0  | https://lucide.dev                      | https://github.com/lucide-icons/lucide    |
| sharp                      | 0.35.6  | https://sharp.pixelplumbing.com         | https://github.com/lovell/sharp           |
| Microsoft PowerPoint (COM) | текущая | https://www.microsoft.com/microsoft-365 | закрытый                                  |

## Модели и их запуск

| Название                                              | Версия                                  | Сайт                                                                         | Исходники                                                  |
| ----------------------------------------------------- | --------------------------------------- | ---------------------------------------------------------------------------- | ---------------------------------------------------------- |
| YuNet (детектор лица)                                 | `face_detection_yunet_2023mar.onnx`     | https://github.com/opencv/opencv_zoo/tree/main/models/face_detection_yunet   | https://github.com/opencv/opencv_zoo                       |
| YuNet 320 (выведена из 640 скриптом `onnx_resize.py`) | `face_detection_yunet_2023mar_320.onnx` | https://github.com/opencv/opencv_zoo/tree/main/models/face_detection_yunet   | https://github.com/opencv/opencv_zoo                       |
| SFace (эмбеддинг)                                     | `face_recognition_sface_2021dec.onnx`   | https://github.com/opencv/opencv_zoo/tree/main/models/face_recognition_sface | https://github.com/zhongyy/SFace                           |
| MiniFASNet V2 и V1SE (живость, MiniVision)            | веса 2020-07-14, коммит `b6d5f04`       | https://github.com/minivision-ai/Silent-Face-Anti-Spoofing                   | https://github.com/minivision-ai/Silent-Face-Anti-Spoofing |
| AuraFace (запасной эмбеддинг, не используется)        | v1                                      | https://huggingface.co/fal/AuraFace-v1                                       | https://huggingface.co/fal/AuraFace-v1                     |
| ONNX (формат моделей)                                 | пакет `onnx` 1.23.2                     | https://onnx.ai                                                              | https://github.com/onnx/onnx                               |
| ONNX Runtime Android                                  | 1.32.0                                  | https://onnxruntime.ai                                                       | https://github.com/microsoft/onnxruntime                   |
| tract-onnx (запуск ONNX на сервере)                   | 0.23.11                                 | https://crates.io/crates/tract-onnx                                          | https://github.com/sonos/tract                             |
| PyTorch CPU (только конвертация)                      | 2.15.0                                  | https://pytorch.org/get-started/locally                                      | https://github.com/pytorch/pytorch                         |
| NumPy (только конвертация)                            | 2.5.5                                   | https://numpy.org                                                            | https://github.com/numpy/numpy                             |

## Сервисы и образы Docker

| Название            | Версия образа                                                    | Сайт                                                      | Исходники                                                 |
| ------------------- | ---------------------------------------------------------------- | --------------------------------------------------------- | --------------------------------------------------------- |
| NATS                | `nats:2.15.2-alpine`                                             | https://nats.io                                           | https://github.com/nats-io/nats-server                    |
| Qdrant              | `qdrant/qdrant:v1.20.0`                                          | https://qdrant.tech                                       | https://github.com/qdrant/qdrant                          |
| PostgreSQL          | `postgres:18.6-alpine`                                           | https://www.postgresql.org/download                       | https://github.com/postgres/postgres                      |
| pgAudit             | `18.1` (`deploy/docker/postgres.Dockerfile`, PostgreSQL License) | https://www.pgaudit.org                                   | https://github.com/pgaudit/pgaudit                        |
| Prometheus          | `prom/prometheus:v3.16.0`                                        | https://prometheus.io/download                            | https://github.com/prometheus/prometheus                  |
| Grafana             | `grafana/grafana:13.2.5`                                         | https://grafana.com/grafana/download                      | https://github.com/grafana/grafana                        |
| node_exporter       | `prom/node-exporter:v1.12.1` (Apache-2.0)                        | https://prometheus.io/docs/guides/node-exporter           | https://github.com/prometheus/node_exporter               |
| cAdvisor            | `ghcr.io/google/cadvisor:v0.61.1` (Apache-2.0)                   | https://github.com/google/cadvisor                        | https://github.com/google/cadvisor                        |
| postgres_exporter   | `prometheuscommunity/postgres-exporter:v0.21.1` (Apache-2.0)     | https://github.com/prometheus-community/postgres_exporter | https://github.com/prometheus-community/postgres_exporter |
| NATS exporter       | `natsio/prometheus-nats-exporter:0.20.3` (Apache-2.0)            | https://github.com/nats-io/prometheus-nats-exporter       | https://github.com/nats-io/prometheus-nats-exporter       |
| Distroless          | `gcr.io/distroless/cc-debian13:nonroot`                          | https://github.com/GoogleContainerTools/distroless        | https://github.com/GoogleContainerTools/distroless        |
| Rust (образ сборки) | `rust:1.99.1-slim-trixie`                                        | https://hub.docker.com/_/rust                             | https://github.com/rust-lang/docker-rust                  |

## Rust: крейты

Страница любого крейта — `https://crates.io/crates/<имя>`.

| Название                                        | Версия                  | Сайт                              | Исходники                                           |
| ----------------------------------------------- | ----------------------- | --------------------------------- | --------------------------------------------------- |
| tokio                                           | 1.54.1                  | https://tokio.rs                  | https://github.com/tokio-rs/tokio                   |
| axum                                            | 0.8.9                   | https://docs.rs/axum              | https://github.com/tokio-rs/axum                    |
| tower / tower-http                              | 0.5.3 / 0.7.1           | https://docs.rs/tower             | https://github.com/tower-rs/tower-http              |
| rustls / tokio-rustls                           | 0.23.46 / 0.26.6        | https://docs.rs/rustls            | https://github.com/rustls/rustls                    |
| rcgen                                           | 0.14.10                 | https://docs.rs/rcgen             | https://github.com/rustls/rcgen                     |
| regex (поиск `/шаблон/` в log-terminal)         | 1.13.2                  | https://docs.rs/regex             | https://github.com/rust-lang/regex                  |
| x509-parser                                     | 0.18.1                  | https://docs.rs/x509-parser       | https://github.com/rusticata/x509-parser            |
| p12-keystore                                    | 0.4.1                   | https://docs.rs/p12-keystore      | https://github.com/ancwrd1/p12-keystore             |
| async-nats                                      | 0.53.0                  | https://docs.rs/async-nats        | https://github.com/nats-io/nats.rs                  |
| prost / prost-build / prost-types               | 0.14.6                  | https://docs.rs/prost             | https://github.com/tokio-rs/prost                   |
| sqlx                                            | 0.9.1                   | https://docs.rs/sqlx              | https://github.com/launchbadge/sqlx                 |
| qdrant-client                                   | 1.20.0                  | https://docs.rs/qdrant-client     | https://github.com/qdrant/rust-client               |
| serde / serde_json                              | 1.0.229 / 1.0.154       | https://serde.rs                  | https://github.com/serde-rs/serde                   |
| figment                                         | 0.10.19                 | https://docs.rs/figment           | https://github.com/SergioBenitez/Figment            |
| tracing / tracing-subscriber / tracing-appender | 0.1.44 / 0.3.23 / 0.2.5 | https://docs.rs/tracing           | https://github.com/tokio-rs/tracing                 |
| prometheus-client                               | 0.26.0                  | https://docs.rs/prometheus-client | https://github.com/prometheus/client_rust           |
| image                                           | 0.25.10                 | https://docs.rs/image             | https://github.com/image-rs/image                   |
| ureq                                            | 3.5.2                   | https://docs.rs/ureq              | https://github.com/algesten/ureq                    |
| clap                                            | 4.6.10                  | https://docs.rs/clap              | https://github.com/clap-rs/clap                     |
| sha2 / hmac                                     | 0.11.3 / 0.13.0         | https://docs.rs/sha2              | https://github.com/RustCrypto/hashes                |
| bcrypt                                          | 0.19.3                  | https://docs.rs/bcrypt            | https://github.com/Keats/rust-bcrypt                |
| zeroize                                         | 1                       | https://docs.rs/zeroize           | https://github.com/RustCrypto/utils                 |
| getrandom                                       | 0.4.3                   | https://docs.rs/getrandom         | https://github.com/rust-random/getrandom            |
| base64                                          | 0.23.1                  | https://docs.rs/base64            | https://github.com/marshallpierce/rust-base64       |
| thiserror / anyhow                              | 2.0.21 / 1.0.105        | https://docs.rs/thiserror         | https://github.com/dtolnay/thiserror                |
| time / uuid                                     | 0.3.55 / 1.29.3         | https://docs.rs/time              | https://github.com/time-rs/time                     |
| bytes / futures / async-trait                   | 1.12.2 / 0.3.34 / 0.1   | https://docs.rs/bytes             | https://github.com/tokio-rs/bytes                   |
| syn / proc-macro2                               | 3 / 1.0.107             | https://docs.rs/syn               | https://github.com/dtolnay/syn                      |
| testcontainers                                  | 0.28.0                  | https://docs.rs/testcontainers    | https://github.com/testcontainers/testcontainers-rs |
| tempfile                                        | 3.27.0                  | https://docs.rs/tempfile          | https://github.com/Stebalien/tempfile               |

## Android: библиотеки

| Название                              | Версия         | Сайт                                                              | Исходники                                                    |
| ------------------------------------- | -------------- | ----------------------------------------------------------------- | ------------------------------------------------------------ |
| Jetpack Compose (BOM), Material 3     | BOM 2026.09.00 | https://developer.android.com/develop/ui/compose                  | https://android.googlesource.com/platform/frameworks/support |
| AndroidX Core KTX                     | 1.19.1         | https://developer.android.com/jetpack/androidx/releases/core      | https://android.googlesource.com/platform/frameworks/support |
| AndroidX Lifecycle                    | 2.11.0         | https://developer.android.com/jetpack/androidx/releases/lifecycle | https://android.googlesource.com/platform/frameworks/support |
| AndroidX Activity Compose             | 1.13.0         | https://developer.android.com/jetpack/androidx/releases/activity  | https://android.googlesource.com/platform/frameworks/support |
| CameraX                               | 1.7.0          | https://developer.android.com/media/camera/camerax                | https://android.googlesource.com/platform/frameworks/support |
| Kotlin Coroutines                     | 1.11.0         | https://kotlinlang.org/docs/coroutines-overview.html              | https://github.com/Kotlin/kotlinx.coroutines                 |
| Retrofit (+ converter-gson)           | 3.0.0          | https://square.github.io/retrofit                                 | https://github.com/square/retrofit                           |
| OkHttp (+ mockwebserver3, okhttp-tls) | 5.5.1          | https://square.github.io/okhttp                                   | https://github.com/square/okhttp                             |
| Timber                                | 5.0.1          | https://github.com/JakeWharton/timber                             | https://github.com/JakeWharton/timber                        |
| JUnit 4                               | 4.13.2         | https://junit.org/junit4                                          | https://github.com/junit-team/junit4                         |
| Robolectric                           | 4.18.1         | https://robolectric.org                                           | https://github.com/robolectric/robolectric                   |
| MockK                                 | 1.14.12        | https://mockk.io                                                  | https://github.com/mockk/mockk                               |
| Turbine                               | 1.2.1          | https://github.com/cashapp/turbine                                | https://github.com/cashapp/turbine                           |
| AndroidX Test Core / JUnit            | 1.7.0 / 1.3.0  | https://developer.android.com/training/testing                    | https://github.com/android/android-test                      |
| Шрифт Manrope                         | variable       | https://fonts.google.com/specimen/Manrope                         | https://github.com/google/fonts/tree/main/ofl/manrope        |

## Web: библиотеки (`web/console/`)

| Название                                       | Версия                  | Сайт                         | Исходники                                                |
| ---------------------------------------------- | ----------------------- | ---------------------------- | -------------------------------------------------------- |
| React / React DOM                              | 19.3.1                  | https://react.dev            | https://github.com/facebook/react                        |
| @vitejs/plugin-react-swc                       | 4.3.3                   | https://vite.dev             | https://github.com/vitejs/vite-plugin-react-swc          |
| Tailwind CSS / @tailwindcss/vite               | 4.3.5                   | https://tailwindcss.com      | https://github.com/tailwindlabs/tailwindcss              |
| clsx / tailwind-merge                          | 2.1.1 / 3.7.1           | https://ui.shadcn.com        | https://github.com/dcastil/tailwind-merge                |
| Lucide React                                   | 1.84.0                  | https://lucide.dev           | https://github.com/lucide-icons/lucide                   |
| Fontsource Inter / JetBrains Mono (variable)   | 5.3.0                   | https://fontsource.org       | https://github.com/fontsource/font-files                 |
| Fontsource Manrope (variable, OFL-1.1)         | 5.3.0                   | https://fontsource.org       | https://github.com/fontsource/font-files                 |
| Fontsource IBM Plex Sans (variable, OFL-1.1)   | 5.3.0                   | https://fontsource.org       | https://github.com/fontsource/font-files                 |
| Fontsource Source Sans 3 (variable, OFL-1.1)   | 5.3.1                   | https://fontsource.org       | https://github.com/fontsource/font-files                 |
| Fontsource Source Code Pro (variable, OFL-1.1) | 5.3.1                   | https://fontsource.org       | https://github.com/fontsource/font-files                 |
| Fontsource Fira Code (variable, OFL-1.1)       | 5.3.0                   | https://fontsource.org       | https://github.com/fontsource/font-files                 |
| Sonner                                         | 2.0.8                   | https://sonner.emilkowal.ski | https://github.com/emilkowalski/sonner                   |
| cmdk                                           | 1.1.1                   | https://cmdk.paco.me         | https://github.com/pacocoursey/cmdk                      |
| Zustand                                        | 5.1.0                   | https://zustand.docs.pmnd.rs | https://github.com/pmndrs/zustand                        |
| TanStack Virtual / Table                       | 3.14.31 / 9.3.1         | https://tanstack.com         | https://github.com/TanStack                              |
| React Flow (`@xyflow/react`)                   | 13.0.3                  | https://reactflow.dev        | https://github.com/xyflow/xyflow                         |
| Shiki                                          | 4.6.0                   | https://shiki.style          | https://github.com/shikijs/shiki                         |
| Testing Library (`react` / `jest-dom`) / jsdom | 16.3.3 / 8.0.0 / 31.0.1 | https://testing-library.com  | https://github.com/testing-library/react-testing-library |

## Внешние API и данные

| Название                                                            | Версия              | Сайт                                          | Исходники                         |
| ------------------------------------------------------------------- | ------------------- | --------------------------------------------- | --------------------------------- |
| ExchangeRate-API, open access (курсы валют)                         | v6                  | https://www.exchangerate-api.com/docs/free    | —                                 |
| Процессинг SM3000 (заказчик)                                        | API v2, ISO 8583    | `internal/docs/reference/2026-11-21-sm3000-*` | —                                 |
| Приложение заказчика `newpos-android` (не собирается, для изучения) | архив от 2026-12-03 | `internal/docs/newpos-android.md`             | `internal/vendor/newpos-android/` |
| Центральный банк Уругвая (BCU), курсы                               | —                   | https://www.bcu.gub.uy                        | —                                 |

## Стандарты и спецификации

| Название                                       | Версия | Сайт                                             | Исходники                                    |
| ---------------------------------------------- | ------ | ------------------------------------------------ | -------------------------------------------- |
| OpenAPI                                        | 3.1.0  | https://spec.openapis.org/oas/v3.1.0             | https://github.com/OAI/OpenAPI-Specification |
| Protocol Buffers                               | proto3 | https://protobuf.dev                             | https://github.com/protocolbuffers/protobuf  |
| ISO 8583                                       | —      | https://www.iso.org/standard/31628.html          | —                                            |
| ISO 4217 (коды валют)                          | —      | https://www.iso.org/iso-4217-currency-codes.html | —                                            |
| ISO/IEC 24745 (защита биометрических шаблонов) | —      | https://www.iso.org/standard/75302.html          | —                                            |
| RFC 3339 (время)                               | —      | https://www.rfc-editor.org/rfc/rfc3339           | —                                            |
| TLS 1.3 (RFC 8446)                             | —      | https://www.rfc-editor.org/rfc/rfc8446           | —                                            |

## Инфраструктура безопасности банковского контура (Idea #7)

| Название                  | Версия | Лицензия   | Сайт                | Исходники                              |
| ------------------------- | ------ | ---------- | ------------------- | -------------------------------------- |
| OpenBao                   | 2.1.0  | MPL-2.0    | https://openbao.org | https://github.com/openbao/openbao     |
| SPIFFE / SPIRE            | 1.16.0 | Apache-2.0 | https://spiffe.io   | https://github.com/spiffe/spire        |
| Falco (`falco-no-driver`) | 0.39.2 | Apache-2.0 | https://falco.org   | https://github.com/falcosecurity/falco |
