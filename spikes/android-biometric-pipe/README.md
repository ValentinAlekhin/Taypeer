# Приватный Android key pipe — PUBLIC spike

Это архив результатов. Для повторения нужен Android-клиент и связанный с ним
стенд из ревизии `e061e96`. В текущем дереве остался самостоятельный
[Rust helper](rust-wrap/README.md) для проверки совместимости на искусственных данных.

В тестовом APK проверяли передачу дескриптора через JNI, закрытие потока,
отмену запроса, ошибки провайдера и авторизацию через Android Keystore.
Использовали выделенные эмуляторы и синтетический образец из 32 байтов `0x50`.

На 2026-10-08 `biometric-os-rust-auth-api36-16k-platform-cancel-comparison`
подтвердил 12/12. API31 ранняя отмена AndroidX (`biometric-api31-early-androidx-cancel-independent`)
остаётся FAIL; самостоятельная отмена started sensor прошла 1/1, но общий набор
нестабилен. Эти отказы сохраняются как доказательства и не считаются PASS.
Настоящий isolated UID читает granted FIFO напрямую; `/proc/self/fd` reopen
отказал с EACCES. После перехода к прямому owned duplicate реальный Native importer
прошёл 13/13 на API31 и API36/16KiB (`biometric-safe-native-fd-api31`,
`biometric-safe-native-fd-api36-16k`). Exact 32-byte EOF, неверные длина/pattern,
file/socket/writer/nonblocking refusal и сохранность original проверены внутри
отдельного isolated UID. Positive JCA и Rust-wrap → OS CryptoObject → JNI → isolated
Rust, а также отказ нового unauthenticated Cipher, дали 3/3 на обеих платформах
(`biometric-safe-native-os-auth-api31`, `biometric-safe-native-os-auth-api36-16k`).
Положительные OS-тесты не читают ключ в instrumentation-процессе.

Отдельная продуктовая QA stage `--suite biometry --authorize-public-biometry`
проверила coordinator: actual cancel/EOF/dismissal и recreation без второго
authenticate — 2/2 на API31 и API36/16KiB. После stage исходные lock-disabled
состояния восстановлены и проверены по boot-bound receipts. Этот coordinator
ещё не подключён к полному enrollment/keyed-open пути.

Стенд пока не доказывает managed-open, registry enrollment, hardware security
level или memory acceptance. Только выполненные JUnit с exact APK/source hashes
являются результатом; ранние результаты не распространяются на новый source.
