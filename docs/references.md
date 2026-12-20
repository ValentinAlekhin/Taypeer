# Референсы

Локальные checkout в `ref/` исключены из Git и сборки. Ни один из них не является
зависимостью Taypeer. Таблица фиксирует HEAD имеющихся копий на момент подготовки;
локальные изменения этих копий не переносятся автоматически.

| Каталог | Upstream | HEAD |
| --- | --- | --- |
| `ref/zedra` | https://github.com/tanlethanh/zedra | `35f86b4b4b33c91365e99bde399374d6b64a3bc2` |
| `ref/iroh-examples` | https://github.com/n0-computer/iroh-examples | `6a8cfcdccc6a633c5608cb25e776cb52fd509dd3` |
| `ref/keepassxc` | https://github.com/keepassxreboot/keepassxc | `4243717a0b398456ffbdeb717983bd685f583ac5` |

Чтобы воспроизвести исходную ревизию, клонировать указанный upstream в его
каталог и выполнить `git checkout --detach <HEAD>`. Для обычной сборки это не нужно.

- Zedra — reference исходной гипотезы мобильного GPUI и платформенных интеграций.
  Совместимость Kit с Android не подтверждена; текущее решение использует
  Kotlin + Compose на Android и сохраняет GPUI + Kit на macOS.
- `iroh-automerge` помогает исследовать транспорт и объединение, но не реализует
  нужные Taypeer блокировку, парольный файл, допуск и ротацию.
- KeePassXC — ориентир взаимодействия и средство проверки KDBX. Копирование кода
  требует отдельного учёта его лицензии; поведение продукта определяется spec.md.

[Каталог Lucide](../resources/lucide/README.md) содержит иконки записей.
[Значки действий](../resources/ui-icons/) сохраняют отдельные SVG-контуры
для desktop. Оба набора используют [лицензии Lucide и Feather](../resources/lucide/LICENSE)
(ISC и MIT). В наборе действий из Feather заимствованы `arrow-up`, `arrow-down`,
`image` и `link`.
[Иконка Taypeer](../resources/taypeer.png) сгенерирована с помощью image_gen.
Из неё собираются значки macOS и Linux.

Остальные источники перечислены в [спецификации](../spec.md).
