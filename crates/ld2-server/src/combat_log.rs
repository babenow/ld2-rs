//! M17/F30f: тексты лога боя (§8) — магические слова заклинаний,
//! скрытый параметр «чем бьёт», выделение жирным (`**...**` — сегменты
//! раскрашивает клиент) и обращение «вы» для самого персонажа.
//!
//! Падежи имён сущностей не склоняются (как и раньше: «Вы бьёте Волк») —
//! открытый контент имён не даёт морфологии.

use crate::consts::{
    ITEM_TYPE_STAFF, ITEM_TYPE_WAND, SKILL_AXE, SKILL_BOW, SKILL_DAGGER, SKILL_POLEARM,
    SKILL_SWORD, SKILL_TWOHAND,
};
use ld2_protocol::spells;

/// Чем бьёт обычным оружием — творительный по навыку/типу предмета.
pub fn weapon_hits_as(skill: Option<&str>, item_type: &str) -> &'static str {
    if item_type == ITEM_TYPE_STAFF {
        return "посохом";
    }
    if item_type == ITEM_TYPE_WAND {
        return "жезлом";
    }
    match skill {
        Some(SKILL_SWORD) => "мечем",
        Some(SKILL_DAGGER) => "кинжалом",
        Some(SKILL_AXE) => "топором",
        Some(SKILL_POLEARM) => "алебардой",
        Some(SKILL_TWOHAND) => "двуручным мечом",
        Some(SKILL_BOW) => "из лука",
        _ => "руками",
    }
}

/// Строка удара заклинанием: кастеру — `{имя}: **слова**, вы бьёте…`,
/// наблюдателям — `{имя}: **слова**. {имя} бьёт…`; урон всегда жирный.
pub fn spell_hit_text(
    spell: &str,
    caster: &str,
    target: &str,
    damage: i64,
    to_caster: bool,
) -> String {
    let hits_as = spells::spell_hits_as(spell).unwrap_or("силой заклинания");
    match spells::spell_words(spell) {
        Some(words) if to_caster => {
            format!("{caster}: **{words}**, вы бьёте {target} {hits_as} **{damage}**")
        }
        Some(words) => {
            format!("{caster}: **{words}**. {caster} бьёт {target} {hits_as} **{damage}**")
        }
        None if to_caster => format!("Вы бьёте {target} {hits_as} **{damage}**"),
        None => format!("{caster} бьёт {target} {hits_as} **{damage}**"),
    }
}

/// M45: магический удар посохом/жезлом (в т.ч. по цели в соседней
/// локации): «Вы бьёте Волк магией посоха **9**». Чем бьёт — тот же
/// творительный оружия (`weapon_hits_as`), но в родительном падеже.
pub fn magic_hit_text(
    source: &str,
    target: &str,
    hits_as: &str,
    damage: i64,
    to_caster: bool,
) -> String {
    let noun = match hits_as {
        "посохом" => "посоха",
        "жезлом" => "жезла",
        _ => "магии",
    };
    if to_caster {
        format!("Вы бьёте {target} магией {noun} **{damage}**")
    } else {
        format!("{source} бьёт {target} магией {noun} **{damage}**")
    }
}

/// Обычный удар/навык: кастеру — «Вы бьёте…», наблюдателям — имя;
/// урон жирный.
pub fn melee_hit_text(
    source: &str,
    target: &str,
    hits_as: &str,
    damage: i64,
    to_caster: bool,
) -> String {
    if to_caster {
        format!("Вы бьёте {target} {hits_as} **{damage}**")
    } else {
        format!("{source} бьёт {target} {hits_as} **{damage}**")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// M17/F30f: форматы кастера/наблюдателя — слова и урон жирные.
    #[test]
    fn spell_text_has_words_and_bold_damage() {
        let mine = spell_hit_text("fire_dart", "Bbnf", "Волк", 10, true);
        assert_eq!(
            mine,
            "Bbnf: **Farta Lussen**, вы бьёте Волк струёй пламени **10**"
        );
        let theirs = spell_hit_text("fire_dart", "Bbnf", "Волк", 10, false);
        assert_eq!(
            theirs,
            "Bbnf: **Farta Lussen**. Bbnf бьёт Волк струёй пламени **10**"
        );
        // Неизвестное заклинание — без слов, но с ударом и жирным уроном.
        let plain = spell_hit_text("mystery", "Bbnf", "Волк", 5, true);
        assert_eq!(plain, "Вы бьёте Волк силой заклинания **5**");
    }

    #[test]
    fn melee_text_by_weapon() {
        assert_eq!(weapon_hits_as(Some("sword"), "weapon"), "мечем");
        assert_eq!(weapon_hits_as(Some("axe"), "weapon"), "топором");
        assert_eq!(weapon_hits_as(None, "staff"), "посохом");
        assert_eq!(weapon_hits_as(None, "wand"), "жезлом");
        assert_eq!(weapon_hits_as(None, "weapon"), "руками");
        let mine = melee_hit_text("Bbnf", "Волк", "мечем", 7, true);
        assert_eq!(mine, "Вы бьёте Волк мечем **7**");
        let theirs = melee_hit_text("Bbnf", "Волк", "мечем", 7, false);
        assert_eq!(theirs, "Bbnf бьёт Волк мечем **7**");
    }
}
