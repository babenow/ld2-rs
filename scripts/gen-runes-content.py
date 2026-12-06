#!/usr/bin/env python3
"""M102: руны v2 — пассивные бонусы и прок-эффекты.

Идемпотентно обновляет 18 рун в content/items.json: короткие имена,
`bonuses`, `chance`/`cost`, `buff.effects` и `effect` (включая яд).
"""
import json
import pathlib

ROOT = pathlib.Path(__file__).resolve().parent.parent
CONTENT = ROOT / "content"

GOLD = {"uncommon": 55, "rare": 150, "epic": 400}


def bonus(param, value, pct=False):
    row = {"param": param, "value": value}
    if pct:
        row["pct"] = True
    return row


def buff(title, duration, stacks, effects):
    return {
        "title": title,
        "duration_s": duration,
        "max_stacks": stacks,
        "effects": effects,
    }


RUNES = [
    # Воин
    {
        "id": "rune_fury", "name": "Руна Один", "rarity": "rare", "class": "warrior",
        "glyph": "r", "spell": "fury", "damage": 10,
        "chance": 0.08, "cost": 3,
        "bonuses": [bonus("crit_chance", 2)],
        "buff": buff("Ярость Одина", 12, 2, [bonus("crit_chance", 8)]),
    },
    {
        "id": "rune_warding", "name": "Руна Баль", "rarity": "uncommon", "class": "warrior",
        "glyph": "g", "spell": "fortitude", "damage": 6,
        "chance": 0.02, "cost": 5,
        "bonuses": [bonus("armor", 10)],
        "buff": buff("Щит Бальдра", 30, 1, [bonus("hp", 10, True), bonus("armor", 10, True)]),
    },
    {
        "id": "rune_stunning", "name": "Руна Тал", "rarity": "rare", "class": "warrior",
        "glyph": "s", "spell": "concussion", "damage": 6,
        "chance": 0.06, "cost": 4,
        "bonuses": [bonus("parry_chance", 1)],
        "effect": {"kind": "stun", "duration_s": 3, "title": "Оглушение"},
    },
    {
        "id": "rune_bloodletter", "name": "Руна Каш", "rarity": "rare", "class": "warrior",
        "glyph": "b", "spell": "hemorrhage", "damage": 7,
        "chance": 0.08, "cost": 3,
        "bonuses": [bonus("damage", 2)],
        "effect": {"kind": "bleed", "value": 3, "duration_s": 6, "title": "Кровотечение"},
    },
    {
        "id": "rune_wolf_rage", "name": "Руна Ван", "rarity": "uncommon", "class": "warrior",
        "glyph": "R", "spell": "wolves_rage", "damage": 8,
        "chance": 0.07, "cost": 4,
        "bonuses": [bonus("crit_chance", 1)],
        "buff": buff("Ярость волка", 12, 2, [bonus("crit_chance", 8)]),
    },
    {
        "id": "rune_wolf_blood", "name": "Руна Ёрд", "rarity": "rare", "class": "warrior",
        "glyph": "RB", "spell": "wolves_rage", "damage": 9,
        "chance": 0.05, "cost": 5,
        "bonuses": [bonus("crit_damage", 5)],
        "buff": buff("Кровь волка", 12, 1, [bonus("crit_chance", 8)]),
        "effect": {"kind": "bleed", "value": 4, "duration_s": 8, "title": "Кровотечение"},
    },
    {
        "id": "rune_wolf_wail", "name": "Руна Фрей", "rarity": "epic", "class": "warrior",
        "glyph": "RBW", "spell": "wolves_rage", "damage": 10,
        "chance": 0.04, "cost": 5,
        "bonuses": [bonus("damage", 3)],
        "buff": buff("Вой Фрейи", 15, 1, [bonus("damage", 12, True), bonus("armor", 10, True)]),
        "effect": {"kind": "bleed", "value": 5, "duration_s": 8, "title": "Кровотечение"},
    },
    # Лучник
    {
        "id": "rune_binding", "name": "Руна Игг", "rarity": "rare", "class": "archer",
        "glyph": "v", "spell": "entangle", "damage": 6,
        "chance": 0.08, "cost": 3,
        "bonuses": [bonus("accuracy", 2)],
        "effect": {"kind": "root", "duration_s": 4, "title": "Опутывание"},
    },
    {
        "id": "rune_marksman", "name": "Руна Улль", "rarity": "uncommon", "class": "archer",
        "glyph": "p", "spell": "precision", "damage": 8,
        "chance": 0.06, "cost": 3,
        "bonuses": [bonus("accuracy", 3), bonus("crit_chance", 1)],
        "buff": buff("Меткость Улля", 12, 1, [bonus("accuracy", 6)]),
    },
    {
        "id": "rune_hawk_eye", "name": "Руна Хейм", "rarity": "uncommon", "class": "archer",
        "glyph": "E", "spell": "hawks_eye", "damage": 8,
        "chance": 0.08, "cost": 3,
        "bonuses": [bonus("accuracy", 2)],
        "buff": buff("Око Хеймдалля", 15, 1, [bonus("accuracy", 8)]),
    },
    {
        "id": "rune_hawk_wind", "name": "Руна Сив", "rarity": "rare", "class": "archer",
        "glyph": "EW", "spell": "hawks_eye", "damage": 9,
        "chance": 0.07, "cost": 4,
        "bonuses": [bonus("dodge", 2)],
        "buff": buff("Ветер Сив", 12, 1, [bonus("damage", 10, True)]),
    },
    {
        "id": "rune_hawk_sting", "name": "Руна Фен", "rarity": "epic", "class": "archer",
        "glyph": "EWS", "spell": "hawks_eye", "damage": 10,
        "chance": 0.05, "cost": 5,
        "bonuses": [bonus("crit_damage", 5)],
        "buff": buff("Жало Фенрира", 15, 1, [bonus("damage", 12, True)]),
        "effect": {
            "kind": "poison", "value": 10, "period_s": 3,
            "duration_s": 30, "title": "Отравление",
        },
    },
    # Маг
    {
        "id": "rune_fire", "name": "Руна Лок", "rarity": "uncommon", "class": "mage",
        "glyph": "f", "spell": "fire_dart", "damage": 12, "school": "fire",
        "chance": 0.10, "cost": 3,
        "bonuses": [bonus("magic_crit_chance", 2)],
        "effect": {"kind": "burn", "value": 12, "period_s": 1, "duration_s": 8, "title": "Горение"},
    },
    {
        "id": "rune_frost", "name": "Руна Нид", "rarity": "uncommon", "class": "mage",
        "glyph": "n", "spell": "frost_bolt", "damage": 10, "school": "frost",
        "chance": 0.08, "cost": 3,
        "bonuses": [bonus("magic_resist", 2)],
        "effect": {"kind": "stun", "duration_s": 2, "title": "Окоченение"},
    },
    {
        "id": "rune_storm", "name": "Руна Тор", "rarity": "uncommon", "class": "mage",
        "glyph": "m", "spell": "storm_bolt", "damage": 14, "school": "storm",
        "chance": 0.06, "cost": 5,
        "bonuses": [bonus("magic_crit_damage", 5)],
        "effect": {"kind": "burn", "value": 14, "period_s": 1, "duration_s": 6, "title": "Разряд"},
    },
    {
        "id": "rune_flame_spark", "name": "Руна Мани", "rarity": "uncommon", "class": "mage",
        "glyph": "S", "spell": "flame_word", "damage": 10, "school": "fire",
        "chance": 0.08, "cost": 3,
        "bonuses": [bonus("magic_crit_chance", 2)],
        "buff": buff("Искра Мани", 12, 2, [bonus("magic_crit_chance", 8)]),
    },
    {
        "id": "rune_flame_gust", "name": "Руна Соль", "rarity": "rare", "class": "mage",
        "glyph": "SG", "spell": "flame_word", "damage": 11, "school": "fire",
        "chance": 0.06, "cost": 4,
        "bonuses": [bonus("magic_crit_chance", 3)],
        "buff": buff("Порыв Соль", 12, 1, [bonus("magic_crit_chance", 8), bonus("magic_crit_damage", 10)]),
    },
    {
        "id": "rune_flame_ash", "name": "Руна Хель", "rarity": "epic", "class": "mage",
        "glyph": "SGA", "spell": "flame_word", "damage": 12, "school": "fire",
        "chance": 0.05, "cost": 5,
        "bonuses": [bonus("magic_crit_damage", 8)],
        "buff": buff("Пепел Хель", 12, 1, [bonus("magic_crit_damage", 10)]),
        "effect": {"kind": "burn", "value": 10, "period_s": 2, "duration_s": 10, "title": "Пепел"},
    },
]


def main():
    path = CONTENT / "items.json"
    data = json.loads(path.read_text(encoding="utf-8"))
    items = data["items"]
    by_id = {item["id"]: item for item in items}
    for row in RUNES:
        old = by_id.get(row["id"])
        stats = {
            "spell": row["spell"],
            "damage": row["damage"],
            "chance": row["chance"],
            "cost": row["cost"],
            "glyph": row["glyph"],
            "bonuses": row["bonuses"],
        }
        if row.get("school"):
            stats["school"] = row["school"]
        if row.get("class"):
            stats["class"] = row["class"]
        if row.get("buff"):
            stats["buff"] = row["buff"]
        if row.get("effect"):
            stats["effect"] = row["effect"]
        item = {
            "id": row["id"],
            "type": "rune",
            "name": row["name"],
            "rarity": row["rarity"],
            "upgrade": 0,
            "cooldown_s": 1.0,
            "stats": stats,
            "gold_value": GOLD[row["rarity"]],
        }
        if old and "description" in old:
            item["description"] = old["description"]
        if old:
            items[items.index(old)] = item
        else:
            items.append(item)
    (CONTENT / "items.json").write_text(
        json.dumps(data, indent=2, ensure_ascii=False) + "\n", encoding="utf-8"
    )
    print(f"рун: {len(RUNES)}, предметов: {len(items)}")


if __name__ == "__main__":
    main()
