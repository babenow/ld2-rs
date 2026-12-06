#!/usr/bin/env python3
"""M48: категории монстров, шерсть/ткань, бинты и портняжные сумки.

Идемпотентная генерация контента по решению заказчика (m05725):

* категории монстров (`category`: humanoid/animal/undead/orc/troll/
  goblin/dragon/ogre) у старых и новых мобов;
* шерсть с животных (1 шт. всегда + 5 % вторая) и ткань 4 рангов с
  гуманоидов/нежити (тот же шанс);
* 6 новых логов с мобами (разбойники, кладбище, нора гоблинов,
  стойбище орков, тролльи топи, пещерная пещера огров);
* бинты 4 рангов (профессия «Лечение»), сумки 4 рангов (портной,
  станок `tailor_table` + игла);
* предметы с бонусом урона по категориям (`damage_vs`);
* навык «Знание животных».

Запуск: python3 scripts/gen-m48-bestiary.py
"""
import json
import os

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
CONTENT = os.path.join(ROOT, "content")


def load(name: str) -> dict:
    with open(os.path.join(CONTENT, name), encoding="utf-8") as fh:
        return json.load(fh)


def save(name: str, doc: dict) -> None:
    with open(os.path.join(CONTENT, name), "w", encoding="utf-8") as fh:
        fh.write(json.dumps(doc, ensure_ascii=False, indent=2) + "\n")


# ─── Предметы ───────────────────────────────────────────────────────────────

NEW_ITEMS = [
    # Шерсть и ткани (материалы портного/лекаря).
    {
        "id": "wool",
        "type": "wool",
        "name": "Шерсть",
        "rarity": "common",
        "upgrade": 0,
        "stats": {},
        "gold_value": 4,
        "qty": 1,
    },
    {
        "id": "cloth_linen",
        "type": "cloth",
        "name": "Льняная ткань",
        "rarity": "common",
        "upgrade": 0,
        "stats": {},
        "gold_value": 6,
        "qty": 1,
    },
    {
        "id": "cloth_silk",
        "type": "cloth",
        "name": "Шёлковая ткань",
        "rarity": "uncommon",
        "upgrade": 0,
        "stats": {},
        "gold_value": 20,
        "qty": 1,
    },
    {
        "id": "cloth_magic",
        "type": "cloth",
        "name": "Магическая ткань",
        "rarity": "rare",
        "upgrade": 0,
        "stats": {},
        "gold_value": 70,
        "qty": 1,
    },
    {
        "id": "cloth_rune",
        "type": "cloth",
        "name": "Рунная ткань",
        "rarity": "epic",
        "upgrade": 0,
        "stats": {},
        "gold_value": 220,
        "qty": 1,
    },
    # Бинты (лекарь): лечат как зелье (`stats.heal`).
    {
        "id": "bandage_linen",
        "type": "bandage",
        "name": "Льняные бинты",
        "rarity": "common",
        "upgrade": 0,
        "cooldown_s": 1.0,
        "stats": {"heal": 30},
        "gold_value": 12,
        "qty": 1,
    },
    {
        "id": "bandage_silk",
        "type": "bandage",
        "name": "Шёлковые бинты",
        "rarity": "uncommon",
        "upgrade": 0,
        "cooldown_s": 1.0,
        "stats": {"heal": 80},
        "gold_value": 40,
        "qty": 1,
    },
    {
        "id": "bandage_magic",
        "type": "bandage",
        "name": "Магические бинты",
        "rarity": "rare",
        "upgrade": 0,
        "cooldown_s": 1.0,
        "stats": {"heal": 160},
        "gold_value": 120,
        "qty": 1,
    },
    {
        "id": "bandage_rune",
        "type": "bandage",
        "name": "Рунные бинты",
        "rarity": "epic",
        "upgrade": 0,
        "cooldown_s": 1.0,
        "stats": {"heal": 300},
        "gold_value": 300,
        "qty": 1,
    },
    # Портняжные сумки и инструмент.
    {
        "id": "rune_bag",
        "type": "bag",
        "name": "Рунная сумка",
        "rarity": "epic",
        "gold_value": 600,
        "qty": 1,
        "bag_slots": 20,
    },
    {
        "id": "tool_needle",
        "type": "needle",
        "name": "Игла",
        "rarity": "common",
        "upgrade": 0,
        "stats": {},
        "gold_value": 15,
        "qty": 1,
    },
    # Бонусы урона по категориям монстров (`kind: damage_vs`).
    {
        "id": "amulet_dark_power",
        "type": "armor",
        "name": "Амулет тёмной власти",
        "rarity": "epic",
        "upgrade": 0,
        "stats": {"armor": 4},
        "bonuses": [{"kind": "damage_vs", "id": "all", "value": 25}],
        "gold_value": 1200,
        "slot": "amulet",
        "requires": {"level": 75},
    },
    {
        "id": "ring_repose",
        "type": "armor",
        "name": "Кольцо упокоения",
        "rarity": "rare",
        "upgrade": 0,
        "stats": {"armor": 3},
        "bonuses": [{"kind": "damage_vs", "id": "undead", "value": 15}],
        "gold_value": 420,
        "slot": "ring",
        "requires": {"level": 25},
    },
]

# ─── Навык «Знание животных» ────────────────────────────────────────────────

NEW_SKILLS = [
    {
        "id": "animal_lore",
        "name": "Знание животных",
        "group": "practice",
        "description": "+2% урона по животным за ранг; 20% опыта животных идёт сюда",
    },
]

BESTIARY_DESCRIPTION = (
    "с р.5/10/15 — статы и слабости вида; +2% урона по всем монстрам за ранг"
)

# ─── Мобы: категории существующих ───────────────────────────────────────────

EXISTING_CATEGORIES = {
    "m_3": "animal",
    "m_white_wolf": "animal",
    "m_rat_1": "animal",
    "m_rat_2": "animal",
    "m_rat_3": "animal",
    "m_giant_rat": "animal",
    "m_dragon": "dragon",
}

# Шерсть с животных: 1 шт. всегда, вторая — 5 % (как просил заказчик).
WOOL_DROP = {"def_id": "wool", "chance": 1.0}
WOOL_BONUS = {"def_id": "wool", "chance": 0.05}


def cloth_drop(cloth_id: str) -> list:
    """Ткань с гуманоидов/нежити: 1 шт. всегда + 5 % вторая."""
    return [{"def_id": cloth_id, "chance": 1.0}, {"def_id": cloth_id, "chance": 0.05}]


GOLD = "gold_coin"

# ─── Новые логова (6 локаций, pvp) ──────────────────────────────────────────


def mob(
    mob_id: str,
    name: str,
    category: str,
    hp: int,
    difficulty: int,
    damage: int,
    drops: list,
    *,
    elite: bool = False,
    combat: dict | None = None,
    respawn: tuple = (90, 180),
) -> dict:
    entity = {
        "id": mob_id,
        "kind": "monster",
        "name": name,
        "hp": {"cur": hp, "max": hp},
        "tags": ["aggro", "elite"] if elite else ["aggro"],
        "aggro": True,
        "difficulty": difficulty,
        "damage": damage,
        "category": category,
        "respawn": {"min_s": respawn[0], "max_s": respawn[1]},
        "drops": drops,
    }
    if combat:
        entity["combat"] = combat
    return entity


NEW_LOCATIONS = [
    {
        "id": "l_bandit_camp",
        "name": "Лагерь разбойников",
        "flags": ["pvp"],
        "text": "Костры между телегами, краденые тюки и смех у шатра. "
        "На восток — тропа обратно в лес.",
        "exits": [
            {"id": "e_forest", "label": "тропа в лес", "dir": "east", "to": "l_forest"}
        ],
        "entities": [
            mob(
                "m_bandit",
                "Разбойник",
                "humanoid",
                32,
                2,
                3,
                [GOLD, *cloth_drop("cloth_linen"), "potion_heal"],
            ),
            mob(
                "m_bandit_leader",
                "Атаман разбойников",
                "humanoid",
                78,
                4,
                6,
                [GOLD, GOLD, *cloth_drop("cloth_linen"), "potion_heal"],
                elite=True,
                combat={"armor": 4, "dodge": 6, "parry": 5, "accuracy": 82},
            ),
        ],
    },
    {
        "id": "l_graveyard",
        "name": "Старое кладбище",
        "flags": ["pvp"],
        "text": "Кривые кресты тонут в тумане; у склепа кто-то скребёт землю. "
        "На север — калитка обратно на улицу.",
        "exits": [
            {
                "id": "e_city_south",
                "label": "калитка на улицу",
                "dir": "north",
                "to": "l_city_south",
            }
        ],
        "entities": [
            mob(
                "m_skeleton",
                "Скелет",
                "undead",
                26,
                2,
                3,
                [GOLD, *cloth_drop("cloth_linen")],
            ),
            mob(
                "m_skeleton_knight",
                "Скелет-рыцарь",
                "undead",
                84,
                5,
                7,
                [GOLD, GOLD, *cloth_drop("cloth_linen"), "potion_heal",
                 {"def_id": "ring_repose", "chance": 0.1}],
                elite=True,
                combat={"armor": 7, "dodge": 4, "parry": 8, "resist": 12, "accuracy": 84},
            ),
        ],
    },
    {
        "id": "l_goblin_hole",
        "name": "Гоблинская нора",
        "flags": ["pvp"],
        "text": "Земляной лаз в корнях, в глубине — чадящие факелы и "
        "гоблинская ругань. На запад — обратно в лес.",
        "exits": [
            {"id": "e_forest", "label": "лаз в лес", "dir": "west", "to": "l_forest"}
        ],
        "entities": [
            mob(
                "m_goblin",
                "Гоблин",
                "goblin",
                22,
                2,
                2,
                [GOLD, *cloth_drop("cloth_linen")],
            ),
            mob(
                "m_goblin_shaman",
                "Гоблин-шаман",
                "goblin",
                46,
                4,
                4,
                [GOLD, *cloth_drop("cloth_linen"), "potion_heal"],
                combat={"resist": 8, "accuracy": 80, "ranged": True},
            ),
        ],
    },
    {
        "id": "l_orc_camp",
        "name": "Стойбище орков",
        "flags": ["pvp"],
        "text": "Частокол, тотем из черепов и дым кострищ. На юге — "
        "лесная тропа, на севере — топь.",
        "exits": [
            {"id": "e_forest", "label": "тропа в лес", "dir": "south", "to": "l_forest"},
            {"id": "e_swamp", "label": "гати в топь", "dir": "north", "to": "l_troll_swamp"},
        ],
        "entities": [
            mob(
                "m_orc_grunt",
                "Орк-новобранец",
                "orc",
                62,
                5,
                5,
                [GOLD, *cloth_drop("cloth_silk")],
            ),
            mob(
                "m_orc_warrior",
                "Орк-воин",
                "orc",
                104,
                7,
                8,
                [GOLD, GOLD, *cloth_drop("cloth_silk")],
                elite=True,
                combat={"armor": 10, "dodge": 5, "parry": 7, "accuracy": 86},
            ),
        ],
    },
    {
        "id": "l_troll_swamp",
        "name": "Тролльи топи",
        "flags": ["pvp"],
        "text": "Гнилая вода, кости в тине и тяжёлые шаги где-то за "
        "камышом. На юге — стойбище, на севере — пещеры.",
        "exits": [
            {
                "id": "e_orc_camp",
                "label": "гати к стойбищу",
                "dir": "south",
                "to": "l_orc_camp",
            },
            {"id": "e_cave", "label": "спуск в пещеры", "dir": "north", "to": "l_ogre_cave"},
        ],
        "entities": [
            mob(
                "m_troll",
                "Тролль",
                "troll",
                124,
                7,
                9,
                [GOLD, *cloth_drop("cloth_silk")],
                respawn=(150, 240),
            ),
            mob(
                "m_troll_elder",
                "Тролль-старейшина",
                "troll",
                168,
                8,
                11,
                [GOLD, GOLD, *cloth_drop("cloth_magic")],
                elite=True,
                combat={"armor": 12, "dodge": 4, "parry": 9, "resist": 10, "accuracy": 86},
                respawn=(240, 360),
            ),
        ],
    },
    {
        "id": "l_ogre_cave",
        "name": "Огрья пещера",
        "flags": ["pvp"],
        "text": "Своды теряются во тьме; пахнет сырой костью. На юге — "
        "выход в топь.",
        "exits": [
            {"id": "e_swamp", "label": "выход в топь", "dir": "south", "to": "l_troll_swamp"}
        ],
        "entities": [
            mob(
                "m_ogre",
                "Огр",
                "ogre",
                152,
                7,
                10,
                [GOLD, *cloth_drop("cloth_magic")],
                respawn=(150, 240),
            ),
            mob(
                "m_ogre_chief",
                "Огр-вождь",
                "ogre",
                224,
                9,
                13,
                [GOLD, GOLD, *cloth_drop("cloth_rune"),
                 {"def_id": "amulet_dark_power", "chance": 0.15}],
                elite=True,
                combat={"armor": 15, "dodge": 4, "parry": 10, "resist": 12, "accuracy": 88},
                respawn=(300, 420),
            ),
        ],
    },
]

# Выходы из старых локаций к новым логовам.
NEW_EXITS = {
    "l_forest": [
        {
            "id": "e_bandit",
            "label": "тропа к лагерю разбойников",
            "dir": "west",
            "to": "l_bandit_camp",
        },
        {"id": "e_goblin", "label": "нора в корнях", "dir": "east", "to": "l_goblin_hole"},
        {"id": "e_orc", "label": "волчья тропа на север", "dir": "north", "to": "l_orc_camp"},
    ],
    "l_city_south": [
        {"id": "e_graveyard", "label": "калитка на кладбище", "dir": "south", "to": "l_graveyard"}
    ],
}

# Станок портного в деревне (рядом с ювелирным столом).
TAILOR_STATION = {
    "id": "st_tailor",
    "kind": "object",
    "name": "Швейный стол",
    "station": "tailor_table",
}

BAG_RECIPES = [
    ("rec_tailor_linen_bag", "Льняная сумка", 1, 1, 6,
     [{"type": "cloth_linen", "qty": 4}], "linen_bag"),
    ("rec_tailor_wool_bag", "Шерстяная сумка", 1, 10, 10,
     [{"type": "wool", "qty": 4}, {"type": "cloth_linen", "qty": 2}], "wool_bag"),
    ("rec_tailor_silk_bag", "Шёлковая сумка", 2, 50, 14,
     [{"type": "cloth_silk", "qty": 6}, {"type": "wool", "qty": 2}], "silk_bag"),
    ("rec_tailor_rune_bag", "Рунная сумка", 3, 150, 20,
     [{"type": "cloth_rune", "qty": 8}, {"type": "cloth_magic", "qty": 2}], "rune_bag"),
]

BANDAGE_RECIPES = [
    ("rec_medic_bandage_linen", "Льняные бинты", 1, 1, 4, "cloth_linen", "bandage_linen"),
    ("rec_medic_bandage_silk", "Шёлковые бинты", 2, 40, 5, "cloth_silk", "bandage_silk"),
    ("rec_medic_bandage_magic", "Магические бинты", 3, 100, 6, "cloth_magic", "bandage_magic"),
    ("rec_medic_bandage_rune", "Рунные бинты", 4, 150, 8, "cloth_rune", "bandage_rune"),
]


def main() -> None:
    # ── Предметы ────────────────────────────────────────────────────────
    items = load("items.json")
    have = {item["id"] for item in items["items"]}
    for item in NEW_ITEMS:
        if item["id"] not in have:
            items["items"].append(item)
    save("items.json", items)

    # ── Навыки ──────────────────────────────────────────────────────────
    skills = load("skills.json")
    have_skills = {s["id"] for s in skills["skills"]}
    for skill in NEW_SKILLS:
        if skill["id"] not in have_skills:
            skills["skills"].append(skill)
    for skill in skills["skills"]:
        if skill["id"] == "bestiary":
            skill["description"] = BESTIARY_DESCRIPTION
    save("skills.json", skills)

    # ── Локации: категории старых мобов, шерсть, новые логова ──────────
    locations = load("locations.json")
    by_id = {loc["id"]: loc for loc in locations["locations"]}
    for loc in locations["locations"]:
        for entity in loc.get("entities", []):
            if not isinstance(entity, dict) or entity.get("kind") != "monster":
                continue
            category = EXISTING_CATEGORIES.get(entity["id"])
            if category:
                entity["category"] = category
            if category == "animal":
                drops = entity.setdefault("drops", [])
                if WOOL_DROP not in drops:
                    drops.append(dict(WOOL_DROP))
                if WOOL_BONUS not in drops:
                    drops.append(dict(WOOL_BONUS))
    # Выходы в новые логова.
    for loc_id, exits in NEW_EXITS.items():
        loc = by_id[loc_id]
        ids = {exit["id"] for exit in loc["exits"]}
        for exit in exits:
            if exit["id"] not in ids:
                loc["exits"].append(exit)
    # Швейный стол.
    village = by_id["l_village"]
    if not any(e.get("station") == "tailor_table" for e in village["entities"]):
        village["entities"].append(dict(TAILOR_STATION))
    # Новые локации.
    have_loc = set(by_id)
    for loc in NEW_LOCATIONS:
        if loc["id"] not in have_loc:
            locations["locations"].append(loc)
    save("locations.json", locations)

    # ── Рецепты ─────────────────────────────────────────────────────────
    recipes = load("recipes.json")
    have_recipes = {r["id"] for r in recipes["recipes"]}
    for rec_id, name, rank, level, time_s, inputs, output in BAG_RECIPES:
        if rec_id in have_recipes:
            continue
        recipes["recipes"].append({
            "id": rec_id,
            "name": name,
            "profession": "tailor",
            "rank": rank,
            "required_level": level,
            "station": "tailor_table",
            "tool": {"type": "needle"},
            "requires": {},
            "inputs": inputs,
            "time_s": time_s,
            "xp": {"profession": 30 + level},
            "output": {"type": output, "qty": 1},
            "station_label": "Швейный стол (деревня)",
            "learned_by_default": False,
        })
    for rec_id, name, rank, level, time_s, cloth, output in BANDAGE_RECIPES:
        if rec_id in have_recipes:
            continue
        recipes["recipes"].append({
            "id": rec_id,
            "name": name,
            "profession": "medic",
            "rank": rank,
            "required_level": level,
            "requires": {},
            "inputs": [{"type": cloth, "qty": 2}],
            "time_s": time_s,
            "xp": {"profession": 20 + level},
            "output": {"type": output, "qty": 2},
            "learned_by_default": False,
        })
    save("recipes.json", recipes)

    # ── Магазины: игла и бинты в продаже ───────────────────────────────
    shops = load("shops.json")
    for npc in shops["npcs"]:
        if npc["id"] in ("npc_city_elder", "npc_sloven"):
            items_list = npc["currencies"][0]["items"]
            for def_id in ("tool_needle", "bandage_linen"):
                if def_id not in items_list:
                    items_list.append(def_id)
    save("shops.json", shops)

    print("M48-контент записан")


if __name__ == "__main__":
    main()
