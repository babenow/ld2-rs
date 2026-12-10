#!/usr/bin/env python3
"""M109: активные и пассивные способности классов (замена M97-генератора).

Пишет `content/skills.json` (поле `active` у 7 базовых навыков) и
`content/talents.json` (9 деревьев по 12 талантов: 2 активных и 10
пассивных, по два на ярус; ранги 5/3, 1/2, 3/5, 1/5, 3/3, 5/5 — всего
41 очко на ветку). Скрипт идемпотентен: повторный запуск даёт тот же JSON.
"""

import json
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SKILLS = ROOT / "content" / "skills.json"
TALENTS = ROOT / "content" / "talents.json"

# Базовые активные навыки (docs/skills.md §4): открываются рангом навыка.
BASE_ACTIVES = {
    "sword": {
        "id": "power_strike",
        "name": "Мощный удар",
        "description": "×1.8 урона одной цели.",
        "kind": "damage",
        "cost": 25,
        "cooldown_s": 8,
        "damage_mult": 1.8,
        "profile": "warrior",
        "req_rank": 5,
    },
    "axe": {
        "id": "cleave",
        "name": "Раскол",
        "description": "×1.4 урона и 20% шанс оглушить цель на 2 с.",
        "kind": "stun",
        "cost": 30,
        "cooldown_s": 12,
        "damage_mult": 1.4,
        "stun_chance": 20,
        "stun_s": 2,
        "profile": "warrior",
        "req_rank": 8,
    },
    "block": {
        "id": "shield_bash",
        "name": "Удар щитом",
        "description": "×1.0 урона и оглушение цели на 2 с.",
        "kind": "stun",
        "cost": 20,
        "cooldown_s": 15,
        "damage_mult": 1.0,
        "stun_chance": 100,
        "stun_s": 2,
        "profile": "warrior",
        "req_rank": 8,
    },
    "bow": {
        "id": "volley",
        "name": "Град стрел",
        "description": "×1.5 урона одной цели.",
        "kind": "damage",
        "cost": 25,
        "cooldown_s": 10,
        "damage_mult": 1.5,
        "profile": "archer",
        "req_rank": 12,
    },
    "stealth": {
        "id": "ambush",
        "name": "Засада",
        "description": "×2.5 урона из скрытности.",
        "kind": "damage",
        "cost": 35,
        "cooldown_s": 30,
        "damage_mult": 2.5,
        "profile": "archer",
        "req_rank": 10,
        "req_skills": {"dagger": 5},
    },
    "survival": {
        "id": "second_wind",
        "name": "Второе дыхание",
        "description": "Лечит 10% максимального здоровья.",
        "kind": "heal",
        "cost": 20,
        "cooldown_s": 120,
        "heal_pct": 10,
        "req_rank": 15,
    },
    "leadership": {
        "id": "rally",
        "name": "Стойкость",
        "description": "+10% урона группе на 20 с.",
        "kind": "buff",
        "cost": 30,
        "cooldown_s": 60,
        "buff_pct": 10,
        "buff_s": 20,
        "req_rank": 10,
    },
}


def focused(mult, per_rank, **rest):
    """Активный талант-урон: базовый множитель и прирост за ранг."""
    active = {
        "kind": "damage",
        "cooldown_s": rest.pop("cooldown_s", 20),
        "cost": rest.pop("cost", 20),
        "damage_mult": mult,
        "per_rank_damage": per_rank,
    }
    active.update(rest)
    return active


def talent_active(id, name, description, active, max_rank=1):
    return {
        "id": id,
        "name": name,
        "description": description,
        "active": {"id": id, "name": name, "description": description, "req_rank": 1, **active},
        "max_rank": max_rank,
    }


def passive(id, name, description, effects, max_rank=5):
    return {
        "id": id,
        "name": name,
        "description": description,
        "effects": effects,
        "max_rank": max_rank,
    }


def effect(param, value, pct=False):
    return {"param": param, "value": value, "pct": pct}


# M110: второй талант в каждом ярусе — вариативность выбора.
# Ранги дополнений по ярусам: 3/2/5/5/3/5 (итого 23; с базовыми 18 — 41
# очко на ветку, а на 60 уровне персонаж имеет 51 очко: 1 ветка + ~25%
# второй).
EXTRA_RANKS = [3, 2, 5, 5, 3, 5]
EXTRA = {
    "war_arms": [
        ("war_arms_sharpen", "Заточка", "+2% критического урона за ранг.", [effect("crit_damage", 2, True)]),
        ("war_arms_rend", "Рассечение", "+2% урона за ранг.", [effect("damage", 2, True)]),
        ("war_arms_stance", "Стойка бойца", "+1% шанса парирования за ранг.", [effect("parry_chance", 1, True)]),
        ("war_arms_bloodlust", "Жажда крови", "+2% урона за ранг.", [effect("damage", 2, True)]),
        ("war_arms_battlefury", "Боевая ярость", "+2% шанса крита за ранг.", [effect("crit_chance", 2, True)]),
        ("war_arms_blademaster", "Мастер клинка", "+2 точности за ранг.", [effect("accuracy", 2)]),
    ],
    "war_protection": [
        ("war_protection_toughness", "Стойкость", "+2% максимального HP за ранг.", [effect("hp", 2, True)]),
        ("war_protection_reflect", "Отражение", "+1% шанса парирования за ранг.", [effect("parry_chance", 1, True)]),
        ("war_protection_thick_skin", "Толстая кожа", "+2% брони за ранг.", [effect("armor", 2, True)]),
        ("war_protection_indomitable", "Несокрушимость", "+3% максимального HP за ранг.", [effect("hp", 3, True)]),
        ("war_protection_counter", "Контрудар", "+2% шанса блока за ранг.", [effect("block_chance", 2, True)]),
        ("war_protection_stone_will", "Каменная воля", "+2% сопротивления магии за ранг.", [effect("magic_resist", 2, True)]),
    ],
    "war_fury": [
        ("war_fury_ferocity", "Бешенство", "+1% шанса крита за ранг.", [effect("crit_chance", 1, True)]),
        ("war_fury_bloodthirst", "Кровожадность", "+2% урона за ранг.", [effect("damage", 2, True)]),
        ("war_fury_reckless", "Безрассудство", "+3% критического урона за ранг.", [effect("crit_damage", 3, True)]),
        ("war_fury_frenzy", "Исступление", "+2% шанса крита за ранг.", [effect("crit_chance", 2, True)]),
        ("war_fury_berserker", "Ярость берсерка", "+3% урона за ранг.", [effect("damage", 3, True)]),
        ("war_fury_unbroken", "Неукротимость", "+2% максимального HP за ранг.", [effect("hp", 2, True)]),
    ],
    "arc_marks": [
        ("arc_marks_keen_eye", "Наметанный глаз", "+1% шанса крита за ранг.", [effect("crit_chance", 1, True)]),
        ("arc_marks_quick_shot", "Быстрый выстрел", "+2% урона за ранг.", [effect("damage", 2, True)]),
        ("arc_marks_sniper", "Снайпер", "+3% критического урона за ранг.", [effect("crit_damage", 3, True)]),
        ("arc_marks_steady_aim", "Точный глаз", "+2 точности за ранг.", [effect("accuracy", 2)]),
        ("arc_marks_squall", "Шквал", "+2% урона за ранг.", [effect("damage", 2, True)]),
        ("arc_marks_hunter", "Охотник", "+2% шанса крита за ранг.", [effect("crit_chance", 2, True)]),
    ],
    "arc_survival": [
        ("arc_survival_forest_spirit", "Дух леса", "+1% уклонения за ранг.", [effect("dodge", 1, True)]),
        ("arc_survival_tough", "Стойкость охотника", "+2% максимального HP за ранг.", [effect("hp", 2, True)]),
        ("arc_survival_slip", "Скольжение", "+2% сопротивления магии за ранг.", [effect("magic_resist", 2, True)]),
        ("arc_survival_nature_ward", "Природная защита", "+2% брони за ранг.", [effect("armor", 2, True)]),
        ("arc_survival_regen", "Регенерация", "+3% максимального HP за ранг.", [effect("hp", 3, True)]),
        ("arc_survival_hardy", "Живучесть", "+1 выносливости за ранг.", [effect("vit", 1)]),
    ],
    "arc_subtlety": [
        ("arc_subtlety_shadow_blade", "Клинок из тени", "+1% урона за ранг.", [effect("damage", 1, True)]),
        ("arc_subtlety_surprise", "Внезапность", "+2% шанса крита за ранг.", [effect("crit_chance", 2, True)]),
        ("arc_subtlety_poison", "Яд", "+2% урона за ранг.", [effect("damage", 2, True)]),
        ("arc_subtlety_nimble", "Ловкач", "+3% уклонения за ранг.", [effect("dodge", 3, True)]),
        ("arc_subtlety_cloak", "Маскировка", "+3% критического урона за ранг.", [effect("crit_damage", 3, True)]),
        ("arc_subtlety_shade", "Тёмное чутьё", "+2% шанса крита за ранг.", [effect("crit_chance", 2, True)]),
    ],
    "mag_fire": [
        ("mag_fire_heat", "Жар", "+2% маг. критического урона за ранг.", [effect("magic_crit_damage", 2, True)]),
        ("mag_fire_flash", "Вспышка", "+2% шанса маг. крита за ранг.", [effect("magic_crit_chance", 2, True)]),
        ("mag_fire_stream", "Пламенный поток", "+2% урона за ранг.", [effect("damage", 2, True)]),
        ("mag_fire_ash", "Пепел", "+2% маг. критического урона за ранг.", [effect("magic_crit_damage", 2, True)]),
        ("mag_fire_pyromania", "Пиромания", "+3% урона за ранг.", [effect("damage", 3, True)]),
        ("mag_fire_incinerate", "Испепеление", "+2% шанса маг. крита за ранг.", [effect("magic_crit_chance", 2, True)]),
    ],
    "mag_frost": [
        ("mag_frost_cold", "Стужа", "+2% сопротивления магии за ранг.", [effect("magic_resist", 2, True)]),
        ("mag_frost_ice_armor", "Ледяной панцирь", "+2% брони за ранг.", [effect("armor", 2, True)]),
        ("mag_frost_frost", "Мороз", "+2% урона за ранг.", [effect("damage", 2, True)]),
        ("mag_frost_deep_freeze", "Промерзание", "+2% шанса маг. крита за ранг.", [effect("magic_crit_chance", 2, True)]),
        ("mag_frost_shackles", "Ледяные оковы", "+2% сопротивления магии за ранг.", [effect("magic_resist", 2, True)]),
        ("mag_frost_absolute", "Абсолютный ноль", "+3% маг. критического урона за ранг.", [effect("magic_crit_damage", 3, True)]),
    ],
    "mag_arcane": [
        ("mag_arcane_clarity", "Ясность", "+1% шанса маг. крита за ранг.", [effect("magic_crit_chance", 1, True)]),
        ("mag_arcane_meditation", "Медитация", "+3% максимальной маны за ранг.", [effect("mp", 3, True)]),
        ("mag_arcane_weave", "Плетение", "+2% урона за ранг.", [effect("damage", 2, True)]),
        ("mag_arcane_archmage_power", "Чародейская мощь", "+3% маг. критического урона за ранг.", [effect("magic_crit_damage", 3, True)]),
        ("mag_arcane_astral", "Астральный щит", "+2% максимального HP за ранг.", [effect("hp", 2, True)]),
        ("mag_arcane_archmage", "Архимаг", "+2% шанса маг. крита за ранг.", [effect("magic_crit_chance", 2, True)]),
    ],
}


def tree(tree_id, profile, name, actives, passives):
    """M110: два таланта в каждом ярусе и порог = сумма рангов прошлых ярусов."""
    extra = EXTRA[tree_id]
    tiers = [
        [passive(*passives[0], max_rank=5), passive(*extra[0], max_rank=EXTRA_RANKS[0])],
        [talent_active(*actives[0]), passive(*extra[1], max_rank=EXTRA_RANKS[1])],
        [passive(*passives[1], max_rank=3), passive(*extra[2], max_rank=EXTRA_RANKS[2])],
        [passive(*passives[2], max_rank=1), passive(*extra[3], max_rank=EXTRA_RANKS[3])],
        [talent_active(*actives[1], max_rank=3), passive(*extra[4], max_rank=EXTRA_RANKS[4])],
        [passive(*passives[3], max_rank=5), passive(*extra[5], max_rank=EXTRA_RANKS[5])],
    ]
    talents = []
    requires = 0
    for tier, rows in enumerate(tiers, start=1):
        for row in rows:
            talents.append(
                {
                    "id": row["id"],
                    "name": row["name"],
                    "max_rank": row.get("max_rank", 1),
                    "tier": tier,
                    "requires": requires,
                    "description": row["description"],
                    "effects": row.get("effects", []),
                    "active": row.get("active"),
                }
            )
        # Порог следующего яруса — сумма максимумов обоих талантов текущего.
        requires += sum(row.get("max_rank", 1) for row in rows)
    return {"id": tree_id, "name": name, "profile": profile, "talents": talents}


TREES = [
    tree(
        "war_arms",
        "warrior",
        "Оружие",
        actives=[
            (
                "war_arms_execute",
                "Казнь",
                "×2.2 урона одной цели.",
                focused(2.2, 0.0, cooldown_s=25),
            ),
            (
                "war_arms_bladestorm",
                "Вихрь клинков",
                "×1.5 урона, +0.3 за ранг.",
                focused(1.5, 0.3, cooldown_s=18, cost=25),
            ),
        ],
        passives=[
            ("war_arms_power", "Сила удара", "+2% урона за ранг.", [effect("damage", 2, True)]),
            (
                "war_arms_precision",
                "Точность",
                "+2 точности за ранг.",
                [effect("accuracy", 2)],
            ),
            (
                "war_arms_bleed",
                "Кровопускание",
                "+5% шанса крита.",
                [effect("crit_chance", 5, True)],
            ),
            (
                "war_arms_mastery",
                "Мастерство",
                "+1 силы за ранг.",
                [effect("str", 1)],
            ),
        ],
    ),
    tree(
        "war_protection",
        "warrior",
        "Защита",
        actives=[
            (
                "war_protection_bulwark",
                "Оплот",
                "Удар и оглушение цели на 2 с.",
                {
                    "kind": "stun",
                    "cooldown_s": 25,
                    "cost": 20,
                    "damage_mult": 1.0,
                    "stun_chance": 100,
                    "stun_s": 2,
                    "per_rank_damage": 0.2,
                },
            ),
            (
                "war_protection_last_stand",
                "Последний рубеж",
                "Лечит 20% HP, +5% за ранг.",
                {
                    "kind": "heal",
                    "cooldown_s": 90,
                    "cost": 30,
                    "heal_pct": 20,
                    "per_rank_heal": 5,
                },
            ),
        ],
        passives=[
            (
                "war_protection_armor",
                "Крепость",
                "+2% брони за ранг.",
                [effect("armor", 2, True)],
            ),
            (
                "war_protection_block",
                "Щит",
                "+2% шанса блока за ранг.",
                [effect("block_chance", 2, True)],
            ),
            (
                "war_protection_vitality",
                "Живучесть",
                "+3% максимального HP.",
                [effect("hp", 3, True)],
            ),
            (
                "war_protection_parry",
                "Парирование",
                "+1% шанса парирования за ранг.",
                [effect("parry_chance", 1, True)],
            ),
        ],
    ),
    tree(
        "war_fury",
        "warrior",
        "Неистовство",
        actives=[
            (
                "war_fury_bloodbath",
                "Кровавая баня",
                "×1.8 урона одной цели.",
                focused(1.8, 0.0, cooldown_s=20),
            ),
            (
                "war_fury_rampage",
                "Буйство",
                "×1.6 урона и 20% шанс оглушить на 1.5 с.",
                focused(1.6, 0.2, cooldown_s=18, cost=25, stun_chance=20, stun_s=1.5),
            ),
        ],
        passives=[
            (
                "war_fury_rage",
                "Ярость",
                "+3% урона за ранг.",
                [effect("damage", 3, True)],
            ),
            (
                "war_fury_crit",
                "Жестокость",
                "+2% шанса крита за ранг.",
                [effect("crit_chance", 2, True)],
            ),
            (
                "war_fury_berserk",
                "Берсерк",
                "+10% критического урона.",
                [effect("crit_damage", 10, True)],
            ),
            (
                "war_fury_strength",
                "Мощь",
                "+1 силы за ранг.",
                [effect("str", 1)],
            ),
        ],
    ),
    tree(
        "arc_marks",
        "archer",
        "Меткость",
        actives=[
            (
                "arc_marks_aimed",
                "Прицельный выстрел",
                "×2.0 урона одной цели.",
                focused(2.0, 0.0, cooldown_s=12),
            ),
            (
                "arc_marks_rain",
                "Дождь стрел",
                "×1.4 урона, +0.25 за ранг.",
                focused(1.4, 0.25, cooldown_s=20, cost=30),
            ),
        ],
        passives=[
            (
                "arc_marks_accuracy",
                "Глазомер",
                "+2 точности за ранг.",
                [effect("accuracy", 2)],
            ),
            (
                "arc_marks_crit",
                "Выверенный выстрел",
                "+2% шанса крита за ранг.",
                [effect("crit_chance", 2, True)],
            ),
            (
                "arc_marks_pierce",
                "Бронебой",
                "+10% критического урона.",
                [effect("crit_damage", 10, True)],
            ),
            (
                "arc_marks_dex",
                "Сноровка",
                "+1 ловкости за ранг.",
                [effect("dex", 1)],
            ),
        ],
    ),
    tree(
        "arc_survival",
        "archer",
        "Выживание",
        actives=[
            (
                "arc_survival_trap",
                "Капкан",
                "Оглушает цель на 2 с.",
                {
                    "kind": "stun",
                    "cooldown_s": 20,
                    "cost": 15,
                    "damage_mult": 0.5,
                    "stun_chance": 100,
                    "stun_s": 2,
                },
            ),
            (
                "arc_survival_mend",
                "Заживление",
                "Лечит 15% HP, +4% за ранг.",
                {
                    "kind": "heal",
                    "cooldown_s": 60,
                    "cost": 20,
                    "heal_pct": 15,
                    "per_rank_heal": 4,
                },
            ),
        ],
        passives=[
            (
                "arc_survival_hp",
                "Стойкость",
                "+3% максимального HP.",
                [effect("hp", 3, True)],
            ),
            (
                "arc_survival_dodge",
                "Ловкость",
                "+1% уклонения за ранг.",
                [effect("dodge", 1, True)],
            ),
            (
                "arc_survival_resist",
                "Закалка",
                "+5% сопротивления магии.",
                [effect("magic_resist", 5, True)],
            ),
            (
                "arc_survival_vit",
                "Здоровье",
                "+1 выносливости за ранг.",
                [effect("vit", 1)],
            ),
        ],
    ),
    tree(
        "arc_subtlety",
        "archer",
        "Хитрость",
        actives=[
            (
                "arc_subtlety_shadow",
                "Тень",
                "×2.2 урона одной цели.",
                focused(2.2, 0.0, cooldown_s=30, cost=25),
            ),
            (
                "arc_subtlety_smoke",
                "Дымовая завеса",
                "Оглушает цель на 1.5 с.",
                {
                    "kind": "stun",
                    "cooldown_s": 25,
                    "cost": 20,
                    "damage_mult": 0.8,
                    "stun_chance": 100,
                    "stun_s": 1.5,
                    "per_rank_damage": 0.2,
                },
            ),
        ],
        passives=[
            (
                "arc_subtlety_crit",
                "Скрытность",
                "+2% шанса крита за ранг.",
                [effect("crit_chance", 2, True)],
            ),
            (
                "arc_subtlety_damage",
                "Коварство",
                "+2% урона за ранг.",
                [effect("damage", 2, True)],
            ),
            (
                "arc_subtlety_dodge",
                "Увёртка",
                "+5% уклонения.",
                [effect("dodge", 5, True)],
            ),
            (
                "arc_subtlety_dex",
                "Ловкость",
                "+1 ловкости за ранг.",
                [effect("dex", 1)],
            ),
        ],
    ),
    tree(
        "mag_fire",
        "mage",
        "Огонь",
        actives=[
            (
                "mag_fire_fireball",
                "Огненный шар",
                "×2.0 урона одной цели.",
                focused(2.0, 0.0, cooldown_s=10),
            ),
            (
                "mag_fire_inferno",
                "Инферно",
                "×2.6 урона одной цели.",
                focused(2.6, 0.0, cooldown_s=22, cost=35),
            ),
        ],
        passives=[
            (
                "mag_fire_power",
                "Пламя",
                "+2% урона огнём за ранг.",
                [effect("damage", 2, True)],
            ),
            (
                "mag_fire_crit",
                "Искра",
                "+2% шанса маг. крита за ранг.",
                [effect("magic_crit_chance", 2, True)],
            ),
            (
                "mag_fire_mastery",
                "Повелитель огня",
                "+10% маг. критического урона.",
                [effect("magic_crit_damage", 10, True)],
            ),
            (
                "mag_fire_int",
                "Интеллект",
                "+1 интеллекта за ранг.",
                [effect("int", 1)],
            ),
        ],
    ),
    tree(
        "mag_frost",
        "mage",
        "Лёд",
        actives=[
            (
                "mag_frost_lance",
                "Ледяное копьё",
                "×1.8 урона одной цели.",
                focused(1.8, 0.0, cooldown_s=9),
            ),
            (
                "mag_frost_nova",
                "Ледяная нова",
                "×1.2 урона и 30% шанс оглушить на 2 с.",
                focused(1.2, 0.2, cooldown_s=18, cost=30, stun_chance=30, stun_s=2),
            ),
        ],
        passives=[
            (
                "mag_frost_power",
                "Холод",
                "+2% урона льдом за ранг.",
                [effect("damage", 2, True)],
            ),
            (
                "mag_frost_resist",
                "Морозная кожа",
                "+5% сопротивления магии за ранг.",
                [effect("magic_resist", 5, True)],
            ),
            (
                "mag_frost_dispel",
                "Рассеивание",
                "+5% рассеивания магии.",
                [effect("magic_dispel", 5, True)],
            ),
            (
                "mag_frost_int",
                "Мудрость",
                "+1 интеллекта за ранг.",
                [effect("int", 1)],
            ),
        ],
    ),
    tree(
        "mag_arcane",
        "mage",
        "Аркана",
        actives=[
            (
                "mag_arcane_bolt",
                "Чародейская стрела",
                "×1.7 урона одной цели.",
                focused(1.7, 0.0, cooldown_s=8, cost=18),
            ),
            (
                "mag_arcane_barrier",
                "Чародейский барьер",
                "Лечит 18% HP, +4% за ранг.",
                {
                    "kind": "heal",
                    "cooldown_s": 75,
                    "cost": 25,
                    "heal_pct": 18,
                    "per_rank_heal": 4,
                },
            ),
        ],
        passives=[
            (
                "mag_arcane_mp",
                "Поток маны",
                "+3% максимальной маны за ранг.",
                [effect("mp", 3, True)],
            ),
            (
                "mag_arcane_crit",
                "Прозрение",
                "+2% шанса маг. крита за ранг.",
                [effect("magic_crit_chance", 2, True)],
            ),
            (
                "mag_arcane_focus",
                "Средоточие",
                "+5% маг. урона.",
                [effect("magic_crit_damage", 5, True)],
            ),
            (
                "mag_arcane_int",
                "Знание",
                "+1 интеллекта за ранг.",
                [effect("int", 1)],
            ),
        ],
    ),
]


def main():
    skills = json.loads(SKILLS.read_text(encoding="utf-8"))
    for row in skills["skills"]:
        active = BASE_ACTIVES.get(row["id"])
        if active:
            row["active"] = active
        else:
            row.pop("active", None)
    SKILLS.write_text(
        json.dumps(skills, ensure_ascii=False, indent=2) + "\n", encoding="utf-8"
    )
    TALENTS.write_text(
        json.dumps({"trees": TREES}, ensure_ascii=False, indent=2) + "\n",
        encoding="utf-8",
    )
    talents = sum(len(t["talents"]) for t in TREES)
    actives = sum(
        1 for t in TREES for row in t["talents"] if row.get("active") is not None
    )
    print(f"ok: навыков {len(skills['skills'])}, базовых активак {len(BASE_ACTIVES)}")
    print(f"ok: деревьев {len(TREES)}, талантов {talents}, активных {actives}")


if __name__ == "__main__":
    main()
