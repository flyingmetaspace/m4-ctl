# Momentum 4 Control

[English version](README.md)

Неофициальное приложение для управления **Sennheiser MOMENTUM 4** по Classic
Bluetooth SPP (RFCOMM) и протоколу GAIA3. Нативное ядро на **Rust**, интерфейс на
**Tauri**, одна кодовая база для **Windows, macOS и Linux**.

Без облака, аккаунта и телеметрии. Приложение общается с наушниками напрямую.

## Скачать — v1.1.0

Файлы лежат на [странице релизов](https://github.com/flyingmetaspace/m4-ctl/releases/latest).

| Платформа | Файлы |
| --- | --- |
| Windows 10/11 x64 | `MOMENTUM-4-Control-1.1.0-windows-x64-setup.exe` (установщик), `…-m4ctl.exe` |
| macOS 12+ Apple Silicon | `MOMENTUM-4-Control-1.1.0-macos-arm64.dmg` |
| macOS 12+ Intel | `MOMENTUM-4-Control-1.1.0-macos-x64.dmg` |
| Linux x64 | `MOMENTUM-4-Control-1.1.0-linux-x64.AppImage`, `…-linux-x64.tar.gz` (портативный) |
| Linux arm64 | `MOMENTUM-4-Control-1.1.0-linux-arm64.AppImage`, `…-linux-arm64.tar.gz` (портативный) |

Сборки не подписаны. Windows SmartScreen предупредит при первом запуске; на macOS
откройте через правую кнопку → **Открыть** (или
`xattr -dr com.apple.quarantine "/Applications/MOMENTUM 4 Control.app"`).
При первом запуске macOS спросит доступ к Bluetooth — разрешите.

## Возможности

- Автоподключение к сопряжённым наушникам Sennheiser.
- Шумоподавление: Adaptive, Custom и Off, сила ANC, защита от ветра (выкл.,
  макс., авто), прозрачность и пауза при прозрачности.
- Эквалайзер: 5 полос на «своих» частотах наушников, усиление баса, режим звука
  и пресеты (встроенные и свои).
- Проверка звука: сравнение ±2 дБ по диапазонам на своей музыке.
- Поведение: определение на голове, умная пауза, сенсорное управление,
  автоответ, Comfort Call, тоны/голос, автовыключение.
- Список мультипоинт-устройств и подключение сопряжённого устройства.
- Переименование наушников.
- Sound zones: применяют EQ-пресет при входе в сохранённое место (только локально).
- Управление из трея, закрытие в трей, единственный экземпляр, восстановление
  после сна.
- Экспорт диагностики с замаскированными Bluetooth-адресами.
- Командная строка `m4ctl` для скриптов и горячих клавиш.

Изменения сохраняются в наушниках и в основном переживают выключение.

## Поддержка платформ

| Платформа | Поиск устройств | Транспорт |
| --- | --- | --- |
| Windows | перечисление WinRT Bluetooth | WinRT RFCOMM (`Devices.Bluetooth.Rfcomm`) |
| macOS | `IOBluetoothDevice.pairedDevices` (с запасным списком недавних) | RFCOMM через `IOBluetooth` на отдельном потоке с `CFRunLoop` |
| Linux | BlueZ D-Bus `org.bluez.Device1` | клиентский профиль `org.bluez.Profile1` для GAIA UUID |

UUID сервиса GAIA (`a2129ff3-081b-4c45-8afe-469d9c4842ec`) резолвит сама
платформа, жёстко заданного RFCOMM-канала нет.

## Требования

- Наушники сопряжены в системных настройках Bluetooth.
- Windows 10/11, macOS 12+ или Linux с BlueZ 5 и запущенным `bluetoothd`.
- На Linux нужны WebKitGTK 4.1 и GTK 3 из дистрибутива: ни AppImage, ни
  портативный архив их не содержат. Linux-сборки рассчитаны на glibc 2.39
  (Ubuntu 24.04), поэтому на более старом дистрибутиве нужно собрать из исходников.
- Для сборки: Rust 1.89+, Node.js 20+ и платформенный webview.

## Установка

**Windows.** Запустите установщик. Он ставится в профиль пользователя без прав
администратора, создаёт ярлык в меню «Пуск» и деинсталлятор.

**macOS.** Откройте `.dmg`, перетащите **MOMENTUM 4 Control** в «Программы» и
запустите. Разрешите доступ к Bluetooth.

**Linux (AppImage).**

```bash
chmod +x MOMENTUM-4-Control-1.1.0-linux-x64.AppImage
./MOMENTUM-4-Control-1.1.0-linux-x64.AppImage
```

Для AppImage нужен FUSE 2. Если его нет, поставьте `libfuse2t64` (Ubuntu 24.04)
или `libfuse2` либо запустите файл с `--appimage-extract-and-run`. Сборка
сделана на Ubuntu 24.04 и требует glibc 2.39 или новее.

**Linux (портативный архив).**

```bash
tar -xzf MOMENTUM-4-Control-1.1.0-linux-x64.tar.gz
cd MOMENTUM-4-Control-1.1.0-linux-x64
./momentum-control
```

Положите `momentum-control` и `m4ctl` в `PATH`, при желании установите
`momentum-control.desktop` и `momentum-control.png` для пункта меню.

Пакеты для запуска: `libwebkit2gtk-4.1-0`, `libgtk-3-0t64`, `libsoup-3.0-0`,
`libayatana-appindicator3-1`. Для сборки добавьте:
`libwebkit2gtk-4.1-dev libgtk-3-dev libsoup-3.0-dev librsvg2-dev
libayatana-appindicator3-dev pkg-config build-essential`.

Сначала сопрягите наушники (настройки Bluetooth или `bluetoothctl`): приложение
не переводит наушники в режим сопряжения.

## Командная строка

`m4ctl` идёт вместе с приложением (на Windows — рядом с результатом сборки).

```bash
m4ctl status
m4ctl status --json
m4ctl battery
m4ctl mode toggle          # Прозрачность <-> ANC, удобно для горячей клавиши
m4ctl strength 80          # сила ANC, 100 = максимум
m4ctl antiwind auto
m4ctl preset Music
m4ctl eq 3.5,1,0,2,1.5
m4ctl bass on
m4ctl onhead on
m4ctl autooff 30
m4ctl rename "Мои наушники"
m4ctl peers --json
```

Все команды перечисляет `m4ctl help`.

## Разработка

```bash
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings

cd ui
npm install
npm run tauri:dev
```

`npm run tauri:dev` собирает Rust-хост, запускает Vite и открывает окно.

### Зависимости сборки для Linux

```bash
sudo apt install libwebkit2gtk-4.1-dev libgtk-3-dev libsoup-3.0-dev \
  librsvg2-dev libayatana-appindicator3-dev patchelf file pkg-config build-essential
cargo build -p m4-cli          # только CLI, без GUI-зависимостей
cd ui && npm install && npm run tauri:build
```

## Релизы

Пуш тега вида `v1.1.0` запускает `.github/workflows/build.yml` на раннерах
Blacksmith и публикует GitHub-релиз с:

- установщиком Windows (NSIS) и `m4ctl.exe`;
- macOS `.dmg`, собранным нативно на Apple Silicon и на Intel;
- `AppImage` и портативный `tar.gz` для Linux x64 и arm64.

Тот же workflow прогоняет тесты Rust и UI на каждый пуш и pull request.

## Структура проекта

```
crates/
  m4-protocol/   кадры GAIA, каталог команд, кодеки payload (без I/O)
  m4-transport/  SPP-транспорты (WinRT, IOBluetooth, BlueZ) + поиск + mock
  m4-core/       очередь, состояние, сервис транзакций, пресеты, зоны
  m4-cli/        m4ctl
ui/              React-фронтенд + хост src-tauri (Tauri v2)
docs/            заметки по протоколу
```

Модель устройства из официального приложения (`app/src/main/assets/app/m4.json`)
использована как справочник по протоколу; см. [`docs/protocol.md`](docs/protocol.md).

## Тесты

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cd ui; npm run typecheck; npm run build
```

Тесты ядра работают на скриптованном mock-транспорте: детерминированно и без
наушников.

## Ограничения

- Проверено на прошивках 3.37.3/3.38.3; другие версии доступны только для чтения,
  пока их возможности не проверены.
- Опасные команды (обновление прошивки, сброс, удаление сопряжений) заблокированы.
- Одни наушники за раз. Приложение Smart Control на телефоне использует тот же
  канал.
- Sound zones требуют провайдера геолокации; он есть только в Windows.
- Сборки macOS и Linux в этом релизе не подписаны.

## Приватность

Приложение общается с наушниками по Bluetooth и пишет настройки, пресеты и логи в
каталог данных платформы. В экспорте диагностики Bluetooth-адреса и имена
устройств маскируются. В сеть ничего не отправляется.

## Отказ от ответственности

Проект не связан с Sennheiser и Sonova. Протокол восстановлен эмпирически и может
отличаться между версиями прошивки. Используйте на свой риск.

## Лицензия

[MIT License](LICENSE)
