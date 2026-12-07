#!/usr/bin/env python3
"""M102/M103: руны v2 — пассивные бонусы, прок и белые (обычные) руны.

Идемпотентно обновляет 18 рун в content/items.json. M103: все руны
белые (rarity common), у каждой один уникальный глиф; внутренний ранг
1–3 (по прежней редкости) задаёт бонус — всегда на 1 больше камня
`gem_stone_<param>_<ранг>` соответствующего ранга.
"""
import json
import pathlib

ROOT = pathlib.Path(__file__).resolve().parent.parent
CONTENT = ROOT / "content"

# M103: бонус руны по рангу 1/2/3 — камень того же ранга + 1.
BONUS = {
    "accuracy": (3, 4, 6),
    "armor": (3, 4, 6),
    "damage": (3, 4, 6),
    "crit_chance": (2, 3, 4),
    "dodge": (2, 3, 4),
    "magic_crit_chance": (2, 3, 4),
    "magic_resist": (2, 3, 4),
    "parry_chance": (2, 3, 4),
    "crit_damage": (4, 8, 11),
    "magic_crit_damage": (4, 8, 11),
}
GOLD = {1: 40, 2: 60, 3: 90}

# id: (ранг, одиночный уникальный глиф, параметры пассивных бонусов).
TIER = {
    "rune_fury": (2, "o", ["crit_chance"]),
    "rune_warding": (1, "b", ["armor"]),
    "rune_stunning": (2, "a", ["parry_chance"]),
    "rune_bloodletter": (2, "k", ["damage"]),
    "rune_wolf_rage": (1, "v", ["crit_chance"]),
    "rune_wolf_blood": (2, "y", ["crit_damage"]),
    "rune_wolf_wail": (3, "r", ["damage"]),
    "rune_binding": (2, "i", ["accuracy"]),
    "rune_marksman": (1, "u", ["accuracy", "crit_chance"]),
    "rune_hawk_eye": (1, "e", ["accuracy"]),
    "rune_hawk_wind": (2, "w", ["dodge"]),
    "rune_hawk_sting": (3, "f", ["crit_damage"]),
    "rune_fire": (1, "l", ["magic_crit_chance"]),
    "rune_frost": (1, "n", ["magic_resist"]),
    "rune_storm": (1, "t", ["magic_crit_damage"]),
    "rune_flame_spark": (1, "m", ["magic_crit_chance"]),
    "rune_flame_gust": (2, "s", ["magic_crit_chance"]),
    "rune_flame_ash": (3, "h", ["magic_crit_damage"]),
}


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
        "id": "rune_fury", "name": "Руна Один", "class": "warrior",
        "spell": "fury", "damage": 10,
        "chance": 0.08, "cost": 3,
        "buff": buff("Ярость Одина", 12, 2, [bonus("crit_chance", 8)]),
    },
    {
        "id": "rune_warding", "name": "Руна Баль", "class": "warrior",
        "spell": "fortitude", "damage": 6,
        "chance": 0.02, "cost": 5,
        "buff": buff("Щит Бальдра", 30, 1, [bonus("hp", 10, True), bonus("armor", 10, True)]),
    },
    {
        "id": "rune_stunning", "name": "Руна Тал", "class": "warrior",
        "spell": "concussion", "damage": 6,
        "chance": 0.06, "cost": 4,
        "effect": {"kind": "stun", "duration_s": 3, "title": "Оглушение"},
    },
    {
        "id": "rune_bloodletter", "name": "Руна Каш", "class": "warrior",
        "spell": "hemorrhage", "damage": 7,
        "chance": 0.08, "cost": 3,
        "effect": {"kind": "bleed", "value": 3, "duration_s": 6, "title": "Кровотечение"},
    },
    {
        "id": "rune_wolf_rage", "name": "Руна Ван", "class": "warrior",
        "spell": "wolves_rage", "damage": 8,
        "chance": 0.07, "cost": 4,
        "buff": buff("Ярость волка", 12, 2, [bonus("crit_chance", 8)]),
    },
    {
        "id": "rune_wolf_blood", "name": "Руна Ёрд", "class": "warrior",
        "spell": "wolves_rage", "damage": 9,
        "chance": 0.05, "cost": 5,
        "buff": buff("Кровь волка", 12, 1, [bonus("crit_chance", 8)]),
        "effect": {"kind": "bleed", "value": 4, "duration_s": 8, "title": "Кровотечение"},
    },
    {
        "id": "rune_wolf_wail", "name": "Руна Фрей", "class": "warrior",
        "spell": "wolves_rage", "damage": 10,
        "chance": 0.04, "cost": 5,
        "buff": buff("Вой Фрейи", 15, 1, [bonus("damage", 12, True), bonus("armor", 10, True)]),
        "effect": {"kind": "bleed", "value": 5, "duration_s": 8, "title": "Кровотечение"},
    },
    # Лучник
    {
        "id": "rune_binding", "name": "Руна Игг", "class": "archer",
        "spell": "entangle", "damage": 6,
        "chance": 0.08, "cost": 3,
        "effect": {"kind": "root", "duration_s": 4, "title": "Опутывание"},
    },
    {
        "id": "rune_marksman", "name": "Руна Улль", "class": "archer",
        "spell": "precision", "damage": 8,
        "chance": 0.06, "cost": 3,
        "buff": buff("Меткость Улля", 12, 1, [bonus("accuracy", 6)]),
    },
    {
        "id": "rune_hawk_eye", "name": "Руна Хейм", "class": "archer",
        "spell": "hawks_eye", "damage": 8,
        "chance": 0.08, "cost": 3,
        "buff": buff("Око Хеймдалля", 15, 1, [bonus("accuracy", 8)]),
    },
    {
        "id": "rune_hawk_wind", "name": "Руна Сив", "class": "archer",
        "spell": "hawks_eye", "damage": 9,
        "chance": 0.07, "cost": 4,
        "buff": buff("Ветер Сив", 12, 1, [bonus("damage", 10, True)]),
    },
    {
        "id": "rune_hawk_sting", "name": "Руна Фен", "class": "archer",
        "spell": "hawks_eye", "damage": 10,
        "chance": 0.05, "cost": 5,
        "buff": buff("Жало Фенрира", 15, 1, [bonus("damage", 12, True)]),
        "effect": {
            "kind": "poison", "value": 10, "period_s": 3,
            "duration_s": 30, "title": "Отравление",
        },
    },
    # Маг
    {
        "id": "rune_fire", "name": "Руна Лок", "class": "mage",
        "spell": "fire_dart", "damage": 12, "school": "fire",
        "chance": 0.10, "cost": 3,
        "effect": {"kind": "burn", "value": 12, "period_s": 1, "duration_s": 8, "title": "Горение"},
    },
    {
        "id": "rune_frost", "name": "Руна Нид", "class": "mage",
        "spell": "frost_bolt", "damage": 10, "school": "frost",
        "chance": 0.08, "cost": 3,
        "effect": {"kind": "stun", "duration_s": 2, "title": "Окоченение"},
    },
    {
        "id": "rune_storm", "name": "Руна Тор", "class": "mage",
        "spell": "storm_bolt", "damage": 14, "school": "storm",
        "chance": 0.06, "cost": 5,
        "effect": {"kind": "burn", "value": 14, "period_s": 1, "duration_s": 6, "title": "Разряд"},
    },
    {
        "id": "rune_flame_spark", "name": "Руна Мани", "class": "mage",
        "spell": "flame_word", "damage": 10, "school": "fire",
        "chance": 0.08, "cost": 3,
        "buff": buff("Искра Мани", 12, 2, [bonus("magic_crit_chance", 8)]),
    },
    {
        "id": "rune_flame_gust", "name": "Руна Соль", "class": "mage",
        "spell": "flame_word", "damage": 11, "school": "fire",
        "chance": 0.06, "cost": 4,
        "buff": buff("Порыв Соль", 12, 1, [bonus("magic_crit_chance", 8), bonus("magic_crit_damage", 10)]),
    },
    {
        "id": "rune_flame_ash", "name": "Руна Хель", "class": "mage",
        "spell": "flame_word", "damage": 12, "school": "fire",
        "chance": 0.05, "cost": 5,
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
        rank, glyph, params = TIER[row["id"]]
        stats = {
            "spell": row["spell"],
            "damage": row["damage"],
            "chance": row["chance"],
            "cost": row["cost"],
            "rank": rank,
            "glyph": glyph,
            "bonuses": [bonus(p, BONUS[p][rank - 1]) for p in params],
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
            "rarity": "common",
            "upgrade": 0,
            "cooldown_s": 1.0,
            "stats": stats,
            "gold_value": GOLD[rank],
        }
        if old := by_id.get(row["id"]):
            if "description" in old:
                item["description"] = old["description"]
            items[items.index(old)] = item
        else:
            items.append(item)
    path.write_text(
        json.dumps(data, indent=2, ensure_ascii=False) + "\n", encoding="utf-8"
    )
    print(f"рун: {len(RUNES)}, предметов: {len(items)}")


if __name__ == "__main__":
    main()
