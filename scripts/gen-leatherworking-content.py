#!/usr/bin/env python3
"""Генератор контента кожевенного дела (M86). Идемпотентный.

Добавляет в content/:
- тиры кожи (leather_q2..q5) и выделку из шкур ранга 2..5;
- вертикальный срез «кожаной» брони: 3 изделия q0–q4 и 12 перекрафтов;
- 10 простых рецептов на прокачку;
- артефакт профессии artifact_tanner (продажа у городского старосты);
- продажу перекрафтов у тренера-старосты (npc_elder.trainer.recipes).

Запуск: python3 scripts/gen-leatherworking-content.py
"""

import json
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
CONTENT = ROOT / "content"

TIERS = [
    # (rank, hide, leather, leather_name, level, gold)
    (2, "hide_q2", "leather_q2", "Хорошая кожа", 50, 60),
    (3, "hide_q3", "leather_q3", "Отличная кожа", 100, 90),
    (4, "hide_q4", "leather_q4", "Превосходная кожа", 150, 120),
    (5, "hide_q5", "leather_q5", "Великолепная кожа", 200, 150),
]

# Изделия с веткой качества: (id, слот, имя q0, имя q1..q4, броня q0..q4, уровень, цены q0..q4)
TREE = [
    (
        "armor_leather_vest", "body", "Кожаный жилет",
        ["Жилет из хорошей кожи", "Жилет из отличной кожи",
         "Жилет из превосходной кожи", "Жилет из великолепной кожи"],
        [3, 4, 5, 6, 8], 1, [50, 80, 140, 220, 380],
        [("leather", 8), ("hide_scraps", 2)], 12,
    ),
    (
        "leggings_leather", "legs", "Кожаные штаны",
        ["Штаны из хорошей кожи", "Штаны из отличной кожи",
         "Штаны из превосходной кожи", "Штаны из великолепной кожи"],
        [2, 3, 4, 5, 7], 5, [40, 60, 110, 180, 300],
        [("leather", 6), ("hide_scraps", 2)], 10,
    ),
    (
        "boots_leather", "feet", "Кожаные сапоги",
        ["Сапоги из хорошей кожи", "Сапоги из отличной кожи",
         "Сапоги из превосходной кожи", "Сапоги из великолепной кожи"],
        [2, 3, 4, 5, 7], 10, [45, 70, 120, 190, 320],
        [("leather", 5), ("hide_scraps", 2)], 10,
    ),
]

RARITY = ["common", "uncommon", "rare", "epic", "legendary"]
RECRAFT_LEVELS = [38, 75, 113, 150]

# Простые рецепты: (id, слот, имя, броня, уровень, редкость, цена, материалы, время, xp)
SIMPLE = [
    ("helm_leather", "head", "Кожаный капюшон", 1, 1, "common", 28,
     [("leather", 3), ("hide_scraps", 1)], 8, 12),
    ("gloves_leather", "gloves", "Кожаные перчатки", 1, 1, "common", 24,
     [("leather", 2), ("hide_scraps", 1)], 8, 12),
    ("shoulders_leather", "shoulders", "Кожаные наплечники", 2, 10, "common", 38,
     [("leather", 4), ("hide_scraps", 2)], 10, 16),
    ("bracers_leather", "bracers", "Кожаные наручи", 1, 10, "common", 32,
     [("leather", 3), ("hide_scraps", 1)], 10, 16),
    ("cloak_leather", "cloak", "Кожаный плащ", 2, 25, "uncommon", 60,
     [("leather", 5), ("hide_scraps", 2)], 12, 20),
    ("helm_leather_q2", "head", "Капюшон из хорошей кожи", 3, 50, "uncommon", 90,
     [("leather_q2", 4), ("hide_scraps_q2", 2)], 14, 24),
    ("gloves_leather_q3", "gloves", "Перчатки из отличной кожи", 4, 75, "rare", 140,
     [("leather_q3", 4), ("hide_scraps_q3", 2)], 16, 28),
    ("shoulders_leather_q3", "shoulders", "Наплечники из отличной кожи", 5, 100, "rare", 200,
     [("leather_q3", 5), ("hide_scraps_q3", 2)], 18, 32),
    ("bracers_leather_q4", "bracers", "Наручи из превосходной кожи", 5, 126, "epic", 260,
     [("leather_q4", 5), ("hide_scraps_q4", 3)], 20, 36),
    ("cloak_leather_q5", "cloak", "Плащ из великолепной кожи", 7, 150, "epic", 340,
     [("leather_q5", 6), ("hide_scraps_q5", 3)], 22, 40),
]

ARTIFACT = {
    "id": "artifact_tanner",
    "type": "artifact",
    "name": "Скребок кожевника",
    "description": "Надетый артефакт: ×1.5 к шансу качества кожевенных рецептов. "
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


TIERED_TYPES = ("leather", "hide_scraps", "hide", "ore", "ingot")


def inputs_json(inputs):
    """Материал тира (leather_q2) — по id с общим типом (leather)."""
    out = []
    for t, q in inputs:
        base = t.rsplit("_q", 1)[0]
        if "_q" in t and base in TIERED_TYPES:
            out.append({"type": base, "id": t, "qty": q})
        else:
            out.append({"type": t, "qty": q})
    return out


def recipe(rid, name, profession, rank, level, inputs, time_s, xp, output, **kw):
    data = {
        "id": rid,
        "name": name,
        "profession": profession,
        "rank": rank,
        "station": "workbench",
        "tool": {"type": "skinning_knife"},
        "requires": {},
        "required_level": level,
        "inputs": inputs_json(inputs),
        "time_s": time_s,
        "xp": {"profession": xp},
        "output": {"type": output, "qty": 1},
        "station_label": "Верстак (деревня)",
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

    # Тиры кожи.
    for rank, hide, leather, lname, level, gold in TIERS:
        new_items.append(item(
            leather, "leather", lname, rarity="common", gold_value=gold,
        ))
        new_recipes.append(recipe(
            f"rec_lw_tan_{rank}", f"{lname} (выделка)", "leatherworking",
            rank, level, [(hide, 3)], 6 + rank, 40 + 25 * rank, leather,
        ))

    # Изделия с веткой качества и перекрафты.
    for base_id, slot, base_name, qnames, armor, level, prices, mats, time_s in TREE:
        names = [base_name, *qnames]
        for q in range(5):
            uid = base_id if q == 0 else f"{base_id}_q{q}"
            new_items.append(item(
                uid, "armor", names[q], rarity=RARITY[q], quality=q, slot=slot,
                upgrade=0, stats={"armor": armor[q]}, requires={"level": level},
                gold_value=prices[q],
            ))
        new_recipes.append(recipe(
            f"rec_lw_{base_id[len('armor_'):] if base_id.startswith('armor_') else base_id}",
            base_name, "leatherworking", 1, level, mats, time_s,
            15, base_id, crit_output=f"{base_id}_q1",
        ))
        for q in range(1, 5):
            prev = base_id if q == 1 else f"{base_id}_q{q - 1}"
            tier = TIERS[q - 1]
            new_recipes.append(recipe(
                f"rec_lw_{base_id[len('armor_'):] if base_id.startswith('armor_') else base_id}_q{q}",
                f"Перекрафт: {names[q].lower()}", "leatherworking", q,
                RECRAFT_LEVELS[q - 1],
                [("armor", 1), (tier[2], 6 + 2 * q), (f"hide_scraps_q{q + 1}", 2 + q)],
                time_s, 15, f"{base_id}_q{q}",
                quality_target=q, destroy_on_fail=True, learned_by_default=False,
            ))
            # Предыдущий предмет — вход по id, а не по типу.
            new_recipes[-1]["inputs"][0] = {"type": "armor", "id": prev, "qty": 1}

    # Простые рецепты.
    for idx, (uid, slot, name, armor, level, rarity, gold, mats, time_s, xp) in enumerate(SIMPLE):
        new_items.append(item(
            uid, "armor", name, rarity=rarity, slot=slot, upgrade=0,
            stats={"armor": armor}, requires={"level": level}, gold_value=gold,
        ))
        rank = 1 if level <= 25 else 2 if level <= 50 else 3 if level <= 126 else 4
        new_recipes.append(recipe(
            f"rec_lw_{uid}", name, "leatherworking", rank, level, mats, time_s, xp, uid,
        ))

    # Артефакт профессии.
    new_items.append(ARTIFACT)

    added_items = 0
    for it in new_items:
        if it["id"] in items_by_id:
            items_by_id[it["id"]].clear()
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

    # Артефакт — у городского старосты (как остальные артефакты).
    for npc in shops_doc["npcs"]:
        if npc["id"] != "npc_city_elder":
            continue
        for tab in npc["currencies"]:
            if tab["currency"] != "gold_coin":
                continue
            if ARTIFACT["id"] not in tab["items"]:
                tab["items"].insert(tab["items"].index("artifact_loupe") + 1, ARTIFACT["id"])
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
