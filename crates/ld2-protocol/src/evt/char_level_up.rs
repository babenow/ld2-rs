//! `evt/char/level_up` — новый уровень персонажа (M22) и очки за него (M96).

use serde::{Deserialize, Serialize};

/// M22: новый уровень персонажа — журнал: себе «Вы получили новый
/// уровень!…», остальным в локации «{имя} получил(а) новый уровень!».
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CharLevelUp {
    pub char_id: String,
    pub name: String,
    /// `male` | `female` — «получил/получила».
    pub gender: String,
    pub level: u32,
    /// M96: очки опыта после начисления за уровни.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub xp_points: Option<i64>,
    /// M96: очки талантов после начисления за уровни.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub talent_points: Option<i64>,
    /// M96: общий опыт и шкала — чтобы клиент обновил лист без снапшота.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub total_xp: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub xp_to_next: Option<i64>,
}
