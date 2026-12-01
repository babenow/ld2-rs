#!/usr/bin/env python3
"""Генератор ювелирного контента M44 (только ювелир).

Идемпотентно обновляет content/items.json, content/recipes.json и
content/shops.json:
  * 3 бижутерии × 5 ступеней качества (медное кольцо, бронзовый амулет,
    серебряный перстень) — по образцу кузнечных M42b;
  * посох и жезл × 5 ступеней (типы `staff`/`wand`, одна рука — жезл):
    посох дороже и сильнее по магии, жезл — дешёвая ступень прокачки;
  * артефакт «Лупа ювелира» (×1.5 к шансу качества ювелирных рецептов,
    продаётся у городского старосты);
  * 25 рецептов: базовый крафт + 4 перекрафта на изделие.

Числа — по M42/M43e: база дешёвая (2–4 слитка), чтобы удобно качать
профессию; перекрафт q1..q4 берёт предыдущую ступень, слиток и камень
ступени; провал перекрафта уничтожает входы. Ранги/уровни как у
кузнеца: мечевая цепочка 1/38/75/113/150, доспех/щит — плоская.

Запуск: python3 scripts/gen-jeweler-content.py
"""

from __future__ import annotations

import json
import os
from typing import Any

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
CONTENT = os.path.join(ROOT, "content")
STATION = "jeweler_table"
STATION_LABEL = "Ювелирный стол"
RARITIES = ["common", "uncommon", "rare", "epic", "legendary"]

# base, slot, имена q0..q4, уровни, ранги, значения атрибута, броня,
# золото, металл базы и его кол-во, время базы, XP базы, камни, металлы
# перекрафтов по ступеням, боссовый материал q4.
PRODUCTS: list[dict[str, Any]] = [
    {
        "base": "ring_copper",
        "slot": "ring",
        "names": [
            "Медное кольцо",
            "Кольцо медной закалки",
            "Медное кольцо бури",
            "Безупречное медное кольцо",
            "Кольцо алого пламени",
        ],
        "levels": [1, 38, 75, 113, 150],
        "ranks": [1, 1, 2, 3, 4],
        "attr": "str",
        "attr_values": [1, 2, 3, 4, 5],
        "armor": [1, 1, 2, 2, 3],
        "gold": [45, 68, 113, 180, 315],
        "base_metal": "copper",
        "base_qty": 2,
        "base_time": 6,
        "base_xp": 15,
        "recraft_xp": [15, 20, 25, 30],
        "recraft_time": [8, 10, 12, 15],
        "recraft_metals": ["tin", "bronze", "silver", "platinum"],
        "recraft_qty": [2, 2, 2, 1],
        "gems": "gem_stone_str",
        "boss": "boss_core_copper",
        "kind": "armor",
    },
    {
        "base": "amulet_bronze_forged",
        "slot": "amulet",
        "names": [
            "Бронзовый амулет",
            "Амулет бронзовой закалки",
            "Амулет стража рубежа",
            "Безупречный бронзовый амулет",
            "Амулет обсидианового стража",
        ],
        "levels": [75, 75, 75, 75, 75],
        "ranks": [2, 2, 2, 2, 2],
        "attr": "vit",
        "attr_values": [2, 3, 4, 5, 6],
        "armor": [2, 2, 3, 3, 4],
        "gold": [120, 180, 270, 405, 610],
        "base_metal": "bronze",
        "base_qty": 3,
        "base_time": 9,
        "base_xp": 20,
        "recraft_xp": [20, 20, 20, 20],
        "recraft_time": [10, 12, 14, 18],
        "recraft_metals": ["bronze", "bronze", "silver", "gold"],
        "recraft_qty": [2, 2, 1, 1],
        "gems": "gem_stone_vit",
        "boss": "boss_obsidian_scale",
        "kind": "armor",
    },
    {
        "base": "ring_silver_forged",
        "slot": "ring",
        "names": [
            "Серебряный перстень",
            "Перстень лунной закалки",
            "Перстень серебряной бури",
            "Безупречный серебряный перстень",
            "Перстень глубокой слезы",
        ],
        "levels": [100, 100, 100, 100, 100],
        "ranks": [3, 3, 3, 3, 3],
        "attr": "int",
        "attr_values": [2, 3, 4, 5, 6],
        "armor": [2, 2, 3, 3, 4],
        "gold": [200, 300, 450, 675, 1010],
        "base_metal": "silver",
        "base_qty": 4,
        "base_time": 12,
        "base_xp": 25,
        "recraft_xp": [25, 25, 25, 25],
        "recraft_time": [12, 12, 15, 18],
        "recraft_metals": ["silver", "silver", "gold", "platinum"],
        "recraft_qty": [2, 2, 2, 1],
        "gems": "gem_stone_int",
        "boss": "boss_deep_tear",
        "kind": "armor",
    },
    {
        "base": "staff_copper",
        "kind": "weapon",
        "itype": "staff",
        "slot": "main_hand",
        "hands": 2,
        "cooldown_s": 1.0,
        "names": [
            "Посох медной оправы",
            "Посох оловянной искры",
            "Посох бронзового пламени",
            "Безупречный серебряный посох",
            "Посох алмазной звезды",
        ],
        "levels": [1, 38, 75, 113, 150],
        "ranks": [1, 1, 1, 1, 1],
        "attr": "int",
        "attr_values": [1, 2, 3, 4, 5],
        "magic": [3, 4, 5, 6, 8],
        "sockets": [2, 2, 3, 3, 4],
        "gold": [80, 120, 200, 320, 520],
        "base_metal": "copper",
        "base_qty": 2,
        "base_wood": 3,
        "base_time": 8,
        "base_xp": 20,
        "recraft_xp": [20, 25, 30, 35],
        "recraft_time": [10, 12, 14, 18],
        "recraft_metals": ["tin", "bronze", "silver", "platinum"],
        "recraft_qty": [2, 2, 2, 1],
        "recraft_wood": [2, 2, 1, 1],
        "gems": "gem_stone_int",
        "boss": "boss_core_copper",
    },
    {
        "base": "wand_copper",
        "kind": "weapon",
        "itype": "wand",
        "slot": "main_hand",
        "hands": 1,
        "cooldown_s": 0.8,
        "names": [
            "Медный жезл",
            "Жезл лунного света",
            "Жезл бронзовой звезды",
            "Безупречный серебряный жезл",
            "Жезл глубокой слезы",
        ],
        "levels": [1, 38, 75, 113, 150],
        "ranks": [1, 1, 1, 1, 1],
        "attr": "int",
        "attr_values": [1, 1, 2, 2, 3],
        "magic": [2, 3, 3, 4, 5],
        "sockets": [1, 1, 2, 2, 3],
        "gold": [45, 68, 113, 180, 300],
        "base_metal": "copper",
        "base_qty": 1,
        "base_wood": 2,
        "base_time": 6,
        "base_xp": 15,
        "recraft_xp": [15, 20, 25, 30],
        "recraft_time": [8, 10, 12, 15],
        "recraft_metals": ["tin", "bronze", "silver", "gold"],
        "recraft_qty": [1, 1, 1, 1],
        "recraft_wood": [2, 1, 1, 1],
        "gems": "gem_stone_magic_crit_chance",
        "boss": "boss_deep_tear",
    },
]

ARTIFACT = {
    "id": "artifact_loupe",
    "type": "artifact",
    "name": "Лупа ювелира",
    "description": (
        "Надетый артефакт: ×1.5 к шансу получить ступень качества выше "
        "при крафте ювелирных изделий. При первом надевании становится "
        "персональным."
    ),
    "personal": True,
    "rarity": "epic",
    "upgrade": 0,
    "stats": {},
    "gold_value": 900,
    "slot": "artifact",
}


def generated_items() -> list[dict]:
    items: list[dict] = []
    for product in PRODUCTS:
        base = product["base"]
        kind = product.get("kind", "armor")
        for quality in range(5):
            item_id = base if quality == 0 else f"{base}_q{quality}"
            if kind == "weapon":
                sockets = product["sockets"][quality]
                items.append(
                    {
                        "id": item_id,
                        "type": product["itype"],
                        "name": product["names"][quality],
                        "rarity": RARITIES[quality],
                        "quality": quality,
                        "slot": product["slot"],
                        "hands": product["hands"],
                        "cooldown_s": product["cooldown_s"],
                        "upgrade": 0,
                        "stats": {"magic": product["magic"][quality]},
                        "bonuses": [
                            {
                                "kind": "attr",
                                "id": product["attr"],
                                "value": product["attr_values"][quality],
                            }
                        ],
                        "sockets": sockets,
                        "rune_sockets": sockets,
                        "requires": {"level": product["levels"][quality]},
                        "gold_value": product["gold"][quality],
                    }
                )
                continue
            items.append(
                {
                    "id": item_id,
                    "type": "armor",
                    "name": product["names"][quality],
                    "rarity": RARITIES[quality],
                    "quality": quality,
                    "slot": product["slot"],
                    "upgrade": 0,
                    "stats": {"armor": product["armor"][quality]},
                    "bonuses": [
                        {
                            "kind": "attr",
                            "id": product["attr"],
                            "value": product["attr_values"][quality],
                        }
                    ],
                    "requires": {"level": product["levels"][quality]},
                    "gold_value": product["gold"][quality],
                }
            )
    items.append(dict(ARTIFACT))
    return items


def base_inputs(product: dict) -> list[dict]:
    """Входы базового крафта: дерево (посох/жезл) + слиток."""
    inputs: list[dict] = []
    if product.get("kind") == "weapon":
        inputs.append({"type": "wood_oak", "qty": product["base_wood"]})
    inputs.append(
        {
            "type": "ingot",
            "id": f"ingot_{product['base_metal']}",
            "qty": product["base_qty"],
        }
    )
    return inputs


def generated_recipes() -> list[dict]:
    recipes: list[dict] = []
    for product in PRODUCTS:
        base = product["base"]
        kind = product.get("kind", "armor")
        itype = product.get("itype", "armor")
        recipes.append(
            {
                "id": f"rec_jewel_{base}",
                "name": product["names"][0],
                "profession": "jeweler",
                "rank": product["ranks"][0],
                "required_level": product["levels"][0],
                "station": STATION,
                "tool": {"type": "chisel"},
                "requires": {},
                "inputs": base_inputs(product),
                "time_s": product["base_time"],
                "xp": {"profession": product["base_xp"]},
                "output": {"type": base, "qty": 1},
                "crit_output": f"{base}_q1",
                "station_label": STATION_LABEL,
            }
        )
        for quality in range(1, 5):
            previous = base if quality == 1 else f"{base}_q{quality - 1}"
            inputs: list[dict] = [{"type": itype, "id": previous, "qty": 1}]
            if kind == "weapon":
                inputs.append(
                    {"type": "wood_oak", "qty": product["recraft_wood"][quality - 1]}
                )
            inputs.append(
                {
                    "type": "ingot",
                    "id": f"ingot_{product['recraft_metals'][quality - 1]}",
                    "qty": product["recraft_qty"][quality - 1],
                }
            )
            inputs.append(
                {
                    "type": "gem",
                    "id": f"{product['gems']}_{min(quality, 3)}",
                    "qty": 1,
                }
            )
            if quality == 4:
                inputs.append({"type": "boss_material", "id": product["boss"], "qty": 1})
            recipes.append(
                {
                    "id": f"rec_jewel_{base}_q{quality}",
                    "name": f"Перекрафт: {product['names'][quality].lower()}",
                    "profession": "jeweler",
                    "rank": product["ranks"][quality],
                    "required_level": product["levels"][quality],
                    "station": STATION,
                    "tool": {"type": "chisel"},
                    "requires": {},
                    "inputs": inputs,
                    "time_s": product["recraft_time"][quality - 1],
                    "xp": {"profession": product["recraft_xp"][quality - 1]},
                    "output": {"type": f"{base}_q{quality}", "qty": 1},
                    "quality_target": quality,
                    "destroy_on_fail": True,
                    "station_label": STATION_LABEL,
                }
            )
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
    """Лупа продаётся у городского старосты рядом с прочими артефактами."""
    for npc in doc["npcs"]:
        if npc.get("id") != "npc_city_elder":
            continue
        for currency in npc.get("currencies", []):
            if currency.get("currency") != "gold_coin":
                continue
            items = currency.setdefault("items", [])
            if ARTIFACT["id"] not in items:
                items.append(ARTIFACT["id"])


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
