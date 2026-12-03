//! M71: признаки «команда в полёте» для индикаторов загрузки.

use super::types::AppStore;
use super::Act;

impl AppStore {
    /// Команда ждёт ответа (в очереди корреляции или последняя).
    pub fn is_pending(&self, act: Act) -> bool {
        self.pending == Some(act) || self.pending_queue.contains(&act)
    }

    /// Есть ли хоть одна команда в полёте (для тика и спиннеров).
    pub fn has_pending(&self) -> bool {
        self.pending.is_some() || !self.pending_queue.is_empty()
    }
}
