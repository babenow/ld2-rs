#!/usr/bin/env python3
"""M102/M103/M104: руны, великие руны и рунные слова.

Идемпотентно обновляет content/items.json: 18 белых рун (M103), 6
великих рун 4 ранга (M104) и 6 рунных слов начертателя (5 ранг).
Глиф руны — одна латинская буква; слово состоит из 2–3 рун и занимает
столько же сокетов.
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
# M104: великие руны (ранг 4) — сильнее обычных, своего камня-аналога нет.
BONUS4 = {
    "accuracy": 9, "armor": 9, "damage": 9,
    "crit_chance": 6, "dodge": 6, "magic_crit_chance": 6,
    "magic_resist": 6, "parry_chance": 6,
    "crit_damage": 15, "magic_crit_damage": 15,
}
GREAT_GOLD = 3500
WORD_GOLD = 3000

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


# M104: великие руны 4 ранга (начертатель). Базовая руна — компонент
# рецепта, поэтому великие руны наследуют заклинание/класс/школу базы.
GREAT = [
    {
        "id": "rune_great_fire", "name": "Великая руна Лок", "glyph": "c",
        "base": "rune_fire", "damage": 18, "chance": 0.12, "cost": 4,
        "bonuses": [("magic_crit_chance", BONUS4["magic_crit_chance"])],
        "effect": {"kind": "burn", "value": 18, "period_s": 1, "duration_s": 10, "title": "Пламя Локи"},
    },
    {
        "id": "rune_great_frost", "name": "Великая руна Нид", "glyph": "d",
        "base": "rune_frost", "damage": 16, "chance": 0.10, "cost": 4,
        "bonuses": [("magic_resist", BONUS4["magic_resist"])],
        "effect": {"kind": "stun", "duration_s": 3, "title": "Окоченение"},
    },
    {
        "id": "rune_great_fury", "name": "Великая руна Один", "glyph": "g",
        "base": "rune_fury", "damage": 15, "chance": 0.10, "cost": 4,
        "bonuses": [("crit_chance", BONUS4["crit_chance"])],
        "buff": buff("Ярость Одина", 15, 2, [bonus("crit_chance", 12)]),
    },
    {
        "id": "rune_great_warding", "name": "Великая руна Баль", "glyph": "j",
        "base": "rune_warding", "damage": 10, "chance": 0.04, "cost": 6,
        "bonuses": [("armor", BONUS4["armor"])],
        "buff": buff("Щит Бальдра", 30, 1, [bonus("hp", 15, True), bonus("armor", 15, True)]),
    },
    {
        "id": "rune_great_hawk_sting", "name": "Великая руна Фен", "glyph": "p",
        "base": "rune_hawk_sting", "damage": 16, "chance": 0.07, "cost": 6,
        "bonuses": [("crit_damage", BONUS4["crit_damage"])],
        "buff": buff("Жало Фенрира", 15, 1, [bonus("damage", 15, True)]),
        "effect": {"kind": "poison", "value": 16, "period_s": 2, "duration_s": 30, "title": "Отравление"},
    },
    {
        "id": "rune_great_storm", "name": "Великая руна Тор", "glyph": "q",
        "base": "rune_storm", "damage": 20, "chance": 0.08, "cost": 6,
        "bonuses": [("magic_crit_damage", BONUS4["magic_crit_damage"])],
        "effect": {"kind": "burn", "value": 20, "period_s": 1, "duration_s": 8, "title": "Разряд"},
    },
]

# M104: рунные слова (5 ранг) — 2–3 руны в одном предмете; занимают
# столько сокетов, сколько рун. Бонусы складываются из компонентов.
WORDS = [
    {
        "id": "word_ember", "name": "Слово Угля", "glyph": "ls", "sockets": 2,
        "runes": ["rune_fire", "rune_flame_gust"], "spell": "flame_word",
        "damage": 16, "chance": 0.10, "cost": 5, "school": "fire", "class": "mage",
        "effect": {"kind": "burn", "value": 18, "period_s": 2, "duration_s": 10, "title": "Пламя слова"},
    },
    {
        "id": "word_frost", "name": "Слово Стужи", "glyph": "nt", "sockets": 3,
        "runes": ["rune_frost", "rune_storm", "rune_flame_spark"],
        "spell": "frost_bolt", "damage": 18, "chance": 0.09, "cost": 6,
        "school": "frost", "class": "mage",
        "effect": {"kind": "stun", "duration_s": 3, "title": "Стынь"},
    },
    {
        "id": "word_hunt", "name": "Слово Охоты", "glyph": "ew", "sockets": 2,
        "runes": ["rune_hawk_eye", "rune_hawk_wind"], "spell": "hawks_eye",
        "damage": 14, "chance": 0.10, "cost": 4, "class": "archer",
        "effect": {"kind": "poison", "value": 14, "period_s": 2, "duration_s": 24, "title": "Яд охоты"},
    },
    {
        "id": "word_blood", "name": "Слово Крови", "glyph": "ky", "sockets": 2,
        "runes": ["rune_bloodletter", "rune_wolf_blood"], "spell": "hemorrhage",
        "damage": 15, "chance": 0.09, "cost": 4, "class": "warrior",
        "effect": {"kind": "bleed", "value": 6, "duration_s": 8, "title": "Кровотечение"},
    },
    {
        "id": "word_fury", "name": "Слово Ярости", "glyph": "ouv", "sockets": 3,
        "runes": ["rune_fury", "rune_wolf_rage", "rune_marksman"],
        "spell": "fury", "damage": 16, "chance": 0.08, "cost": 5, "class": "warrior",
        "buff": buff("Слово Ярости", 15, 2, [bonus("crit_chance", 12)]),
    },
    {
        "id": "word_ward", "name": "Слово Защиты", "glyph": "ba", "sockets": 2,
        "runes": ["rune_warding", "rune_stunning"], "spell": "fortitude",
        "damage": 12, "chance": 0.06, "cost": 6, "class": "warrior",
        "buff": buff("Слово Защиты", 30, 1, [bonus("hp", 15, True), bonus("armor", 15, True)]),
    },
]

DUST = {
    "id": "rune_dust", "type": "material", "name": "Рунная пыль",
    "rarity": "uncommon", "upgrade": 0, "stats": {}, "gold_value": 5,
    "description": "Рунная пыль: крошка разобранных рун, идёт в рунные слова.",
}


def write_item(items, by_id, item):
    if old := by_id.get(item["id"]):
        if "description" in old:
            item["description"] = old["description"]
        items[items.index(old)] = item
        by_id[item["id"]] = item
    else:
        items.append(item)
        by_id[item["id"]] = item


def main():
    path = CONTENT / "items.json"
    data = json.loads(path.read_text(encoding="utf-8"))
    items = data["items"]
    by_id = {item["id"]: item for item in items}

    # 18 обычных белых рун.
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
        if row.get("runes"):
            stats["runes"] = row["runes"]
        write_item(items, by_id, {
            "id": row["id"], "type": "rune", "name": row["name"],
            "rarity": "common", "upgrade": 0, "cooldown_s": 1.0,
            "stats": stats, "gold_value": GOLD[rank],
        })

    # Великие руны 4 ранга.
    for row in GREAT:
        base = by_id[row["base"]]["stats"]
        stats = {
            "spell": base.get("spell", ""),
            "damage": row["damage"], "chance": row["chance"], "cost": row["cost"],
            "rank": 4, "glyph": row["glyph"],
            "bonuses": [bonus(p, v) for p, v in row["bonuses"]],
        }
        for key in ("school", "class"):
            if base.get(key):
                stats[key] = base[key]
        if row.get("buff"):
            stats["buff"] = row["buff"]
        if row.get("effect"):
            stats["effect"] = row["effect"]
        if row.get("runes"):
            stats["runes"] = row["runes"]
        write_item(items, by_id, {
            "id": row["id"], "type": "rune", "name": row["name"],
            "rarity": "common", "upgrade": 0, "cooldown_s": 1.0,
            "stats": stats, "gold_value": GREAT_GOLD,
        })

    # Рунные слова: бонусы — сумма компонентов, ранг 5.
    for row in WORDS:
        merged = {}
        for rid in row["runes"]:
            for b in by_id[rid]["stats"].get("bonuses", []):
                key = (b["param"], bool(b.get("pct")))
                merged[key] = merged.get(key, 0) + b["value"]
        merged = [bonus(p, v, pct) for (p, pct), v in merged.items()]
        stats = {
            "spell": row["spell"], "damage": row["damage"],
            "chance": row["chance"], "cost": row["cost"],
            "rank": 5, "glyph": row["glyph"], "sockets": row["sockets"],
            "bonuses": merged,
        }
        for key in ("school", "class"):
            if row.get(key):
                stats[key] = row[key]
        if row.get("buff"):
            stats["buff"] = row["buff"]
        if row.get("effect"):
            stats["effect"] = row["effect"]
        if row.get("runes"):
            stats["runes"] = row["runes"]
        write_item(items, by_id, {
            "id": row["id"], "type": "rune_word", "name": row["name"],
            "rarity": "epic", "upgrade": 0, "cooldown_s": 1.0,
            "stats": stats, "gold_value": WORD_GOLD,
        })

    write_item(items, by_id, DUST)

    path.write_text(
        json.dumps(data, indent=2, ensure_ascii=False) + "\n", encoding="utf-8"
    )
    print(
        f"рун: {len(RUNES)}, великих: {len(GREAT)}, слов: {len(WORDS)}, "
        f"предметов: {len(items)}"
    )

if __name__ == "__main__":
    main()
