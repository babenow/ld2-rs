//! Схема контента ld2 (M27/E1): типы всех файлов каталога `content/`.
//!
//! Единая схема для сервера (сид/hot reload) и редактора `ld2-editor`:
//! неизвестные поля сохраняются в `extra` (`serde(flatten)`) — редактор
//! не теряет данные при пересохранении, сервер продолжает «съедать»
//! расширения контента (§6/§11 контракта).

use ld2_protocol::types::{Entity, Exit, ItemBonus, Requires};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Строка content-файла: выход хранит целевую локацию (`to`) — на проводе
/// её быть не должно (§6 [`Exit`] без `to`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContentExit {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub dir: Option<String>,
    /// Целевая локация (только БД/контент, в снапшот не попадает).
    pub to: String,
    /// Неизвестные поля схемы (открытый контент, §6/§11): сохраняются
    /// при пересохранении — редактор не теряет данные сервера.
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

impl ContentExit {
    /// Проводной вид выхода (§6): без `to`.
    pub fn to_wire(&self) -> Exit {
        Exit {
            id: self.id.clone(),
            label: self.label.clone(),
            dir: self.dir.clone(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContentLocation {
    pub id: String,
    pub name: String,
    /// Единственная спавн-точка новых персонажей (→ `meta.spawn_location`).
    #[serde(default)]
    pub spawn: bool,
    #[serde(default)]
    pub flags: Vec<String>,
    pub text: String,
    #[serde(default)]
    pub exits: Vec<ContentExit>,
    #[serde(default)]
    pub entities: Vec<Entity>,
    /// Неизвестные поля схемы (открытый контент, §6/§11): сохраняются
    /// при пересохранении — редактор не теряет данные сервера.
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

/// Навык из `skills.json` (skills.md §3: id + имя; группа — для UI).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContentSkill {
    pub id: String,
    pub name: String,
    pub group: String,
    /// M14/F17: описание эффекта для UI (тултип/карточка навыка).
    /// `default` — старый skills.json без поля продолжает грузиться.
    #[serde(default)]
    pub description: String,
    /// M109: активная способность навыка (открывается рангом `req_rank`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active: Option<ContentAbility>,
    /// Неизвестные поля схемы (открытый контент, §6/§11): сохраняются
    /// при пересохранении — редактор не теряет данные сервера.
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

/// Определение предмета из `items.json` (§6 `ItemSnapshot`-ядро).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContentItemDef {
    pub id: String,
    #[serde(rename = "type")]
    pub item_type: String,
    pub name: String,
    /// M39: текст для карточки/тултипа предмета; пусто — без описания.
    #[serde(default)]
    pub description: String,
    /// M39: персональный предмет — нельзя передавать, при выбросе
    /// уничтожается (не падает на землю).
    #[serde(default)]
    pub personal: bool,
    pub rarity: String,
    /// M42: ступень качества crafted-предмета (0 — обычный, 1–4 —
    /// Улучшенный…Легендарный). У некрофтовых предметов 0.
    #[serde(default)]
    pub quality: u8,
    #[serde(default)]
    pub upgrade: i32,
    #[serde(default)]
    pub stats: serde_json::Map<String, serde_json::Value>,
    #[serde(default)]
    pub requires: Option<Requires>,
    #[serde(default)]
    pub gold_value: i64,
    /// Стартовое количество стака при взятии/выдаче.
    #[serde(default)]
    pub qty: Option<i64>,
    /// Навык, который качается убийством этим оружием (skills.md §2.3);
    /// `None` → `unarmed`.
    #[serde(default)]
    pub skill: Option<String>,
    /// Количество сокетов (посохи, ADR-002) — создаются при вставке.
    #[serde(default)]
    pub sockets: u32,
    /// M18/F58 (ADR-012, уточнение заказчика): сколько слотов
    /// принимают руны — **отдельное поле определения** (как
    /// `sockets`), а не в `stats`. `None` — не указано → дефолт по
    /// типу: броня 0, оружие/посох — все слоты.
    #[serde(default)]
    pub rune_sockets: Option<i32>,
    /// M17/F30g: кулдаун использования/скорость атаки, с
    /// (дефолт 1.0 — «по умолчанию 1 сек»).
    #[serde(default)]
    pub cooldown_s: Option<f64>,
    /// M17/F30b: слот, куда предмет надевается (main_hand/off_hand/
    /// head/…/псевдослоты пар ring|artifact); `None` — не экипируется.
    #[serde(default)]
    pub slot: Option<String>,
    /// M17/F30b: руки (2 — двуручное: занимает обе руки и блокирует
    /// левую); `None` → 1.
    #[serde(default)]
    pub hands: Option<i32>,
    /// M28: ёмкость сумки (число слотов); `None` — предмет не сумка.
    #[serde(default)]
    pub bag_slots: Option<u32>,
    /// M28: типы предметов, которые принимает сумка (например,
    /// `["herb"]` — сумка травника); `None`/пусто — любые.
    #[serde(default)]
    pub bag_types: Option<Vec<String>>,
    /// M28/B8: тип спец-слота под сумку (`general` — обычная,
    /// `reagent`, `quiver`, `keyring`); `None` — обычная.
    #[serde(default)]
    pub bag_kind: Option<String>,
    /// M18/F47: бонусы предмета (ADR-010) — атрибут/параметр/навык.
    #[serde(default)]
    pub bonuses: Vec<ItemBonus>,
    /// Неизвестные поля схемы (открытый контент, §6/§11): сохраняются
    /// при пересохранении — редактор не теряет данные сервера.
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

/// M109: активная способность навыка или таланта (контент).
///
/// Одна и та же схема у `skills.json` (`active` навыка — открывается
/// рангом навыка) и `talents.json` (`active` таланта — открывается
/// первым рангом, дальше усиливается). Параметры `damage_mult`/
/// `heal_pct`/`buff_pct` — базовые на первом ранге, `per_rank_*` —
/// прибавка за каждый следующий ранг таланта.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ContentAbility {
    /// Уникальный id приёма (он же `skill_id` в `cmd/skill.use`).
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    /// `damage` | `heal` | `stun` | `buff`.
    #[serde(default = "default_ability_kind")]
    pub kind: String,
    /// Стоимость в ресурсе класса (ярость/энергия/мана), 0 — бесплатно.
    #[serde(default)]
    pub cost: i64,
    pub cooldown_s: f64,
    /// Множитель урона от базового урона листа (kind damage/stun).
    #[serde(default)]
    pub damage_mult: f64,
    /// Прибавка к множителю за каждый ранг таланта выше первого.
    #[serde(default)]
    pub per_rank_damage: f64,
    /// Лечение в % от максимума HP (kind heal).
    #[serde(default)]
    pub heal_pct: i64,
    /// Прибавка к лечению за ранг таланта выше первого.
    #[serde(default)]
    pub per_rank_heal: i64,
    /// Шанс оглушения цели, % (kind stun).
    #[serde(default)]
    pub stun_chance: i64,
    /// Длительность оглушения, с.
    #[serde(default)]
    pub stun_s: f64,
    /// Прибавка к урону группы, % (kind buff).
    #[serde(default)]
    pub buff_pct: i64,
    /// Длительность баффа, с.
    #[serde(default)]
    pub buff_s: i64,
    /// Ограничение класса (`warrior`/`archer`/`mage`); None — любой.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile: Option<String>,
    /// Ранг навыка, открывающий приём (для `active` навыка).
    #[serde(default)]
    pub req_rank: u32,
    /// Дополнительные требования по рангам других навыков.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub req_skills: BTreeMap<String, u32>,
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

fn default_ability_kind() -> String {
    "damage".into()
}

/// Эффект таланта (M97): плоское (`pct = false`) или процентное
/// (`pct = true`, `value` = проценты) значение на ранг.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ContentTalentEffect {
    /// Параметр: атрибут (`str`…), `hp`/`mp`/`resource` или производная
    /// характеристика (`damage`, `crit_chance`, …).
    pub param: String,
    /// Значение за один ранг.
    pub value: i64,
    /// `true` — процент от базы (`value` = проценты).
    #[serde(default)]
    pub pct: bool,
    /// Неизвестные поля схемы (открытый контент, §6/§11).
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

/// Талант из `talents.json` (M97): до `max_rank` рангов, ярус и порог
/// вложенных в дерево очков.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ContentTalent {
    pub id: String,
    pub name: String,
    /// Максимум рангов (1 очко за ранг).
    pub max_rank: u32,
    /// Ярус (1…6) — для порядка отображения.
    pub tier: u32,
    /// Сколько очков должно быть вложено в дерево, чтобы открыть ярус.
    #[serde(default)]
    pub requires: u32,
    #[serde(default)]
    pub description: String,
    pub effects: Vec<ContentTalentEffect>,
    /// M109: активная способность таланта (ранг 1 открывает приём).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active: Option<ContentAbility>,
    /// Неизвестные поля схемы (открытый контент, §6/§11).
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

/// Дерево талантов профиля (M97): три дерева на класс.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ContentTalentTree {
    pub id: String,
    /// Профиль-владелец (`warrior`/`archer`/`mage`).
    pub profile: String,
    pub name: String,
    pub talents: Vec<ContentTalent>,
    /// Неизвестные поля схемы (открытый контент, §6/§11).
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

/// Профессия из `professions.json` (skills.md §5.1: первичная/вторичная).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContentProfession {
    pub id: String,
    pub name: String,
    /// `primary` — занимает слот `profession_limit`; `secondary` — нет.
    #[serde(rename = "type", default = "default_primary")]
    pub prof_type: String,
    /// Неизвестные поля схемы (открытый контент, §6/§11): сохраняются
    /// при пересохранении — редактор не теряет данные сервера.
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

fn default_primary() -> String {
    "primary".into()
}

/// Инструмент рецепта: предмет с этим `item_type` в инвентаре (skills.md §5.4).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContentTool {
    #[serde(rename = "type")]
    pub item_type: String,
    /// Неизвестные поля схемы (открытый контент, §6/§11): сохраняются
    /// при пересохранении — редактор не теряет данные сервера.
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

/// Требования рецепта (открытый объект §6: attr/skill — сервер читает).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ContentRequires {
    #[serde(default)]
    pub attr: std::collections::BTreeMap<String, i64>,
    #[serde(default)]
    pub skill: std::collections::BTreeMap<String, i64>,
    /// Неизвестные поля схемы (открытый контент, §6/§11): сохраняются
    /// при пересохранении — редактор не теряет данные сервера.
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

/// Рецепт из `recipes.json` (skills.md §5.4 — payload `cmd/craft.recipes`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContentRecipe {
    pub id: String,
    pub name: String,
    pub profession: String,
    #[serde(default = "one")]
    pub rank: i32,
    /// M43e: минимальный уровень профессии (аналог `required_level`
    /// у ресурсной жилы). `1` — доступен сразу на ранге 1.
    #[serde(default = "one_u32")]
    pub required_level: u32,
    /// Станок, который должен быть в локации; `None` — без станка.
    #[serde(default)]
    pub station: Option<String>,
    #[serde(default)]
    pub tool: Option<ContentTool>,
    #[serde(default)]
    pub requires: ContentRequires,
    #[serde(default)]
    pub inputs: Vec<ContentInput>,
    #[serde(default = "one")]
    pub time_s: i32,
    #[serde(default)]
    pub xp: ContentRecipeXp,
    pub output: ContentOutput,
    /// M42: id предмета, который выдаётся при крите базового рецепта
    /// (q0 → q1). `None` — рецепт не критует.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub crit_output: Option<String>,
    /// M42: целевая ступень качества (1–4) для рецептов перекрафта.
    /// Определяет базу шанса и `destroy_on_fail`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quality_target: Option<u8>,
    /// M42: при провале входы (вещь и ресурсы) уничтожаются.
    #[serde(default)]
    pub destroy_on_fail: bool,
    /// M43e: рецепт известен всем с начала (FALSE — учится у тренера
    /// или свитком; сбрасывается вместе с профессией).
    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    pub learned_by_default: bool,
    #[serde(default)]
    pub station_label: Option<String>,
    /// Неизвестные поля схемы (открытый контент, §6/§11): сохраняются
    /// при пересохранении — редактор не теряет данные сервера.
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

fn one() -> i32 {
    1
}

fn one_u32() -> u32 {
    1
}

fn default_true() -> bool {
    true
}

fn is_zero(value: &i64) -> bool {
    *value == 0
}

fn is_true(value: &bool) -> bool {
    *value
}

/// Ингредиент: `qty` штук с `item_type` в инвентаре.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContentInput {
    #[serde(rename = "type")]
    pub item_type: String,
    /// M42: точный id определения (камни/ступени качества). Если задан,
    /// матчинг и списание идут по `item_defs.id`, иначе по `item_type`.
    #[serde(default, rename = "id", skip_serializing_if = "Option::is_none")]
    pub def_id: Option<String>,
    #[serde(default = "one_i64")]
    pub qty: i64,
    /// Неизвестные поля схемы (открытый контент, §6/§11): сохраняются
    /// при пересохранении — редактор не теряет данные сервера.
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

fn one_i64() -> i64 {
    1
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ContentRecipeXp {
    #[serde(default)]
    pub profession: i64,
    /// Неизвестные поля схемы (открытый контент, §6/§11): сохраняются
    /// при пересохранении — редактор не теряет данные сервера.
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContentOutput {
    #[serde(rename = "type")]
    pub item_type: String,
    #[serde(default = "one_i64")]
    pub qty: i64,
    /// Неизвестные поля схемы (открытый контент, §6/§11): сохраняются
    /// при пересохранении — редактор не теряет данные сервера.
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

/// Квест из `quests.json` (ФР-12).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContentQuest {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub giver: Option<String>,
    #[serde(default)]
    pub goals: Vec<ContentGoal>,
    #[serde(default)]
    pub reward: ContentReward,
    #[serde(default)]
    pub reward_label: Option<String>,
    /// M43e: общее поручение — после взятия уходит на серверный
    /// кулдаун (доступно всем); `cooldown_s` — длительность.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub shared: bool,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub cooldown_s: i64,
    /// M43e: цепочка — предыдущий квест должен быть сдан.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub requires_quest: Option<String>,
    /// Неизвестные поля схемы (открытый контент, §6/§11): сохраняются
    /// при пересохранении — редактор не теряет данные сервера.
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

/// Цель квеста: `kill <target>` — убийства сущности с данным id.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContentGoal {
    #[serde(rename = "type")]
    pub goal_type: String,
    #[serde(default)]
    pub target: Option<String>,
    #[serde(default = "one_i64")]
    pub need: i64,
    #[serde(default)]
    pub text: String,
    /// Неизвестные поля схемы (открытый контент, §6/§11): сохраняются
    /// при пересохранении — редактор не теряет данные сервера.
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

/// Награда квеста: XP в пул + предметы; M21 — опционально
/// **повышение ранга профессии** (`rank_up: "<profession_id>"`):
/// та же граница уровней, что у тренера, но без золота.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ContentReward {
    #[serde(default)]
    pub xp: i64,
    #[serde(default)]
    pub items: Vec<ContentInput>,
    #[serde(default)]
    pub rank_up: Option<String>,
    /// Неизвестные поля схемы (открытый контент, §6/§11): сохраняются
    /// при пересохранении — редактор не теряет данные сервера.
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

// ─── dialogs.json / shops.json (E5.2: отдельные файлы каталога) ───────────
//
// Сервер держит собственные типы (`ld2-server::dialogs`/`shops`) — здесь
// тонкие вьюхи для редактора: валидация ссылок и подписи в списках.
// Неизвестные поля сохраняются в `extra` (файлы правятся сырым JSON).

/// Корень `content/dialogs.json`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ContentDialogs {
    #[serde(default)]
    pub npcs: Vec<ContentDialogNpc>,
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

/// Диалог одного NPC.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ContentDialogNpc {
    pub id: String,
    #[serde(default)]
    pub root: Option<String>,
    #[serde(default)]
    pub lines: Vec<ContentDialogLine>,
    #[serde(default)]
    pub training: Vec<ContentTrainingEntry>,
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

/// Строка диалога (ветка): текст + реплики-переходы.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ContentDialogLine {
    pub id: String,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub when: Option<ContentDialogWhen>,
    #[serde(default)]
    pub quest: Option<String>,
    #[serde(default)]
    pub every_s: Option<i64>,
    #[serde(default)]
    pub replies: Vec<ContentDialogReply>,
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

/// Реплика игрока: переход `next` или действие `action`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ContentDialogReply {
    pub id: String,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub next: Option<String>,
    #[serde(default)]
    pub when: Option<ContentDialogWhen>,
    #[serde(default)]
    pub action: Option<String>,
    /// M43e: реплика сразу берёт квест (после неё начинается поручение).
    #[serde(default)]
    pub accept_quest: Option<String>,
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

/// Условия видимости строки/реплики (AND; незаданные ключи не проверяются).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ContentDialogWhen {
    #[serde(default)]
    pub gender: Option<String>,
    #[serde(default)]
    pub level: Option<ContentMin>,
    #[serde(default)]
    pub attr: Option<ContentNamedMin>,
    #[serde(default)]
    pub skill: Option<ContentRankMin>,
    #[serde(default)]
    pub profession: Option<ContentRankMin>,
    #[serde(default)]
    pub item: Option<ContentItemQty>,
    /// M43e: у персонажа это поручение активно (взято/к сдаче).
    #[serde(default)]
    pub quest_active: Option<String>,
    /// M43e: цели выполнены, поручение ждёт сдачи у этого NPC.
    #[serde(default)]
    pub quest_turn_in: Option<String>,
    /// M43e: общее поручение на серверном кулдауне (и не взято этим
    /// персонажем) — отдельная реплика «сейчас ничего нет».
    #[serde(default)]
    pub errand_cooldown: Option<String>,
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

/// `when.level = {"min": 5}`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ContentMin {
    pub min: i64,
}

/// `when.attr = {"name": "str", "min": 5}`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ContentNamedMin {
    pub name: String,
    pub min: i64,
}

/// `when.skill/profession = {"id": "...", "min_rank": 1}`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ContentRankMin {
    pub id: String,
    #[serde(default = "one_i64")]
    pub min_rank: i64,
}

/// `when.item` / плата предметом: `{"def_id": "...", "qty": 1}`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ContentItemQty {
    pub def_id: String,
    #[serde(default = "one_i64")]
    pub qty: i64,
}

/// Обучение навыку у NPC (`training[]`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ContentTrainingEntry {
    pub skill: String,
    #[serde(default)]
    pub points: i64,
    #[serde(default)]
    pub gold: i64,
    #[serde(default)]
    pub items: Vec<ContentItemQty>,
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

/// Корень `content/shops.json`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ContentShops {
    #[serde(default)]
    pub npcs: Vec<ContentShopNpc>,
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

/// Магазин одного NPC.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ContentShopNpc {
    pub id: String,
    #[serde(default = "one_f64")]
    pub markup: f64,
    /// M70: интервал обновления ассортимента, секунды.
    #[serde(default = "default_restock_s")]
    pub restock_s: u64,
    /// M70: разброс количества партий товара `def_id -> [min, max]`.
    #[serde(default)]
    pub stock: std::collections::HashMap<String, [i64; 2]>,
    /// M83: какие категории торговец скупает и по какой доле цены покупки
    /// (`potion -> 0.95`). Пусто — скупает всё по общей ставке.
    #[serde(default)]
    pub buys: std::collections::HashMap<String, f64>,
    #[serde(default)]
    pub currencies: Vec<ContentShopCurrency>,
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

/// Валютная вкладка магазина.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ContentShopCurrency {
    pub currency: String,
    #[serde(default = "one_f64")]
    pub rate: f64,
    #[serde(default)]
    pub items: Vec<String>,
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

fn one_f64() -> f64 {
    1.0
}

/// M70: респавн магазина по умолчанию — 10 минут.
pub fn default_restock_s() -> u64 {
    600
}

/// Весь контент каталога (для версии, сида и редактора).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GameContent {
    pub locations: Vec<ContentLocation>,
    pub skills: Vec<ContentSkill>,
    pub items: Vec<ContentItemDef>,
    pub professions: Vec<ContentProfession>,
    pub recipes: Vec<ContentRecipe>,
    pub quests: Vec<ContentQuest>,
    /// M97: деревья талантов по профилям (9 деревьев, 54 таланта).
    #[serde(default)]
    pub talents: Vec<ContentTalentTree>,
    /// M101: тренировочные рецепты мастеров — общий каталог по профессиям
    /// (`content/trainer_recipes.json`); НПС берут из него, чему учить.
    #[serde(default)]
    pub trainer_recipes: Vec<ContentTrainerRecipes>,
}

/// M101: каталог тренировочных рецептов одной профессии.
#[derive(Debug, Clone, Default, serde::Deserialize, serde::Serialize)]
pub struct ContentTrainerRecipes {
    pub profession: String,
    #[serde(default)]
    pub recipes: Vec<ContentTrainerRecipe>,
}

/// M101: рецепт в каталоге обучения и его базовая цена (золото).
#[derive(Debug, Clone, serde::Deserialize, serde::Serialize)]
pub struct ContentTrainerRecipe {
    pub id: String,
    #[serde(default)]
    pub gold: i64,
}

/// M101: корень `content/trainer_recipes.json`.
#[derive(Debug, Clone, Default, serde::Deserialize, serde::Serialize)]
pub struct TrainerRecipesRoot {
    #[serde(default)]
    pub trainers: Vec<ContentTrainerRecipes>,
}
