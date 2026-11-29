//! M43: активная очередь крафта (in-memory; возврат материалов — в БД).

/// Текущий крафт в очереди.
#[derive(Debug, Clone)]
pub struct CraftQueue {
    pub recipe_id: String,
    pub station: Option<String>,
    pub total: u32,
    pub done: u32,
    /// Старт текущего крафта, epoch-мс.
    pub started_ms: i64,
    /// Окончание текущего крафта без крита, epoch-мс.
    pub finishes_ms: i64,
    /// Длительность одной ступени, мс.
    pub duration_ms: i64,
    /// Момент крита, если бросок удался.
    pub crit_at_ms: Option<i64>,
    /// Целевая ступень качества (1–4) для шанса/крита.
    pub quality: u8,
    /// Крит уже случился — золотая фаза.
    pub gold: bool,
    /// M43e: бросок успеха крафта (материалы уже списаны).
    pub success: bool,
    /// Входы текущего крафта для возврата (JSON-массив ContentInput).
    pub refund: serde_json::Value,
}

impl CraftQueue {
    pub fn current_index(&self) -> u32 {
        self.done + 1
    }
}
