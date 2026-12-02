---
name: ld2-workflow
description: "Рабочий процесс ld2-rs для старта фичи, багфикса и релиза: интервью и критерии готовности, ветка по Git Flow, проверки fmt/clippy/tests/refactor-audit, CHANGELOG и HISTORY, PR и тег vX.Y.Z. Использовать, когда просят начать фичу или веху, исправить баг или регрессию, подготовить или выпустить релиз, а также когда задачу нужно провести от плана до PR по правилам репозитория."
whenToUse: "«начни фичу», «сделай M54…», «исправь баг», «падает тест», «готовь релиз», «выпусти v0.23.0», «hotfix»."
---

# ld2-workflow — фича, багфикс, релиз

Навык ведёт задачу по процессу репозитория `ld2-rs`. Нормативные источники — `AGENTS.md`,
`CONTRIBUTING.md`, `docs/tz.md`; при расхождении они важнее этого файла.

**Сначала интервью, потом действия.** Не начинай с кода, ветки или коммита, пока не согласованы
режим, цель и границы. Вопросы задавай одним блоком (3–5 штук) с предлагаемым ответом по
умолчанию. Не спрашивай то, что уже есть в репозитории, — сначала посмотри.

## Выбор режима

| Запрос | Режим |
|---|---|
| «начни фичу», «сделай M<n>», «добавь …» | Фича |
| «исправь баг», «регрессия», «падает …» | Багфикс |
| «готовь релиз», «выпусти vX.Y.Z» | Релиз |

Если режим неочевиден — спроси. Мелкую правку (опечатка, один тест) можно вести без полного
цикла, но формат коммита, проверки и запреты ниже действуют всегда.

## 1. Интервью

Задай одним блоком:

1. Режим и цель в одном предложении.
2. Веха `M<n>` и ФР/NFR — или «вне плана».
3. Критерии готовности: 1–3 проверяемых пункта.
4. Затронутые области/crate: `protocol`, `content`, `core`, `client`, `server`, `editor`,
   `test-kit`.
5. Ветка и база (`develop`; `main` — только hotfix/release).
6. Разрешения: push, PR, merge, tag. По умолчанию — до PR; merge и tag только после отдельного
   подтверждения.

Дальше по режиму:

- **Фича:** есть ли `docs/plans/M<n>-*.md`; нужен ли новый план; меняется ли контракт §4
  (тогда `[tz-amend]`, ADR, golden-тесты, 2 approvals).
- **Багфикс:** шаги воспроизведения, ожидаемое/фактическое, затронутая версия/коммит; это
  hotfix выпущенного `vX.Y.Z` или обычный фикс в `develop`; какой тест закрепит регрессию.
- **Релиз:** целевая версия и тип bump; диапазон изменений с последнего тега; нужен ли `rc`;
  закрывается ли веха (тег `m<n>-done`); есть ли доступ к push тега и GitHub Actions.

Перед действиями перескажи план в 3–7 пунктах и получи «да».

## 2. Preflight (до любых изменений)

```bash
git status --short
git fetch origin
git log --oneline -5
gh auth status
```

Остановись и спроси, если:

- рабочее дерево грязное — предложи commit/stash; не смешивай чужие и свои изменения;
- HEAD detached или ветка не та, что ожидается;
- `gh` не авторизован, а впереди PR.

Прочитай перед работой: `AGENTS.md`, `CONTRIBUTING.md` §3–§7, нужный `docs/plans/M*.md`,
разделы `docs/tz.md`, `docs/protocol.md` (если меняется контракт), последние записи `HISTORY.md`
и верх `CHANGELOG.md`.

Проверь БД для полного прогона:

```bash
docker compose up -d postgres
docker compose ps postgres
```

Тестовая БД — `ld2_test`, URL `postgres://ld2:ld2@127.0.0.1:5432/ld2_test`. Если Postgres
недоступен, гоняй тесты без `LD2_TEST_DATABASE_URL` и явно отметь это в PR.

## 3. Режим «Фича»

1. **Актуализируй базу.**
   ```bash
   git checkout develop && git pull --rebase
   ```
2. **Ветка.** Предложи `feature/<m>-<slug>` (CONTRIBUTING §3), например
   `feature/M54-craft-filters`. В истории репозитория встречается и `feat/<m>-<slug>` — если
   команда уже использует такой префикс, сохрани его. Имя — латиницей, через дефис.
   Проверь, что ветки ещё нет (`git branch --list`, `git ls-remote --heads origin`), затем:
   ```bash
   git checkout -b feature/M54-craft-filters
   ```
3. **План.** Составь todo из 3–7 пунктов. Сверься с `docs/plans/M<n>-*.md`. Если плана нет и
   фича крупная — предложи создать `docs/plans/M<n>-<ИМЯ>.md`; создавай только с согласия.
4. **Контракт.** Если меняются `crates/ld2-protocol` или wire-формат §4 — остановись и
   согласуй `[tz-amend]`: правка `docs/tz.md` §4, `docs/protocol.md`, golden-тесты
   `crates/ld2-protocol/tests/golden.rs`, ADR в `docs/decisions/`, 2 approvals. Без этого код
   не писать.
5. **Порядок §15 ТЗ:** `protocol → reducer/store → серверный сценарий/контент → UI → тесты`.
6. **Тесты.** UI-фича без reducer-теста не мёржится (§15.5). Геймплейная фича — e2e против
   `ld2-server`. Тесты с БД включаются только `LD2_TEST_DATABASE_URL`.
7. **Проверки** — §6 ниже, все зелёные.
8. **Документы.** Запись в `CHANGELOG.md` (в актуальную `## Unreleased` текущей версии, по
   стилю файла) и `HISTORY.md` (дата + короткий итог). Если меняется пользовательское
   поведение — обнови `docs/user-manual.md`. `ROADMAP.md`, план вехи и `TODO.md` — только если
   закрывается веха или задача была вне плана.
9. **Коммиты** — §7. Один логический шаг = один коммит; не дроби «wip».
10. **PR.** После подтверждения:
    ```bash
    git push -u origin feature/M54-craft-filters
    gh pr create --base develop --title "feat(client): …" --body-file /tmp/pr.md
    ```
    Тело PR — по шаблону §7, на русском. Верни ссылку и статус проверок. PR не мержи и ветку
    не удаляй без просьбы.

## 4. Режим «Багфикс»

1. **Воспроизведи.** Зафиксируй минимальные шаги, ожидаемое и фактическое. Если баг не
   воспроизводится — не чини «на глаз», вернись с вопросами.
2. **Сначала падающий тест** (если баг воспроизводится тестом). Добавь регрессионный тест,
   убедись, что он красный, затем чини.
3. **Классифицируй:**
   - обычный фикс → ветка от `develop`, PR в `develop`;
   - hotfix выпущенного релиза → ветка `hotfix/<X.Y.(Z+1)>` от `main`, patch-bump, PR в
     `main`, затем back-merge в `develop` (CONTRIBUTING §3.2).
4. **Ветка.** `feature/<m>-<slug>` (или `fix/<slug>`, если так принято в команде) от
   `develop`; для hotfix — `hotfix/<X.Y.(Z+1)>` от `main`. Спроси, если неясно.
5. **Минимальный диф.** Чини причину, а не симптом; никакого попутного рефакторинга. Причину
   опиши в теле коммита.
6. **Контракт.** Если без правки wire-формата не обойтись — это `[tz-amend]`-путь из §3.4,
   а не «тихая» правка.
7. **Проверки** — §6. **Документы:** запись в `CHANGELOG.md` (по стилю файла; при наличии
   подразделов — `Fixed`) и `HISTORY.md`.
8. **PR** в `develop` (hotfix — в `main`, затем в `develop`). Для hotfix тег `vX.Y.(Z+1)` —
   только после отдельного подтверждения.

## 5. Режим «Релиз»

1. **Определи версию.**
   ```bash
   git tag --sort=-v:refname | head -5
   grep -n "version" Cargo.toml
   LAST=$(git tag --sort=-v:refname | head -1)
   git log --oneline "$LAST"..develop
   ```
   Предложи bump по CONTRIBUTING §5.1: major — ломает UX/совместимость или wire-`v`;
   minor — новая фича/команды; patch — фиксы, рефакторинг, баланс. Версия workspace может
   отставать от «незарелизенной» в CHANGELOG/ROADMAP — сверь и спроси.
2. **Ветка.** `git checkout -b release/X.Y.Z develop` (от свежего `develop`).
3. **Bump lockstep.** Версия живёт в `[workspace.package]` корневого `Cargo.toml`; все crate-ы
   наследуют `version.workspace = true`. Поменяй только её, затем:
   ```bash
   cargo check --workspace
   git diff --stat Cargo.toml Cargo.lock
   ```
   Один коммит `chore(build): релиз vX.Y.Z` — версия и `Cargo.lock`; записи CHANGELOG можно
   включить в него или вынести в `docs(release): …`.
4. **CHANGELOG.** Преврати актуальную (верхнюю) `## Unreleased` текущей версии в
   `## vX.Y.Z — YYYY-MM-DD`, сохранив фактический стиль файла (сейчас — хронологические пункты;
   если секция уже разложена по `Added/Changed/Fixed/Removed`, сохрани подзаголовки).
   Исторические `## Unreleased` не трогай. Оставь пустой `## Unreleased` для следующей работы.
5. **HISTORY/ROADMAP.** Запись в `HISTORY.md`; строку версии в `ROADMAP.md` — в статус
   «выпущено»; если веха закрывается — тег `m<n>-done` на merge-коммите `develop`.
6. **Проверки** — §6 + релизная сборка:
   ```bash
   cargo build --release --locked -p ld2-client
   ```
7. **PR** `release/X.Y.Z` → `main` с описанием релизных заметок. После approval и зелёного CI
   (спроси разрешение):
   ```bash
   gh pr merge --merge   # merge-коммит, история релиза явная
   ```
   Если protection запрещает прямой merge/push — действуй через PR, не обходи защиту.
8. **Тег** (только после подтверждения):
   ```bash
   git checkout main && git pull --rebase
   git tag -a vX.Y.Z -m "релиз X.Y.Z"    # -s, если настроена подпись (ADR-001)
   git push origin vX.Y.Z
   ```
   Пуш тега запускает `.github/workflows/release.yml` (артефакты Win/macOS/Linux).
9. **Back-merge.** `release/X.Y.Z` → `develop` (PR или `git merge --no-ff`, по правам), затем
   удали ветку. Проверь:
   ```bash
   gh release view vX.Y.Z
   gh run list --workflow=release.yml --limit 1
   ```
   Убедись, что артефакты трёх ОС и `SHA256SUMS*` на месте; подпись без секретов — ad-hoc
   (dev-only), это нормально, но отметь в отчёте.

## 6. Обязательный gate

```bash
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
LD2_TEST_DATABASE_URL=postgres://ld2:ld2@127.0.0.1:5432/ld2_test cargo test --workspace
scripts/refactor-audit.sh --verify
```

- Без БД: `cargo test --workspace`; gated-тесты молча пропускаются — напиши это в PR.
- Если rustup не переключается на зафиксированный toolchain — `RUSTUP_TOOLCHAIN=stable` при
  той же версии.
- Рефакторинг: бюджет `scripts/refactor-budget.txt` не должен расти; рост — блокер.
- Перед PR: `git diff --check`, `git status --short` — нет секретов, `target/`, `.exe/.dmg`,
  `server.toml`.
- Красный CI — блокер; не мержить и не тегировать.

## 7. Коммиты и PR

Формат — Conventional Commits, русский, обязательный scope:

```
feat(client): фильтр «Избранное» в окне крафта

Почему и что изменилось — коротко, ≤ 100 колонок.

FR: ФР-12
Milestone: M54
```

Допустимые scope: `protocol`, `content`, `core`, `client`, `server`, `editor`, `test-kit`,
`transport`, `reducer`, `ui`, `build`, `ci`, `docs`, `history`, `budget`.
Запрещено: `wip`, `fix` без описания, merge-коммиты от `git pull`, прямые коммиты в
`main`/`develop`, push-force.

Тело PR (русский):

```
Ties to: ФР-12, M54
What/Why/How: …
Checklist:
- [x] cargo fmt --check
- [x] cargo clippy --workspace --all-targets -- -D warnings
- [x] тесты (с БД / без БД — указать)
- [x] reducer-тест / e2e
- [x] CHANGELOG.md, HISTORY.md
```

Если `develop` ушёл вперёд — `git fetch && git rebase origin/develop` (только rebase, без
merge-коммитов), затем повтори проверки перед push.

## 8. Когда остановиться

Спроси, не продолжай, если:

- грязное дерево, конфликт rebase, detached HEAD;
- нужна правка контракта без `[tz-amend]`/ADR/golden-тестов;
- вырос бюджет рефакторинга;
- падают тесты, не связанные с задачей;
- нужны секреты, доступ к прод-БД или публикация (push, merge, tag, release).

Никогда: force-push, правка `rust-toolchain.toml` без ADR, правка `docs/tz.md` без
`[tz-amend]`, коммит секретов и артефактов сборки, удаление чужих незакоммиченных изменений.

## 9. Итоговый отчёт

В конце верни: режим, ветку, что сделано, результаты проверок (точные команды), какие
документы обновлены, ссылку на PR/релиз и открытые риски. Кратко, без пересказа диффа.
