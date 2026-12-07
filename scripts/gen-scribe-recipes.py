#!/usr/bin/env python3
"""M104: рецепты начертателя — руны, великие руны, слова и разбор.

Идемпотентно пересобирает M104-рецепты в content/recipes.json и
каталог обучения у тренера (content/trainer_recipes.json).
Опыт: руны 250/500/900/1500 (ранги 1–4), слово 2000; разбор — 25%.
"""
import json
import pathlib

ROOT = pathlib.Path(__file__).resolve().parent.parent
CONTENT = ROOT / "content"
RUNES_XP = {1: 250, 2: 500, 3: 900, 4: 1500}
RUNE_GOLD = {1: 150, 2: 400, 3: 1200, 4: 3500}
WORD_GOLD = 9000
DISASSEMBLE_XP = {1: 62, 2: 125, 3: 225, 4: 375}
GENERATED = ("rec_rune_", "rec_great_rune_", "rec_word_", "rec_disassemble_")


def mats(rank):
    suffix = "" if rank == 1 else f"_q{rank}"
    return [
        {"type": "parchment", "id": f"parchment{suffix}", "qty": 1},
        {"type": "ink", "id": f"ink{suffix}", "qty": 1},
        {"type": "material", "id": f"essence_q{rank}", "qty": 1},
    ]


def recipe(rid, name, rank, inputs, xp, out_id, time_s, default=False, gold=1):
    return {
        "id": rid, "name": name, "profession": "scribe", "rank": rank,
        "station": "scribe_table", "tool": {"type": "quill"}, "requires": {},
        "required_level": 1 if default else {1: 1, 2: 50, 3: 100, 4: 150, 5: 200}[rank],
        "inputs": inputs, "time_s": time_s, "xp": {"profession": xp},
        "output": {"type": out_id, "qty": 1},
        "station_label": "Стол начертателя (деревня)",
        "learned_by_default": default,
    }


def main():
    items = json.loads((CONTENT / "items.json").read_text(encoding="utf-8"))["items"]
    by_id = {item["id"]: item for item in items}
    data = json.loads((CONTENT / "recipes.json").read_text(encoding="utf-8"))
    recipes = [r for r in data["recipes"] if not r["id"].startswith(GENERATED)]
    trainer = json.loads((CONTENT / "trainer_recipes.json").read_text(encoding="utf-8"))
    group = next(g for g in trainer["trainers"] if g["profession"] == "scribe")
    offers = {o["id"]: o for o in group["recipes"] if not o["id"].startswith(GENERATED)}

    new_recipes = []

    def add(rid, name, rank, inputs, xp, out_id, time_s=6, default=False, gold=1):
        new_recipes.append(recipe(rid, name, rank, inputs, xp, out_id, time_s, default, gold))
        if not default:
            offers[rid] = {"id": rid, "gold": gold}

    runes = [i for i in items if i["type"] == "rune"]
    for it in runes:
        rank = it["stats"]["rank"]
        if rank <= 3:
            suffix = it["id"][len("rune_"):]
            add(f"rec_rune_{suffix}", it["name"], rank, mats(rank),
                RUNES_XP[rank], it["id"], 5 + rank, gold=RUNE_GOLD[rank])
        if it["id"].startswith("rune_great_"):
            suffix = it["id"][len("rune_great_"):]
            base = "rune_" + suffix
            add(f"rec_great_rune_{suffix}", it["name"], 4,
                [{"type": "rune", "id": base, "qty": 1}] + mats(4),
                RUNES_XP[4], it["id"], 10, gold=RUNE_GOLD[4])

    for it in items:
        if it["type"] == "rune_word":
            suffix = it["id"][len("word_"):]
            inputs = [{"type": "rune", "id": r, "qty": 1}
                      for r in it["stats"].get("runes", [])] if it["stats"].get("runes") else []
            add(f"rec_word_{suffix}", it["name"], 5, inputs + mats(5),
                2000, it["id"], 12, gold=WORD_GOLD)

    for it in runes:
        rank = it["stats"]["rank"]
        add(f"rec_disassemble_{it['id']}", f"Разобрать: {it['name']}", rank,
            [{"type": "rune", "id": it["id"], "qty": 1}],
            DISASSEMBLE_XP[rank], "rune_dust", 3, default=True)

    data["recipes"] = recipes + new_recipes
    group["recipes"] = sorted(offers.values(), key=lambda o: o["id"])
    (CONTENT / "recipes.json").write_text(
        json.dumps(data, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    (CONTENT / "trainer_recipes.json").write_text(
        json.dumps(trainer, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    print(f"рецептов: {len(data['recipes'])}, M104: {len(new_recipes)}, "
          f"scribe у тренера: {len(group['recipes'])}")


if __name__ == "__main__":
    main()
