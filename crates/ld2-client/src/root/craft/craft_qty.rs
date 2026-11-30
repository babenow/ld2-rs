//! Поддержка окна крафта: нормализация количества и причина блокировки
//! рецепта. Вынесено из craft.rs (бюджет RF0e: файлы > 600 строк — под ратчетом).

use ld2_core::l10n::{t, tf, Key};

use super::Root;

/// Единая нормализация количества крафта: всегда 1..=max
/// (при max<=0 поле удерживается в 1..=1, кнопка «Создать» скрыта).
pub(super) fn clamped(value: i64, max: i64) -> i64 {
    value.clamp(1, max.max(1))
}

impl Root {
    /// Точная причина, почему выбранный рецепт недоступен (для низа окна):
    /// `(красным?, текст)`. Без рецепта — подсказка «выберите рецепт».
    pub(super) fn craft_block_reason(&self) -> Option<(bool, String)> {
        let lang = self.lang;
        let Some(recipe) = self.selected_recipe() else {
            return Some((false, t(lang, Key::CraftSelectHint).to_string()));
        };
        let Some(snap) = self.store.snapshot.as_ref() else {
            return Some((true, t(lang, Key::CraftNoMaterials).to_string()));
        };
        let (prof_rank, prof_level) = snap
            .char
            .professions
            .iter()
            .find(|p| Some(&p.id) == self.craft_profession.as_ref())
            .map(|p| (i64::from(p.rank), i64::from(p.level)))
            .unwrap_or((0, 0));
        let rank = recipe["rank"].as_i64().unwrap_or(1);
        if rank > prof_rank {
            return Some((
                true,
                tf(lang, Key::CraftNeedRank, &[("{n}", &rank.to_string())]),
            ));
        }
        // M43e: уровень рецепта — как `required_level` у руды.
        // Как у жилы: рецепт выше уровня допустим, но не на 25+.
        let need_level = recipe["required_level"].as_i64().unwrap_or(1);
        if need_level.saturating_sub(prof_level.max(1)) >= 25 {
            return Some((
                true,
                tf(
                    lang,
                    Key::CraftNeedLevel,
                    &[("{n}", &need_level.to_string())],
                ),
            ));
        }
        if let Some(station) = recipe["station"].as_str() {
            if self.craft_station.as_deref() != Some(station) {
                return Some((true, t(lang, Key::CraftWrongStation).to_string()));
            }
        }
        if let Some(tool) = recipe["tool"]["type"].as_str() {
            if self.inv_have(None, tool) == 0 {
                let name = recipe["tool"]["name"].as_str().unwrap_or(tool);
                return Some((true, tf(lang, Key::CraftNeedTool, &[("{tool}", name)])));
            }
        }
        if let Some(inputs) = recipe["inputs"].as_array() {
            for input in inputs {
                let need = input["qty"].as_i64().unwrap_or(1);
                if need <= 0 {
                    continue;
                }
                let have = self.inv_have(
                    input["id"].as_str(),
                    input["type"].as_str().unwrap_or_default(),
                );
                if have < need {
                    let name = input["name"]
                        .as_str()
                        .or_else(|| input["type"].as_str())
                        .unwrap_or_default();
                    return Some((
                        true,
                        tf(
                            lang,
                            Key::CraftMissingItem,
                            &[
                                ("{name}", name),
                                ("{have}", &have.to_string()),
                                ("{need}", &need.to_string()),
                            ],
                        ),
                    ));
                }
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::clamped;

    #[test]
    fn craft_qty_clamps_to_max() {
        assert_eq!(clamped(500, 5), 5);
        assert_eq!(clamped(5, 5), 5);
        assert_eq!(clamped(3, 99), 3);
    }

    #[test]
    fn craft_qty_floors_at_one() {
        assert_eq!(clamped(0, 5), 1);
        assert_eq!(clamped(-3, 5), 1);
        assert_eq!(clamped(1, 5), 1);
    }

    #[test]
    fn craft_qty_without_materials_stays_one() {
        // max=0: кнопка «Создать» скрыта, поле удерживается в 1..=1.
        assert_eq!(clamped(7, 0), 1);
        assert_eq!(clamped(1, 0), 1);
    }
}
