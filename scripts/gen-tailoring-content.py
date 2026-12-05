#!/usr/bin/env python3
"""Генератор контента портняжного дела (M88). Идемпотентный.

Добавляет в content/:
- тир ткани «небесная» (cloth_celestial) и цепочку ткачества
  wool → linen → silk → magic → rune → celestial;
- вертикальный срез «тканевой» брони: 3 изделия q0–q4 и 12 перекрафтов;
- 8 простых рецептов на прокачку (в т.ч. для готовых вещей);
- артефакт профессии artifact_spindle (продажа у городского старосты);
- продажу перекрафтов у тренера-старосты (npc_elder.trainer.recipes).

Запуск: python3 scripts/gen-tailoring-content.py
"""

import json
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
CONTENT = ROOT / "content"

# Цепочка ткачества: (ранг, имя рецепта, материалы, выход, уровень, время, xp)
WEAVE = [
    (1, "rec_tailor_weave_linen", "Льняная ткань (ткачество)",
     [("wool", 3)], "cloth_linen", 1, 4, 20),
    (2, "rec_tailor_weave_silk", "Шёлковая ткань (ткачество)",
     [("cloth_linen", 3), ("wool", 2)], "cloth_silk", 50, 6, 45),
    (3, "rec_tailor_weave_magic", "Магическая ткань (ткачество)",
     [("cloth_silk", 3), ("cloth_linen", 2)], "cloth_magic", 100, 8, 70),
    (4, "rec_tailor_weave_rune", "Рунная ткань (ткачество)",
     [("cloth_magic", 3), ("cloth_silk", 3)], "cloth_rune", 150, 10, 100),
    (5, "rec_tailor_weave_celestial", "Небесная ткань (ткачество)",
     [("cloth_rune", 3), ("wool", 4)], "cloth_celestial", 200, 12, 140),
]

CELESTIAL = {
    "id": "cloth_celestial",
    "type": "cloth",
    "name": "Небесная ткань",
    "rarity": "legendary",
    "upgrade": 0,
    "stats": {},
    "gold_value": 500,
}

# Ткани ступеней качества: q1 → q4 (q0 — лён).
TIER_CLOTH = ["cloth_silk", "cloth_magic", "cloth_rune", "cloth_celestial"]

# Изделия с веткой качества: (id, слот, имя q0, имена q1..q4, броня q0..q4,
# уровень, цены q0..q4, материалы базы, время)
TREE = [
    (
        "robe_linen", "body", "Льняная роба",
        ["Шёлковая роба", "Магическая роба", "Рунная роба", "Небесная роба"],
        [2, 3, 4, 5, 7], 1, [40, 65, 110, 180, 300],
        [("cloth_linen", 5), ("wool", 2)], 12,
    ),
    (
        "hat_wool", "head", "Шерстяной колпак",
        ["Шёлковый колпак", "Магический колпак", "Рунный колпак", "Небесный колпак"],
        [1, 2, 3, 4, 6], 5, [35, 55, 95, 150, 260],
        [("wool", 4), ("cloth_linen", 2)], 10,
    ),
    (
        "cloak_linen", "cloak", "Льняной плащ",
        ["Шёлковый плащ", "Магический плащ", "Рунный плащ", "Небесный плащ"],
        [1, 2, 3, 4, 6], 10, [55, 85, 140, 220, 360],
        [("cloth_linen", 6), ("wool", 3)], 12,
    ),
]

RARITY = ["common", "uncommon", "rare", "epic", "legendary"]
RECRAFT_LEVELS = [38, 75, 113, 150]

# Простые рецепты: (id предмета, слот, имя, броня, уровень, редкость, цена,
# материалы, время, xp). id предмета может уже существовать.
SIMPLE = [
    ("gloves_cloth", "gloves", "Тканевые перчатки", 1, 1, "common", 30,
     [("cloth_linen", 2), ("wool", 1)], 8, 12),
    ("cloak_traveler", "cloak", "Плащ путника", 2, 10, "common", 60,
     [("cloth_linen", 4), ("wool", 2)], 10, 16),
    ("shoulders_cloth", "shoulders", "Тканевые наплечники", 1, 10, "common", 38,
     [("cloth_linen", 3), ("wool", 2)], 10, 16),
    ("bracers_cloth", "bracers", "Тканевые наручи", 1, 10, "common", 32,
     [("cloth_linen", 2), ("wool", 1)], 10, 16),
    ("hat_silk", "head", "Шёлковая шляпа", 3, 50, "uncommon", 95,
     [("cloth_silk", 4), ("wool", 2)], 14, 24),
    ("gloves_silk", "gloves", "Шёлковые перчатки", 2, 75, "rare", 140,
     [("cloth_silk", 3), ("cloth_linen", 2)], 16, 28),
    ("boots_cloth", "feet", "Тканевые сапоги", 2, 100, "rare", 190,
     [("cloth_magic", 4), ("cloth_silk", 2)], 18, 32),
    ("cloak_silk", "cloak", "Шёлковый плащ", 3, 126, "epic", 250,
     [("cloth_magic", 5), ("cloth_silk", 3)], 20, 36),
]

ARTIFACT = {
    "id": "artifact_spindle",
    "type": "artifact",
    "name": "Веретено мастера",
    "description": "Надетый артефакт: ×1.5 к шансу качества портняжных рецептов. "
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
    """Материал тира ткани (cloth_silk) — по id с общим типом (cloth)."""
    out = []
    for t, q in inputs:
        if t.startswith("cloth_"):
            out.append({"type": "cloth", "id": t, "qty": q})
        else:
            out.append({"type": t, "qty": q})
    return out


def recipe(rid, name, rank, level, inputs, time_s, xp, output, **kw):
    data = {
        "id": rid,
        "name": name,
        "profession": "tailor",
        "rank": rank,
        "station": "tailor_table",
        "tool": {"type": "needle"},
        "requires": {},
        "required_level": level,
        "inputs": inputs_json(inputs),
        "time_s": time_s,
        "xp": {"profession": xp},
        "output": {"type": output, "qty": 1},
        "station_label": "Швейный стол (деревня)",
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

    new_items = [CELESTIAL]
    new_recipes = []

    # Цепочка ткачества.
    for rank, rid, name, mats, out, level, time_s, xp in WEAVE:
        new_recipes.append(recipe(rid, name, rank, level, mats, time_s, xp, out))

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
            f"rec_tailor_{base_id}", base_name, 1, level, mats, time_s,
            15, base_id, crit_output=f"{base_id}_q1",
        ))
        for q in range(1, 5):
            prev = base_id if q == 1 else f"{base_id}_q{q - 1}"
            cloth = TIER_CLOTH[q - 1]
            new_recipes.append(recipe(
                f"rec_tailor_{base_id}_q{q}",
                f"Перекрафт: {names[q].lower()}", q, RECRAFT_LEVELS[q - 1],
                [("armor", 1), (cloth, 6 + 2 * q), ("wool", 2 + q)],
                time_s, 15, f"{base_id}_q{q}",
                quality_target=q, destroy_on_fail=True, learned_by_default=False,
            ))
            # Предыдущий предмет — вход по id, а не по типу.
            new_recipes[-1]["inputs"][0] = {"type": "armor", "id": prev, "qty": 1}

    # Простые рецепты (часть вещей уже есть в контенте).
    for uid, slot, name, armor, level, rarity, gold, mats, time_s, xp in SIMPLE:
        if uid not in items_by_id:
            new_items.append(item(
                uid, "armor", name, rarity=rarity, slot=slot, upgrade=0,
                stats={"armor": armor}, requires={"level": level}, gold_value=gold,
            ))
        rank = 1 if level <= 25 else 2 if level <= 50 else 3 if level <= 126 else 4
        new_recipes.append(recipe(
            f"rec_tailor_{uid}", name, rank, level, mats, time_s, xp, uid,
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

    # Артефакт — у городского старосты (рядом с остальными артефактами).
    for npc in shops_doc["npcs"]:
        if npc["id"] != "npc_city_elder":
            continue
        for tab in npc["currencies"]:
            if tab["currency"] != "gold_coin":
                continue
            if ARTIFACT["id"] not in tab["items"]:
                anchor = "artifact_alembic"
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
