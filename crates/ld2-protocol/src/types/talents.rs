//! M97: типы деревьев талантов — каталог для окна «Таланты» и изученные ранги.

use serde::{Deserialize, Serialize};

use super::JsonMap;

/// M97: эффект таланта в каталоге дерева (значение на ранг).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TalentEffectState {
    /// Параметр: атрибут (`str`…), `hp`/`mp` или производная
    /// характеристика (`damage`, `crit_chance`, …).
    pub param: String,
    /// Значение за один ранг.
    pub value: i64,
    /// `true` — значение в процентах.
    #[serde(default)]
    pub pct: bool,
    #[serde(flatten, default)]
    pub extra: JsonMap,
}

/// M97: талант в каталоге дерева (для окна «Таланты»).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TalentSnapshot {
    pub id: String,
    pub name: String,
    pub max_rank: u32,
    pub tier: u32,
    /// Сколько очков вложено в дерево, чтобы открыть талант.
    pub requires: u32,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub effects: Vec<TalentEffectState>,
    #[serde(flatten, default)]
    pub extra: JsonMap,
}

/// M97: дерево талантов профиля (в снапшоте — деревья своего класса).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TalentTreeSnapshot {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub talents: Vec<TalentSnapshot>,
    #[serde(flatten, default)]
    pub extra: JsonMap,
}

/// M97: изученный талант — id и число рангов.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TalentState {
    pub id: String,
    pub rank: u32,
    #[serde(flatten, default)]
    pub extra: JsonMap,
}
