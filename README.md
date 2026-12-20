# Taypeer

Локальный менеджер паролей одного человека для macOS 15+ Apple Silicon,
Android 12+ ARM64 и Linux x86_64 (NixOS/niri/Wayland). [Продуктовые требования](spec.md).

Название продукта — **Taypeer**, расширение БД — `.taypeer`.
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

Установи Python 3.9+ и Rust через rustup. [rust-toolchain.toml](rust-toolchain.toml)
выбирает Rust **1.100.1** с rustfmt и Clippy. Для проверки ссылок в Markdown
нужен pnpm **10.17.1**, он установит проектный Node.js **22.22.3**.

```sh
python3 scripts/dev.py run desktop
python3 scripts/dev.py check rust --package taypeer-core
pnpm install --frozen-lockfile
python3 scripts/dev.py check docs
```

CLI без команды показывает справку. Глобальный `--dry-run` печатает шаги
без выполнения. На машине владельца используй `rtk proxy python3 scripts/dev.py …`.

| Задача | Команда после `python3 scripts/dev.py` |
| --- | --- |
| Проверить документацию или инструменты | `check docs`, `check tools` |
| Проверить Rust или корпус fuzz | `check rust [--package NAME]`, `check fuzz` |
| Проверить desktop | `check desktop` или отдельный `--suite components`, `appview`, `smoke` |
| Собрать или запустить desktop | `build desktop [--release]`, `run desktop -- ARGS` |
| Собрать подписанный macOS bundle | `build macos [--release]` |
| Собрать и проверить Nix-пакет | `build linux`, `check linux-package [PATH]` |
| Проверить Android | `android host`, `android test`, `android visual` |

В [правилах работы](AGENTS.md#проверки) описано, когда нужен `check full`. В [CI](.github/workflows/ci.yml) он запускается
на macOS и Ubuntu. Nix-пакет и библиотека хранения Windows проверяются отдельно.
[Документация проверок](docs/testing.md#общая-проверка-проекта) описывает
состав наборов и границы нативной приёмки.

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
| [Архитектура](docs/architecture.md) | Границы компонентов, хранение и обмен |
| [AGENTS.md](AGENTS.md) | Общие правила и инструкции по модулям |
| [Спецификация](spec.md), [словарь](CONTEXT.md) | Требования и термины |
| [Данные](docs/data-model.md), [совместимость](docs/compatibility.md) | Точные инженерные контракты |
| [macOS UI и headless smoke](docs/demo.md) | Запуск, файловые сценарии и границы реализации |
| [Roadmap](docs/roadmap.md), [проверки](docs/testing.md) | Следующие работы и способы приёмки |
| [Исследования](spikes/README.md), [референсы](docs/references.md) | Решения, доказательства и ревизии |
| [Fixtures](tests/fixtures/README.md) | Искусственные тестовые данные |

`ref/` исключён из Git и не нужен для сборки. Временные БД и ключи хранятся
в исключённом из Git `local-data/`. Результаты проверок находятся в `artifacts/`.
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
