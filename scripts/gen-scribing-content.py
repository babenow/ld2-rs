#!/usr/bin/env python3
"""Генератор контента начертания (M89). Идемпотентный.

Добавляет в content/:
- источники пергамента и чернил: рецепты из веток и травы;
- тиры пергамента/чернил q2–q5 (parchment_q2..q5, ink_q2..q5);
- три ветки свитков-заклинаний q0–q4 (мороз/огонь/шторм) и 12 перекрафтов;
- артефакт профессии artifact_quill (продажа у городского старосты);
- продажу пера начертателя у городского старосты;
- продажу перекрафтов у тренера-старосты (npc_elder.trainer.recipes).

Запуск: python3 scripts/gen-scribing-content.py
"""

import json
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
CONTENT = ROOT / "content"

RARITY = ["common", "uncommon", "rare", "epic", "legendary"]
RECRAFT_LEVELS = [38, 75, 113, 150]

# Цепочка пергамента: (id, имя, цена, ранг, уровень, материалы, время, xp).
PARCHMENT = [
    ("parchment", "Пергамент", 3, 1, 1, [("branches", 4)], 3, 12),
    ("parchment_q2", "Плотный пергамент", 8, 2, 50, [("parchment", 2), ("branches", 3)], 4, 30),
    ("parchment_q3", "Выделанный пергамент", 18, 3, 100,
     [("parchment_q2", 2), ("wood_oak", 2)], 6, 45),
    ("parchment_q4", "Магический пергамент", 40, 4, 150,
     [("parchment_q3", 2), ("wood_oak", 3)], 8, 60),
    ("parchment_q5", "Рунный пергамент", 90, 5, 200,
     [("parchment_q4", 2), ("wood_oak", 4)], 10, 80),
]

# Цепочка чернил: (id, имя, цена, ранг, уровень, материалы, время, xp).
INK = [
    ("ink", "Чернила", 3, 1, 1, [("herb", 3)], 3, 12),
    ("ink_q2", "Тёмные чернила", 10, 2, 50, [("ink", 2), ("herb_q2", 2)], 4, 30),
    ("ink_q3", "Лазурные чернила", 24, 3, 100, [("ink_q2", 2), ("herb_q3", 3)], 6, 45),
    ("ink_q4", "Мерцающие чернила", 55, 4, 150, [("ink_q3", 2), ("herb_q4", 4)], 8, 60),
    ("ink_q5", "Звёздные чернила", 120, 5, 200, [("ink_q4", 2), ("herb_q5", 5)], 10, 80),
]

# Ветки свитков: (база, spell, school, имена q0..q4, урон q0..q4,
# цены q0..q4, уровень, время базы, xp базы).
TREE = [
    (
        "scroll_frost", "frost_bolt", "frost",
        ["Свиток мороза", "Свиток стужи", "Свиток ледяного шипа",
         "Свиток зимней бури", "Свиток вечной мерзлоты"],
        [9, 12, 16, 21, 27], [30, 50, 85, 140, 230], 1, 4, 65,
    ),
    (
        "scroll_fire", "fire_dart", "fire",
        ["Свиток огня", "Свиток искры", "Свиток пламени",
         "Свиток пожара", "Свиток адского пламени"],
        [11, 15, 20, 26, 33], [35, 60, 100, 165, 270], 10, 5, 70,
    ),
    (
        "scroll_storm", "storm_bolt", "storm",
        ["Свиток шторма", "Свиток порыва", "Свиток молнии",
         "Свиток грозы", "Свиток небесной кары"],
        [13, 18, 24, 31, 40], [40, 70, 115, 190, 310], 20, 6, 80,
    ),
]

# Материалы базы ветки: (id пергамента, id чернил, кол-во).
BASE_MATS = {
    "scroll_frost": ("parchment", "ink", 1),
    "scroll_fire": ("parchment", "ink", 2),
    "scroll_storm": ("parchment", "ink", 3),
}

ARTIFACT = {
    "id": "artifact_quill",
    "type": "artifact",
    "name": "Перо архивариуса",
    "description": "Надетый артефакт: ×1.5 к шансу качества начертания. "
                   "При первом надевании становится персональным.",
    "personal": True,
    "rarity": "epic",
    "upgrade": 0,
    "stats": {},
    "gold_value": 900,
    "slot": "artifact",
}


def item(uid, itype, name, **kw):
    data = {"id": uid, "type": itype, "name": name}
    data.update(kw)
    return data


def inputs_json(inputs):
    """Материал-тир (parchment_q2, ink_q2) — по id с общим типом."""
    known = {"parchment", "ink"}
    out = []
    for t, q in inputs:
        if t in known or t.startswith(("parchment_", "ink_")):
            base = t.split("_q")[0]
            out.append({"type": base, "id": t, "qty": q})
        elif t.startswith(("scroll_", "herb")):
            base = "scroll" if t.startswith("scroll_") else t.split("_q")[0]
            out.append({"type": base, "id": t, "qty": q})
        else:
            out.append({"type": t, "qty": q})
    return out


def recipe(rid, name, rank, level, inputs, time_s, xp, output, **kw):
    data = {
        "id": rid,
        "name": name,
        "profession": "scribe",
        "rank": rank,
        "station": "scribe_table",
        "tool": {"type": "quill"},
        "requires": {},
        "required_level": level,
        "inputs": inputs_json(inputs),
        "time_s": time_s,
        "xp": {"profession": xp},
        "output": {"type": output, "qty": 1},
        "station_label": "Стол начертателя (деревня)",
    }
    data.update(kw)
    return data


def main():
    items_doc = json.loads((CONTENT / "items.json").read_text())
    recipes_doc = json.loads((CONTENT / "recipes.json").read_text())
    shops_doc = json.loads((CONTENT / "shops.json").read_text())
    creatures_doc = json.loads((CONTENT / "creatures.json").read_text())

    items = items_doc["items"]
    items_by_id = {i["id"]: i for i in items}
    recipes = recipes_doc["recipes"]
    recipes_by_id = {r["id"]: r for r in recipes}

    new_items = []
    new_recipes = []

    # Пергамент и чернила: базовые рецепты-источники и тиры q2–q5.
    for chain in (PARCHMENT, INK):
        for uid, name, gold, rank, level, mats, time_s, xp in chain:
            if uid not in items_by_id:
                itype = "parchment" if uid.startswith("parchment") else "ink"
                new_items.append(item(
                    uid, itype, name, rarity=RARITY[min(rank, 5) - 1],
                    upgrade=0, stats={}, gold_value=gold,
                ))
            new_recipes.append(recipe(
                f"rec_scribe_{uid}", name, rank, level, mats, time_s, xp, uid,
            ))

    for base_id, spell, school, names, damage, prices, level, time_s, xp in TREE:
        tier_parchment = ["parchment_q2", "parchment_q3", "parchment_q4", "parchment_q5"]
        tier_ink = ["ink_q2", "ink_q3", "ink_q4", "ink_q5"]
        for q in range(5):
            uid = base_id if q == 0 else f"{base_id}_q{q}"
            new_items.append(item(
                uid, "scroll", names[q], rarity=RARITY[q], quality=q,
                upgrade=0, cooldown_s=1.0,
                stats={"spell": spell, "damage": damage[q], "school": school},
                requires={"level": level}, gold_value=prices[q],
            ))
        if base_id not in recipes_by_id:
            p, ink, mult = BASE_MATS[base_id]
            new_recipes.append(recipe(
                f"rec_{base_id}", names[0], 1, level,
                [(p, mult), (ink, mult)], time_s, xp, base_id,
                crit_output=f"{base_id}_q1",
            ))
        for q in range(1, 5):
            prev = base_id if q == 1 else f"{base_id}_q{q - 1}"
            new_recipes.append(recipe(
                f"rec_{base_id}_q{q}",
                f"Перекрафт: {names[q].lower()}", q, RECRAFT_LEVELS[q - 1],
                [("scroll", 1), (tier_parchment[q - 1], 1 + q), (tier_ink[q - 1], 1 + q)],
                6, 25, f"{base_id}_q{q}",
                quality_target=q, destroy_on_fail=True, learned_by_default=False,
            ))
            # Предыдущий свиток — вход по id, а не по типу.
            new_recipes[-1]["inputs"][0] = {"type": "scroll", "id": prev, "qty": 1}

    new_items.append(ARTIFACT)

    added_items = 0
    for it in new_items:
        if it["id"] in items_by_id:
            items_by_id[it["id"]].update(it)
        else:
            items.append(it)
            items_by_id[it["id"]] = it
            added_items += 1
    added_recipes = 0
    for rc in new_recipes:
        if rc["id"] in recipes_by_id:
            recipes_by_id[rc["id"]].clear()
            recipes_by_id[rc["id"]].update(rc)
        else:
            recipes.append(rc)
            recipes_by_id[rc["id"]] = rc
            added_recipes += 1

    # Перо начертателя и артефакт — у городского старосты.
    for npc in shops_doc["npcs"]:
        if npc["id"] != "npc_city_elder":
            continue
        for tab in npc["currencies"]:
            if tab["currency"] != "gold_coin":
                continue
            if "tool_quill" not in tab["items"]:
                anchor = "tool_needle"
                pos = tab["items"].index(anchor) + 1 if anchor in tab["items"] else len(tab["items"])
                tab["items"].insert(pos, "tool_quill")
            npc.setdefault("stock", {})["tool_quill"] = [1, 3]
            if ARTIFACT["id"] not in tab["items"]:
                anchor = "artifact_spindle"
                pos = tab["items"].index(anchor) + 1 if anchor in tab["items"] else len(tab["items"])
                tab["items"].insert(pos, ARTIFACT["id"])
            npc.setdefault("stock", {})[ARTIFACT["id"]] = [1, 1]

    # Перекрафты — у старосты (тренер всех профессий).
    for creature in creatures_doc["creatures"]:
        if creature.get("id") != "npc_elder":
            continue
        trainer = creature.setdefault("trainer", {})
        trainer.setdefault("recipes", [])
        have = {r["id"] for r in trainer["recipes"]}
        for rc in new_recipes:
            if rc.get("quality_target") and rc["id"] not in have:
                gold = 300 if rc["quality_target"] == 1 else 450 if rc["quality_target"] == 2 \
                    else 700 if rc["quality_target"] == 3 else 1200
                trainer["recipes"].append({"id": rc["id"], "gold": gold})

    for path, doc in [
        (CONTENT / "items.json", items_doc),
        (CONTENT / "recipes.json", recipes_doc),
        (CONTENT / "shops.json", shops_doc),
        (CONTENT / "creatures.json", creatures_doc),
    ]:
        path.write_text(json.dumps(doc, ensure_ascii=False, indent=2) + "\n")

    print(f"новых предметов: {added_items}, новых рецептов: {added_recipes}")


if __name__ == "__main__":
    main()
