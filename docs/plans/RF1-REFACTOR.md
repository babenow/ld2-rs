# RF1: план рефакторинга кода

Цель — снять упор бюджета RF0e и вернуть запас на новые фичи (M40 подземелья,
M42b качество крафта), не меняя игровое поведение. Рефакторинг функциональный:
только перенос/разбиение кода; баги — отдельными коммитами.

## Состояние на старте (scripts/refactor-audit.sh, 2026-12-15)

- Всего прод-строк 88 421: server 34 591, client 26 507, editor 10 790,
  core 8 944, protocol 3 582, content 2 992, test-kit 1 015.
- Файлов > 900 (жёсткий потолок §12): **11**; функций > 200: **29**; тестов 477.
- Бюджет впритык: **19 файлов с запасом 0** (root.rs, admin.rs, game.rs,
  action_bar.rs, sheet/character.rs, social.rs, text_input.rs, store.rs,
  reducers/ack.rs, reducers/misc.rs, editor/app.rs, editor/project.rs,
  session/dev.rs, session/economy.rs, session/entity.rs, session/quests.rs,
  session/upgrade.rs, world/entities.rs, test-kit/fixtures.rs) и ещё 13 —
  с запасом ≤ 6 строк. Любая фича упирается в gate и требует «trim-правок».

## Правила игры

1. Каждая фаза — ветка `refactor/rf1-<имя>` от свежего `develop`, squash-merge,
   полный suite зелёный, CI 5/5.
2. После фазы — `scripts/refactor-audit.sh --update`: лимиты падают до текущих
   (ратчет разрешает только уменьшение — это и есть бонус фазы).
3. Поведение не меняется: протокол, golden-тесты, контент, wire-версия `v` —
   не трогать. Разбиение = `mod`/файлы/функции; публичные сигнатуры `Session`,
   `Root`, редьюсеров остаются.
4. Один commit = один модуль; в footer `Milestone: RF1`, `FR: §12` (ТЗ бюджет).
5. Приоритет фаз — по боли: client (запас 0 везде, идёт M43 UI) → server
   (идёт M40/M42b) → editor (самый большой, но никто не блокируется).

## RF1.1 — клиент: god-объекты root.rs и модулей игры (ожидаемо −2 500 строк из «плотных» файлов)

- `crates/ld2-client/src/root.rs` (1 055 / фн new 205, запас 0):
  * `Root::new` (205) → собрать структуру по доменам: `root/defaults.rs`
    (`impl Default`-конфиг UI) + короткие секции (`new_hotkeys`, `new_chat`…);
  * `enum Click` (~62 варианта) → `root/clicks.rs` остаётся точкой входа,
    варианты группируются в под-enum'ы доменов (`CraftClick`, `ShopClick`,
    `SheetClick`…) и матчатся в `on_click` паттерном `Click::Craft(c)`;
  * поля `Root` (149) → сгруппировать в под-структуры по вкладкам
    (`craft: CraftUi`, `shop: ShopUi`, `sheet: SheetUi`, …) c `Deref`-геттерами
    по вкусу — цель: root.rs ≤ 650 прод-строк.
- `crates/ld2-client/src/root/craft.rs` (1 313 / лимит 1 430): вынести
  детали и каталог (`craft_details`, `craft_recipe_list` уже виртуальный) →
  `craft/details.rs`, `craft/list.rs` (образец — `craft/rows.rs` из M105).
- `crates/ld2-client/src/root/backpack.rs` (1 137 / фн container_grid 180):
  `backpack/grid.rs`, `backpack/drag.rs`.
- `crates/ld2-client/src/root/game/entities.rs` (1 014 / entity_row 289,
  entity_menu 209): `game/entity_row.rs`, `game/entity_menu.rs`.
- `crates/ld2-client/src/root/game/dialog.rs` (923 / training_view 232):
  `game/dialog_trade.rs`, `game/dialog_training.rs`.
- Критерии: файлов > 900 в клиенте — 0; функций > 200 — 0; все лимиты вниз;
  тесты клиента ≥ 89 (часть — новые юнит-тесты чистых хелперов).

## RF1.2 — сервер session: длинные обработчики (цель: все < 200)

- `crates/ld2-server/src/session/items.rs` (1 031 / take_loot 250,
  item_equip 222): `session/items/loot.rs`, `session/items/equip.rs`
  (общие проверки — `items/common.rs`).
- `crates/ld2-server/src/session/quests.rs` (quest_transition 412 — самая
  длинная в сервере): дискретизация по типу цели
  (`quests/kill.rs`, `quests/collect.rs`, `quests/talk.rs`, `quests/deliver.rs`).
- `crates/ld2-server/src/session/upgrade.rs` (upgrade_start 345) и
  `session/magic.rs` (magic_rune_cast 332, magic_scroll_cast 247): общий пайплайн
  «проверить → списать ресурс → применить → снапшот-патч» —
  `session/spend.rs` (списание) + `session/patch.rs` (сборка char-патчей);
  тела обработчиков ≤ 150.
- `crates/ld2-server/src/session/chars.rs` (character_state 319): продолжение
  M109-пути (`char_abilities` уже вынесена) → `chars/state_equip.rs`,
  `chars/state_quests.rs`; файл ≤ 700.
- `crates/ld2-server/src/session/dev.rs::scenario` (294) — разбить по шагам
  сценария (`dev/steps.rs`), файл ≤ 600.
- `crates/ld2-server/src/session/entity.rs::entity_info` (246), `socketing.rs`
  (socket_insert 285 — после M104 разнести остаток в `socket_words.rs`).
- Критерии: функций > 200 в сервере — 0, кроме `tick/combat.rs` (фаза RF1.3);
  лимиты вниз; `--test quests/magic/items/upgrade/economy` зелёные.

## RF1.3 — сервер tick/world: боевой цикл (самый большой файл сервера)

- `crates/ld2-server/src/tick/combat.rs` (1 587 / plan_mob_attacks 235,
  char_attack 215, ещё ~10 функций 150+): разделить на
  `tick/combat/plan.rs` (планирование ударов мобов),
  `tick/combat/resolve.rs` (применение попаданий, лут-события),
  `tick/combat/rage.rs` (ярость/ресурсы); `run.rs` вызывает модули.
- `crates/ld2-server/src/world/spawn.rs::seed_mobs` (213) → `world/spawn/seed.rs`.
- `crates/ld2-server/src/tick/jobs.rs` (932, запас −) → `tick/jobs/` (craft,
  respawn, cleanup).
- `crates/ld2-server/src/content/mod.rs::seed_content` (201, запас 0/1) — остаток
  перенос в `content/seed.rs` (M105 уже заложил).
- Критерии: tick/combat.rs ≤ 600; функций > 200 — нет; боевые e2e
  (combat/spawn/instances-гейты) зелёные.

## RF1.4 — core: стор и l10n

- `crates/ld2-core/src/store.rs` (874, запас 0) — редьюсеры уже в `store/`;
  вынести выборку/снимки (`store/select.rs`) и тестовые фикстуры
  (`store/tests.rs` per mod) — ≤ 650.
- `crates/ld2-core/src/store/reducers/ack.rs` (617) и `misc.rs::reduce_misc`
  (205) — разнести misc по событиям (`reducers/notify.rs`, `reducers/aim.rs`…).
- `crates/ld2-core/src/l10n/{ru,en}.rs` (665/664 — функция `t` = весь match):
  решение зафиксировать ADR: вариант A — таблица `[Key; N]` (конст-массивы
  строк по ключу, индекс = дискриминант) с тестом полноты; вариант B — разбить
  match по доменам (`l10n/ru/combat.rs` + склейка `match`). Выбрать A, если
  компилируется без дедов: функция 665 строк — главный выбивающийся элемент,
  после таблицы лимит строк файла перестает быть проблемой матчей.
- Критерии: l10n-тесты (полнота ключей ru=en, ALL_KEYS) зелёные; store.rs ≤ 650.

## RF1.5 — редактор (самый большой файл репозитория)

- `crates/ld2-editor/src/app.rs` (8 369 / items_inspector 653, init_inputs 481,
  dialogs_inspector 370, map_body 314, …): разнести инспекторы по модулям
  `app/items.rs`, `app/dialogs.rs`, `app/quests.rs`, `app/shops.rs`,
  `app/locations.rs`, `app/creatures.rs`, `app/inputs.rs` (по образцу
  `settings/pages.rs` из M107); общие билдеры строк — `app/widgets.rs`.
- `crates/ld2-editor/src/project.rs` (1 982): `project/item_ops.rs`,
  `project/location_ops.rs`, `project/dialog_ops.rs`.
- Тесты: у app.rs сейчас 0 — покрыть чистые хелперы (парсинг путей, diff-логика
  project.rs остаётся тестированной); минимум тестов editor поднят в бюджете.
- Критерии: app.rs ≤ 1 500 и decreasing; функций > 300 — нет; editor suite
  зелёный; лимиты editor вниз.

## RF1.6 — хвосты (по ходу фаз)

- `crates/ld2-protocol/src/cmd.rs`/`evt.rs` (718/731, запас 3) — при
  добавлении новых команд группировать по доменам (`protocol/cmd/`);
  wire-формат не меняется, golden не трогать.
- `crates/ld2-test-kit/src/fixtures.rs` (667, запас 0) — фикстуры по темам
  (`fixtures/`), `tests <крейт> ` минимумы не падают.
- Свести дубли путей применения приёма: `Click::PowerStrike` (отдельный хоткей
  `Action::PowerStrike`, шлёт `cmd/skill.use { skill_id: "power_strike" }`)
  и `Click::UseAbility(id)` шлют одну и ту же команду — после RF1.1 свести хоткей
  к `Click::UseAbility(domain::SKILL_POWER_STRIKE)`, сохранив маппинг клавиш
  и l10n-подпись; wire-формат не меняется.

## Порядок и объём

| Фаза | Почему именно сейчас | Оценка |
|---|---|---|
| RF1.1 клиент | M43 (UI профессий) и M42b упираются в запас 0 | 3–4 ветки |
| RF1.2 session | M40 подземелья добавят обработчики — нужны свободные лимиты | 3–4 ветки |
| RF1.3 tick | боевая логика подземелий растёт в этом же файле | 2 ветки |
| RF1.4 core | l10n блокирует каждую фичу (685 ключей, запас 2) | 1–2 ветки |
| RF1.5 editor | изолирован от геймплея, но 8 369 строк — главный долг | 4–5 веток |
| RF1.6 хвосты | попутно | внутри фаз |

Итоговый чек-лист плана: файлы > 900 — 0; функции > 200 — 0 (кроме табличных
исключений l10n после RF1.4); запас ≥ 15 строк у каждого бюджетного файла;
`--update` после каждой фазы зафиксирован в бюджете; 477+ тестов, CI зелёный.

## Риски

- Разбиение `Root`/`Click` — самый объёмный и «цепляющий всё» шаг: делать
  механически (move-only), ревью по диффу без правок логики.
- l10n-таблица: риск рассинхрона ru/en — спасает тест полноты (уже есть).
- Editor: нет UI-тестов, только компиляция + unit — поэтому перенос без смены
  поведения и ручная проверка диалогов редактора на каждом merge.
- Бюджет после `--update` может «закрыть» двери параллельной фиче — фазы
  мержить быстро, без долгоживущих веток.
