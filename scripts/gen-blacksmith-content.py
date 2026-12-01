#!/usr/bin/env python3
"""Генератор кузнечного контента M42b (только кузнец).

Идемпотентно обновляет content/items.json и content/recipes.json:
  * 10 слитков (медь…мифрил + сталь), молот/клещи;
  * 3 изделия × 5 ступеней качества (меч/доспех/щит);
  * минимальная цепочка кожевника для накладок (leather/leather_pad);
  * боссовые материалы для легендарной ступени (заготовки);
  * рецепты: плавка, инструменты, базовый крафт + 4 перекрафта;
  * M46: 15 простых изделий (обычные и зелёные с бонусами) — дешёвые
    рецепты «для прокачки», все базовые (учится сразу).

Числа — по M42: 20+ респавнов на базовый предмет (4 руды → 1 слиток),
перекрафт дешевле (q1/q2 — 2/3, q3 — 4/9, q4 — 2/9 слитков базы),
камни ювелира по id, провал перекрафта уничтожает входы. Остальные
профессии не наполняются.

Запуск: python3 scripts/gen-blacksmith-content.py
"""

from __future__ import annotations

import json
import os
from typing import Any

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
CONTENT = os.path.join(ROOT, "content")
SMELTER_STATION = "smelter"
SMELTER_LABEL = "Горн (город)"
ANVIL_STATION = "anvil"
ANVIL_LABEL = "Наковальня (город)"
WORKBENCH_STATION = "workbench"
WORKBENCH_LABEL = "Верстак (деревня)"

# key, name, rarity, gold, rank, ore_type, time_s
INGOTS = [
    ("copper", "Медный слиток", "common", 15, 1, "ore_copper", 3),
    ("tin", "Оловянный слиток", "common", 28, 1, "ore_tin", 3),
    ("bronze", "Бронзовый слиток", "uncommon", 80, 2, "ore_bronze", 4),
    ("iron", "Железный слиток", "uncommon", 55, 2, "ore_iron", 4),
    ("silver", "Серебряный слиток", "uncommon", 110, 3, "ore_silver", 5),
    ("gold", "Золотой слиток", "rare", 280, 3, "ore_gold", 5),
    ("platinum", "Платиновый слиток", "rare", 400, 4, "ore_platinum", 6),
    ("adamantite", "Адамантитовый слиток", "epic", 560, 4, "ore_adamantite", 6),
    ("mithril", "Мифриловый слиток", "epic", 700, 5, "ore_mithril", 7),
]

# M43e: минимальный уровень профессии у рецепта — как required_level
# у рудной жилы (тир руды/изделия).
INGOT_LEVEL = {
    "copper": 1,
    "tin": 35,
    "bronze": 75,
    "iron": 50,
    "silver": 100,
    "gold": 126,
    "platinum": 150,
    "adamantite": 176,
    "mithril": 200,
}
EQUIPMENT_LEVEL = {
    "sword_copper": 1,
    "armor_bronze_forged": 75,
    "shield_iron_forged": 50,
}

# M43e: ступени медного меча — выше ранг/уровень и выше металл.
# 75 % следующего ранга: 38 (ранг2), 75 (ранг3), 113 (ранг4), 150 (ранг5).
SWORD_RECRAFT = {
    1: ("tin", 1, 38),
    2: ("bronze", 2, 75),
    3: ("silver", 3, 113),
    4: ("platinum", 4, 150),
}

TOOLS = [
    ("tongs", "Кузнечные клещи", "common", 40),
    ("hammer", "Кузнечный молот", "common", 60),
]

# Минимальная зависимость от кожевника (полная профессия — позже).
LEATHER = [
    ("leather", "Кожа", "common", 30),
    ("leather_pad", "Кожаные накладки", "uncommon", 70),
]

BOSS_MATERIALS = [
    ("boss_core_copper", "Сердце медного стража", "epic", 500),
    ("boss_obsidian_scale", "Обсидиановая чешуя", "epic", 500),
    ("boss_deep_tear", "Слеза глубин", "epic", 500),
]

# M46: простое снаряжение «для прокачки» — дёшево, доступно сразу
# (все рецепты базовые). Обычные вещи без бонусов, зелёные (uncommon)
# несут небольшой бонус — необязательно полезный (решение заказчика).
# Ступени по уровню: 1 / 10 / 25 / 50 / 75, металлы — по тиру руды.
SIMPLE = [
    {
        "id": "dagger_copper",
        "kind": "weapon",
        "name": "Медный кинжал",
        "rarity": "common",
        "slot": "main_hand",
        "stats": {"dmg": "2..4"},
        "level": 1,
        "rank": 1,
        "ingot": "copper",
        "ingots": 2,
        "extra": [("wood_oak", 1)],
        "bonuses": [],
        "time_s": 8,
        "xp": 12,
        "gold": 30,
        "cooldown": 0.8,
        "skill": "dagger",
    },
    {
        "id": "helm_copper",
        "kind": "armor",
        "name": "Медный шлем",
        "rarity": "common",
        "slot": "head",
        "stats": {"armor": 1},
        "level": 1,
        "rank": 1,
        "ingot": "copper",
        "ingots": 2,
        "extra": [("leather_pad", 1)],
        "bonuses": [],
        "time_s": 8,
        "xp": 12,
        "gold": 28,
    },
    {
        "id": "gloves_copper",
        "kind": "armor",
        "name": "Медные рукавицы",
        "rarity": "uncommon",
        "slot": "gloves",
        "stats": {"armor": 1},
        "level": 3,
        "rank": 1,
        "ingot": "copper",
        "ingots": 2,
        "extra": [("leather_pad", 1)],
        "bonuses": [("param", "accuracy", 1, False)],
        "time_s": 8,
        "xp": 14,
        "gold": 40,
    },
    {
        "id": "boots_tin",
        "kind": "armor",
        "name": "Оловянные сапоги",
        "rarity": "common",
        "slot": "feet",
        "stats": {"armor": 2},
        "level": 10,
        "rank": 1,
        "ingot": "tin",
        "ingots": 2,
        "extra": [("leather_pad", 1)],
        "bonuses": [],
        "time_s": 10,
        "xp": 14,
        "gold": 40,
    },
    {
        "id": "bracers_tin",
        "kind": "armor",
        "name": "Оловянные наручи",
        "rarity": "uncommon",
        "slot": "bracers",
        "stats": {"armor": 2},
        "level": 10,
        "rank": 1,
        "ingot": "tin",
        "ingots": 2,
        "extra": [("leather_pad", 1)],
        "bonuses": [("attr", "dex", 1, False)],
        "time_s": 10,
        "xp": 16,
        "gold": 55,
    },
    {
        "id": "buckler_tin",
        "kind": "shield",
        "name": "Оловянный баклер",
        "rarity": "uncommon",
        "slot": "off_hand",
        "stats": {"armor": 2, "param": {"block_chance": 4}},
        "level": 10,
        "rank": 1,
        "ingot": "tin",
        "ingots": 3,
        "extra": [("wood_oak", 1)],
        "bonuses": [("param", "block_chance", 2, True)],
        "time_s": 12,
        "xp": 18,
        "gold": 70,
    },
    {
        "id": "mace_tin",
        "kind": "weapon",
        "name": "Оловянная булава",
        "rarity": "common",
        "slot": "main_hand",
        "stats": {"dmg": "5..8"},
        "level": 25,
        "rank": 1,
        "ingot": "tin",
        "ingots": 3,
        "extra": [("wood_oak", 1)],
        "bonuses": [],
        "time_s": 12,
        "xp": 18,
        "gold": 80,
        "cooldown": 1.1,
        "skill": "axe",
    },
    {
        "id": "pauldrons_tin",
        "kind": "armor",
        "name": "Оловянные наплечники",
        "rarity": "uncommon",
        "slot": "shoulders",
        "stats": {"armor": 3},
        "level": 25,
        "rank": 1,
        "ingot": "tin",
        "ingots": 3,
        "extra": [("leather_pad", 2)],
        "bonuses": [("param", "dodge", 1, True)],
        "time_s": 14,
        "xp": 20,
        "gold": 95,
    },
    {
        "id": "cloak_tin",
        "kind": "armor",
        "name": "Оловянный плащ",
        "rarity": "uncommon",
        "slot": "cloak",
        "stats": {"armor": 2},
        "level": 25,
        "rank": 1,
        "ingot": "tin",
        "ingots": 2,
        "extra": [("leather_pad", 2)],
        "bonuses": [("attr", "int", 1, False)],
        "time_s": 14,
        "xp": 20,
        "gold": 95,
    },
    {
        "id": "sword_iron_short",
        "kind": "weapon",
        "name": "Железный короткий меч",
        "rarity": "common",
        "slot": "main_hand",
        "stats": {"dmg": "8..12"},
        "level": 50,
        "rank": 1,
        "ingot": "iron",
        "ingots": 4,
        "extra": [("wood_oak", 1), ("leather_pad", 1)],
        "bonuses": [],
        "time_s": 16,
        "xp": 22,
        "gold": 130,
        "cooldown": 1.0,
        "skill": "sword",
    },
    {
        "id": "legs_iron",
        "kind": "armor",
        "name": "Железные поножи",
        "rarity": "uncommon",
        "slot": "legs",
        "stats": {"armor": 5},
        "level": 50,
        "rank": 1,
        "ingot": "iron",
        "ingots": 3,
        "extra": [("leather_pad", 2)],
        "bonuses": [("attr", "vit", 1, False)],
        "time_s": 16,
        "xp": 24,
        "gold": 150,
    },
    {
        "id": "body_iron",
        "kind": "armor",
        "name": "Железная кираса",
        "rarity": "uncommon",
        "slot": "body",
        "stats": {"armor": 6},
        "level": 50,
        "rank": 1,
        "ingot": "iron",
        "ingots": 4,
        "extra": [("leather_pad", 2)],
        "bonuses": [("param", "parry_chance", 2, True)],
        "time_s": 18,
        "xp": 26,
        "gold": 160,
    },
    {
        "id": "axe_bronze",
        "kind": "weapon",
        "name": "Бронзовый топор",
        "rarity": "common",
        "slot": "main_hand",
        "hands": 2,
        "stats": {"dmg": "12..18"},
        "level": 75,
        "rank": 2,
        "ingot": "bronze",
        "ingots": 4,
        "extra": [("wood_oak", 2)],
        "bonuses": [],
        "time_s": 20,
        "xp": 28,
        "gold": 200,
        "cooldown": 1.4,
        "skill": "axe",
    },
    {
        "id": "helm_bronze",
        "kind": "armor",
        "name": "Бронзовый шлем",
        "rarity": "uncommon",
        "slot": "head",
        "stats": {"armor": 7},
        "level": 75,
        "rank": 2,
        "ingot": "bronze",
        "ingots": 3,
        "extra": [("leather_pad", 2)],
        "bonuses": [("attr", "str", 2, False), ("param", "magic_resist", 1, False)],
        "time_s": 20,
        "xp": 30,
        "gold": 230,
    },
    {
        "id": "gauntlets_bronze",
        "kind": "armor",
        "name": "Бронзовые рукавицы",
        "rarity": "uncommon",
        "slot": "gloves",
        "stats": {"armor": 6},
        "level": 75,
        "rank": 2,
        "ingot": "bronze",
        "ingots": 3,
        "extra": [("leather_pad", 2)],
        "bonuses": [("param", "crit_chance", 1, True)],
        "time_s": 20,
        "xp": 30,
        "gold": 230,
    },
    # M46b: старшие ступени — серебро (100), золото (126), платина (150),
    # адамантит (176). Тот же принцип: дёшево сковать, дорого носить.
    {
        "id": "sword_silver",
        "kind": "weapon",
        "name": "Серебряный меч",
        "rarity": "common",
        "slot": "main_hand",
        "stats": {"dmg": "14..20"},
        "level": 100,
        "rank": 2,
        "ingot": "silver",
        "ingots": 4,
        "extra": [("wood_oak", 1), ("leather_pad", 1)],
        "bonuses": [],
        "time_s": 24,
        "xp": 34,
        "gold": 280,
        "cooldown": 1.0,
        "skill": "sword",
    },
    {
        "id": "body_silver",
        "kind": "armor",
        "name": "Серебряная кираса",
        "rarity": "uncommon",
        "slot": "body",
        "stats": {"armor": 9},
        "level": 100,
        "rank": 2,
        "ingot": "silver",
        "ingots": 4,
        "extra": [("leather_pad", 2)],
        "bonuses": [("attr", "vit", 2, False)],
        "time_s": 24,
        "xp": 36,
        "gold": 340,
    },
    {
        "id": "bracers_silver",
        "kind": "armor",
        "name": "Серебряные наручи",
        "rarity": "uncommon",
        "slot": "bracers",
        "stats": {"armor": 7},
        "level": 100,
        "rank": 2,
        "ingot": "silver",
        "ingots": 3,
        "extra": [("leather_pad", 2)],
        "bonuses": [("param", "magic_resist", 2, True)],
        "time_s": 22,
        "xp": 34,
        "gold": 300,
    },
    {
        "id": "helm_gold",
        "kind": "armor",
        "name": "Золотой шлем",
        "rarity": "uncommon",
        "slot": "head",
        "stats": {"armor": 10},
        "level": 126,
        "rank": 3,
        "ingot": "gold",
        "ingots": 3,
        "extra": [("leather_pad", 2)],
        "bonuses": [("attr", "int", 2, False), ("param", "magic_resist", 1, True)],
        "time_s": 26,
        "xp": 42,
        "gold": 420,
    },
    {
        "id": "legs_gold",
        "kind": "armor",
        "name": "Золотые поножи",
        "rarity": "uncommon",
        "slot": "legs",
        "stats": {"armor": 10},
        "level": 126,
        "rank": 3,
        "ingot": "gold",
        "ingots": 3,
        "extra": [("leather_pad", 2)],
        "bonuses": [("param", "dodge", 1, True)],
        "time_s": 26,
        "xp": 42,
        "gold": 420,
    },
    {
        "id": "buckler_gold",
        "kind": "shield",
        "name": "Золотой баклер",
        "rarity": "uncommon",
        "slot": "off_hand",
        "stats": {"armor": 8, "param": {"block_chance": 12}},
        "level": 126,
        "rank": 3,
        "ingot": "gold",
        "ingots": 4,
        "extra": [("wood_oak", 1)],
        "bonuses": [("param", "block_chance", 2, True)],
        "time_s": 28,
        "xp": 44,
        "gold": 460,
    },
    {
        "id": "sword_platinum",
        "kind": "weapon",
        "name": "Платиновый меч",
        "rarity": "common",
        "slot": "main_hand",
        "stats": {"dmg": "20..28"},
        "level": 150,
        "rank": 4,
        "ingot": "platinum",
        "ingots": 4,
        "extra": [("wood_oak", 1), ("leather_pad", 1)],
        "bonuses": [],
        "time_s": 30,
        "xp": 50,
        "gold": 560,
        "cooldown": 1.0,
        "skill": "sword",
    },
    {
        "id": "body_platinum",
        "kind": "armor",
        "name": "Платиновая кираса",
        "rarity": "uncommon",
        "slot": "body",
        "stats": {"armor": 13},
        "level": 150,
        "rank": 4,
        "ingot": "platinum",
        "ingots": 4,
        "extra": [("leather_pad", 2)],
        "bonuses": [("attr", "vit", 3, False)],
        "time_s": 30,
        "xp": 52,
        "gold": 640,
    },
    {
        "id": "buckler_platinum",
        "kind": "shield",
        "name": "Платиновый баклер",
        "rarity": "uncommon",
        "slot": "off_hand",
        "stats": {"armor": 11, "param": {"block_chance": 18}},
        "level": 150,
        "rank": 4,
        "ingot": "platinum",
        "ingots": 4,
        "extra": [("wood_oak", 1)],
        "bonuses": [("param", "block_chance", 3, True)],
        "time_s": 30,
        "xp": 52,
        "gold": 620,
    },
    {
        "id": "helm_adamantite",
        "kind": "armor",
        "name": "Адамантитовый шлем",
        "rarity": "uncommon",
        "slot": "head",
        "stats": {"armor": 14},
        "level": 176,
        "rank": 4,
        "ingot": "adamantite",
        "ingots": 4,
        "extra": [("leather_pad", 2)],
        "bonuses": [("attr", "int", 3, False), ("param", "magic_resist", 2, True)],
        "time_s": 34,
        "xp": 58,
        "gold": 720,
    },
    {
        "id": "legs_adamantite",
        "kind": "armor",
        "name": "Адамантитовые поножи",
        "rarity": "uncommon",
        "slot": "legs",
        "stats": {"armor": 14},
        "level": 176,
        "rank": 4,
        "ingot": "adamantite",
        "ingots": 4,
        "extra": [("leather_pad", 2)],
        "bonuses": [("param", "dodge", 2, True)],
        "time_s": 34,
        "xp": 58,
        "gold": 720,
    },
    {
        "id": "axe_adamantite",
        "kind": "weapon",
        "name": "Адамантитовый топор",
        "rarity": "uncommon",
        "slot": "main_hand",
        "stats": {"dmg": "26..36"},
        "level": 176,
        "rank": 4,
        "ingot": "adamantite",
        "ingots": 5,
        "extra": [("wood_oak", 2)],
        "bonuses": [("param", "crit_chance", 1, True)],
        "time_s": 36,
        "xp": 60,
        "gold": 780,
        "cooldown": 1.4,
        "hands": 2,
        "skill": "axe",
    },
]

QUALITY_MULT = [1.0, 1.10, 1.25, 1.50, 2.00]
QUALITY_RARITY = ["common", "uncommon", "rare", "epic", "legendary"]
QUALITY_GOLD = [1.0, 1.5, 2.5, 4.0, 7.0]

# key, names[5], kind, slot, base stats, level, base rarity, base gold,
# rank, ingot, ingots, extra inputs, gem family, boss material, skill
EQUIPMENT = [
    (
        "sword_copper",
        [
            "Медный меч",
            "Клинок медной закалки",
            "Медный клинок бури",
            "Безупречный медный клинок",
            "Клинок алого пламени",
        ],
        "weapon",
        "main_hand",
        {"dmg": "3..5"},
        1,
        "common",
        45,
        1,
        "copper",
        45,
        [("wood_oak", 1), ("leather_pad", 1)],
        "gem_stone_damage",
        "boss_core_copper",
        "sword",
    ),
    (
        "armor_bronze_forged",
        [
            "Бронзовый доспех ковки",
            "Бронзовый доспех с заклёпками",
            "Доспех бронзовой волны",
            "Безупречный бронзовый доспех",
            "Доспех медного владыки",
        ],
        "armor",
        "body",
        {"armor": 6},
        8,
        "uncommon",
        120,
        2,
        "bronze",
        30,
        [("leather_pad", 2)],
        "gem_stone_armor",
        "boss_obsidian_scale",
        None,
    ),
    (
        "shield_iron_forged",
        [
            "Железный щит ковки",
            "Железный щит с умбоном",
            "Щит железной стены",
            "Безупречный железный щит",
            "Щит последнего рубежа",
        ],
        "shield",
        "off_hand",
        {"armor": 6, "param": {"block_chance": 8}},
        12,
        "uncommon",
        160,
        2,
        "iron",
        45,
        [("wood_oak", 1), ("leather_pad", 1)],
        "gem_stone_block",
        "boss_deep_tear",
        None,
    ),
]


def round_half_up(value: float) -> int:
    return int(value + 0.5)


def scale_value(value: Any, mult: float) -> Any:
    if isinstance(value, bool):
        return value
    if isinstance(value, (int, float)):
        return round_half_up(float(value) * mult)
    if isinstance(value, str) and ".." in value:
        left, right = value.split("..", 1)
        try:
            return f"{round_half_up(float(left) * mult)}..{round_half_up(float(right) * mult)}"
        except ValueError:
            return value
    if isinstance(value, dict):
        return {key: scale_value(inner, mult) for key, inner in value.items()}
    return value


def xp_for(rank: int) -> int:
    """M43e: кузнечные рецепты дают заметно меньше опыта профессии.

    Прежние 65/90/115/140/165 закрывали уровень за 1–2 крафта; теперь
    15/20/25/30/35 — уровень требует нескольких действий.
    """
    return 10 + 5 * rank


def other_xp_for(rank: int) -> int:
    """Прочие профессии в этом генераторе — прежняя шкала (не трогаем)."""
    return 40 + 25 * rank


def item(
    item_id: str,
    item_type: str,
    name: str,
    rarity: str,
    gold: int,
    *,
    quality: int = 0,
    stats: dict | None = None,
    slot: str | None = None,
    level: int | None = None,
    skill: str | None = None,
    cooldown: float | None = None,
    qty: int | None = None,
    bonuses: list[dict] | None = None,
    hands: int | None = None,
) -> dict:
    out: dict = {
        "id": item_id,
        "type": item_type,
        "name": name,
        "rarity": rarity,
        "quality": quality,
    }
    if slot:
        out["slot"] = slot
    out["upgrade"] = 0
    out["stats"] = stats or {}
    if level is not None:
        out["requires"] = {"level": level}
    if cooldown is not None:
        out["cooldown_s"] = cooldown
    if hands is not None:
        out["hands"] = hands
    if bonuses:
        out["bonuses"] = bonuses
    if skill:
        out["skill"] = skill
    out["gold_value"] = gold
    if qty is not None:
        out["qty"] = qty
    return out


def generated_items() -> list[dict]:
    items: list[dict] = []
    for key, name, rarity, gold, _rank, _ore, _time in INGOTS:
        item_id = f"ingot_{key}"
        items.append(item(item_id, item_id, name, rarity, gold, qty=1))
    items.append(item("ingot_steel", "ingot_steel", "Стальной слиток", "uncommon", 120, qty=1))
    for item_id, name, rarity, gold in TOOLS:
        items.append(item(item_id, item_id, name, rarity, gold, qty=1))
    for item_id, name, rarity, gold in LEATHER:
        items.append(item(item_id, item_id, name, rarity, gold, qty=1))
    for item_id, name, rarity, gold in BOSS_MATERIALS:
        items.append(item(item_id, "boss_material", name, rarity, gold, qty=1))

    for (
        key,
        names,
        kind,
        slot,
        stats,
        level,
        base_rarity,
        base_gold,
        _rank,
        _ingot,
        _ingots,
        _extra,
        _gem,
        _boss,
        skill,
    ) in EQUIPMENT:
        for quality, name in enumerate(names):
            items.append(
                item(
                    key if quality == 0 else f"{key}_q{quality}",
                    kind,
                    name,
                    base_rarity if quality == 0 else QUALITY_RARITY[quality],
                    round_half_up(base_gold * QUALITY_GOLD[quality]),
                    quality=quality,
                    stats=scale_value(stats, QUALITY_MULT[quality]),
                    slot=slot,
                    level=level,
                    skill=skill,
                    cooldown=1.0 if kind == "weapon" else None,
                )
            )
    # M46: простое снаряжение для прокачки (обычные и зелёные).
    for spec in SIMPLE:
        bonuses = []
        for kind, bonus_id, value, pct in spec["bonuses"]:
            bonus = {"kind": kind, "id": bonus_id, "value": value}
            if pct:
                bonus["pct"] = True
            bonuses.append(bonus)
        items.append(
            item(
                spec["id"],
                spec["kind"],
                spec["name"],
                spec["rarity"],
                spec["gold"],
                stats=spec["stats"],
                slot=spec["slot"],
                level=spec["level"],
                skill=spec.get("skill"),
                cooldown=spec.get("cooldown"),
                bonuses=bonuses,
                hands=spec.get("hands"),
            )
        )
    return items


def forge_inputs(
    ingot: str,
    ingots: int,
    extra: list[tuple[str, int]],
) -> list[dict]:
    inputs = [{"type": f"ingot_{ingot}", "qty": ingots}]
    inputs.extend({"type": item_type, "qty": qty} for item_type, qty in extra)
    return inputs


def recraft_ingots(ingots: int, quality: int) -> int:
    """Слитки на перекрафт: q1/q2 = 2/3, q3 = 4/9, q4 = 2/9 базы.

    Для медного меча (45) это 30/30/20/10; базовая ковка остаётся 45.
    """
    factors = {1: 2 / 3, 2: 2 / 3, 3: 4 / 9, 4: 2 / 9}
    return max(1, round_half_up(ingots * factors[quality]))


def generated_recipes() -> list[dict]:
    recipes: list[dict] = []
    for key, _name, _rarity, _gold, rank, ore, time_s in INGOTS:
        recipes.append(
            {
                "id": f"rec_smelt_{key}",
                "name": f"Выплавка: {_name.lower()}",
                "profession": "blacksmith",
                "rank": rank,
                "required_level": INGOT_LEVEL[key],
                "station": SMELTER_STATION,
                "tool": {"type": "tongs"},
                "requires": {},
                "inputs": [{"type": ore, "qty": 4}],
                "time_s": time_s,
                "xp": {"profession": xp_for(rank)},
                "output": {"type": f"ingot_{key}", "qty": 1},
                "station_label": SMELTER_LABEL,
            }
        )
    recipes.append(
        {
            "id": "rec_smelt_steel",
            "name": "Выплавка: стальной слиток",
            "profession": "blacksmith",
            "rank": 3,
            "required_level": 100,
            "station": SMELTER_STATION,
            "tool": {"type": "tongs"},
            "requires": {},
            "inputs": [
                {"type": "ingot_iron", "qty": 2},
                {"type": "ingot_tin", "qty": 1},
            ],
            "time_s": 5,
            "xp": {"profession": xp_for(3)},
            "output": {"type": "ingot_steel", "qty": 1},
            "station_label": SMELTER_LABEL,
        }
    )
    recipes.append(
        {
            "id": "rec_forge_tongs",
            "name": "Кузнечные клещи",
            "profession": "blacksmith",
            "rank": 1,
            "required_level": 1,
            "station": ANVIL_STATION,
            "requires": {},
            "inputs": [{"type": "ore_copper", "qty": 2}],
            "time_s": 4,
            "xp": {"profession": xp_for(1)},
            "output": {"type": "tongs", "qty": 1},
            "station_label": ANVIL_LABEL,
        }
    )
    recipes.append(
        {
            "id": "rec_forge_hammer",
            "name": "Кузнечный молот",
            "profession": "blacksmith",
            "rank": 1,
            "required_level": 1,
            "station": ANVIL_STATION,
            "tool": {"type": "tongs"},
            "requires": {},
            "inputs": [
                {"type": "ingot_copper", "qty": 2},
                {"type": "wood_oak", "qty": 1},
                {"type": "leather_pad", "qty": 1},
            ],
            "time_s": 4,
            "xp": {"profession": xp_for(1)},
            "output": {"type": "hammer", "qty": 1},
            "learned_by_default": False,
            "station_label": ANVIL_LABEL,
        }
    )
    # Кожевник: только минимум для накладок.
    recipes.append(
        {
            "id": "rec_leather_tan",
            "name": "Выделка кожи",
            "profession": "leatherworking",
            "rank": 1,
            "required_level": 1,
            "station": WORKBENCH_STATION,
            "tool": {"type": "skinning_knife"},
            "requires": {},
            "inputs": [{"type": "hide", "qty": 2}],
            "time_s": 5,
            "xp": {"profession": other_xp_for(1)},
            "output": {"type": "leather", "qty": 1},
            "station_label": WORKBENCH_LABEL,
        }
    )
    recipes.append(
        {
            "id": "rec_leather_pad",
            "name": "Кожаные накладки",
            "profession": "leatherworking",
            "rank": 2,
            "required_level": 1,
            "station": WORKBENCH_STATION,
            "tool": {"type": "skinning_knife"},
            "requires": {},
            "inputs": [
                {"type": "leather", "qty": 2},
                {"type": "hide_scraps", "qty": 1},
            ],
            "time_s": 6,
            "xp": {"profession": other_xp_for(2)},
            "output": {"type": "leather_pad", "qty": 2},
            "station_label": WORKBENCH_LABEL,
        }
    )

    # Кузнечные изделия: базовый рецепт + 4 перекрафта.
    for (
        key,
        names,
        _kind,
        _slot,
        _stats,
        _level,
        _base_rarity,
        _base_gold,
        rank,
        ingot,
        ingots,
        extra,
        gem_family,
        boss,
        _skill,
    ) in EQUIPMENT:
        base_inputs = forge_inputs(ingot, ingots, extra)
        recipes.append(
            {
                "id": f"rec_forge_{key}",
                "name": names[0],
                "profession": "blacksmith",
                "rank": rank,
                "required_level": EQUIPMENT_LEVEL[key],
                "station": ANVIL_STATION,
                "tool": {"type": "hammer"},
                "requires": {},
                "inputs": base_inputs,
                "time_s": 30,
                "xp": {"profession": xp_for(rank)},
                "output": {"type": key, "qty": 1},
                "crit_output": f"{key}_q1",
                "station_label": ANVIL_LABEL,
            }
        )
        for quality in range(1, 5):
            previous = key if quality == 1 else f"{key}_q{quality - 1}"
            metal = ingot
            rec_rank = rank
            rec_level = EQUIPMENT_LEVEL[key]
            if key == "sword_copper":
                metal, rec_rank, rec_level = SWORD_RECRAFT[quality]
            inputs = [{"type": "weapon" if _kind == "weapon" else _kind, "id": previous, "qty": 1}]
            inputs.extend(
                forge_inputs(metal, recraft_ingots(ingots, quality), extra)
            )
            gem_tier = min(quality, 3)
            inputs.append(
                {
                    "type": "gem",
                    "id": f"{gem_family}_{gem_tier}",
                    "qty": 1,
                }
            )
            if quality == 4:
                inputs.append({"type": "boss_material", "id": boss, "qty": 1})
            recipes.append(
                {
                    "id": f"rec_forge_{key}_q{quality}",
                    "name": f"Перекрафт: {names[quality].lower()}",
                    "profession": "blacksmith",
                    "rank": rec_rank,
                    "required_level": rec_level,
                    "station": ANVIL_STATION,
                    "tool": {"type": "hammer"},
                    "requires": {},
                    "inputs": inputs,
                    "time_s": 30,
                    "xp": {"profession": xp_for(rec_rank)},
                    "output": {"type": f"{key}_q{quality}", "qty": 1},
                    "quality_target": quality,
                    "destroy_on_fail": True,
                    **({"learned_by_default": False} if quality == 4 else {}),
                    "station_label": ANVIL_LABEL,
                }
            )
    # M46: простые рецепты «для прокачки» — дешёвые, все базовые.
    for spec in SIMPLE:
        inputs = [{"type": f"ingot_{spec['ingot']}", "qty": spec["ingots"]}]
        inputs.extend({"type": item_type, "qty": qty} for item_type, qty in spec["extra"])
        recipes.append(
            {
                "id": f"rec_forge_{spec['id']}",
                "name": spec["name"],
                "profession": "blacksmith",
                "rank": spec["rank"],
                "required_level": spec["level"],
                "station": ANVIL_STATION,
                "tool": {"type": "hammer"},
                "requires": {},
                "inputs": inputs,
                "time_s": spec["time_s"],
                "xp": {"profession": spec["xp"]},
                "output": {"type": spec["id"], "qty": 1},
                "learned_by_default": True,
                "station_label": ANVIL_LABEL,
            }
        )
    # Стартовый набор кузнеца — три рецепта; остальные (кроме q4,
    # которые учатся свитками) продаёт тренер.
    starters = {
        "rec_smelt_copper",
        "rec_forge_tongs",
        "rec_forge_sword_copper",
    }
    starters.update(f"rec_forge_{spec['id']}" for spec in SIMPLE)
    for recipe in recipes:
        if recipe["profession"] == "blacksmith" and recipe["id"] not in starters:
            recipe["learned_by_default"] = False
    return recipes


def update_items(doc: dict) -> None:
    generated = generated_items()
    ids = {entry["id"] for entry in generated}
    doc["items"][:] = [entry for entry in doc["items"] if entry["id"] not in ids]
    doc["items"].extend(generated)


def update_recipes(doc: dict) -> None:
    generated = generated_recipes()
    ids = {entry["id"] for entry in generated}
    doc["recipes"][:] = [entry for entry in doc["recipes"] if entry["id"] not in ids]
    doc["recipes"].extend(generated)


def update_shops(doc: dict) -> None:
    """Молот и клещи продаются у оружейника — иначе не запустить плавку."""
    for npc in doc["npcs"]:
        if npc.get("id") != "npc_weaponsmith":
            continue
        for currency in npc.get("currencies", []):
            if currency.get("currency") != "gold_coin":
                continue
            items = currency.setdefault("items", [])
            for item_id in ("hammer", "tongs"):
                if item_id not in items:
                    items.append(item_id)


def load(name: str) -> dict:
    with open(os.path.join(CONTENT, name), encoding="utf-8") as fh:
        return json.load(fh)


def save(name: str, doc: dict) -> None:
    with open(os.path.join(CONTENT, name), "w", encoding="utf-8") as fh:
        fh.write(json.dumps(doc, ensure_ascii=False, indent=2) + "\n")


def main() -> None:
    items = load("items.json")
    recipes = load("recipes.json")
    shops = load("shops.json")
    update_items(items)
    update_recipes(recipes)
    update_shops(shops)
    save("items.json", items)
    save("recipes.json", recipes)
    save("shops.json", shops)
    print(
        f"готово: предметов {len(items['items'])}, "
        f"рецептов {len(recipes['recipes'])}, "
        f"магазинов {len(shops['npcs'])}"
    )


if __name__ == "__main__":
    main()
