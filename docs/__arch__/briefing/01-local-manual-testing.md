# Ручное тестирование на своей машине

Цель: самому пройти весь путь «регистрация → оплата улыбкой → отказы → отзыв» на ноутбуке,
без офисного стенда и без настоящего терминала. Серверная часть — стенд FacePay в Docker
Desktop на этой же машине, терминал — эмулятор Android `POS-terminal` с веб-камерой ноутбука.

Составлено 2026-11-29. Отмечайте пункты `[x]` прямо в файле.

## Как устроен локальный прогон

```text
Эмулятор POS-terminal (веб-камера)  --mTLS, 10.0.2.2:8443-->  gateway  --NATS-->  worker / identity / audit / payment-adapter
                                                                           \--> PostgreSQL, Qdrant
Ноутбук: консоль 127.0.0.1:8086, экран банка 127.0.0.1:8085, Grafana 127.0.0.1:3000
```

`10.0.2.2` — так эмулятор видит ноутбук. Сервер сам считает эталонный вектор и проверяет
живость; терминал находит лицо, выбирает кадр и ловит улыбку.

## Где вводить команды

- Все команды в этом документе — для **PowerShell**, из корня проекта.
- `deploy/stand/facepay-stand` — bash-скрипт: PowerShell сам его не выполнит (молча вернёт
  приглашение). Поэтому он запускается через bash из Git полным путём
  (`C:\Program Files\Git\bin\bash.exe`). Просто `bash` может оказаться bash из WSL.
- Слово ЗАГЛАВНЫМИ в команде (например `НОМЕР`) замените своим значением.
- Один раз после клонирования или чистки проекта поставьте git-хуки:
  ```powershell
  cargo xtask install-hooks
  ```

## 0. Подготовка (один раз)

- [x] Запущен Docker Desktop (значок кита «Engine running»).
- [x] Инструменты на месте:
  ```powershell
  cargo xtask doctor
  ```
  Ошибок нет; предупреждения про необязательные инструменты допустимы.
- [x] Свободно ~15 ГБ на диске (образы, модели, тома).
- [x] Если раньше был стенд, а `out/stand/stand.env` удалён, а тома Docker остались, `up`
      упадёт с «password authentication failed». Тогда тома нужно удалить сознательно
      (данные стенда пропадут):
  ```powershell
  docker compose -p facepay-stand down
  docker volume ls -q --filter label=com.docker.compose.project=facepay-stand | ForEach-Object { docker volume rm $_ }
  ```
  Предупреждение «No resource found» и пустой вывод означают, что удалять нечего.

## 1. Поднять стенд

- [x] Стенд с адресами для эмулятора и для браузера (20–30 минут в первый раз: образы,
      модели, сертификаты, миграции):
  ```powershell
  & "C:\Program Files\Git\bin\bash.exe" deploy/stand/facepay-stand up --host 10.0.2.2 --host localhost
  ```
- [x] Все контейнеры запущены и здоровы:
  ```powershell
  & "C:\Program Files\Git\bin\bash.exe" deploy/stand/facepay-stand status
  ```
  Ожидается: gateway, biometric-worker, identity-service, audit-service, payment-adapter, NATS,
  PostgreSQL, Qdrant, Prometheus, Grafana и четыре экспортёра — `Up (healthy)`.
- [x] Секреты появились в `out/stand/stand.env`, сертификаты — в `out/pki/`. Файлы никому не
      пересылать и в git не добавлять (они git-ignored).

## 2. Идентичность терминала и APK

- [x] Выпустить сертификат терминала, которому разрешена регистрация людей:
  ```powershell
  & "C:\Program Files\Git\bin\bash.exe" deploy/stand/facepay-stand terminal pos-1-enroll --enroll
  ```
  Появятся `out/pki/terminal-pos-1-enroll.p12` и `out/pki/terminal-pos-1-enroll.p12.password`.
- [x] (по желанию) Второй терминал только для оплаты — чтобы проверить отказ в регистрации:
  ```powershell
  & "C:\Program Files\Git\bin\bash.exe" deploy/stand/facepay-stand terminal pos-1
  ```
- [x] Собрать debug-APK, который звонит на `10.0.2.2:8443` (5–10 минут):
  ```powershell
  & "C:\Program Files\Git\bin\bash.exe" deploy/stand/facepay-stand apk --host 10.0.2.2
  ```
  APK лежит в `dist/stand/facepay-pos-10.0.2.2-<время>.apk`.

## 3. Эмулятор

- [x] Запустить эмулятор с веб-камерой на обеих камерах (PowerShell):
  ```powershell
  & "$env:LOCALAPPDATA\Android\Sdk\emulator\emulator.exe" -avd POS-terminal -camera-back webcam0 -camera-front webcam0
  ```
- [x] Эмулятор загрузился, `adb devices` показывает `emulator-5554 device`.
- [x] Установить самый свежий APK из `dist/stand/`:
  ```powershell
  adb install -r (Get-ChildItem dist/stand/*.apk | Sort-Object LastWriteTime | Select-Object -Last 1).FullName
  ```
- [x] Положить в приложение сертификат терминала (из корня проекта):
  ```powershell
  adb push out/pki/terminal-pos-1-enroll.p12 /data/local/tmp/dev-terminal.p12
  adb push out/pki/terminal-pos-1-enroll.p12.password /data/local/tmp/dev-terminal.p12.password
  adb shell run-as com.company.pos cp /data/local/tmp/dev-terminal.p12 files/dev-terminal.p12
  adb shell run-as com.company.pos cp /data/local/tmp/dev-terminal.p12.password files/dev-terminal.p12.password
  adb shell rm /data/local/tmp/dev-terminal.p12 /data/local/tmp/dev-terminal.p12.password
  adb shell am force-stop com.company.pos
  adb shell am start -n com.company.pos/.MainActivity
  ```
- [x] При первом запуске разрешить приложению камеру.
- [x] Импорт прошёл: в логах есть строка `dev terminal certificate imported into the keystore`:
  ```powershell
  cargo xtask android-logs
  ```
  Логи — в `out/logs/android/`.
- [x] Если картинки с камеры нет: в эмуляторе Extended controls (…) → Camera → Front/Back →
      `Webcam0`.

## 4. Готовность смены

- [x] Шестерёнка → **Готовность смены** → **Проверить**. Ждать до 12 секунд.
- [x] Связь и mTLS — зелёная: оба сертификата ~365 дней, терминал допущен.
- [x] Часы — расхождение несколько секунд.
- [x] Камера открылась.
- [x] Звук: прозвучала тестовая фраза.
- [x] Ожидаемые замечания на эмуляторе (это нормально): модель YuNet медленная (> 400 мс на
      эмуляции x86) и «модели живости нет на терминале — живость решает сервер».
- [x] Итог «Готов, есть замечания». «Не готов» — открыть строку с ошибкой и разобраться до
      следующего шага.

## 5. Наблюдение со стороны сервера (открыть до тестов)

- [x] Операторская консоль: `http://127.0.0.1:8086` — сервисы, логи, трассы запросов терминала.
  ```powershell
  & "C:\Program Files\Git\bin\bash.exe" deploy/stand/facepay-stand log-terminal on
  ```
- [x] Экран банка-симулятора: `http://127.0.0.1:8085` — балансы и последние операции.
- [x] Grafana: `http://127.0.0.1:3000`, логин и пароль — `GRAFANA_ADMIN_USER` /
      `GRAFANA_ADMIN_PASSWORD` из `out/stand/stand.env`; дашборды «FacePay / …» и
      «FacePay / Hardware».

## 6. Регистрация

- [x] Шестерёнка → **Оператор: регистрация** (есть только в debug-сборке).
- [x] Отметить «Клиент согласен», смотреть в камеру ровно, свет спереди.
- [x] Результат: «Зарегистрирован. Номер: …XXXX». **Записать номер** — понадобится для отзыва.
- [x] Время от нажатия до ответа меньше 10 секунд (критерий MVP №1).
- [x] Повторная регистрация того же лица → «Это лицо уже зарегистрировано».
- [ ] (если выпускали `pos-1`) С сертификатом `pos-1` регистрация → «Этому терминалу регистрация
      не разрешена». Для этого нужно положить его `.p12` вместо `pos-1-enroll` (шаг 3).

## 7. Оплата улыбкой

Перед серией оплат включите отметку сессии, чтобы потом получить отчёт по порогам (шаг 11):

```powershell
& "C:\Program Files\Git\bin\bash.exe" deploy/stand/facepay-stand mark genuine
```

- [x] Ввести сумму → **Оплатить лицом**.
- [x] Терминал узнаёт лицо и просит «Улыбнитесь, чтобы оплатить» (и говорит это голосом).
- [x] Начать с нейтрального лица, затем улыбнуться → оплата проходит.
- [x] На экране банка (8085) баланс уменьшился, в журнале новая продажа.
- [x] В консоли (8086) видна трасса: gateway → worker → identity → audit → payment-adapter.
- [x] **Отменить платёж** на экране результата → на экране банка операция отменена, деньги
      вернулись.
- [x] Повторить 5–10 оплат; отмечать, сколько раз улыбку узнали с первого раза.

## 8. Без улыбки — отказ

- [x] Начать оплату и не улыбаться 15 секунд → «Улыбка не распознана. Деньги не списаны».
- [x] На экране банка новой продажи нет.

## 9. Атаки — отказ

```powershell
& "C:\Program Files\Git\bin\bash.exe" deploy/stand/facepay-stand mark screen
```

- [x] Фото зарегистрированного лица на экране телефона (яркость на максимум) перед веб-камерой →
      отказ «Не удалось подтвердить присутствие», списания нет.
- [ ] (по желанию) Распечатка фото → отказ. Перед этим:
  ```powershell
  & "C:\Program Files\Git\bin\bash.exe" deploy/stand/facepay-stand mark print
  ```
- [ ] (по желанию) Другой, не зарегистрированный человек → «Мы вас не нашли». Перед этим:
  ```powershell
  & "C:\Program Files\Git\bin\bash.exe" deploy/stand/facepay-stand mark impostor
  ```
- [x] Закончить отметки:
  ```powershell
  & "C:\Program Files\Git\bin\bash.exe" deploy/stand/facepay-stand mark end
  ```

## 10. Отзыв биометрии

- [x] Список людей, зарегистрированных этим терминалом (без имён, только хвосты id):
  ```powershell
  & "C:\Program Files\Git\bin\bash.exe" deploy/stand/facepay-stand revoke pos-1-enroll --list
  ```
- [x] Отозвать по номеру из шага 6:
  ```powershell
  & "C:\Program Files\Git\bin\bash.exe" deploy/stand/facepay-stand revoke pos-1-enroll НОМЕР
  ```
  Команда сама проверяет: пользователь `erased`, векторов не осталось, событие аудита пришло.
- [x] Оплата лицом этим человеком → «Мы вас не нашли» (критерий MVP №6).

## 11. Отчёты и проверки после прогона

- [x] Отчёт по порогам из отмеченных сессий:
  ```powershell
  & "C:\Program Files\Git\bin\bash.exe" deploy/stand/facepay-stand calibrate
  ```
  Файл `out/reports/calibration-<время>.md`. Меньше 20 попыток в группе — отчёт это отметит.
- [x] Время «улыбка → ответ» (медиана и p90):
  ```powershell
  cargo xtask android-logs
  cargo xtask demo-timing
  ```
  На эмуляторе цель < 1 с не показательна: детектор там в разы медленнее, чем на терминале.
- [x] Аудит: в консоли (8086) у каждой регистрации, оплаты, отказа и отзыва есть событие аудита.
      Проверка хеш-цепочки (`cargo xtask audit-verify`) требует отдельной роли с правом чтения
      аудита (`FACEPAY_AUDIT_CHAIN__DATABASE_URL`) — в локальном прогоне её можно пропустить.
- [x] Логи стенда сохранить:
  ```powershell
  & "C:\Program Files\Git\bin\bash.exe" deploy/stand/facepay-stand logs --save
  ```
- [x] Проверить, что в логах нет картинок, векторов и имён (быстрый поиск):
  ```powershell
  Get-ChildItem out\logs -Recurse -Include *.jsonl,*.log | Select-String -Pattern '"embedding"\s*:\s*\[' -List
  ```
  Ожидается пустой вывод.

## 12. Пороги (если отказы не те)

Пороги — в `out/stand/stand.env`. После правки поднимите стенд снова (пересборки нет):

```powershell
& "C:\Program Files\Git\bin\bash.exe" deploy/stand/facepay-stand up --host 10.0.2.2 --host localhost
```

| Симптом                              | Что крутить                                         |
| ------------------------------------ | --------------------------------------------------- |
| Живой человек получает отказ живости | `FACEPAY_LIVENESS_THRESHOLD` ниже (сейчас `0.8`)    |
| Фото проходит                        | `FACEPAY_LIVENESS_THRESHOLD` выше                   |
| Свой не узнаётся                     | `FACEPAY_MATCH_THRESHOLD` ниже (сейчас `0.40`)      |
| Чужой узнаётся                       | `FACEPAY_MATCH_THRESHOLD` выше — сразу остановиться |
| Улыбку не ловит / ловит без улыбки   | настройки терминала → «Чувствительность к улыбке»   |

Веб-камера ноутбука хуже камеры терминала: отказ живости на эмуляторе — ещё не повод менять
порог; окончательные значения подбираются на NEW9220 (см. «Первый бенчмарк»).

## 13. Завершение

- [ ] Записать итоги: сколько регистраций, оплат, отказов, атак; выбранные пороги; замечания.
- [ ] Остановить стенд (тома и данные сохранятся):
  ```powershell
  & "C:\Program Files\Git\bin\bash.exe" deploy/stand/facepay-stand down
  ```
- [ ] Удалить локальные копии `.p12`, если копировали их куда-то кроме `out/pki/`.

## Если что-то не так

| Что видно                                   | Что делать                                                                             |
| ------------------------------------------- | -------------------------------------------------------------------------------------- |
| «Сервис недоступен» на терминале            | `facepay-stand status`; «Готовность смены» → строка связи; в APK адрес `10.0.2.2`      |
| Готовность: «терминал не зарегистрирован»   | повторить `facepay-stand terminal pos-1-enroll --enroll`, затем импорт `.p12` заново   |
| Готовность: «нет сертификата терминала»     | импорт `.p12` не прошёл: `cargo xtask android-logs`, искать `dev terminal certificate` |
| «Часы терминала неверны»                    | в эмуляторе включить автоматическое время; перезапустить эмулятор                      |
| `up` падает: password authentication failed | потерян `stand.env` при живых томах — раздел 0, последний пункт                        |
| Чёрный экран камеры                         | Extended controls → Camera → Webcam0; закрыть другие программы, занявшие веб-камеру    |
| Порт 8086/8080 занят                        | не запускать параллельно `cargo xtask log-terminal` и стенд с другим log-terminal      |
