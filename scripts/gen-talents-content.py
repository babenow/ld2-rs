#!/usr/bin/env python3
"""M97: генератор деревьев талантов (content/talents.json).

Правила (docs/plans/M97-talents.md):
- три класса (профиля) — war/arc/mag, по три дерева, по шесть талантов;
- максимум 5 рангов, каждый ранг — 1 очко талантов;
- ярус N открывается после 5·(N−1) вложенных в дерево очков;
- эффект задаётся плоским (`value`, без `pct`) или процентным
  (`pct: true`, value = проценты) значением на ранг.

Запуск идемпотентен: повторная генерация даёт байт-в-байт тот же файл.
"""

import json
import pathlib

ROOT = pathlib.Path(__file__).resolve().parent.parent
OUT = ROOT / "content" / "talents.json"

# param -> (подпись эффекта, суффикс в описании)
PARAMS = {
    "damage": "урон",
    "accuracy": "точность",
    "crit_chance": "шанс крита",
    "crit_damage": "сила крита",
    "armor": "броня",
    "dodge": "уклонение",
    "parry_chance": "парирование",
    "block_chance": "блок",
    "magic_defense": "маг. защита",
    "magic_dodge": "маг. уклонение",
    "magic_resist": "маг. сопротивление",
    "magic_dispel": "маг. рассеивание",
    "magic_crit_chance": "шанс маг. крита",
    "magic_crit_damage": "сила маг. крита",
    "str": "сила",
    "dex": "ловкость",
    "vit": "выносливость",
    "int": "интеллект",
    "spir": "духовность",
    "hp": "здоровье",
    "mp": "мана",
}


def talent(tid, name, effect, value, ranks=5, pct=False, desc=None):
    """Один талант: эффект на ранг и описание."""
    label = PARAMS[effect]
    suffix = "%" if pct else ""
    text = desc or f"+{value}{suffix} к показателю «{label}» за ранг"
    return {
        "id": tid,
        "name": name,
        "max_rank": ranks,
        "effects": [{"param": effect, "value": value, "pct": pct}],
        "description": text,
    }


def tree(tid, profile, name, talents):
    """Дерево: таланты получают ярус и порог вложенных очков."""
    rows = []
    for tier, item in enumerate(talents, start=1):
        row = dict(item)
        row["tier"] = tier
        row["requires"] = 5 * (tier - 1)
        rows.append(row)
    return {"id": tid, "profile": profile, "name": name, "talents": rows}


TREES = [
    # ---------------- Воин ----------------
    tree(
        "war_arms", "warrior", "Оружие",
        [
            talent("war_arms_power", "Сила удара", "damage", 2, pct=True),
            talent("war_arms_precision", "Точность", "accuracy", 2),
            talent("war_arms_bleed", "Кровопускание", "crit_chance", 2, pct=True),
            talent("war_arms_mastery", "Мастерство", "crit_damage", 4, pct=True),
            talent("war_arms_crush", "Сокрушение", "str", 1),
            talent("war_arms_execute", "Казнь", "damage", 4, pct=True),
        ],
    ),
    tree(
        "war_protection", "warrior", "Защита",
        [
            talent("war_prot_fortress", "Крепость", "armor", 3, pct=True),
            talent("war_prot_stamina", "Стойкость", "vit", 1),
            talent("war_prot_shield", "Щит", "block_chance", 2, pct=True),
            talent("war_prot_parry", "Парирование", "parry_chance", 2, pct=True),
            talent("war_prot_unbroken", "Несокрушимость", "hp", 1, pct=True),
            talent("war_prot_bastion", "Бастион", "armor", 5, pct=True),
        ],
    ),
    tree(
        "war_fury", "warrior", "Неистовство",
        [
            talent("war_fury_rage", "Ярость", "damage", 2, pct=True),
            talent("war_fury_double", "Двойной удар", "crit_chance", 2, pct=True),
            talent("war_fury_swift", "Быстрота", "dodge", 1, pct=True),
            talent("war_fury_thirst", "Жажда боя", "str", 1),
            talent("war_fury_berserk", "Берсерк", "crit_damage", 4, pct=True),
            talent("war_fury_blood", "Кровожадность", "hp", 2, pct=True),
        ],
    ),
    # ---------------- Лучник ----------------
    tree(
        "arc_marks", "archer", "Меткость",
        [
            talent("arc_marks_aim", "Верный прицел", "accuracy", 3),
            talent("arc_marks_eye", "Острый глаз", "crit_chance", 2, pct=True),
            talent("arc_marks_pierce", "Пронзающий выстрел", "damage", 2, pct=True),
            talent("arc_marks_dex", "Ловкость", "dex", 1),
            talent("arc_marks_lethal", "Смертоносность", "crit_damage", 3, pct=True),
            talent("arc_marks_death", "Смертельный выстрел", "damage", 4, pct=True),
        ],
    ),
    tree(
        "arc_survival", "archer", "Выживание",
        [
            talent("arc_surv_tough", "Закалка", "vit", 1),
            talent("arc_surv_evasion", "Уворот", "dodge", 1, pct=True),
            talent("arc_surv_parry", "Отведение удара", "parry_chance", 1, pct=True),
            talent("arc_surv_skin", "Толстая кожа", "armor", 2, pct=True),
            talent("arc_surv_vitality", "Живучесть", "hp", 1, pct=True),
            talent("arc_surv_resist", "Природная стойкость", "magic_resist", 3),
        ],
    ),
    tree(
        "arc_subtlety", "archer", "Скрытность",
        [
            talent("arc_subtle_aim", "Точный глаз", "accuracy", 2),
            talent("arc_subtle_shadow", "Удар из тени", "crit_chance", 2, pct=True),
            talent("arc_subtle_swift", "Лёгкая поступь", "dodge", 1, pct=True),
            talent("arc_subtle_cunning", "Хитрость", "dex", 1),
            talent("arc_subtle_assassin", "Убийца", "crit_damage", 4, pct=True),
            talent("arc_subtle_mastery", "Мастерство тени", "damage", 3, pct=True),
        ],
    ),
    # ---------------- Маг ----------------
    tree(
        "mag_fire", "mage", "Огонь",
        [
            talent("mag_fire_ignite", "Воспламенение", "magic_crit_chance", 2, pct=True),
            talent("mag_fire_searing", "Испепеление", "magic_crit_damage", 4, pct=True),
            talent("mag_fire_int", "Пламенный разум", "int", 1),
            talent("mag_fire_power", "Мощь пламени", "magic_crit_chance", 3, pct=True),
            talent("mag_fire_pyro", "Пиромантия", "magic_crit_damage", 6, pct=True),
            talent("mag_fire_storm", "Огненный шквал", "magic_crit_damage", 6, pct=True),
        ],
    ),
    tree(
        "mag_frost", "mage", "Лёд",
        [
            talent("mag_frost_ward", "Морозный оберег", "magic_resist", 2),
            talent("mag_frost_armor", "Ледяная броня", "armor", 3, pct=True),
            talent("mag_frost_blood", "Хладнокровие", "vit", 1),
            talent("mag_frost_shatter", "Раскол", "magic_dodge", 2),
            talent("mag_frost_barrier", "Ледяной барьер", "hp", 2, pct=True),
            talent("mag_frost_zero", "Абсолютный ноль", "magic_defense", 3),
        ],
    ),
    tree(
        "mag_arcane", "mage", "Тайная магия",
        [
            talent("mag_arcane_mind", "Арканный разум", "int", 1),
            talent("mag_arcane_flow", "Поток маны", "mp", 1, pct=True),
            talent("mag_arcane_spirit", "Созерцание", "spir", 1),
            talent("mag_arcane_dispel", "Рассеивание", "magic_dispel", 2),
            talent("mag_arcane_power", "Мощь тайной магии", "magic_crit_chance", 2, pct=True),
            talent("mag_arcane_mastery", "Арканное мастерство", "mp", 2, pct=True),
        ],
    ),
]

DOC = {"trees": TREES}


def main():
    text = json.dumps(DOC, ensure_ascii=False, indent=2) + "\n"
    OUT.write_text(text, encoding="utf-8")
    print(f"ok: {OUT} ({len(text)} байт, деревьев {len(TREES)}, талантов {sum(len(t['talents']) for t in TREES)})")


if __name__ == "__main__":
    main()
