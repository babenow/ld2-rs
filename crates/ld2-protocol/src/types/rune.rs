//! Руны и сокеты (M18, M102): снапшот заряда/энергии и типа слота.
use serde::{Deserialize, Serialize};

/// Заряды руны в сокете (D4: каст тратит ману И заряд).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RuneInfo {
    pub name: String,
    pub spell: String,
    pub charges: i32,
    pub max: i32,
    /// M102: затрата рунной энергии за каст/прок (аддитивно §11).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cost: Option<i64>,
    /// M17/F30a: +урон руны в оружии (аддитивно §6: `None` — у
    /// сервера без поля).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub damage: Option<i64>,
    /// M17/F30g: определение руны — ключ кулдауна каста на клиенте.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub def_id: Option<String>,
    /// M18/F58f: настраиваемый знак руны — контент-поле `glyph`
    /// (параметры руны, `stats.glyph`); латинская буква `a..=z`/`A..=Z`
    /// — глиф шрифта Dwarven Runes. Аддитивно §11: поля нет у сервера
    /// или руны → клиент фолбэчит стабильным хешем имени руны.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub glyph: Option<String>,
    /// M104: слово занимает несколько сокетов; `false` — копия-заполнитель
    /// (второй/третий слот), чтобы каст и прок срабатывали один раз.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub word_owner: Option<bool>,
    /// M24: класс руны (`stats.class`: warrior|archer|mage) — каст
    /// и авто-приём только своему классу; аддитивно §11: поля нет у
    /// сервера/старой записи → любому классу.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub class: Option<String>,
    /// M18/F58f: раритет вставленного предмета — у самоцвета символ
    /// в отображении зависит от него (предмет и слот). Сервер кладёт
    /// при инкрустации (§8); аддитивно §11: поля нет → клиент
    /// показывает слот прежним символом ◈.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rarity: Option<String>,
    /// M18/F58f: подпись занятого слота — что даёт вставка (урон/шанс/
    /// бафф/эффект/трата; для самоцвета — атрибут). Сервер формирует
    /// при инкрустации (§8 — сервер-истина); аддитивно §11: старый
    /// сервер/старые записи без поля → клиент показывает без подписи.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<Vec<String>>,
}

/// Сокет посоха: `rune: null` — свободный (`◈◈○` в UI, ФР-09).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Socket {
    pub index: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rune: Option<RuneInfo>,
    /// M18/F58 (ADR-012): тип слота — что он принимает (`rune` | `gem`).
    /// Аддитивно §11: старый сервер поля не шлёт → клиент фолбэчит по
    /// типу предмета (прежнее поведение: броня — самоцветы,
    /// оружие/посох — руны).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accepts: Option<String>,
}
