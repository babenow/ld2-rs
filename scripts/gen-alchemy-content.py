#!/usr/bin/env python3
"""M87: алхимия — травы, эссенции, зелья лечения/маны, артефакт.

Идемпотентно правит content/*.json; JSON пишется байт-в-байт как в репо.
"""
import json
import pathlib

ROOT = pathlib.Path(__file__).resolve().parent.parent
CONTENT = ROOT / "content"


def load(name):
    return json.loads((CONTENT / name).read_text(encoding="utf-8"))


def save(name, data):
    (CONTENT / name).write_text(
        json.dumps(data, indent=2, ensure_ascii=False) + "\n", encoding="utf-8"
    )


def upsert_item(items, row):
    """M93: не терять описания предметов, заполненные gen-m91-desc.py."""
    old = next((i for i in items if i["id"] == row["id"]), None)
    if old and "description" not in row and "description" in old:
        row["description"] = old["description"]
    upsert(items, "id", row)


def upsert(items, key, row):
    for i, old in enumerate(items):
        if old["id"] == row[key]:
            items[i] = row
            return
    items.append(row)


# M91: у каждой ступени своё имя (описания — scripts/gen-m91-desc.py).
HERBS = {
    "herb": ("Полевая мята", 2),
    "herb_q2": ("Тысячелистник", 6),
    "herb_q3": ("Пустырник", 12),
    "herb_q4": ("Золототысячник", 20),
    "herb_q5": ("Лунный цвет", 30),
}

ESSENCES = {
    1: ("Экстракт травы", 5),
    2: ("Хороший экстракт трав", 12),
    3: ("Отличный экстракт трав", 24),
    4: ("Превосходный экстракт трав", 40),
    5: ("Великолепный экстракт трав", 60),
}

# M90: колбы — расходник на каждое зелье; чем выше ступень, тем крепче колба.
FLASKS = {
    1: ("Колба", "common", 15, [4, 8]),
    2: ("Крепкая колба", "uncommon", 45, [3, 6]),
    3: ("Гранёная колба", "rare", 110, [2, 4]),
    4: ("Колба мастера", "epic", 240, [1, 3]),
    5: ("Колба архимага", "legendary", 500, [1, 2]),
}

# M92: покупные реагенты — эликсиры стоят не только времени, но и денег.
REAGENTS = {
    "reagent_amber": (
        "Янтарная смола",
        "common",
        120,
        [5, 10],
        "Смола древних сосен: связывает настой и держит его в теле.",
    ),
    "reagent_crystal": (
        "Кристальная эссенция",
        "rare",
        900,
        [2, 4],
        "Светящаяся жидкость из горного кристалла — усиливает настой.",
    ),
    "reagent_void_salt": (
        "Соль пустоты",
        "epic",
        2500,
        [1, 2],
        "Соль из трещин между мирами; без неё великий эликсир не застынет.",
    ),
}

# M93: по экстракту на каждую траву — промежуточные ступени прокачки.
EXTRACTS = {
    1: ("extract_mint", "Мятный экстракт", "common", 30),
    2: ("extract_yarrow", "Экстракт тысячелистника", "uncommon", 60),
    3: ("extract_wormwood", "Экстракт пустырника", "rare", 100),
    4: ("extract_centaury", "Экстракт золототысячника", "epic", 150),
    5: ("extract_moon", "Экстракт лунного цвета", "legendary", 220),
}
EXTRACT_LEVELS = [1, 10, 20, 30, 40]

# M93: отвары на экстрактах каждые пять уровней — опыт идёт без провалов.
TONICS = [
    ("potion_heal_tonic", "Лечебный отвар", "heal", 45, "common", 45, 5,
     "extract_mint", 45, 4),
    ("potion_mana_tonic", "Отвар маны", "restore_mp", 40, "common", 55, 10,
     "extract_mint", 50, 4),
    ("potion_heal_strong", "Крепкий лечебный отвар", "heal", 70, "uncommon", 80, 15,
     "extract_yarrow", 55, 5),
    ("potion_mana_strong", "Крепкий отвар маны", "restore_mp", 60, "uncommon", 95, 20,
     "extract_yarrow", 60, 5),
    ("potion_heal_greater", "Большой лечебный отвар", "heal", 100, "rare", 130, 25,
     "extract_wormwood", 65, 6),
    ("potion_mana_greater", "Большой отвар маны", "restore_mp", 85, "rare", 150, 30,
     "extract_wormwood", 70, 6),
    ("potion_heal_superior", "Превосходный лечебный отвар", "heal", 135, "epic", 190, 35,
     "extract_centaury", 75, 7),
    ("potion_mana_superior", "Превосходный отвар маны", "restore_mp", 115, "epic", 210, 40,
     "extract_centaury", 80, 7),
    ("potion_heal_ultimate", "Великий лечебный отвар", "heal", 180, "legendary", 260, 45,
     "extract_moon", 90, 8),
    ("potion_mana_ultimate", "Великий отвар маны", "restore_mp", 150, "legendary", 280, 45,
     "extract_moon", 90, 8),
]

# M92: эликсиры мастерства — ступень, плюс ко всем основным атрибутам, 30 минут.
ELIXIRS = [
    ("elixir_mastery_1", "Эликсир мастерства I", 1, 5, 1, 500, "common", 400),
    ("elixir_mastery_2", "Эликсир мастерства II", 2, 8, 50, 1500, "uncommon", 1200),
    ("elixir_mastery_3", "Эликсир мастерства III", 3, 12, 100, 4000, "rare", 3200),
    ("elixir_mastery_4", "Эликсир мастерства IV", 4, 17, 150, 9000, "epic", 7000),
    ("elixir_mastery_5", "Эликсир мастерства V", 5, 25, 200, 20000, "legendary", 16000),
]

HEAL = [
    ("potion_heal", "Зелье лечения", 30, "common", 25, None),
    ("potion_heal_q1", "Улучшенное зелье лечения", 45, "uncommon", 45, 1),
    ("potion_heal_q2", "Отличное зелье лечения", 60, "rare", 80, 2),
    ("potion_heal_q3", "Превосходное зелье лечения", 80, "epic", 140, 3),
    ("potion_heal_q4", "Легендарное зелье лечения", 105, "legendary", 220, 4),
]

MANA = [
    ("potion_mana", "Зелье маны", 25, "common", 30, None),
    ("potion_mana_q1", "Улучшенное зелье маны", 40, "uncommon", 55, 1),
    ("potion_mana_q2", "Отличное зелье маны", 55, "rare", 95, 2),
    ("potion_mana_q3", "Превосходное зелье маны", 75, "epic", 160, 3),
    ("potion_mana_q4", "Легендарное зелье маны", 100, "legendary", 250, 4),
]


def elixir_def(eid, name, value, rarity, gold, description):
    return {
        "id": eid,
        "type": "potion",
        "name": name,
        "description": description,
        "rarity": rarity,
        "upgrade": 0,
        "cooldown_s": 1.0,
        "stats": {
            "buff": {"param": "main", "value": value, "duration_s": 1800, "max_stacks": 1}
        },
        "gold_value": gold,
        "qty": 1,
    }


def potion_def(row, stat):
    pid, name, value, rarity, gold, quality = row
    item = {
        "id": pid,
        "type": "potion",
        "name": name,
        "rarity": rarity,
        "upgrade": 0,
        "cooldown_s": 1.0,
        "stats": {stat: value},
        "gold_value": gold,
        "qty": 1,
    }
    if quality is not None:
        item["quality"] = quality
    return item


def with_flask(inputs, tier):
    """M90: на каждое зелье нужна колба ступени, соответствующей качеству."""
    return inputs + [{"type": "flask", "id": f"flask_q{tier}", "qty": 1}]


def recipe(rid, name, rank, level, inputs, output, xp, time_s, **extra):
    row = {
        "id": rid,
        "name": name,
        "profession": "alchemist",
        "rank": rank,
        "station": "alchemy_table",
        "requires": {},
        "required_level": level,
        "inputs": inputs,
        "time_s": time_s,
        "xp": {"profession": xp},
        "output": {"type": output, "qty": 1},
        "station_label": "Алхимический стол (лаборатория)",
    }
    row.update(extra)
    return row


def main():
    items = load("items.json")["items"]
    recipes = load("recipes.json")["recipes"]
    locations = load("locations.json")["locations"]
    shops = load("shops.json")["npcs"]
    creatures = load("creatures.json")["creatures"]

    # M101: ступень травы/эссенции = её редкость (белая…фиолетовая),
    # поэтому ранг рецепта растёт вместе с реагентами.
    tier_rarity = ["common", "uncommon", "rare", "epic", "legendary"]
    for idx, (hid, (name, gold)) in enumerate(HERBS.items(), start=1):
        if hid == "herb":
            continue
        upsert_item(items, {
            "id": hid, "type": "herb", "name": name,
            "rarity": tier_rarity[min(idx, len(tier_rarity)) - 1],
            "upgrade": 0, "stats": {}, "gold_value": gold, "qty": 1,
        })

    for rank, (name, gold) in ESSENCES.items():
        upsert_item(items, {
            "id": f"essence_q{rank}", "type": "material", "name": name,
            "rarity": tier_rarity[rank - 1],
            "upgrade": 0, "stats": {}, "gold_value": gold,
            "qty": 1,
        })

    for tier, (name, rarity, gold, _stock) in FLASKS.items():
        upsert_item(items, {
            "id": f"flask_q{tier}", "type": "flask", "name": name,
            "rarity": rarity, "upgrade": 0, "stats": {}, "gold_value": gold,
            "qty": 1,
        })

    for row in HEAL:
        upsert_item(items, potion_def(row, "heal"))
    for row in MANA:
        upsert_item(items, potion_def(row, "restore_mp"))

    # M92: покупные реагенты (материалы у торговца алхимика).
    for rid, (name, rarity, gold, _stock, description) in REAGENTS.items():
        upsert_item(items, {
            "id": rid, "type": "material", "name": name,
            "description": description, "rarity": rarity, "upgrade": 0,
            "stats": {}, "gold_value": gold, "qty": 1,
        })

    # M92: эликсиры мастерства — +к основным статам на 30 минут.
    for eid, name, tier, value, _level, _price, rarity, gold in ELIXIRS:
        upsert_item(items, elixir_def(
            eid, name, value, rarity, gold,
            f"+{value} ко всем основным характеристикам на 30 минут.",
        ))

    # M93: экстракты трав (материалы) и отвары на них.
    for tier, (eid, name, rarity, gold) in EXTRACTS.items():
        upsert_item(items, {
            "id": eid, "type": "material", "name": name, "rarity": rarity,
            "description": f"Вытяжка из травы {tier}-й ступени для отваров и эликсиров.",
            "upgrade": 0, "stats": {}, "gold_value": gold, "qty": 1,
        })
    for pid, name, stat, value, rarity, gold, _level, _extract, _xp, _time in TONICS:
        upsert_item(items, {
            "id": pid, "type": "potion", "name": name, "rarity": rarity,
            "upgrade": 0, "cooldown_s": 1.0, "stats": {stat: value},
            "gold_value": gold, "qty": 1,
        })

    upsert_item(items, {
        "id": "potion_heal_small", "type": "potion", "name": "Малое зелье лечения",
        "rarity": "common", "upgrade": 0, "cooldown_s": 1.0,
        "stats": {"heal": 15}, "gold_value": 10, "qty": 1,
    })
    upsert_item(items, {
        "id": "potion_mana_small", "type": "potion", "name": "Малое зелье маны",
        "rarity": "common", "upgrade": 0, "cooldown_s": 1.0,
        "stats": {"restore_mp": 15}, "gold_value": 12, "qty": 1,
    })
    upsert_item(items, {
        "id": "potion_elixir", "type": "potion", "name": "Эликсир бодрости",
        "rarity": "uncommon", "upgrade": 0, "cooldown_s": 3.0,
        "stats": {"heal": 20, "restore_mp": 20}, "gold_value": 45, "qty": 1,
    })
    upsert_item(items, {
        "id": "artifact_alembic", "type": "artifact", "name": "Перегонный куб",
        "description": "Надетый артефакт: ×1.5 к шансу качества алхимических рецептов. При первом надевании становится персональным.",
        "personal": True, "rarity": "epic", "upgrade": 0, "stats": {},
        "gold_value": 900, "slot": "artifact",
    })

    for rank in range(1, 6):
        herb = "herb" if rank == 1 else f"herb_q{rank}"
        upsert(recipes, "id", recipe(
            f"rec_alc_essence_{rank}", f"{ESSENCES[rank][0]} (дистилляция)",
            rank, [1, 50, 100, 150, 200][rank - 1],
            [{"type": "herb", "id": herb, "qty": 2}],
            f"essence_q{rank}", [35, 50, 65, 80, 95][rank - 1], 5,
        ))

    heal_base = [r for r in recipes if r["id"] == "rec_potion_heal"][0]
    heal_base["learned_by_default"] = False
    heal_base["rank"] = 1
    heal_base["required_level"] = 1
    # M95: стартовое зелье не даёт «пачку» опыта.
    heal_base["xp"]["profession"] = 45

    upsert(recipes, "id", recipe(
        "rec_potion_mana", "Зелье маны", 1, 1,
        [{"type": "herb", "qty": 2}, {"type": "material", "id": "essence_q1", "qty": 1}],
        "potion_mana", 45, 3,
    ))
    upsert(recipes, "id", recipe(
        "rec_potion_heal_small", "Малое зелье лечения", 1, 1,
        [{"type": "herb", "qty": 1}], "potion_heal_small", 15, 2,
    ))
    upsert(recipes, "id", recipe(
        "rec_potion_mana_small", "Малое зелье маны", 1, 1,
        [{"type": "herb", "qty": 1}, {"type": "material", "id": "essence_q1", "qty": 1}],
        "potion_mana_small", 18, 2,
    ))
    upsert(recipes, "id", recipe(
        "rec_potion_elixir", "Эликсир бодрости", 2, 20,
        [
            {"type": "herb", "id": "herb_q2", "qty": 1},
            {"type": "material", "id": "essence_q1", "qty": 1},
        ],
        "potion_elixir", 35, 3,
    ))

    # M92: эликсиры мастерства — эссенция, колба, травы и покупные реагенты.
    elixir_inputs = {
        1: ([{"type": "herb", "id": "herb_q2", "qty": 4},
             {"type": "material", "id": "essence_q1", "qty": 2},
             {"type": "flask", "id": "flask_q2", "qty": 2},
             {"type": "material", "id": "reagent_amber", "qty": 2},
             {"type": "material", "id": "extract_mint", "qty": 1}], 20, 70),
        2: ([{"type": "herb", "id": "herb_q3", "qty": 5},
             {"type": "material", "id": "essence_q2", "qty": 3},
             {"type": "flask", "id": "flask_q3", "qty": 2},
             {"type": "material", "id": "reagent_amber", "qty": 4},
             {"type": "material", "id": "extract_yarrow", "qty": 1}], 25, 130),
        3: ([{"type": "herb", "id": "herb_q4", "qty": 6},
             {"type": "material", "id": "essence_q3", "qty": 3},
             {"type": "flask", "id": "flask_q4", "qty": 2},
             {"type": "material", "id": "reagent_amber", "qty": 3},
             {"type": "material", "id": "reagent_crystal", "qty": 1},
             {"type": "material", "id": "extract_wormwood", "qty": 1}], 30, 220),
        4: ([{"type": "herb", "id": "herb_q5", "qty": 8},
             {"type": "material", "id": "essence_q4", "qty": 4},
             {"type": "flask", "id": "flask_q5", "qty": 2},
             {"type": "material", "id": "reagent_amber", "qty": 4},
             {"type": "material", "id": "reagent_crystal", "qty": 2},
             {"type": "material", "id": "extract_centaury", "qty": 1}], 35, 340),
        5: ([{"type": "herb", "id": "herb_q5", "qty": 12},
             {"type": "material", "id": "essence_q5", "qty": 5},
             {"type": "flask", "id": "flask_q5", "qty": 3},
             {"type": "material", "id": "reagent_amber", "qty": 4},
             {"type": "material", "id": "reagent_crystal", "qty": 4},
             {"type": "material", "id": "reagent_void_salt", "qty": 2},
             {"type": "material", "id": "extract_moon", "qty": 1}], 40, 520),
    }
    for eid, name, tier, value, level, _price, rarity, _gold in ELIXIRS:
        inputs, time_s, xp = elixir_inputs[tier]
        upsert(recipes, "id", recipe(
            f"rec_{eid}", name, tier, level,
            [dict(i) for i in inputs], eid, xp, time_s,
            learned_by_default=False,
        ))

    # M93: вытяжки трав и отвары каждые пять уровней (опыт без «серой» зоны).
    for tier, (eid, name, _rarity, _gold) in EXTRACTS.items():
        herb = "herb" if tier == 1 else f"herb_q{tier}"
        upsert(recipes, "id", recipe(
            f"rec_extract_{tier}", f"{name} (вытяжка)", 1, EXTRACT_LEVELS[tier - 1],
            [{"type": "herb", "id": herb, "qty": 3}], eid,
            [35, 45, 55, 70, 85][tier - 1], 5 + tier,
            learned_by_default=False,
        ))
    for pid, name, _stat, _value, _rarity, _gold, level, extract, xp, time_s in TONICS:
        tier = next(t for t, (eid, *_rest) in EXTRACTS.items() if eid == extract)
        herb = "herb" if tier == 1 else f"herb_q{tier}"
        inputs = [
            {"type": "material", "id": extract, "qty": 1},
            {"type": "herb", "id": herb, "qty": 2},
            {"type": "flask", "id": f"flask_q{tier}", "qty": 1},
        ]
        if pid.startswith("potion_mana"):
            inputs[1] = {"type": "material", "id": "essence_q1", "qty": 2 if tier > 1 else 1}
        upsert(recipes, "id", recipe(
            f"rec_{pid}", name, 1, level, inputs, pid, xp, time_s,
            learned_by_default=False,
        ))

    for base, tree in (("potion_heal", HEAL), ("potion_mana", MANA)):
        for q in range(1, 5):
            prev = base if q == 1 else f"{base}_q{q - 1}"
            upsert(recipes, "id", recipe(
                f"rec_{base}_q{q}", f"Улучшение: {tree[q][1].lower()}",
                1, [38, 75, 113, 150][q - 1],
                [
                    {"type": "potion", "id": prev, "qty": 3},
                    {"type": "material", "id": f"essence_q{q + 1}", "qty": 2},
                ],
                f"{base}_q{q}", [15, 20, 30, 45][q - 1], 6,
                quality_target=q, destroy_on_fail=True, learned_by_default=False,
            ))

    # M90: стол работает без инструмента, но каждое зелье требует колбу.
    for row in recipes:
        rid = row["id"]
        if not rid.startswith("rec_potion"):
            continue
        row.pop("tool", None)
        tier = 1
        if rid.rsplit("_q", 1)[-1].isdigit():
            tier = int(rid.rsplit("_q", 1)[-1]) + 1
        if not any(i.get("type") == "flask" for i in row["inputs"]):
            row["inputs"] = with_flask(row["inputs"], tier)
        row["station_label"] = "Алхимический стол (лаборатория)"

    nodes = {
        "l_bandit_camp": ("r_bandit_herb", "Заросли травы", "herb_q2", 2),
        "l_graveyard": ("r_grave_herb", "Кладбищенская трава", "herb_q3", 3),
        "l_troll_swamp": ("r_swamp_herb", "Болотная трава", "herb_q4", 4),
        "l_ogre_cave": ("r_ogre_herb", "Пещерная трава", "herb_q5", 5),
    }
    for lid, (nid, name, resource, rank) in nodes.items():
        loc = [l for l in locations if l["id"] == lid][0]
        upsert(loc["entities"], "id", {
            "id": nid, "kind": "resource", "name": name,
            "resource": resource, "max": 1,
            "respawn": {"min_s": 45, "max_s": 90},
            "despawn_when_empty": True,
            "profession": "herbalist", "min_rank": rank, "tool": "sickle",
        })

    # M94: крит вернулся — у зелий/эликсиров с колбой (без качества)
    # критический успех даёт тот же напиток (вторую порцию наливают в колбу).
    for row in recipes:
        if row.get("profession") != "alchemist":
            continue
        if row.get("quality_target") or row["output"]["type"] == "material":
            row.pop("crit_output", None)
            continue
        if any(i.get("type") == "flask" for i in row["inputs"]):
            row["crit_output"] = row["output"]["type"]
        else:
            row.pop("crit_output", None)

    alchemist = [s for s in shops if s["id"] == "npc_alchemist"][0]
    for tier, (_name, _rarity, _gold, stock) in FLASKS.items():
        fid = f"flask_q{tier}"
        if fid not in alchemist["currencies"][0]["items"]:
            alchemist["currencies"][0]["items"].append(fid)
        alchemist["stock"].setdefault(fid, stock)
    for pid in ("potion_heal_small", "potion_mana_small", "potion_mana", "herb_q2"):
        if pid not in alchemist["currencies"][0]["items"]:
            alchemist["currencies"][0]["items"].append(pid)
        alchemist["stock"].setdefault(pid, [2, 5] if pid.startswith("potion") else [1, 3])
    # M92: покупные реагенты для эликсиров (дешёвые — у алхимика, дорогие — у старосты).
    for rid in ("reagent_amber", "reagent_crystal"):
        if rid not in alchemist["currencies"][0]["items"]:
            alchemist["currencies"][0]["items"].append(rid)
        alchemist["stock"].setdefault(rid, REAGENTS[rid][3])

    elder_shop = [s for s in shops if s["id"] == "npc_city_elder"][0]
    for pid, stock in (
        ("artifact_alembic", [1, 1]),
        ("potion_mana", [2, 5]),
        ("reagent_void_salt", REAGENTS["reagent_void_salt"][3]),
        ("reagent_crystal", [1, 2]),
    ):
        if pid not in elder_shop["currencies"][0]["items"]:
            elder_shop["currencies"][0]["items"].append(pid)
        elder_shop["stock"].setdefault(pid, stock)

    elder = [c for c in creatures if c["id"] == "npc_elder"][0]
    trainer = elder.setdefault("trainer", {}).setdefault("recipes", [])
    for base in ("potion_heal", "potion_mana"):
        for q, gold in zip(range(1, 5), (300, 450, 700, 1200)):
            rid = f"rec_{base}_q{q}"
            if not any(row["id"] == rid for row in trainer):
                trainer.append({"id": rid, "gold": gold})
    # M92: рецепты эликсиров мастерства — дорогие, по ступеням.
    for eid, _name, _tier, _value, _level, price, _rarity, _gold in ELIXIRS:
        rid = f"rec_{eid}"
        if not any(row["id"] == rid for row in trainer):
            trainer.append({"id": rid, "gold": price})

    # M90: стол — в лабораторию, лаборатория — в академию магии.
    village = next(l for l in locations if l["id"] == "l_village")
    village["entities"] = [e for e in village["entities"] if e["id"] != "st_alchemy"]
    lab = next(l for l in locations if l["id"] == "l_alchemy")
    for entity in lab["entities"]:
        if entity["id"] == "st_alchemy_city":
            entity.pop("tool", None)
    lab["text"] = "Сосуды с настойками, запах трав. На восток — выход в академию магии."
    lab["exits"] = [
        {"id": "e_east", "label": "в академию магии", "dir": "east", "to": "l_magic_academy"}
    ]
    academy = next((l for l in locations if l["id"] == "l_magic_academy"), None)
    if academy is None:
        locations.append({
            "id": "l_magic_academy",
            "name": "Академия магии",
            "text": "Мраморные арки, витражи и запах пыльных фолиантов. На восток — северная улица, на западе — дверь в алхимическую лабораторию.",
            "exits": [
                {"id": "e_east", "label": "на северную улицу", "dir": "east", "to": "l_city_north"},
                {"id": "e_west", "label": "дверь: алхимическая лаборатория", "dir": "west", "to": "l_alchemy"},
            ],
            "entities": [],
            "flags": ["safe"],
        })
    north = next(l for l in locations if l["id"] == "l_city_north")
    for exit in north["exits"]:
        if exit["to"] == "l_alchemy":
            exit["to"] = "l_magic_academy"
            exit["label"] = "ворота академии магии"
    north["text"] = "Ровные фасады, лотки у стен. На юг — центральная улица; на западе — ворота академии магии, на востоке — плотницкая мастерская."

    save("items.json", {"items": items})
    save("recipes.json", {"recipes": recipes})
    save("locations.json", {"locations": locations})
    save("shops.json", {"npcs": shops})
    save("creatures.json", {"creatures": creatures})


if __name__ == "__main__":
    main()
