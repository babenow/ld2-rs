//! Редьюсеры крафта, квестов и криминала (RF4h).

use ld2_protocol::names;

use super::super::*;
use crate::l10n::tf;

impl AppStore {
    /// M43: события очереди крафта — прогресс, крит, очистка.
    fn reduce_craft_queue(&mut self, msg_type: &str, payload: serde_json::Value) -> Vec<Effect> {
        if msg_type == names::EVT_CRAFT_STARTED {
            let Ok(started) = serde_json::from_value::<ld2_protocol::evt::CraftStarted>(payload)
            else {
                return vec![];
            };
            self.craft_progress = Some(CraftProgress {
                recipe_id: started.recipe_id,
                started_ms: started.started_ms,
                finishes_ms: started.finishes_ms,
                index: started.index,
                total: started.total,
                quality: started.quality,
                gold: false,
            });
            return vec![];
        }
        if msg_type == names::EVT_CRAFT_CRIT {
            let Ok(crit) = serde_json::from_value::<ld2_protocol::evt::CraftCrit>(payload) else {
                return vec![];
            };
            if let Some(progress) = self.craft_progress.as_mut() {
                progress.started_ms = crit.started_ms;
                progress.finishes_ms = crit.finishes_ms;
                progress.quality = crit.quality;
                progress.gold = true;
            }
            self.push_log(LogKind::Loot, t(self.lang, Key::CraftCritLog).to_string());
            return vec![];
        }
        if msg_type == names::EVT_CRAFT_QUEUE_CLEARED {
            let reason = payload["reason"].as_str().unwrap_or("").to_string();
            self.craft_progress = None;
            // M60 (заказчик): при отмене — «Изготовление {имя} прервано»;
            // без имени (старый сервер) — прежняя строка с причиной.
            let item_name = payload["item_name"].as_str().unwrap_or("").to_string();
            let line = if item_name.is_empty() {
                tf(
                    self.lang,
                    Key::CraftQueueClearedLog,
                    &[("{reason}", &reason)],
                )
            } else {
                tf(
                    self.lang,
                    Key::CraftInterruptedLog,
                    &[("{name}", &item_name)],
                )
            };
            self.push_log(LogKind::Loot, line);
        }
        vec![]
    }

    /// Крафт/квесты/криминал: `evt/craft/*`, `evt/quest/*`, `evt/crime/*` (RF4h).
    /// M91: строки журнала о квесте — взятие/готовность/сдача и полученный
    /// опыт (переведены; `Available`/`Unknown` в журнал не пишутся).
    fn log_quest_update(
        &mut self,
        quest: &ld2_protocol::types::QuestState,
        pool: Option<i64>,
        old_pool: Option<i64>,
    ) {
        let title = quest.title.clone().unwrap_or_else(|| quest.id.clone());
        let phase = match quest.state {
            ld2_protocol::types::QuestPhase::Active => Some(Key::QuestLogAccepted),
            ld2_protocol::types::QuestPhase::TurnIn => Some(Key::QuestLogReady),
            ld2_protocol::types::QuestPhase::Done => Some(Key::QuestLogDone),
            _ => None,
        };
        if let Some(key) = phase {
            self.push_log(LogKind::Quest, tf(self.lang, key, &[("title", &title)]));
        }
        if let (Some(pool), Some(old)) = (pool, old_pool) {
            if pool > old {
                self.push_log(
                    LogKind::Quest,
                    tf(
                        self.lang,
                        Key::QuestLogXp,
                        &[
                            ("xp", &(pool - old).to_string()),
                            ("pool", &pool.to_string()),
                        ],
                    ),
                );
            }
        }
    }

    pub(crate) fn reduce_craft(
        &mut self,
        msg_type: &str,
        payload: serde_json::Value,
    ) -> Vec<Effect> {
        match msg_type {
            names::EVT_CRAFT_STARTED | names::EVT_CRAFT_CRIT | names::EVT_CRAFT_QUEUE_CLEARED => {
                self.reduce_craft_queue(msg_type, payload)
            }
            names::EVT_QUEST_PROGRESS | names::EVT_QUEST_UPDATED => {
                #[derive(serde::Deserialize)]
                struct WithQuest {
                    quest: QuestState,
                    #[serde(default)]
                    pool_left: Option<i64>,
                }
                let Ok(w) = serde_json::from_value::<WithQuest>(payload) else {
                    return vec![];
                };
                // M91: старый пул — для строки «получен опыт» в журнале.
                let old_pool = self.snapshot.as_ref().map(|snap| snap.char.xp_pool);
                // ФР-12: замена квеста в снапшоте + пул от сдачи (§7).
                if let Some(snap) = self.snapshot.as_mut() {
                    if let Some(pool) = w.pool_left {
                        snap.char.xp_pool = pool;
                    }
                    if let Some(q) = snap.char.quests.iter_mut().find(|q| q.id == w.quest.id) {
                        *q = w.quest.clone();
                    } else {
                        snap.char.quests.push(w.quest.clone());
                    }
                }
                // M18/F35: квест взят/сдан — убирается из открытого диалога
                // NPC (реплики и кнопки не врут).
                if let Some(dialog) = self.npc_dialog.as_mut() {
                    if !matches!(w.quest.state, ld2_protocol::types::QuestPhase::Available) {
                        dialog.quests.retain(|q| q.id != w.quest.id);
                    }
                }
                self.log_quest_update(&w.quest, w.pool_left, old_pool);
                vec![]
            }
            names::EVT_CRAFT_RESULT => {
                if serde_json::from_value::<ld2_protocol::evt::CraftResult>(payload).is_err() {
                    return vec![];
                }
                self.craft_progress = None;
                // M43e: итоговые строки даёт сервер через
                // `evt/journal/message` («Вы получили …», «Вы выковали …»,
                // «Вам не удалось выковать …»); id рецепта в журнал не
                // попадает.
                vec![]
            }
            names::EVT_CRAFT_RECIPE_LEARNED => {
                let recipe_id = payload["recipe_id"]
                    .as_str()
                    .unwrap_or_default()
                    .to_string();
                let name = payload["name"]
                    .as_str()
                    .map(str::to_string)
                    .unwrap_or_else(|| recipe_id.clone());
                self.recipes_loaded = false;
                self.push_log(
                    LogKind::Loot,
                    tf(self.lang, Key::RecipeLearnedLog, &[("{name}", &name)]),
                );
                vec![]
            }
            names::EVT_CRAFT_PROFESSION => {
                #[derive(serde::Deserialize)]
                struct WithProfession {
                    profession: ld2_protocol::types::ProfessionSnapshot,
                    #[serde(default)]
                    name: Option<String>,
                    #[serde(default)]
                    gain: Option<i64>,
                }
                let Ok(w) = serde_json::from_value::<WithProfession>(payload) else {
                    return vec![];
                };
                let old = self.snapshot.as_ref().and_then(|s| {
                    s.char
                        .professions
                        .iter()
                        .find(|p| p.id == w.profession.id)
                        .map(|p| (p.level, p.rank))
                });
                if let Some(snap) = self.snapshot.as_mut() {
                    if let Some(p) = snap
                        .char
                        .professions
                        .iter_mut()
                        .find(|p| p.id == w.profession.id)
                    {
                        *p = w.profession.clone();
                    } else {
                        snap.char.professions.push(w.profession.clone());
                    }
                }
                // M22: журнал на русском (имя из контента) — ранг
                // только при смене, опыт и уровень профессии отдельно.
                let name = w.name.clone().unwrap_or_else(|| w.profession.id.clone());
                if old.is_none_or(|(_, rank)| rank != w.profession.rank) {
                    self.push_log(
                        LogKind::Loot,
                        format!("Профессия «{name}»: ранг {}", w.profession.rank),
                    );
                }
                if let Some(gain) = w.gain.filter(|g| *g > 0) {
                    self.push_log(LogKind::Xp, format!("{name}: опыт +{gain}"));
                }
                // Условие устойчиво: если записи в снапшоте ещё не
                // было (old=None) — сравниваем с0, иначе повышение
                // терялось (фикс: строка «+N» приходила, а об уровне —
                // нет).
                if w.profession.level > old.map(|(level, _)| level).unwrap_or(0) {
                    self.push_log(
                        LogKind::Xp,
                        format!("Уровень профессии {name}: {}", w.profession.level),
                    );
                }
                vec![]
            }
            names::EVT_CRIME_STATUS => {
                let Ok(update) = serde_json::from_value::<CrimeStatusUpdate>(payload) else {
                    return vec![];
                };
                // ФР-11: полная замена списка — клиент НЕ пересчитывает blend (§4.10).
                if let Some(snap) = self.snapshot.as_mut() {
                    snap.char.crime.statuses = update.statuses.clone();
                }
                let text = update.log_hint.unwrap_or_else(|| {
                    let kinds: Vec<&str> =
                        update.statuses.iter().map(|s| s.kind.as_str()).collect();
                    if kinds.is_empty() {
                        "Статусы преступления сняты".to_string()
                    } else {
                        format!("Статусы: {}", kinds.join(", "))
                    }
                });
                self.push_log(LogKind::Crime, text);
                vec![]
            }
            names::EVT_CRIME_ADDED => {
                let Ok(added) = serde_json::from_value::<CrimeAdded>(payload) else {
                    return vec![];
                };
                // Журнал + обновление бейджей (досерверный срок — как есть).
                self.crime_log.push(added.log_entry.clone());
                if let Some(snap) = self.snapshot.as_mut() {
                    snap.char
                        .crime
                        .statuses
                        .retain(|s| s.kind != added.status.kind);
                    snap.char.crime.statuses.push(added.status);
                }
                self.push_log(
                    LogKind::Crime,
                    format!(
                        "{}: +{}с (итого {}с)",
                        added.log_entry.kind, added.log_entry.delta_s, added.log_entry.total_s
                    ),
                );
                vec![]
            }
            names::EVT_CRIME_REMOVED => {
                let Ok(removed) = serde_json::from_value::<CrimeRemoved>(payload) else {
                    return vec![];
                };
                if let Some(snap) = self.snapshot.as_mut() {
                    snap.char.crime.statuses.retain(|s| s.kind != removed.kind);
                }
                self.push_log(LogKind::Crime, format!("Статус «{}» снят", removed.kind));
                vec![]
            }
            _ => vec![],
        }
    }
}
