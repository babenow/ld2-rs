//! Прогресс персонажа: обучение у тренеров и таланты (M97).

use serde::{Deserialize, Serialize};

/// M18/F44/ADR-009: повышение ранга навыка у тренера через диалог —
/// шкала навыка 100 % + очки опыта (пул) + плата из диалога NPC.
/// Заменяет `char.xp_invest` (обходил гейт 100 %).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct SkillTrain {
    pub entity_id: String,
    pub skill_id: String,
}

/// M97: изучение таланта — 1 очко талантов за ранг; дерево, ярус и
/// уровень проверяет сервер.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct TalentLearn {
    pub talent_id: String,
}

/// M97: сброс всех талантов (очки возвращаются, бесплатно в v1).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct TalentReset {}
