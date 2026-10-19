# Taypeer

Локальный менеджер паролей одного человека для macOS 15+ Apple Silicon,
Android 12+ ARM64 и Linux x86_64 (NixOS/niri/Wayland). [Продуктовые требования](spec.md).

Название продукта — **Taypeer**, расширение БД — `.taypeer`.
Корневая папка локального проекта и папка `wireframes/` не переименованы.
Исторические отчёты и доказательства в `spikes/` сохраняют прежнее имя;
байтовые метки исследовательского криптопротокола не меняются при ребрендинге.

**Стадия:** общий Rust runtime, desktop UI для macOS/Linux и Android UI
для кандидата первого стабильного формата (схема 1). Клиенты используют отдельный процесс на БД;
состав доступных действий и незакрытая приёмка различаются по платформам.
[Запуск macOS](docs/demo.md), [Linux](docs/linux.md), [состояние desktop UI](docs/macos-ui.md).
[Решение по исследованиям](spikes/README.md) разрешает этот этап;
[незакрытые проверки](docs/roadmap.md#безопасность-и-платформенная-приёмка)
остаются обязательными до настоящих паролей.

## Начать разработку

Нужны Rust через rustup и pnpm **10.17.1**. `rust-toolchain.toml` выбирает
проверенный в macOS-стенде Rust **1.97.1** с rustfmt и Clippy.
pnpm устанавливает проектный Node.js **22.22.3** по lockfile.
Команда разработки использует Python 3.9+ и его стандартную библиотеку.
Сценарные тесты дочерних процессов также используют stdlib и только публичные
искусственные данные; дополнительные требования специализированных workflows
описаны в их runbooks.

```sh
pnpm install --frozen-lockfile
python3 scripts/dev.py arch dev
python3 scripts/dev.py run desktop
python3 scripts/dev.py check rust --package taypeer-core
```

На машине владельца используй `rtk proxy python3 scripts/dev.py …`.
Перед каждой задачей сначала проверь архитектурное влияние; порядок описан
в [AGENTS.md](AGENTS.md). CLI без команды показывает справку; глобальный
`--dry-run` перед командой печатает её шаги без выполнения.

Проверку выбирают явно: `check docs`, `check arch`, `check tools`, `check rust`,
`check desktop`, `check fuzz` или `check linux-package [PATH]`. У Rust можно
повторять `--package NAME`, у desktop выбирать `--suite components`, `appview`
или `smoke`. Документация и макеты не требуют полного Rust-прогона.
Правила выбора — в [taypeer-dev](.agents/skills/taypeer-dev/SKILL.md),
состав наборов — в [документации проверок](docs/testing.md#общая-проверка-проекта).

`check full` нужен для CI, общих зависимостей, toolchain, межкомпонентных
Rust-контрактов и исполняемого инструментария разработки. Он проверяет LikeC4,
ссылки, инструменты, Rustdoc, сборку, поведенческие тесты Rust, desktop
AppView-сценарии на macOS/Linux и конечный `--smoke-test` без открытия окна.
После загрузки зависимостей явный офлайн-режим Rust:
`CARGO_NET_OFFLINE=true python3 scripts/dev.py check full`.
[CI](.github/workflows/ci.yml) настроен на macOS и Ubuntu,
сохранение сборки архитектуры, production Nix-пакет и Windows storage job.
Нативная приёмка платформ и проверки безопасности учитываются
[отдельно](docs/testing.md).

Сборка и запуск: `build desktop [--release]`, `run desktop -- ARGS`,
`build macos [--release]` / `run macos` для подписанного bundle и
`build linux` / `run linux` для Nix. Группы `arch`, `design`, `android` и
`ui compare` вызывают Python API специализированных инструментов;
их требования и проверки сохранены. `scripts/dev.py` — точка входа, логика
проверок, упаковки, кэшей и платформенных сборок находится в
[`scripts/taypeer_dev/`](scripts/taypeer_dev/). Shell-скрипты проекта заменены
Python-модулями; штатные Gradle wrappers сохранены.
CLI не устанавливает зависимости автоматически. Подготовка локальной подписи —
`setup macos-signing`, PUBLIC corpus — `fixtures create-corpus OUTPUT`;
привилегированный Linux replay — отдельный `check power-cut`.

## Кэши сборки

В обычных Rust-сборках отключены debug-символы и incremental-кэш; зависимости
переиспользуются, изменённые локальные crates пересобираются полностью.
Параллелизм сборки и тестов сохраняется. Изолированный `fuzz/` задаёт такой же
development-профиль отдельно; release и sanitizer-профили не изменены.

Из корня checkout на macOS/Linux:

```sh
python3 scripts/dev.py cache report  # размеры и preview, без удаления
python3 scripts/dev.py cache check   # код 1 при Cargo-кэшах свыше 25 ГиБ
python3 scripts/dev.py cache clean   # разрешённая очистка при остановленных сборках
```

Очистка удаляет только перечисленные incremental-кэши и результаты старых spike.
Во время активной сборки отчёт размеров приблизителен: исчезнувшие временные
файлы пропускаются, остальные ошибки чтения остаются ошибками.
SDK/AVD, Gradle, основной `target/deps`, release, корпуса, профили и QA evidence
сохраняются. Проверки активных процессов, symlink и tracked-файлов ограничивают
очистку; проверка процессов предварительная, поэтому новые сборки и QA во время
неё не запускают. Полный check выводит отчёт, а обслуживание координируется по
[правилам агентов](AGENTS.md#сборки-и-место-на-диске).

## Навигация

| Источник | Назначение |
| --- | --- |
| [Архитектура](docs/architecture.md) | Просмотр LikeC4, карта представлений, принципы и владение документацией |
| [Скилл Rust](.agents/skills/taypeer-rust/SKILL.md) | Обязательные правила работы, декомпозиция, идиомы Rust и критерии ревью |
| [Команда разработки](.agents/skills/taypeer-dev/SKILL.md) | Выбор проверок, сборка, запуск и специализированные workflows |
| [Спецификация](spec.md), [словарь](CONTEXT.md) | Требования и термины |
| [Данные](docs/data-model.md), [совместимость](docs/compatibility.md) | Точные инженерные контракты |
| [macOS UI и headless smoke](docs/demo.md) | Запуск, файловые сценарии и границы реализации |
| [Roadmap](docs/roadmap.md), [проверки](docs/testing.md) | Следующие работы и способы приёмки |
| [Исследования](spikes/README.md), [референсы](docs/references.md) | Решения, доказательства и ревизии |
| [Wireframes](wireframes/README.md) | Макеты и правила композиции UI |
| [Fixtures](tests/fixtures/README.md) | Искусственные тестовые данные |

`ref/` исключён из Git и не нужен для сборки. Временные БД и ключи хранятся
в исключённом из Git `local-data/`; результаты генерации архитектуры — в `artifacts/`.
Лицензия собственного кода пока не выбрана; сторонние лицензии и атрибуция сохраняются.

## Платформы и runtime

Desktop и Android используют общий Rust runtime и отдельный процесс БД.
[Контракт и текущие ограничения](docs/runtime.md). Пользовательского CLI нет.

Новые профили используют переносимые зашифрованные credentials без обращения
к системному хранилищу при обычном входе. Первая разблокировка каждой БД после
перезапуска активирует обмен; последующая блокировка сохраняет ciphertext-обмен.
Старые профили и dev-файлы не импортируются автоматически. Windows поддерживается
на уровне библиотеки хранения; клиент для Windows в этот этап не входит.

Linux (NixOS x86_64, Wayland): `nix build path:.#taypeer`, `nix run path:.#`.
`nix develop path:.` предоставляет библиотеки GUI и инструменты разработки.
Профиль, desktop-интеграция и незакрытые проверки описаны в [docs/linux.md](docs/linux.md).
