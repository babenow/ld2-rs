# AGENTS.md — правила для ИИ-агентов

Инструкции для ИИ-агентов (Codex, Claude Code, Zed AI и т.п.), работающих в репозитории `ld2-rs`.
Нормативные документы имеют приоритет: [`CONTRIBUTING.md`](./CONTRIBUTING.md) (процесс),
[`docs/tz.md`](./docs/tz.md) (ТЗ и контракт протокола), ADR — `docs/decisions/`.
Всё, что не описано здесь, — см. CONTRIBUTING.md.

---

## 1. Что это за проект

**ld2** — desktop-клиент текстовой онлайн-MMORPG на Rust + реальный сервер на PostgreSQL +
редактор контента. Один Cargo-workspace из 7 crate-ов, версии — в lockstep (сейчас `0.22.0`,
незарелизенная `v0.23.0+`). UI — [gpui](https://gpui.rs/) + Ely, единственный UI-слой (ADR-004).

```
crates/
├── ld2-protocol/    # serde-типы контракта §4 ТЗ (без UI/сети); golden-тесты в tests/
├── ld2-content/     # схема, загрузка и валидация контента (сервер + редактор)
├── ld2-core/        # ядро клиента: store/reducers, transport, l10n, config
├── ld2-client/      # desktop-клиент gpui+Ely (бинарь ld2-gpui)
├── ld2-server/      # сервер: PostgreSQL/sqlx, WS §1/§2 (бинарь ld2-server), migrations/
├── ld2-editor/      # редактор контента gpui+Ely (бинарь ld2-editor)
└── ld2-test-kit/    # тестовая поддержка: WS-харнесс, проверки, фикстуры (dev-only)
content/             # рантайм-контент: 9 JSON (locations, creatures, items, skills, …)
docs/                # tz.md, protocol.md, data-model.md, decisions/ (ADR), plans/ (PLAN-M*.md)
scripts/             # refactor-audit.sh, backup.sh, иконки, подпись, бенчи
deploy/              # server.toml для контейнера
```

## 2. Язык проекта — русский

Все коммиты (subject и body), комментарии кода (включая doc-комментарии `///`, `//!`),
описания PR, ADR и документация — **на русском языке**. Английский — только в `type`/`scope`
коммитов, служебных маркерах (`BREAKING CHANGE:`, `FR:`, `Milestone:`, `Refs:`), идентификаторах
API (`E_…`, `cmd/`, `evt/`) и названиях инструментов (CONTRIBUTING §1).

## 3. Команды (локальные проверки = CI + pre-commit)

```bash
cargo fmt --check                                            # стиль (применить: cargo fmt)
cargo clippy --workspace --all-targets -- -D warnings        # варнинги = ошибки
cargo test --workspace                                       # без БД: gated-тесты молча пропускаются
LD2_TEST_DATABASE_URL=postgres://ld2:ld2@127.0.0.1:5432/ld2_test cargo test --workspace   # полный прогон
scripts/refactor-audit.sh --verify                           # ратчет бюджета рефакторинга (RF0e)
```

- Toolchain зафиксирован в `rust-toolchain.toml` (1.100.0, rustfmt+clippy) — **не менять** без ADR.
  Если rustup не может переключиться (песочница) — `RUSTUP_TOOLCHAIN=stable` при той же версии.
- Сборка/запуск: `cargo build -p <crate>`, `cargo run -p ld2-client` (клиент),
  `cargo run -p ld2-editor` (редактор). `cargo check --workspace --all-targets` — быстрый прогон.
- Windows: `python3` в PATH нередко резолвится в заглушку WindowsApps — python-скрипты запускать
  с `%LOCALAPPDATA%\Python\bin` в начале PATH (см. `.zed/tasks.json`).

## 4. Тесты

- Тесты с PostgreSQL (сервер, e2e) включаются переменной `LD2_TEST_DATABASE_URL`; без неё они
  **молча пропускаются**. CI гоняет их только в job `server` с сервисом Postgres.
- Поднять БД для локального прогона: `docker compose up -d postgres`; создать тестовую БД
  `ld2_test` — задача «БД: тестовая ld2_test» в `.zed/tasks.json` (идемпотентный psql-сниппет).
- Новая UI-фича без reducer-теста **не мёржится** (§15.5 ТЗ).
- Golden-тесты контракта (`crates/ld2-protocol/tests/`) и wire-типы — не менять без `[tz-amend]`.

## 5. Бюджет рефакторинга (RF0e)

`scripts/refactor-budget.txt` — ратчет: лимиты строк на файл/функцию и минимумы тестов
**только уменьшаются**. Рост бюджета — блокирующий CI-gate. Перед PR с рефакторингом:
`scripts/refactor-audit.sh --verify`.

## 6. Git: ветки и коммиты

- **Git Flow:** рабочая ветка — `develop`; `main` — только релизные состояния. Ветки:
  `feature/<milestone>-<имя>` (например `feature/M4-inventory-drag`), `chore/<имя>`, `docs/<имя>`,
  `release/<X.Y.Z>`, `hotfix/<X.Y.(Z+1)>`. Ветвление от свежего `develop`; актуализация — только
  rebase, без merge-коммитов. Прямые push в `main`/`develop` и push-force — запрещены.
- **Conventional Commits:** обязателен и `type`, и `scope` (`protocol`, `content`, `core`,
  `client`, `server`, `editor`, `test-kit`, `transport`, `reducer`, `ui`, `build`, `ci`, `docs`,
  `history`, `budget`). Subject — императив, по-русски, ≤ 72 символов. В footer — `FR: ФР-11`,
  `Milestone: M6` и т.п. Примеры — CONTRIBUTING §4.
- **Протокол:** правка контракта — только PR `[tz-amend]` + ADR + обновление §4 ТЗ и golden-тестов;
  breaking — только если меняется wire-версия конверта `v`.
- **Merge:** squash в `develop`; версии всех crate-ов bump'ятся синхронно на `release/*` (lockstep);
  теги релизов `vX.Y.Z`, контрольные теги вех `m<n>-done`. `Cargo.lock` коммитится.

## 7. Секреты и конфиги

Ключи, токены, `.env*`, `*.pem`, `*.p12` **не коммитятся никогда**. Корневой `server.toml` —
не коммитится (содержит `database.url`); шаблон — `crates/ld2-server/server.example.toml`.
Dev-креды контейнера (`ld2/ld2` в `deploy/server.toml`) — учебная заготовка, не секрет.
Артефакты сборки (`target/`, `.exe`, `.dmg`, `.AppImage`) — не коммитятся.

## 8. Запуск сервера

```bash
cp crates/ld2-server/server.example.toml server.toml   # однажды, затем править database.url
cargo run -p ld2-server -- --config server.toml check  # валидация конфига
# подкоманды: migrate / seed / revert
docker compose up --build -d                           # postgres + сервер
curl http://127.0.0.1:24817/healthz                    # → 200 ok (версия контента — M27)
```

- Порт `24817`: docker-сервер и локальный сервер одновременно **не запускать**.
- Миграции — `crates/ld2-server/migrations/` (0001–0028); sqlx собирается без `DATABASE_URL`
  (runtime-запросы).
- Контент: 9 JSON в `content/` (M63: НПС/монстры — `creatures.json`), валидация — `ld2-content`; сервер поддерживает hot reload
  (poll/SIGHUP/`cmd/admin.content.reload`).
- gpui/Ely — жёсткий пин `gpui-pre =0.3.10` / `ely-gpui-component =0.1.1` (ADR-004) — не поднимать
  без обоснования.
- Windows: release-сборка клиента — GUI-приложение (подсистема windows, без консоли); перед
  пересборкой release закрыть запущенный `ld2-gpui.exe` (иначе «Отказано в доступе»).

## 9. Где искать документацию

| Документ | Когда |
|---|---|
| `docs/tz.md` | Нормативное ТЗ: ФР-01…19, §4 контракт протокола, §9 структура, §10 milestone-план |
| `docs/protocol.md` | Полный контракт «клиент ↔ сервер»: конверт, команды/события, коды ошибок, чек-листы |
| `docs/data-model.md` | Пять слоёв данных, таблицы PostgreSQL, миграции, инварианты |
| `docs/skills.md`, `character-params.md`, `professions.md` | Игровой баланс: навыки, XP, параметры, профессии |
| `docs/decisions/` | ADR-001…013 (подпись, мана/руны, Ely/gpui, auth, диалоги, сокеты, discovery…) |
| `docs/plans/M*-*.md` | Детальные планы вех (актуальные: M40, M42, M43) |
| `docs/deployment.md` | Эксплуатация сервера, конфиг-reference `server.toml` |
| `ROADMAP.md` / `HISTORY.md` / `CHANGELOG.md` | Карта версий M0–M27, дневник работ, агрегация изменений |

## 10. Короткий чек-лист агента

1. Работать в ветке от `develop`; тема ветки = тема PR (без смешивания).
2. Коммит по Conventional Commits, на русском, с обязательным scope.
3. Перед завершением: `cargo fmt --check`, clippy `-D warnings`, тесты (с БД — при поднятой
   `ld2_test`), `scripts/refactor-audit.sh --verify` — всё зелёное локально.
4. Не трогать: `rust-toolchain.toml`, `docs/tz.md` (без `docs/…` + `[tz-amend]`), golden-тесты,
   бюджет рефакторинга, секреты.
5. Изменение контракта/баланса — синхронно обновлять `docs/protocol.md`/ТЗ, ADR при необходимости.
