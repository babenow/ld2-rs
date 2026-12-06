#!/usr/bin/env python3
"""M101: все рецепты — свитки-рецепты, которые продаёт тренер профессии.

Идемпотентно:
- каждому рецепту из `content/recipes.json` — предмет-свиток
  (`stats.recipe_id`) в `content/items.json`;
- `learned_by_default` у рецептов убирается (учиться только свитком);
- свитки добавляются в магазин тренера профессии (`content/shops.json`):
  blacksmith → npc_rax, остальные профессии → npc_elder;
- тренировочные рецепты — отдельный общий каталог
  `content/trainer_recipes.json` (M101): по профессиям, с базовой ценой;
  списки `trainer.recipes` из НПС удаляются — НПС смотрит в каталог;
- M101: ранги рецептов нормализуются по редкости реагентов — рецепт не
  ниже самого «высокого» реагента. Запускать последним, после остальных
  генераторов рецептов (они пишут старые ранги).
"""

from __future__ import annotations

import json
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
CONTENT = ROOT / "content"

# Цена свитка по рангу рецепта (1..5), золото.
PRICE = {1: 150, 2: 400, 3: 1200, 4: 3500, 5: 9000}
RARITY = {1: "common", 2: "uncommon", 3: "rare", 4: "epic", 5: "legendary"}
RARITY_TIER = {"common": 1, "uncommon": 2, "rare": 3, "epic": 4, "legendary": 5}

# Профессия → NPC-тренер, в магазине которого лежат свитки.
TRAINER = {
    "blacksmith": "npc_rax",
}
DEFAULT_TRAINER = "npc_elder"


def scroll_id(recipe_id: str) -> str:
    return "scroll_recipe_" + (recipe_id[4:] if recipe_id.startswith("rec_") else recipe_id)


def main() -> None:
    recipes_doc = json.loads((CONTENT / "recipes.json").read_text("utf-8"))
    items_doc = json.loads((CONTENT / "items.json").read_text("utf-8"))
    shops_doc = json.loads((CONTENT / "shops.json").read_text("utf-8"))
    creatures_doc = json.loads((CONTENT / "creatures.json").read_text("utf-8"))
    professions_doc = json.loads((CONTENT / "professions.json").read_text("utf-8"))
    profession_name = {p["id"]: p["name"] for p in professions_doc["professions"]}

    items = {it["id"]: it for it in items_doc["items"]}

    # M101: рецепт не должен требовать реагент выше своего ранга — ранг
    # рецепта поднимается до самой высокой редкости точных реагентов.
    def reagent_rank(inp: dict) -> int:
        iid = inp.get("id")
        if not iid:
            return 1
        return RARITY_TIER.get((items.get(iid) or {}).get("rarity", "common"), 1)

    for recipe in recipes_doc["recipes"]:
        need = max([reagent_rank(inp) for inp in recipe.get("inputs", [])] + [1])
        recipe["rank"] = min(5, max(int(recipe.get("rank", 1)), need))

    by_recipe: dict[str, str] = {}
    for item in items.values():
        rid = (item.get("stats") or {}).get("recipe_id")
        if rid:
            by_recipe[rid] = item["id"]

    for recipe in recipes_doc["recipes"]:
        pname = profession_name.get(recipe["profession"], recipe["profession"])
        # M100: явный false — иначе модель контента (default true) считает
        # рецепт базовым.
        recipe["learned_by_default"] = False
        rid = recipe["id"]
        rank = int(recipe.get("rank", 1))
        item_id = by_recipe.get(rid) or scroll_id(rid)
        item = items.get(item_id)
        if item is not None:
            # M101: отдельная категория «Рецепты» и имя «Рецепт: …».
            item["type"] = "recipe"
            item["name"] = f"Рецепт: {recipe['name']}"
            item["description"] = f"Учит рецепту «{recipe['name']}» ({pname})."
            item.setdefault("stats", {})["recipe_id"] = rid
            item["rarity"] = RARITY.get(rank, "common")
            item["gold_value"] = PRICE.get(rank, 9000)
            continue
        item = {
            "id": item_id,
            "type": "recipe",
            "name": f"Рецепт: {recipe['name']}",
            "description": f"Учит рецепту «{recipe['name']}» ({pname}).",
            "rarity": RARITY.get(rank, "common"),
            "upgrade": 0,
            "cooldown_s": 1.0,
            "stats": {"recipe_id": rid},
            "gold_value": PRICE.get(rank, 9000),
            "qty": 1,
        }
        items[item_id] = item
        by_recipe[rid] = item_id

    items_doc["items"] = sorted(items.values(), key=lambda it: it["id"])

    # --- магазины тренеров ---
    shops = {s["id"]: s for s in shops_doc["npcs"]}
    for shop in shops.values():
        for cur in shop.get("currencies", []):
            cur["items"] = [i for i in cur.get("items", []) if not i.startswith("scroll_recipe_")]
        shop["stock"] = {
            k: v for k, v in shop.get("stock", {}).items() if not k.startswith("scroll_recipe_")
        }

    for recipe in recipes_doc["recipes"]:
        npc = TRAINER.get(recipe["profession"], DEFAULT_TRAINER)
        shop = shops.get(npc)
        if shop is None:
            shop = {"id": npc, "markup": 1.1, "restock_s": 3600, "currencies": [], "stock": {}}
            shops[npc] = shop
            shops_doc["npcs"].append(shop)
        gold = next(
            (c for c in shop["currencies"] if c.get("currency") == "gold_coin"), None
        )
        if gold is None:
            gold = {"currency": "gold_coin", "rate": 1.0, "items": []}
            shop["currencies"].append(gold)
        iid = by_recipe[recipe["id"]]
        if iid not in gold["items"]:
            gold["items"].append(iid)
        shop.setdefault("stock", {})[iid] = [1, 2]

    shops_doc["npcs"] = sorted(shops.values(), key=lambda s: s["id"])

    # --- M101: общий каталог тренировочных рецептов по профессиям ---
    by_profession: dict[str, list[dict]] = {}
    for recipe in recipes_doc["recipes"]:
        by_profession.setdefault(recipe["profession"], []).append(
            {"id": recipe["id"], "gold": PRICE[int(recipe.get("rank", 1))]}
        )
    trainer_recipes = {
        "trainers": [
            {
                "profession": prof,
                "recipes": sorted(offers, key=lambda o: o["id"]),
            }
            for prof, offers in sorted(by_profession.items())
        ]
    }
    # Списки в НПС больше не хранятся: НПС берёт рецепты из каталога.
    for creature in creatures_doc["creatures"]:
        trainer = creature.get("trainer") or (creature.get("extra") or {}).get("trainer")
        if trainer and "recipes" in trainer:
            trainer.pop("recipes")

    (CONTENT / "recipes.json").write_text(
        json.dumps(recipes_doc, ensure_ascii=False, indent=2) + "\n", "utf-8"
    )
    (CONTENT / "items.json").write_text(
        json.dumps(items_doc, ensure_ascii=False, indent=2) + "\n", "utf-8"
    )
    (CONTENT / "shops.json").write_text(
        json.dumps(shops_doc, ensure_ascii=False, indent=2) + "\n", "utf-8"
    )
    (CONTENT / "creatures.json").write_text(
        json.dumps(creatures_doc, ensure_ascii=False, indent=2) + "\n", "utf-8"
    )
    (CONTENT / "trainer_recipes.json").write_text(
        json.dumps(trainer_recipes, ensure_ascii=False, indent=2) + "\n", "utf-8"
    )
    print(
        f"свитков: {len(by_recipe)}, предметов: {len(items_doc['items'])}, "
        f"магазинов: {len(shops_doc['npcs'])}"
    )


if __name__ == "__main__":
    main()
