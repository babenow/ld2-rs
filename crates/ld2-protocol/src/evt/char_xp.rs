//! M98: событие опыта — навык и прогресс персонажа в одном пакете.

use serde::{Deserialize, Serialize};

/// Начисление XP навыку (§8; `xp_points_left` — M96: остаток очков опыта
/// после оплаты ранга у тренера).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CharXp {
    pub skill_id: String,
    pub amount: i64,
    pub skill_xp: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rank: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub xp_to_next: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub xp_points_left: Option<i64>,
    /// M98: опыт/уровень персонажа — шкала обновляется сразу, без resync.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub progress: Option<CharXpProgress>,
}

/// M98: прогресс персонажа в событии опыта (унифицировано с квестами).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CharXpProgress {
    pub total_xp: i64,
    pub level: u32,
    pub xp_in_level: i64,
    pub xp_to_next: i64,
}
