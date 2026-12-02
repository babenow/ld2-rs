//! M43: события очереди крафта — прогресс, крит и очистка.

use serde::{Deserialize, Serialize};

/// Начало очередного крафта: серверные времена для интерполяции полосы.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CraftStarted {
    pub recipe_id: String,
    /// Epoch-мс начала.
    pub started_ms: i64,
    /// Epoch-мс окончания (без крита).
    pub finishes_ms: i64,
    /// Номер текущего предмета (1-based).
    pub index: u32,
    pub total: u32,
    /// Целевая ступень качества (0 — обычный крафт без крита).
    pub quality: u8,
}

/// Крит в процессе: полоса золотеет и перезапускается для следующей ступени.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CraftCrit {
    pub recipe_id: String,
    pub quality: u8,
    pub started_ms: i64,
    pub finishes_ms: i64,
}

/// Очередь очищена (уход/урон/выход/отмена/нехватка материалов).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CraftQueueCleared {
    /// `cancelled` | `left_station` | `damage` | `logout` | `restart` | `ingredients`.
    pub reason: String,
    /// M60: название прерванного изделия — строка журнала
    /// «Изготовление {имя} прервано» (нет — старое «Очередь очищена»).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item_name: Option<String>,
}
