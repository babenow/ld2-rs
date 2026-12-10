# Протокол ld2 — контракт «клиент ↔ сервер»

**Версия контракта (wire):** `v = 2` · **Статус:** нормативный (экспорт и развёртывание §4 [`tz.md`](./tz.md))
**Контракт обязателен для двух сторон:** `ld2-client` и реального сервера `ld2-server` (с M12); тестовая поддержка — `ld2-test-kit`. Историческая редакция предусматривала мок-сервер — он заменён реальным сервером, но типы и правила контракта не менялись.
**Единственный источник типов:** crate `ld2-protocol` (serde-типы без зависимостей от UI/сети).

Соглашения этого документа: ключи JSON — `snake_case`; UTF-8; «MUST/SHOULD» = «ОБЯЗАТЕЛЬНО/РЕКОМЕНДУЕТСЯ».

---

## 1. Транспорт

| Параметр | Значение |
|---|---|
| Протокол | WebSocket (`wss://` в release, `ws://` только dev/localhost) |
| Фреймы | текстовые, ровно один JSON-объект на сообщение; бинарные фреймы = ошибка протокола, соединение закрывается |
| Макс. размер | 128 KiB (на сообщение). Больше — закрытие `E_TOO_LARGE`; крупные данные (снапшоты) нарезаются |
| Keepalive | WS ping/pong (сервер: 30 с, ожидание pong 10 с) + прикладной `cmd/ping → evt/pong` |
| Рекомендуемый заголовок | `Sec-WebSocket-Protocol: ld2.v1` (негативный ответ сервера не фатален для dev) |
| Кодировки | номера — целые; суммы в золоте — целые (никогда float); вероятности — 0.0…1.0 (float, только если сервер их раскрывает) |

### 1.1 Время (КРИТИЧНО)

- **`ts` в конверте** — строка ISO-8601 в UTC (`"2026-11-02T21:05:11Z"`) для логов и отладки.
- **Все игровые дедлайны** (сроки статусов, cooldown'ы, таймеры сделок, `expires_at`) — **целые epoch-секунды UTC**.
- Клиент хранит `time_offset = median(5 × (server_ts − local_now))`, перекалибровка раз в 5 мин;
  локальный обратный отсчёт = `expires_at − (now + offset)`. **Сервер — истина по времени.**
- Клиенты с системными часами в прошлом/будущем не должны ломать работу UI.

---

## 2. Конверт сообщений

### 2.1 Команда (клиент → сервер)

```json
{
  "v": 2,
  "type": "cmd/location.move",
  "seq": 42,
  "ts": "2026-11-02T21:05:11Z",
  "payload": { "exit_id": "e_north" }
}
```

| Поле | Обяз. | Описание |
|---|---|---|
| `v` | да | wire-версия протокола (см. §11) |
| `type` | да | `cmd/<domain>.<action>` |
| `seq` | да | u32, монотонно возрастающий, **обрывается** (wrapping); старт — случайный |
| `ts` | да | ISO-8601 UTC |
| `payload` | нет | схема по домену (§7); пустая команда → `{}` или поле опущено |

### 2.2 Подтверждение (сервер → клиент)

```json
{ "v": 2, "type": "ack", "seq": 42, "state_version": 1337, "result": "ok",
  "payload": { "location": {} } }

{ "v": 2, "type": "ack", "seq": 42, "state_version": 1337, "result": "error",
  "error": { "code": "E_EXIT_BLOCKED", "message": "Выход завален", "retry_after_s": null } }
```

| Поле | Обяз. | Описание |
|---|---|---|
| `seq` | да | эхо seq команды |
| `result` | да | `"ok"` \| `"error"` |
| `state_version` | да* | версия состояния персонажа ПОСЛЕ команды (см. §3); `null` — если состояние не менялось (*да для игровых команд) |
| `payload` | нет | результат команды (например, новая локация) — НЕ через отдельные события, чтобы не было гонки |
| `error` | при `error` | `{ code, message, retry_after_s? }` |

Гарантия: **на каждую команду ровно один ack** (или клиентская таймаут-обработка, §2.4).
Все события, обусловленные командой, отправляются **после** её ack.

### 2.3 Событие (сервер → клиент)

```json
{ "v": 2, "type": "evt/chat.message", "ts": "2026-11-02T21:05:12Z",
  "state_version": 1337,
  "payload": { "channel": "location", "from": "p_77", "name": "Марк", "text": "кто в пати?" } }
```

- `state_version` (необяз.) — версия состояния, которой соответствует событие;
  клиент МУСТ игнорировать события со `state_version` < уже применённой (защита от гонок/повторов).
- Неизвестный `type` или `v > 1` → клиент: логирует `tracing::warn`, **игнорирует**, не паникует (кроме §11 для `v >`).

### 2.4 Правила надёжности

1. **Один ack на команду.** Таймаут клиента — 10 с. По таймауту клиент может повторить команду **только если** она идемпотентна (§7), не более 1 раза.
2. **Идемпотентность на сервере:** окно последних 128 `seq`-ов сессии; повтор уже обработанного `seq` → вернуть **точный кэшированный ack**, не выполняя действие повторно.
3. **Порядок:** в рамках одного WS-соединения события доставляются в порядке отправки сервером; клиент МУСТ применять их последовательно (не переупорядочивать).
4. **При потере** (разрыв) — только полное восстановление через §3 (snapshot/delta), никаких догадок.
5. **Гонка ack vs push:** события не «обгоняют» свои ack (см. §2.2 последний абзац), но клиент обязан уметь пережить push-событие при ещё не закрытом ack.

---

## 3. Модель состояния: snapshot + delta + события

- Единственный источник истины — **сервер**. Клиент **не считает** исходы (урон, шансы, сроки) — только рендерит данные.
- Состояние персонажа снабжено монотонным `state_version` (u64 на сессию, НЕ сбрасывается при смене локации).
- На `cmd/char.select` (и всегда при успешном `auth.resume`) сервер шлёт `evt/state/snapshot` — полное состояние:
  персонаж, инвентарь/экипировка, квесты, статусы, party, guild, текущая локация + видимые сущности.
- Далее — только `evt/…` события и `ack` с `state_version`.
- `cmd/state.resync { last_state_version }` → сервер отвечает либо `evt/state/delta` (может достроить), либо полным
  `evt/state/snapshot`. Клиент МУСТ поддерживать **полную замену сторов** в любой момент.

```json
// evt/state/delta — минимальный JSON-Patch-like subset (свой формат, не полная RFC 6902)
{ "v": 2, "type": "evt/state/delta", "ts": "…", "state_version": 1340, "payload": {
    "from_version": 1337, "to_version": 1340,
    "patch": [
      { "op": "replace", "path": "/char/hp/cur", "value": 31 },
      { "op": "remove",  "path": "/location/entities/m_3" },
      { "op": "add",     "path": "/location/entities/p_99", "value": { "id": "p_99", "kind": "player", "name": "Сара" } }
    ] } }
```

Правила patch: `path` — JSON Pointer от корня снапшота; `op` ∈ {`add`, `remove`, `replace`}; отсутствие пути
при `remove/replace` — **ошибка клиентской апликации**: клиент МУСТ сброситься на `state.resync`.

---

## 4. Сессия и авторизация

```
connect
  → cmd/auth.register { login, password, email }    → ack {payload: access_token, expires_in_s}
                                                  ← evt/session.start (регистрация = немедленный вход)
  → cmd/auth.login { login, password }            → ack {payload: access_token, expires_in_s}
  ← evt/session.start { config, characters[], refresh_token {token, expires_in_s} }
  → cmd/char.select { char_id }                   → ack
  ← evt/state/snapshot
  … игра …
```

| Команда/событие | Назначение |
|---|---|
| `cmd/auth.register` `{login, password, email}` | регистрация и **немедленный вход** (ack + `session.start`, как `login`); **email обязателен, нормализуется (`trim` + lowercase) и уникален** (D33, ADR-007); лимиты длины — настройки сервера; пароль только по TLS/WSS |
| `cmd/auth.login` `{login, password}` | первый вход; пароль уходит только по TLS/WSS |
| `cmd/auth.resume` `{refresh_token}` | восстановление сессии при reconnect (вместо login) |
| `cmd/session.refresh` | → ack с новым `access_token` (клиент трекает `expires_in_s − 60 с`) |
| `cmd/auth.logout` | отзыв refresh-токена, закрытие сессии |
| `evt/session.start` | см. §6; повторяется и после resume |
| `ack` с `error.code = E_AUTH_EXPIRED` | клиент → экран входа, UI-настройки сохраняются |

**Хранение токенов клиентом:** только ОС-хранилище (keyring: macOS Keychain / Windows Credential
Manager / Secret Service), service = `ld2.client`, ключ = `<host>:<login>`. Никаких токенов в конфигах/логах.

---

## 5. Конфиг аккаунта и capabilities (`evt/session.start`)

Клиент **обязан** брать все лимиты/фичи отсюда, без хардкода; незнакомые ключи — игнорировать.

```json
{
  "server": { "name": "ld2-dev", "region": "ru", "min_client": null },
  "session": { "access_token": "…", "expires_in_s": 900,
               "refresh": { "token": "…", "expires_in_s": 2592000 } },
  "char_slot_limit": 8,
  "profession_limit": 2,
  "party_max_members": 4,                 // M12.7b: лимит группы
  "raid_max_members": 8,                  // M40/F40a: лимит рейда (≥ группы)
  "role": "player",                       // player|admin|moderator (M14/F19)
  "premium_until": 1798761600,            // M33: премиум до (epoch-с); нет поля — без премиума
  "features": {
    "loot.roll": false, "respawn.inn": true, "guild.bank": false,
    "upgrade.rules": "break_on_fail", "trade.value_hint": true, "chat.slash": true
  },
  "crime": {
    "t_max_s": 604800, "blend_k": 0.5,
    "base": { "murderer_s": 21600, "marauder_s": 7200 },
    "kinds": [
      { "kind": "murderer", "title": "Убийца", "severity": "high" },
      { "kind": "marauder", "title": "Мародёр", "severity": "medium" },
      { "kind": "thief", "title": "Вор", "severity": "medium" }
    ]
  },
  "chat": { "server_history": 200,
            "channels": ["system","location","global","party","raid","guild","whisper"],
            "max_len": 500, "cooldown_s": 1.5 },
  "journal_ttl_s": 30,        // M25: жизнь строки журнала (Лог), с; 0 — не удаляются
  "inventory": { "slots": 20, "bag_slots": 4,   // M28: базовые ячейки и слоты под сумки (0 — выключить)
                 "equip_slots": ["head","shoulders","bracers","gloves","body","legs","feet","cloak","ring1","ring2","amulet","main_hand","off_hand","artifact1","artifact2"] },
  "upgrade": { "max_level": 9, "preview": true, "shows_chance": true, "duration_s": 3.0 },
  "magic": { "rune_recharge": "time", "rune_recharge_s": 30, "scroll_requires_target": true,  // time|item (M18/F58c); с на 1 рунной энергии (M24/M102, без поля — 30)
             "mana": { "regen_out_s": 45, "regen_in_pct_s": 1.0, "rune_cost": 10 } },
  "quests": { "max_active": 10 },             // M18/F36: лимит текущих квестов
  "characters": [
    { "id": "c1", "name": "Ким", "profile": "warrior", "location": "Черный лес",
      "summary": "Навыки: меч 3, аркана 1", "crime": ["murderer"], "online": true }
  ]
}
```

`profile` в `characters[]` — опционально (аддитивно, ADR-005): класс из
`char.create` (`warrior`/`archer`/`mage` — M17/F30b: «Вор» → «Лучник»)
для цвета ника на экране выбора; сервер без поля валиден — клиент
рисует нейтрально.

- `kinds` — расширяемый список видов статусов; клиент рендерит любые `kind` через title/severity, незнакомые — generic.
- `min_client` (string|null) — если не `null` и версия приложения меньше → экран «Требуется обновление», вход блокируется.

---

## 6. Схемы общих типов

> Дополнительные состояния контракта — `CharacterState`, `PartyState`, `GuildState`, `TradeState`,
> `GuildLogEntry`, `CrimeLogEntry` — нормализованы в `ld2-protocol` (`types.rs`/`evt.rs`) и сверяются
> golden-тестами (`crates/ld2-protocol/tests/golden.rs`). Поля с `…` в примерах и открытые строки
> (`kind`, `rarity`, `severity`, `channel`) сервер может расширять — клиент обязан съедать (§11).

```jsonc
// Hp
{ "cur": 42, "max": 60 }

// Mp — ресурс класса (D4; M17/F30e): у мага — мана (каст руны тратит
// ману и рунную энергию, M102), у воина — ярость (растёт от урона, падает вне боя),
// у лучника — энергия (тратится активными навыками, +20/сек)
{ "cur": 45, "max": 60 }

// Entity (строка в location.entities)
{ "id": "p_77", "kind": "player",           // player | monster | npc | corpse | object | resource
  "name": "Марк",
  "hp": { "cur": 30, "max": 55 },           // у npc/corpse может отсутствовать
  "tags": ["marauder"],                     // любые игровые теги-статусы
  "was_player": true,                       // только для corpse — труп игрока (!!)
  "aggro": false,
  "…": "…" }                                // расширимые поля (extra) сохраняются, §11.2
// M91: extra.orders — активные поручения [{quest_id, title, started_ms, until_ms}]

// Exit
{ "id": "e_north", "label": "тропа на север", "dir": "north" }   // dir — опционально

// LocationSnapshot (в снапшоте или в ack payload)
{ "id": "l_forest", "name": "Черный лес", "flags": ["pvp"], "text": "Сосны давят тьмою…",
  "exits": [ Exit ], "entities": [ Entity ] }
// M45: мобы соседних локаций приходят с nearby: true, location: "<id>",
// location_name: "<название>" — «рядом», по ним бьют только дистанционным оружием.
// M59: у них же via_exit: "<подпись выхода>" — раздел «Вдали» подписывает
// группу названием выхода, которым достигается локация.
// M47: у мобов со своей локации и «рядом» в Entity.extra есть effects —
// [{ kind: "stun"|"root"|"bleed"|"burn", until: <epoch, мс>, value }];
// карточка монстра рисует значки с обратным отсчётом правее имени;
// until в мс серверного времени, истёкшие сервер не присылает.
// M48: у мобов в extra.category — категория (humanoid/animal/undead/orc/
// troll/goblin/dragon/ogre), клиент рисует значок в карточке; категория
// определяет дроп шерсти/ткани и скрытый бонус урона (damage_vs).
// M63: у мобов в extra.description — текст контента (окно «Описание»,
// в тултипе его нет), extra.loot — таблица лута [{ name, chance: 0..1 }]
// (повторы сгруппированы: «выпадет хотя бы раз»), extra.skin — материалы
// снятия шкуры { level, materials: [{ name, chance|null }] } (клиент
// показывает раздел только изученной профессии «Кожевник»).
// M49: у игроков (kind: player) в extra.buffs — активные баффы
// [{ kind, title, stacks, expires_at: <epoch, с> }] из кэша мира
// (обновляется при входе и каждым evt/char/buffs); клиент показывает
// их в блоке таргета с обратным отсчётом. Раздел «Вдали»: клик по
// сущности соседней локации берёт цель только при дальнобойном оружии
// в руках (посох/жезл или лук); сервер проверяет дистанцию сам (§ M45).
// M29: entities содержит онлайн-игроков этой локации строками kind: player
// (hp не передаётся; свой персонаж в список не входит). Вход/переход/выход
// соседа приходят адресными evt/entity/spawn и evt/entity/despawn; у перехода
// и респавна в событиях есть text с готовой строкой журнала —
// «пришла Сара» / «Марк ушел — тропа на север», гибель моба — «Волк погиб».

// ItemSnapshot
{ "uid": "i_17", "type": "staff",            // weapon|armor|staff|shield|artifact|potion|scroll|rune|gem|material|quest|bag
  "name": "Ясеневый посох", "rarity": "rare",
  "quality": 2,                              // M42: качество crafted-предмета 1–4; нет поля — обычный
  "description": "Посох огня: +2 к магии.",  // M39: текст для карточки/тултипа; нет поля — без описания
  "personal": true,                          // M39: печать (нельзя передавать; выброс уничтожает); нет поля — обычный
  "owner": "Иван",                           // M69: ник владельца печати; нет поля — нет печати
  "history": [ {"kind": "anvil", "actor": "Иван", "at": 1733356800000} ],
                                             // M69: история изготовления (kind: anvil|smelter|other, at — мс);
                                             // пусто/no field — не крафтовый; bind on equip, если history непуст
  "upgrade": 2,                              // +N, 0 если не улучшен
  "stats": { "dmg": "3..5", "magic": 2 },
  "requires": { "attr": { "int": 12 }, "profession": null, "level": null },
  "sockets": [ { "index": 0, "accepts": "rune",              // M18/F58 (ADR-012): тип слота: rune|gem; аддитивно
                    "rune": { "name": "Руна Лок", "spell": "fire_dart", "charges": 0, "max": 0,
                              "cost": 3,                      // M102: рунная энергия за каст/прок
                              "damage": 12,
                              "glyph": "l",                   // M18/F58f/M103: один знак руны (контент stats.glyph); аддитивно
                              "detail": ["+12 к урону"],       // подпись слота (что даёт); сервер-строки §8
                              "rarity": "common",            // M103: белая руна
                              "word_owner": true } },        // M104: слово занимает 2–3 сокета; false — копия
               { "index": 1, "accepts": "rune", "rune": null } ],   // старый сервер поля не шлёт → клиент фолбэчит; у руны может быть "class" (M24)
  "slot": "main_hand", "hands": 2,         // M17/F30b: слот предмета (ring/artifact —
                                            // псевдослоты пар) и руки (2 — двуручник)
  "def_id": "dagger_knife",              // M17/F30g: ключ кулдауна использования
  "qty": 1, "gold_value": 120,
  "container": "backpack", "slot_index": 3,  // M28: backpack | bags (слот под сумку: 0..bag_slots−1 общие, +3 спец.) | uid сумки
  "bag_slots": 20,                           // M28: ёмкость сумки (только для type=bag)
  "bag_types": ["herb"],                     // M28/B7: какие типы принимает сумка (пусто/нет — любые)
  "bag_kind": "reagent",                     // M28/B8: general|reagent|quiver|keyring — слот панели
  "bonuses": [ { "kind": "attr",  "id": "str",      "value": 3 },   // M18/F47 (ADR-010):
               { "kind": "param", "id": "accuracy", "value": 4, "pct": true } ] }
                                            // бонусы: kind ∈ attr|param|skill; pct — только у
                                            // param (суммируются к итогу); без поля — нет бонусов

// SkillSnapshot
{ "id": "sword", "name": "Владение мечом", "description": "+2% физ. урона мечом",
  "rank": 3, "level": 120, "xp": 300, "xp_to_next": 436,
  "rank_cap": 6 }  // M31: потолок по уровню (2 ранга/уровень; нет поля — без ограничения)

// BuffState (M18/F58d, ADR-012 §6): активный бафф руны в char.buffs
{ "kind": "rune_marksman", "title": "Меткость",     // kind — ключ, title — для UI
  "stacks": 2, "expires_at": 1762140341 }           // стак 1..=max_stacks, epoch-сек

// CrimeStatus
{ "kind": "murderer", "severity": "high", "expires_at": 1762150000 }

// QuestState
{ "id": "q_boars", "title": "Кабаны", "state": "active",     // available|active|turn_in|done
  "goals": [ { "text": "Кабанов убито", "cur": 2, "need": 5 } ],
  "reward_preview": { "xp": 450, "items": [] },
  "reward_label": "450 XP",                                    // M18/F36; M96: квест даёт опыт персонажа
  "shared": true }                                             // M43e: общее поручение, опц.
```

---

## 7. Команды (`cmd/*`)

Условные обозначения в графе «Идемп.»: **+** — повтор безопасен и возвращает кэшированный ack, **−** — повтор запрещён (клиент не должен ретраить).

| Команда | Payload | Ack payload | Идемп. | Назначение |
|---|---|---|---|---|
| `auth.login` | `{login, password}` | `{access_token, expires_in_s}` | + | вход |
| `char.inspect` | `{char_id}` | `{char: CharInspectView}` | + | M35: ПКМ-осмотр игрока в той же локации — уровень, экипировка, профессии |
| `auth.register` | `{login, password, email}` | `{access_token, expires_in_s}` | + | регистрация и немедленный вход (→ `evt/session.start`); лимиты — настройки сервера; `email` обязателен и уникален (`E_BAD_EMAIL`/`E_EMAIL_TAKEN`) |
| `auth.resume` | `{refresh_token}` | `{access_token, expires_in_s}` | + | reconnect |
| `auth.logout` | `{}` | `{}` | + | выход |
| `session.refresh` | `{}` | `{access_token, expires_in_s}` | + | ротация токена |
| `char.list` | `{}` | `{characters[]}` | + | список персонажей |
| `char.create` | `{name, profile, gender?}` | `{character}` | − | создание (profile: Воин/Лучник/Маг, список — capability сервера; gender `male`\|`female`, без поля → `male` — M18/F34) |
| `char.select` | `{char_id}` | `{}` (→ `evt/state/snapshot`) | + | вход в мир |
| `char.delete` | `{char_id}` | `{}` | − | удаление |
| `skill.train` | `{entity_id, skill_id}` | `{rank, xp, xp_to_next, xp_points_left}` | − | повышение ранга навыка **у тренера в диалоге** (M18/F44, ADR-009): гейты — тренер в локации (`E_NO_TRAINER`), **шкала 100 %** (`E_SKILL_NOT_READY`), очки опыта (`E_XP_POINTS`, M96), плата из контента диалога (`E_INGREDIENTS`), потолок/атрибут (`E_RANK_CAP`/`E_REQUIREMENT_ATTR`); списывает очки опыта персонажа, шкала обнуляется; ранг 0 (изучение нового навыка, M98) учится без шкалы; заменяет `char.xp_invest` |
| `talent.learn` | `{talent_id}` | `{char, talent_id, rank}` | − | M97: изучить талант (ранг +1) — очки талантов (с 10 уровня, +1 за уровень), ярус открыт при `requires` очках в дереве (`E_REQUIREMENT_ATTR`), профиль дерева = профиль персонажа, ранг ≤ `max_rank`; в ack — обновлённый `char` (очки, таланты, статы) |
| `talent.reset` | `{}` | `{char, talent_points}` | − | M97: сбросить все таланты бесплатно, очки возвращаются по уровню (`max(0, level − 9)`), в ack — обновлённый `char` |
| `location.look` | `{}` | `{location}` | + | перерисовать локацию |
| `location.move` | `{exit_id}` | `{location}` | − | переход |
| `map.world` | `{offset?}` | `{locations[], offset, total, root}` | + | M26: чанк графа мира (статический контент, ~0.5 МБ — не влезает в лимит WS 64 КБ); повторять с `offset` до `offset >= total`; кэш на процесс сбрасывается hot reload (M27) |
| `entity.info` | `{entity_id}` | `{entity_detail}` | + | осмотр сущности/трупа; M22: у динамического трупа поле `inner[]` — лут освежевания (отдельный блок «Внутри», uid `inner:<corpse>:<idx>`) |
| `npc.talk` | `{entity_id}` | `{dialog: {id, name}, node, quests[], actions[], training[]}` | + | диалог NPC: **корень ветки** (`node`: `{id, text, quest?, replies: [{id, text, wait_s?, action?}]}`; `wait_s` — секунды до конца кулдауна целевой строки: ответ показывается **неактивным** с таймером, без поля — активен; `action` — действие вместо перехода (`"shop"` → панель магазина, `"train"` → панель обучения; клиент шлёт `shop.list`/`skill.train`); ответы с не выполненными условиями скрыты; `node: null` — нет записи), доступные квесты, `actions`, `training: [{skill, points, gold, items?}]` — чему NPC учит и по какой цене; `professions: [{id, gold}]` — профессии NPC с ценой (M21, изучение — `craft.learn`); `recipes: [{id, name, rank, gold, learned}]` — **M101**: мастер профессии учит рецептам напрямую за золото (без свитка; `learned` — уже изучен), свитки-рецепты при этом остаются в магазине тренера; список — из общего каталога `content/trainer_recipes.json` по профессиям NPC, только рецепты, доступные по рангу и уровню профессии (зазор < 25, как у крафта), `gold` = базовая цена × `trainer.recipe_markup` (все мастера профессии учат одинаково, разница только в цене); сортировка: невыученные сверху, изученные внизу, внутри — по рангу от низшего к высшему; `orders: [{quest_id, title, started_ms, until_ms}]` — заказы-ремонты в работе (M43e, прогресс-бар внизу диалога у всех) (M18/F35, ветки F37/F42/F43/F44; `greeting` убран — ADR-008, обучение — ADR-009) |
| `npc.reply` | `{entity_id, node_id, reply_id}` | `{node: {...}\|null, quests[], orders[]}` | − | ответ персонажа — переход по ветке (`node` — форма из `npc.talk`, включая `wait_s`); реплики с `accept_quest`/`complete_quest` берут/сдают поручение, `orders` — заказы в работе (M43e); `node: null` — конец диалога (M18/F37, ADR-008) |
| `shop.list` | `{entity_id}` | `{shop: {tabs: [{currency, currency_name, rate, items: [{def_id, name, rarity, price, qty, stock, item}]}], buyback: [{id, currency, name, rarity, price, qty, item}], sell_ratio, sell, restock_in_s, restock_at}}` | + | товары NPC с ценами (база `gold_value` × наценка сервера × наценка торговца × скидка; `actions` в `npc.talk` содержит `shop`); M69: `rate` — курс вкладки, `sell_ratio` — доля цены покупки, которую торговец платит при продаже; M70e: `sell` — цена продажи за штуку по каждому `def_id` в валюте первой вкладки; M70: `stock` — партий на складе, `restock_in_s`/`restock_at` — таймер респавна склада; M75: склад общий на весь сервер и хранится в `shop_stock` (таймер переживает перезапуск), `restock_at` — точный момент следующего респавна (epoch, мс); M79: реролл делает серверный тик по расписанию; M70c: распроданная позиция остаётся в списке с `stock: 0`; M70b: `buyback` — лоты выкупа этого персонажа у торговца (`price` = сумма продажи × `markup` торговца, `item` — снапшот с сохранённым состоянием); M83: `sell` содержит только категории из списка скупки торговца (`buys` в `shops.json`) (M18/F39) |
| `shop.buy` | `{entity_id, currency, def_id, qty?}` | `{qty, price, def_id, stock}` | − | покупка: списание валюты (события) + выдача предмета; M70: `qty` — партий (`null` — одна), `price` — итог; M70c: `def_id` и `stock` — остаток склада после покупки (клиент обновляет витрину без запроса); не хватает остатка склада — `E_TARGET_GONE`; `E_NOT_ENOUGH_MONEY` / `E_INVENTORY_FULL` (M18/F39); M72: в журнал пишется «Вы купили N … за K …» |
| `shop.buyback` | `{entity_id, lot_id}` | `{price, lot_id}` | − | M70b: выкуп проданного лота целиком — цена = полученная при продаже сумма × наценка торговца (`markup` в `shops.json`), предмет возвращается со всем состоянием (заточка/камни/бонусы/персональность/история); лимит 20 лотов на персонажа и торговца; в журнал пишет «Вы выкупили N имя за K валюта»; `E_ITEM_GONE` (лот забран), `E_NOT_ENOUGH_MONEY`, `E_INVENTORY_FULL`; M80: ack повторяет `lot_id` — клиент убирает лот из списка сразу |
| `shop.sell` | `{entity_id, item_uid, qty?}` | `{gold}` | − | M69: продажа торговцу — `qty` штук из стака (`null` — весь стак) в валюте золотой вкладки по `max(floor(цена_покупки_у_торговца × sell_ratio), 1)` (M70e; по умолчанию 80% цены покупки); `E_ITEM_GONE` (нет предмета/надет/цена 0); персональные продаются; M72: в журнал пишется «Вы продали N … за K …»; M83: доля цены — по категории предмета (см. `shop.list`), категория вне списка скупки — `E_ITEM_GONE` |
| `combat.attack` | `{target_id}` | `{}` | − | удар |
| `combat.stop` | `{}` | `{}` | + | выйти из боя |
| `combat.flee` | `{}` | `{}` | − | попытка сбежать |
| `skill.use` | `{skill_id, target_id?}` | `{}` | − | активный навык |
| `item.use` | `{item_uid, target_id?}` | `{}` / `{recipe_id, name}` / `{already_known:true, recipe_id, name}` | − | зелье/свиток-прочее (M17/F30g: кулдаун `cooldown_s`, дефолт 1 с → `E_COOLDOWN`; M87: `stats.heal`/`stats.restore_mp` — атомарные +HP/+MP, патч `evt/char/stats`; M92: `stats.buff` — бафф на 30 минут, `evt/char/buffs` и свежий `evt/state/snapshot`; M100: свиток рецепта (`stats.recipe_id`) учит рецепт и расходуется, повторный свиток уже изученного возвращает `{already_known:true, recipe_id, name}` и **не** тратится) |
| `item.use` (камень) | `{item_uid}` | `{stone_uid, quality}` | − | **M18/F54:** `type=upgrade_stone` — выбирает активный камень усиления (не расходуется); ack несёт uid и качество в процентных пунктах. Следующие `upgrade.preview`/`start` работают с ним, 1 шт. списывается на старте |
| `item.equip` | `{item_uid, slot}` | `{char, item}` | + | надеть (M17/F30b: слот↔предмет, руки, класс); одноручное оружие в `off_hand` — только с навыком `dual_wield` ранга ≥ 1 (`E_REQUIREMENT_ATTR`), двуручник в правой блокирует левую (M98) |
| `item.unequip` | `{slot}` | `{char, item}` | + | снять |
| `item.drop` | `{item_uid, qty?}` | `{}` | − | выбросить (в PvP-зоне = лут). Предмет с печатью (`personal`) не падает на землю, а уничтожается (`evt/item/removed`, reason `destroyed`) |
| `item.move` | `{item_uid, target_uid?}` или `{item_uid, to_container, to_index}` | `{}` / `{item_uid, container, slot_index}` | − | перемещение (M28): legacy `target_uid` — поменять местами в рюкзаке; `to_container` (`backpack`/`bags`/uid сумки) + `to_index` — положить в ячейку контейнера (ack несёт итоговое место); снятие/надевание сумки — перенос в `bags`/из `bags`; непустую сумку снять/выбросить нельзя (`E_INVENTORY_FULL`); сумка с `bag_types` принимает только эти типы (`E_BAG_TYPE`); спец-слоты панели (`bag_slots+0/1/2` — реагенты, колчан, ключница) принимают только сумку своего `bag_kind` (`E_BAG_SLOT`) |
| `magic.scroll_cast` | `{item_uid, target_id?}` | `{}` | − | каст со свитка |
| `magic.rune_cast` | `{staff_uid, socket_index, target_id?}` | `{}` | − | каст с руны предмета с сокетами (M25 — не только посох); **M24**: `stats.class` руны (warrior\|archer\|mage) — каст только своему классу, иначе `E_REQUIREMENT_ATTR` (нет поля — любому классу); **M102**: каст тратит рунную энергию (`cost`), не заряды |
| `socket.insert` | `{staff_uid, socket_index, rune_uid}` | `{staff, char?}` | − | инкрустация (`staff_uid` — uid цели; M17/F30a; M18/F32: руны → оружие `weapon`/`staff`, самоцветы → броня `armor`; цель надета — ack несёт `char`) — **M18/F58** сверяется `accepts` слота, а не тип предмета (гемы в оружие); **M24**: инкрустация в **один** предмет — стак (qty>1) не заполняется целиком: целевая штука становится отдельной строкой (`evt/item/added`), старый стак −1 (`evt/item/state`), ack несёт `staff` уже новой строки |
| `socket.extract` | `{staff_uid, socket_index}` | `{staff, rune, char?}` | − | извлечение (цель надета — ack несёт `char`, M18/F32) |
| `upgrade.preview` | `{item_uid}` | `{preview_id, delta{}, cost{}, chance?}` | + | превью «сейчас→после»; **M18/F54:** без активного камня → `E_INGREDIENTS`; `chance` уже включает бонус камня × рейты сервера |
| `upgrade.start` | `{item_uid, preview_id}` | `{}` (→ `evt/upgrade/result`) | − | улучшение; **M18/F54:** тратит 1 шт. активного камня (`evt/item/state` qty−1 либо `evt/item/removed`), камень сбрасывается |
| `craft.list` | `{}` | `{professions[]}` | + | мои профессии: id/ранг/уровень/xp (+ `extra`: `rank_span`, `rank_up_gold`) |
| `craft.recipes` | `{profession?, station?}` | `{recipes[]}` | + | список рецептов; M43: у рецептов есть `output.name`, `inputs[].name`, `quality_chance`, `required_level`, `success_chance`; M43e: `station` — только рецепты этого верстака (Горн/Наковальня); M54e: `output.detail` — полная карточка предмета (`def_id`, `type`, `name`, `rarity`, `quality`, `upgrade`, `description`, `personal`, `stats`, `requires`, `gold_value`, `bonuses`) для тултипа результата |
| `craft.learn` | `{profession_id}` | `{profession}` | − | изучить профессию у NPC |
| `craft.learn_recipe` | `{recipe_id}` | — | − | **M101:** обучение рецепту у мастера за золото (без свитка): нужны изученная профессия (`E_PROFESSION`), ранг профессии ≥ ранга рецепта (`E_RANK_CAP`), зазор уровня профессии до `required_level` < 25 (`E_LEVEL_REQUIRED`), мастер в текущей локации (`E_NO_TRAINER`); уже изученный — идемпотентный ack без оплаты; ack `{recipe_id, name}` + `evt/craft/recipe_learned` |
| `craft.reset` | `{profession_id}` | `{profession_id}` | − | забыть профессию (окно профессий): прогресс теряется, слот основной освобождается; `E_PROFESSION` — не изучена |
| `craft.rank_up` | `{profession_id}` | `{profession}` | − | M21: повысить ранг **у тренера** (уровень ≥ границы → `E_LEVEL_REQUIRED`, без тренера → `E_NO_TRAINER`, без золота → `E_INGREDIENTS`; цена `round(base × growth^ранг)`) |
| `craft.start` | `{recipe_id, qty}` | `{}` (→ `evt/craft/result`) | − | крафт; входы рецепта адресуются по `type` или точному `id` (M42), провал перекрафта уничтожает входы |
| `craft.queue` | `{recipe_id, qty}` | `{}` (→ `evt/craft/started`, `evt/craft/result`) | − | M43: очередь до 99, один рецепт; материалы списываются по одному, событие прогресса/крита |
| `craft.cancel` | `{}` | `{}` (→ `evt/craft/queue_cleared`) | − | M43: очистить очередь и вернуть материалы текущего крафта |
| `quest.list` | `{}` | `{quests[]}` | + | журнал квестов |
| `quest.accept` / `quest.turn_in` / `quest.abandon` | `{quest_id}` | `{quest, xp?}` | − | взаимодействие; `accept` ограничен `quests.max_active` (§5, M18/F36 → `E_QUEST_LIMIT`); M96: сдача даёт опыт персонажа, в ack/событии — `xp` (опыт квеста), уровень и очки приходят `evt/char/level_up` |
| `crime.log` | `{limit?}` | `{entries[]}` | + | журнал нарушений |
| `chat.send` | `{channel, text, to?}` | `{}` (→ `evt/chat.message`) | − | сообщение (`system` — только admin/moderator) |
| `chat.delete` | `{id}` | `{}` (→ `evt/chat.deleted`) | − | удаление сообщения (admin/moderator, M14/F19) |
| `party.create` | `{}` | `{party}` | − | создать группу |
| `party.invite` | `{player_id}` | `{}` (→ `evt/party/updated`) | − | пригласить |
| `party.accept` / `party.decline` | `{invite_id}` | `{party}` | − | ответить |
| `party.leave` | `{}` | `{}` | + | выйти |
| `party.kick` | `{player_id}` | `{}` | − | исключить |
| `party.convert_raid` | `{}` | `{party}` | − | M40/F40a: лидер превращает группу в рейд (до `raid_max_members`) |
| `party.convert_party` | `{}` | `{party}` | − | M40/F40a: лидер возвращает рейд в группу (если участников ≤ `party_max_members`) |
| `trade.open` | `{player_id}` | `{offer_id}` (→ `evt/trade/state`) | − | открыть сделку |
| `trade.add_item` | `{offer_id, item_uid, qty?}` | `{}` (→ `evt/trade/state`) | − | положить предмет; надетый нельзя (`E_BUSY`), с печатью — `E_ITEM_PERSONAL` (M39) |
| `trade.set_gold` | `{offer_id, gold}` | `{}` (→ `evt/trade/state`) | − | предложить золото |
| `trade.propose` / `trade.accept` | `{offer_id, version}` | `{}` | − | зафиксировать (сверка version) |
| `trade.cancel` | `{offer_id}` | `{}` | + | отмена |
| `guild.browse` | `{query?}` | `{guilds[]}` | + | поиск гильдий |
| `guild.create` | `{name}` | `{guild}` | − | создать (по правилу сервера) |
| `guild.join` / `guild.leave` | `{guild_id?}` | `{}` | − | вступить/выйти |
| `guild.invite` / `guild.kick` | `{player_id}` | `{}` | − | пригласить/исключить |
| `guild.rank_set` | `{player_id, rank}` | `{}` | + (атомарно) | смена ранга |
| `state.resync` | `{last_state_version}` | `{}` (→ snapshot/delta) | + | восстановление |
| `ping` | `{}` | `{}` (→ `evt/pong`) | + | RTT |
| `time.sync` | `{}` | `{}` (→ `evt/time.sync`) | + | калибровка времени |
| `corpse.harvest` | `{ entity_id, action: "skin"\|"gut" }` | `{ action, name }` | − | снятие шкур: разделка трупа животного — сервер-джоб5 с (нажатие → прогрессбар → `evt/harvest/result`); опыт skin — общая шкала 10..40 (0 при профессии выше животного на 25+); ошибки: `E_PROFESSION` (не изучена), `E_TOOL_MISSING` (нет ножа), `E_LEVEL_REQUIRED` (требуемый уровень выше на25+), `E_TARGET_GONE` (нет флагов/уже разделано/нет трупа), `E_COOLDOWN` (повторный старт на том же трупе; на другом — переключение: текущая разделка прерывается, шкура брошенного трупа портится) |
| `resource.gather` | `{ entity_id }` | `{}` | − | M20/F20b + M39: добыча 1 единицы ресурса — сервер-джоб 2–6 с для руды (нажатие → прогрессбар → `evt/harvest/result` с `action:"gather"`); инструмент, ранг профессии и уровень жилы (допуск25) проверяются на сервере; пока джоб идёт, персонаж занят (`E_BUSY`). Руда добывается с шансом (см. `[gameplay.professions] mining_chance_*`): провал списывает 1 запас жилы, руда/камень/XP не выдаются, итог `ok=false` + `text`; успех даёт 10..40 XP обратно шансу; профессия выше жилы на 25+ — 0 XP. Пустая жила — `E_VEIN_EMPTY` без запуска джоба. Отказы: `E_TOOL_MISSING`/`E_PROFESSION`/`E_LEVEL_REQUIRED`/`E_TARGET_GONE`/`E_INVENTORY_FULL` |
| `dialog.choice` | `{ dialog_id, page_id, action_id }` | `{}` | − | M20: выбор действия в игровом многостраничном диалоге (**заготовка**) |
| `dialog.submit` | `{ dialog_id, values {id → значение} }` | `{ values }` | − | M20: ввод execute-диалога; **M24**: ветка `admin.*` в `dialog_id` — выдача/удаление предмета (роль проверяется повторно; qty ≥ 1, верхняя граница 999 — **кроме валюты** `type=money` (без потолка, до INTEGER-стака) → `E_BAD_QTY`) |
| `admin.items` | `{}` | `{ items: [{id, name, type, rarity, qty, upgrade, gold_value}] }` | + | M24: каталог всех предметов для админ-окна (одним запросом); только `role=admin` → `E_PERMISSION` |
| `admin.give.ask` | `{ target, def_id }` | `{}` + `evt/dialog/open` | − | M24: открыть execute-диалог количества выдачи; id `admin.give:<target>#<def_id>` (разделитель `#`); `E_ITEM_GONE` (нет def), `E_TARGET_GONE` (цель не поддерживается) |
| `admin.remove.ask` | `{ target, ref }` | `{}` + `evt/dialog/open` | − | M24: execute-диалог количества удаления; id `admin.remove:<target>#<ref>`; F24a — `self` (ref = uid) |
| `admin.clear` | `{ target }` | `{}` | − | M24: удалить ВСЕ предметы цели (кнопка «Удалить все»): инвентарь — все записи (события `evt/item/removed` себе/онлайн-цели), труп — все слоты + `evt/corpse/created`, сундук/магазин — база/контент tombstone-ами + надстройка, монстр — весь лут (респавн восстановит); `E_TARGET_GONE` |
| `admin.god_mode` | `{ enabled }` | `{ enabled }` | − | M24: toggle «режим бога» (неуязвимость: урон не применяется вовсе); только `role=admin`, состояние сессионное (в мире) |
| `admin.content.reload` | `{}` | `{ version, applied, locations, items }` | + | M27: hot reload контента — перечитать каталог `content/` на работающем сервере (сид в БД при смене версии, замена диалогов/магазинов/версии в памяти, сброс кэша карты); только `role=admin` → `E_PERMISSION`; при ошибке контент не применяется, старое состояние сохранено (`E_INTERNAL`, причина — в логах) |
| `admin.target.info` | `{ target }` | `{ items: [{ref, id, name, type, rarity, qty}] }` | + | M24: содержимое цели правой колонки — инвентарь (`self`/`char:<имя>`, оффлайн тоже), слоты трупа (`corpse:<id>`, ref `loot:`/`inner:`), админ-лут монстра (`monster:<id>`, ref `bonus:<idx>`), сундук (`container:<id>`, ref `cont:`/`contx:` — база/надстройка), магазин (`shop:<npc>`, ref `shop:<tab>:<idx>`/`xshop:<idx>`); `E_TARGET_GONE` |

**Ограничения текста чата:** `chat.max_len`, `chat.cooldown_s` из §5; превышение → `E_RATE_LIMITED` c `retry_after_s`.

---

## 8. События (`evt/*`)

### Сессия/состояние
| Событие | Payload | Назначение |
|---|---|---|
| `evt/session.start` | §5 | конфиг + токены + список персонажей |
| `evt/account/premium` | `{ premium_until: i64 \| null }` | M33: срок премиума изменился (покупка/админ) — title bar клиента |
| `evt/session/replaced` | `{}` | M34: в аккаунт вошли из другого окна — старый клиент разлогинивается и показывает ошибку-тост |
| `evt/session/afk` | `{ remaining_s, timeout_s }` \| `{ reset: true }` \| `{ offline: true }` | M36: бездействие — предупреждение на последних 5 % (каждую секунду), сброс активности, перевод в офлайн (экран выбора персонажа) |
| `evt/state/snapshot` | `{ state_version, char, location, party, guild, server_ts }` | полное состояние |
| `evt/state/delta` | §3 | патч состояния |
| `evt/pong` | `{ ts, rtt_ms }` | эхо пинга |
| `evt/time.sync` | `{ server_ts, rtt_hint_ms? }` | калибровка offset |
| `evt/error` | `{ code, message, fatal? }` | серверные уведомления вне ack (не-фатальные) |

### Персонаж и мир
| Событие | Payload | Назначение |
|---|---|---|
| `evt/char/xp` | `{ skill_id, amount, skill_xp, rank?, xp_to_next?, xp_points_left?, progress? }` | начисление XP навыка (`rank` — при повышении, `xp_points_left` — остаток очков опыта после обучения у тренера); `progress: {total_xp, level, xp_in_level, xp_to_next}` (M98) — опыт/уровень персонажа в том же событии, шкала обновляется без `state.resync` (убийства и квесты — одинаково) |
| `evt/char/stats` | `{ patch }` | изменение атрибутов/HP/MP; M102: `rune_energy` — текущая рунная энергия |
| `evt/char/death` | `{ victim_char: true, lost_items[], corpse, respawn { location_id, delay_s } }` | смерть ПЕРСОНАЖА, полная потеря лута |
| `evt/location/changed` | `{ location: LocationSnapshot }` | новая локация (broadcast в ней же) |
| `evt/entity/spawn` | `{ entity: Entity, location_id, text? }` | появление сущности; M47: у мобов `entity.extra.effects` — активные эффекты; M29: `text` — готовая строка журнала («пришла Сара»), без неё клиент пишет «{name} появляется»; M45: моб, прибежавший к стрелку из соседней локации, приходит с `text` «{name} прибегает к вам» |
| `evt/entity/move` | `{ entity_id, patch }` | перемещение/изменение внутри локации |
| `evt/entity/hp` | `{ entity_id, hp, effects? }` | смена HP; M47: `effects` — активные баффы/дебаффы моба `[{ kind, until, value }]` для значков с таймером (аддитивно §11) |
| `evt/entity/despawn` | `{ entity_id, location_id, kind?, text? }` | исчезновение (смерть/уход/TTL); `kind` M20 — «{name} исчез» для предмета; M29: `text` — готовая строка журнала («Марк ушел — тропа на север», «Волк погиб») |
| `evt/mob/attack` | `{ entity_id, next_attack_at, interval_ms }` | M25: моб атаковал — бар атаки у монстра в списке (заполнение → атака); `interval_ms` = (конфиг-интервал + `attack_speed` моба) × множитель фазы босса, но не ниже настройки `min_attack_interval_s` (0.5 с) |
| `evt/mob/phase` | `{ entity_id, phase, name, glyph? }` | M25: босс перешёл в фазу по времени боя — глиф/имя в списке монстров + журнал |
| `evt/mob/skill` | `{ entity_id, source_name, name, glyph? }` | M25: босс использовал навык — журнал |
| `evt/mob/cast` | `{ entity_id, source_name, name, glyph?, ends_at }` | M25: босс начал каст (подготовка — не атакует) — «готовит: …» в списке/журнале |
| `evt/char/afflict` | `{ kind: stun\|silence\|blind, title, until_ms }` | M25: наложен эффект приёма босса — стан: всплывающее окно с прогрессбаром; прочие — журнал |
| `evt/corpse/created` | `{ entity: Entity, loot_count }` | труп (`was_player` различает игрока) |
| `evt/corpse/looted` | `{ corpse_id, by, by_name, was_player }` | лут собран; если `was_player` — клиент показывает предупреждение о статусе |

### Бой и магия
| Событие | Payload | Назначение |
|---|---|---|
| `evt/combat/hit` | `{ source, source_name, target, target_name, kind, amount, crit, miss, text }` | удар; `kind` = melee\|skill\|rune\|scroll\|magic (M45: посох/жезл/лук); `text` — серверный, рендерится как есть; M17/F30f: `**…**` — жирные сегменты (слова заклинания и урон), кастеру — «вы», наблюдателям — имя |
| `evt/combat/cooldown` | `{ skill_id?, until_epoch, duration_ms? }` | блокировка действия; `item:<def_id>` + `duration_ms` — кулдаун предмета (M17/F30g, прогресс-бар кнопки) |
| `evt/combat/end` | `{ reason }` | конец боя |
| `evt/magic/cast` | `{ by, by_name, spell, what: "scroll"\|"rune", target?, charges_left?, mp_left?, ok }` | каст (свой/чужой); `charges_left` — остаток рунной энергии (M102), `mp_left` — остаток маны |

### Предметы
| Событие | Payload | Назначение |
|---|---|---|
| `evt/item/added` | `{ item: ItemSnapshot }` | предмет получен |
| `evt/item/removed` | `{ uid, reason }` | потерян/израсходован (`reason` = consumed\|traded\|dropped\|lost_on_death\|destroyed\|sold\|quest; M39: персональный предмет при выбросе; M69: `sold` — продан торговцу; M97-fix: `quest` — предмет забрали при сдаче/отказе от квеста, журнал «Вы потеряли …») |
| `evt/item/state` | `{ uid, patch }` | патч предмета (upgrade, sockets, qty) |
| `evt/item/dropped` | `{ char_id, by_name, gender, qty, item_name }` | M20: выброс — журнал «{by} выбросил(а)…» / «Вы выбросили…» (всем в локации) |
| `evt/item/expired` | `{ uid, name }` | M20: предмет в локации исчез по TTL — «{name} исчез» |
| `evt/char/level_up` | `{ char_id, name, gender, level, xp_points?, talent_points?, total_xp?, xp_to_next? }` | M22: новый уровень персонажа — журнал «Вы получили новый уровень!…» (своему) / «{имя} получил(а) новый уровень!» (в локации); M96: за каждый уровень +1 очко опыта и +1 очко талантов, поля — остатки после начисления |
| `evt/harvest/result` | `{ entity_id, name, action, ok, ruined?, text? }` | снятие шкур: итог разделки — журнал «Вы освежевали труп …»/«Вы сняли шкуру с трупа …» (при `ok`), прогресс-бар чистится; лут добавляется в труп (`evt/corpse/created` — обновление); `ruined=true` — разделка прервана: взаимодействием с предметом/уроном (skin → «Шкура испорчена», повтор невозможен; gut → отмена, повтор можно) либо переключением на другой труп (M24: шкура брошенного трупа портится всегда); при переключении итог шлётся до ack нового старта. **M39** `action:"gather"` — итог сбора ресурса: бар чистится, руда/камень уже пришли `evt/item/added`/`evt/item/state` (камень из жилы — строка «Найден самоцвет…»), `ok=false` — сбор прерван уроном/жила исчезла/нет места/не повезло с шансом (`ruined` не используется); `text` — готовая строка журнала (например, «Не удалось добыть руду: …») |
| `evt/resource/gathered` | `{ char_id, by_name, gender }` | M40: успешная добыча руды — общая строка журнала всем в локации: «Вы добыли руду» / «{имя} добыл(а) руду» |
| `evt/journal/message` | `{ text }` | M43e: готовая строка журнала от сервера (`journal::to_char`/`broadcast`; адресат/чёрный список решает сервер) |
| `evt/dialog/open` | `{ id, kind: "page"\|"execute", title, pages: [{id, text, actions: [{id, label}]}], inputs: [{id, label, kind, default}] }` | M20: игровой диалог — многостраничный (кнопки действий + «Назад» на клиенте) или execute (поля ввода → `cmd/dialog.submit`) — **заготовка** |
| `evt/upgrade/result` | `{ uid, ok, new_upgrade?, item_destroyed?, cost {} }` | итог улучшения |
| `evt/craft/result` | `{ recipe_id, ok, made: [{uid, qty}], consumed [] }` | итог крафта; M94: крит алхимии с лишней колбой даёт два элемента `made` (второй — вторая порция) |
| `evt/craft/started` | `{ recipe_id, started_ms, finishes_ms, index, total, quality }` | M43: старт очередного предмета (прогресс-бар) |
| `evt/craft/crit` | `{ recipe_id, quality, started_ms, finishes_ms }` | M43: крит в процессе — золотая полоса, новая ступень |
| `evt/craft/queue_cleared` | `{ reason: "cancelled"\|"left_station"\|"damage"\|"logout"\|"restart"\|"ingredients", item_name? }` | M43: очередь очищена, текущие входы возвращены; M60: `item_name` — название прерванного изделия (журнал: «Изготовление … прервано») |
| `evt/craft/profession` | `{ profession: { id, rank, level, xp, xp_to_next }, name?, gain? }` | профессия изучена / уровень растёт / ранг повышен (M21: `level` — вторая шкала; M22: `name` — рус. имя и `gain` — полученный опыт → журнал «{name}: опыт +{n}»/«Уровень профессии {name}: {level}») |
| `evt/craft/recipe_learned` | `{ recipe_id, name, profession }` | M43e/M100: рецепт выучен свитком → журнал и обновление окна крафта |
| `evt/quest/progress` | `{ quest: QuestState }` | прогресс цели |
| `evt/quest/updated` | `{ quest: QuestState, xp?, char? }` | смена состояния (взят/сдан/доступен); M96: `xp` — опыт персонажа за сдачу (журнал «Опыт: +N»); сдача дополнительно несёт `char` — свежий лист персонажа, чтобы HUD обновил опыт/уровень без resync |

### Преступность (см. §10)
| Событие | Payload | Назначение |
|---|---|---|
| `evt/char/buffs` | `{ buffs: [BuffState] }` | M18/F58d: полная замена списка баффов рун (стак/таймер) |
| `evt/crime/status` | `{ statuses: [CrimeStatus], log_hint }` | **полная замена** списка статусов |
| `evt/crime/added` | `{ status, log_entry }` | новый срок (дополняет журнал) |
| `evt/crime/removed` | `{ kind }` | статус истёк (fallback: клиент снимает по `expires_at`) |

### Социальное
| Событие | Payload | Назначение |
|---|---|---|
| `evt/chat/message` | `{ id?, channel, from, name, text, tags[]?, sent_at (ISO-8601), replay? }` | сообщение чата (`id` — для удаления M14/F19; `replay:true` — реплей истории при входе, клиент не показывает, M14/F22) |
| `evt/chat/deleted` | `{ id }` | сообщение удалено из истории (M14/F19) |
| `evt/party/updated` | `{ party: PartyState \| null }` | полное состояние группы/рейда (список, лидер, HP); `party.kind` = `party`\|`raid` |
| `evt/trade/state` | `{ offer_id, version, you: ItemSnapshot[], them: ItemSnapshot[], you_gold, them_gold, you_locked, them_locked, value_hint? }` | каждое изменение = новый `version` |
| `evt/trade/closed` | `{ offer_id, reason: "done"\|"cancelled"\|"failed", result? }` | завершение сделки |
| `evt/guild/updated` | `{ guild: GuildState \| null }` | полное состояние гильдии |
| `evt/guild/log` | `{ entry: { kind, text, at, … } }` | событие гильдии (вступление, ранг), `at` — epoch |

---

## 9. Коды ошибок

`ack.error.code` — UPPER_SNAKE. Клиент МУСТ иметь локализованный текст на каждый код; поле `message`
(русский текст сервера) — резервный вариант отображения.

| Код | Когда |
|---|---|
| `E_AUTH_EXPIRED` | access/refresh истёк → экран входа |
| `E_BAD_CREDENTIALS` | неверный логин/пароль |
| `E_LOGIN_TAKEN` | логин уже занят (`auth.register`) |
| `E_WEAK_PASSWORD` | логин/пароль короче лимитов сервера (`auth.register`) |
| `E_REGISTER_DISABLED` | регистрация выключена настройкой сервера |
| `E_BAD_EMAIL` | email пуст/невалиден по синтаксису (`auth.register`, D33) |
| `E_EMAIL_TAKEN` | email уже занят другим аккаунтом (`auth.register`, D33) |
| `E_CHAR_LIMIT` | слотов персонажей больше нет (`char_slot_limit`) |
| `E_NAME_TAKEN` | имя занято/невалидно |
| `E_BAD_PROFILE` | неизвестный/недоступный `profile` в `char.create` |
| `E_BAD_GENDER` | неизвестное значение `gender` в `char.create` (M18/F34: `male`\|`female`) |
| `E_QUEST_LIMIT` | взятых квестов больше `quests.max_active` в `quest.accept` (M18/F36) |
| `E_NOT_ENOUGH_MONEY` | не хватает валюты в `shop.buy` (M18/F39) |
| `E_NOT_IN_LOCATION` | команда вне контекста локации |
| `E_NO_TRAINER` | в локации нет тренера для этой профессии/навыка (`craft.learn`, `skill.train`, M14/M18) |
| `E_EXIT_BLOCKED` | выход закрыт (завал, требование, правило) |
| `E_TARGET_GONE` | цели нет (умерла/ушла) |
| `E_VEIN_EMPTY` | жила пуста: руда ещё не возродилась (M39; клиент пишет журнальную строку «В жиле нет больше руды…») |
| `E_NOT_IN_COMBAT` / `E_IN_COMBAT` | бой разрешён/запрещён здесь |
| `E_COOLDOWN` | действие на кулдауне |
| `E_NO_CHARGES` | не хватает рунной энергии на `cost` (M102) |
| `E_NOT_ENOUGH_MP` | не хватает маны для каста (D4: руна тратит ману и энергию) |
| `E_NO_RUNE_SLOT` | предмет без свободного/подходящего сокета |
| `E_DUPLICATE_RUNE` | та же руна уже вставлена в предмет (не стакается, M18/F58f) |
| `E_REQUIREMENT_ATTR` | не хватает атрибута/уровня |
| `E_PROFESSION` | нет требуемой профессии |
| `E_INVENTORY_FULL` | инвентарь заполнен |
| `E_STUNNED` | M25: дебафф контроля (стан/немота/ослепление от приёмов босса) — команды заблокированы до `until_ms` |
| `E_BAG_TYPE` | M28: сумка с ограничением `bag_types` не принимает этот тип предмета (`item.move`) |
| `E_BAG_SLOT` | M28/B8: сумка не подходит к спец-слоту панели (реагенты/колчан/ключница) — нужен `bag_kind` слота |
| `E_BUSY` | M24: персонаж занят разделкой — действия мира/развития отклоняются, пока идёт таймер (`item.*` — исключение, прерывает по M23) |
| `E_BAD_QTY` | M24: количество в админ-диалоге вне допустимого диапазона (1..=999; для валюты `type=money` верхней границы нет — до INTEGER-стака) |
| `E_ITEM_GONE` | предмета уже нет (двойное действие/обмен) |
| `E_ITEM_PERSONAL` | M39: предмет с печатью персональности нельзя передавать (сделка) |
| `E_UPGRADE_PREVIEW_STALE` | `preview_id` устарел (пересоздать превью) |
| `E_UPGRADE_MAX` | достигнут максимум улучшения |
| `E_TRADE_STALE` | `version` сделки не совпал → перерисовать окно |
| `E_TRADE_PARTNER_GONE` | партнёр ушёл |
| `E_PARTY_FULL` / `E_GUILD_LIMIT` | лимиты группы/гильдии |
| `E_RAID_FULL` | M40/F40a: рейд заполнен (`raid_max_members`) |
| `E_NOT_LEADER` | M40/F40a: действие доступно только лидеру группы/рейда |
| `E_GUILD_PERMISSION` | нет прав (ранг) |
| `E_PERMISSION` | нет прав роли аккаунта (модерация чата, M14/F19) |
| `E_XP_POINTS` | не хватает очков опыта (`skill.train`) |
| `E_RANK_CAP` | достигнут потолок ранга навыка/профессии |
| `E_LEVEL_REQUIRED` | M21: уровень профессии не набран до границы ранга (`craft.rank_up`/награда квеста); M101: уровень профессии ниже `required_level` рецепта при обучении у мастера (зазор ≥ 25) |
| `E_SKILL_NOT_READY` | шкала навыка не заполнена на 100 % — повышение ранга недоступно (`skill.train`, M18/F44) |
| `E_PROFESSION_LIMIT` | превышен `profession_limit` первичных профессий |
| `E_STATION_REQUIRED` | для рецепта нет станка в локации |
| `E_TOOL_MISSING` | нет требуемого инструмента в инвентаре |
| `E_INGREDIENTS` | не хватает ингредиентов для рецепта |
| `E_RATE_LIMITED` | троттлинг (+ `retry_after_s`) |
| `E_PVP_FORBIDDEN` | действие запрещено правилами зоны |
| `E_TOO_LARGE` | фрейм > 128 KiB |
| `E_INTERNAL` | внутренняя ошибка (логировать на сервере, показать общий текст) |

---

## 10. Преступность: модель частичного сложения (серверная)

Клиент **не пересчитывает** сроки — только рендерит `statuses[]` (§8) и строки журнала (`log_hint`,
`evt/crime/added.log_entry`). Формула ниже — рекомендуемая модель для сервера, заменяемая
конфигом (`crime.*` из §5), **контракт это допускает** — клиент обязан съедать любые значения.

Обозначения: `T` — текущий общий срок (сек), `t` — срок нового преступления, `T_MAX` — потолок, `k = blend_k`.

```
T_new = min( T_MAX ,  T + k · t · (1 − T / T_MAX) )
```

- `kind`-ы сосуществуют независимо (у каждого свой `expires_at`); формула — эскалация общего срока.
- `k = 1.0` → обычное сложение; `k < 1` → каждый следующий нарушитель вносит меньше; при `T → T_MAX` вклад → 0.
- Пример (k=0.5, T_MAX=604800, murderer=21600, marauder=7200): 21600 → затем +0.5·7200·(1−21600/604800) ≈ **24741 с** (≈6 ч 52 м).
- События сервера: `evt/crime/added` (новый статус/срок), `evt/crime/status` (замена списка),
  `evt/crime/removed` (истечение) + подстраховка клиентом по `expires_at` (см. §8).

---

## 11. Версионирование и совместимость

1. `v` в конверте — wire-версия протокола. Сейчас `v = 2` (M96: `xp_pool` → `xp_points`/`talent_points`, `CharXp.pool_left` → `xp_points_left`).
2. **Совместимо** (без bump): новые опциональные поля, новые `evt/*`/`cmd/*`, новые значения в списках (`features`, `kinds`, `channels`), новые `error.code` (клиент показывает fallback по `message`).
3. **Несовместимо** (bump `v → 2`): удаление/переименование полей и команд, смена типов, изменение семантики.
4. Несовпадение `v` (например, клиент `v=1`, сервер `v=2`) → клиент показывает «Требуется обновление клиента» (блокирует вход, кроме dev-сборки); discovery `version` тоже обязан совпасть (§15).
5. Незнакомый `type` — игнорировать с логом (никогда не ронять).
6. Типы — только в `ld2-protocol`; правки контракта = PR `[tz-amend]` + golden-тесты **до** изменений клиента.

M104: рунное слово (`type: rune_word`) занимает 2–3 рунных сокета; в каждом сокете лежит копия `RuneInfo` с `word_owner: true` у первого и `false` у остальных (поле аддитивное, `Option<bool>`); `cmd/socket.extract` из любого занятого сокета освобождает все копии и возвращает слово. `RuneInfo.rarity` у рун теперь `common` (M103), глиф — один символ; у слова глиф 2–3 символа. `RuneInfo.detail` для слова начинается строкой «занимает N сокета».
M102: в `CharacterState` аддитивно добавлены `rune_energy` и `rune_energy_max` — общий пул рунной энергии (макс из `[gameplay.magic].rune_energy_max`, дефолт 8); прок и каст руны тратят энергию (`RuneInfo.cost`), поля сокета `charges`/`max` остаются для совместимости нулями. Баффы рун на себя — строки `char_buffs` с `kind = "<руна>:<параметр>"` (несколько `effects` дают несколько строк), процентные `hp`/`mp` входят в пересчёт пулов; эффект `poison` на мобе тикает как `burn` с `kind` из `effect` и уменьшает сопротивление силам природы (магический урон).

M109: в `CharacterState` аддитивно добавлены `abilities` (`AbilitySnapshot[]`: `id`, `name`, `description`, `kind`, `cost`, `cooldown_s`, `damage_mult`, `per_rank_damage`, `heal_pct`, `per_rank_heal`, `buff_pct`, `buff_s`, `stun_chance`, `stun_s`, `source` = `skill|talent`, `rank`, `max_rank`, `extra`); `cmd/skill.use` берёт параметры приёма из контента (`skills.json → active`, `talents.json → talent.active`), блок `[skills.active.*]` из `server.toml` удалён. `TalentSnapshot.active` — признак активного таланта. M97: в `CharacterState` аддитивно добавлены `talents` (`[{id, rank}]` — изученные ранги)
и `talent_trees` (`[{id, name, talents:[{id,name,max_rank,tier,requires,description,effects}]}]` —
только деревья профиля персонажа); команды `talent.learn`/`talent.reset`; эффекты талантов
входят в серверный пересчёт статов (атрибуты, проценты пулов, `derived`).

---

## 12. Примеры диалогов

### 12.1 Вход и снапшот

```jsonc
→ { "v":1, "type":"cmd/auth.login", "seq":1, "ts":"…", "payload": { "login":"demo","password":"demo123" } }
← { "v":1, "type":"ack", "seq":1, "state_version":null, "result":"ok",
    "payload": { "access_token":"at_…","expires_in_s":900 } }
← { "v":1, "type":"evt/session.start", "ts":"…", "payload": { "/*": "см. §5" } }
→ { "v":1, "type":"cmd/char.select", "seq":2, "ts":"…", "payload": { "char_id":"c1" } }
← { "v":1, "type":"ack", "seq":2, "state_version":1337, "result":"ok" }
← { "v":1, "type":"evt/state/snapshot", "ts":"…", "state_version":1337, "payload": { "/*":"см. типы" } }
```

### 12.2 Переход и бой

```jsonc
→ { "v":1, "type":"cmd/location.move", "seq":3, "payload": { "exit_id":"e_north" } }
← { "v":1, "type":"ack", "seq":3, "state_version":1338, "result":"ok",
    "payload": { "location": { "id":"l_forest","name":"Черный лес","flags":["pvp"],
      "text":"Сосны давят тьмою…","exits":[{"id":"e_s","label":"тропа на юг"}],
      "entities":[{"id":"m_3","kind":"monster","name":"Волк","hp":{"cur":18,"max":18}}] } } }
→ { "v":1, "type":"cmd/combat.attack", "seq":4, "payload": { "target_id":"m_3" } }
← { "v":1, "type":"ack", "seq":4, "state_version":1339, "result":"ok" }
← { "v":1, "type":"evt/combat/hit", "ts":"…", "state_version":1339, "payload":
    { "source":"c1","source_name":"Ким","target":"m_3","target_name":"Волк","kind":"melee",
      "amount":7,"crit":false,"miss":false,"text":"Вы бьёте Волк руками **7**" } }
```

### 12.3 Мародёрство → статус

```jsonc
→ { "v":1, "type":"cmd/entity.info", "seq":9, "payload": { "entity_id":"cor_9" } }
← ack (труп игрока, loot_count:3, was_player:true)
→ { "v":1, "type":"cmd/item.use", "seq":10, "payload": { "item_uid":"loot:cor_9:0" } }  // взять лут
← { "v":1, "type":"ack", "seq":10, "state_version":1345, "result":"ok",
    "payload": { "item": { "uid":"i_44", "type":"weapon","name":"Кинжал","rarity":"common" } } }
← { "v":1, "type":"evt/corpse/looted", "ts":"…", "payload":
    { "corpse_id":"cor_9","by":"c1","by_name":"Ким","was_player":true } }
← { "v":1, "type":"evt/crime/added", "ts":"…", "payload":
    { "status": { "kind":"marauder","severity":"medium","expires_at":1762147511 },
      "log_entry": { "kind":"marauder","at":1762140311,"delta_s":7200,"total_s":24741 } } }
← { "v":1, "type":"evt/crime/status", "ts":"…", "payload":
    { "statuses":[ {"kind":"murderer","severity":"high","expires_at":1762150000},
                   {"kind":"marauder","severity":"medium","expires_at":1762147511} ],
      "log_hint":"За мародёрство: +2ч 00м (итого срок 6ч 52м)" } }
```

### 12.4 Reconnect

```jsonc
(связь потеряна)
→ cmd/auth.resume { refresh_token } → ack + evt/session.start
→ cmd/state.resync { last_state_version: 1345 }
← evt/state/snapshot { state_version: 1380, … }   // или evt/state/delta, если возможно
```

### 12.5 Улучшение предмета

```jsonc
→ { "v":1, "type":"cmd/item.use", "seq":20, "payload": { "item_uid":"i_st1" } }   // выбрать камень
← ack { "stone_uid":"i_st1", "quality":5 }
→ { "v":1, "type":"cmd/upgrade.preview", "seq":21, "payload": { "item_uid":"i_17" } }
← ack { "preview_id":"pv_7","delta":{"magic":"+2"},"cost":{"gold":300,"materials":{"rune_dust":2}},
        "chance":0.75 }
→ { "v":1, "type":"cmd/upgrade.start", "seq":22, "payload": { "item_uid":"i_17","preview_id":"pv_7" } }
← ack { state_version: 1381, result: ok }
← { "v":1, "type":"evt/upgrade/result", "ts":"…", "state_version":1382, "payload":
    { "uid":"i_17","ok":true,"new_upgrade":3,"item_destroyed":false,
      "cost":{"gold":300,"materials":{"rune_dust":2}} } }
← { "v":1, "type":"evt/item/removed", "ts":"…", "state_version":1383,
    "payload": { "uid":"i_st1","reason":"consumed" } }   // камень потрачен (M18/F54)
← { "v":1, "type":"evt/item/state", "ts":"…", "state_version":1382,
    "payload": { "uid":"i_17","patch": { "upgrade":3 } } }
```

---

## 13. Чек-лист автора сервера

- [ ] Протокол `v=2`, `Sec-WebSocket-Protocol: ld2.v1`, лимит фрейма 128 KiB, текстовые JSON.
- [ ] `seq`-окно 128 с кэшированными ack; ровно один ack на команду; события после своих ack.
- [ ] `state_version` монотонный на сессию персонажа; snapshot на select/resume; delta/снапшот по `resync`.
- [ ] `ts` = ISO-8601, игровая истина времени — epoch-секунды; `time.sync` отвечает.
- [ ] Всё содержимое лимитов/фич — в `evt/session.start` (§5), без «сюрпризов» в коде клиента.
- [ ] Коды ошибок §9; локализуемый `message` по-русски; `retry_after_s` там, где есть троттлинг.
- [ ] `cmd/auth.register`: лимиты длины из конфига (`E_WEAK_PASSWORD`), уникальность
      (`E_LOGIN_TAKEN`), выключенный флаг (`E_REGISTER_DISABLED`), rate-limit → `E_RATE_LIMITED`;
      email: синтаксис/нормализация (`E_BAD_EMAIL`), уникальность (`E_EMAIL_TAKEN`, D33).
- [ ] `craft.learn`/`skill.train`: тренер в локации (`E_NO_TRAINER`), оплата золотом/предметами
      (`E_INGREDIENTS`, M14/M18); у `skill.train` — гейт шкалы 100 % (`E_SKILL_NOT_READY`) и очки
      опыта (`E_XP_POINTS`); кулдаун/гейт `skill.use` (`E_COOLDOWN`/`E_REQUIREMENT_ATTR`).
- [ ] Модель преступности §10 через конфиг `crime.*`; статусы включаются присутствием `kind` в `crime.kinds` (по умолчанию: murderer, marauder, **thief**).
- [ ] Мана (D4): сервер проверяет `mp` перед кастом руны (`E_NOT_ENOUGH_MP`), свитки — без маны; реген по `magic.mana` из §5.
- [ ] Неизвестные `cmd` от клиента (старее/новее по версии) — `E_INTERNAL`/игнор по §11, без падений.

## 14. Чек-лист автора клиента

- [ ] Неизвестные `type`/поля игнорируются с логом; `v>1` → «обновите клиент».
- [ ] Таймаут ack 10 с, ретраи только идемпотентных команд (§7), backoff/reconnect по `CONTRIBUTING`/`tz` §6.3.
- [ ] Время: `time_offset` из `evt/time.sync`, отсчёты по серверным `expires_at`, пересчёт после снапшота.
- [ ] Токены только в keyring; логи без паролей/токенов.
- [ ] Все лимиты из §5 (никаких `MAX_CHARS` в коде).
- [ ] `evt/crime/status` — полная замена; fallback-истечение по `expires_at`; **никаких собственных расчётов blend**.
- [ ] Мана: mp-бар из `char.mp`; при `E_NOT_ENOUGH_MP`/`E_NO_CHARGES` — приглушение иконки с причиной; `mp_left`/`charges_left` из `evt/magic/cast` — отображение бейджей.

## 15. Discovery подключения (вне WS-контракта, M19/ADR-013)

Клиент хранит в настройках **домен** (не полный WS-URL) и до подключения
резолвит адрес сервера — смена адреса сервера не требует перевыпуска
клиента. `GET https://<домен>/.well-known/ld2.json` (в dev-сборке для
localhost допустим `http://`):

```jsonc
// 200 OK; секция [discovery] сервера не настроена → 404 (discovery выключен)
{
  "address": "wss://game.example.com/ws", // единственный обязательный ключ
  "version": 2,                            // версия WS-контракта (§2, envelope::PROTOCOL_VERSION)
  "min_client": "0.18.0"                   // опц.: из [server].min_client (§5); клиент старше → отказ
}
```

Правила клиента (§11-совместимо, вне WS):

- ввод настроек с `ws://`/`wss://` — **прямой режим** (dev/отладка), без discovery;
- иначе — домен: `https://<домен>/.well-known/ld2.json`; `address` обязан
  быть `ws(s)://` и проходить guard release (§8: внешний `ws://` запрещён);
- `version` ≠ версии клиента → отказ («контракт требует обновления
  клиента»); `min_client` новее версии клиента → отказ («нужно обновление
  клиента»); недоступен/некорректен документ → понятная ошибка, без
  подключения; результат кэшируется до смены домена.

Сервер: маршрут в `app.rs` рядом с `/healthz`, адрес из `[discovery]
address` (TOML), `min_client` — из `[server].min_client`.

---

*Канонический файл контракта. Краткое изложение — `tz.md` §4; типы — crate `ld2-protocol`.
Правки контракта — PR `[tz-amend]` + обновление golden-тестов и, если нужно, этой документации.*
