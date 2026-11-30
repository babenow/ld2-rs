#!/usr/bin/env python3
"""Бенчмарк: сколько ресурсов в среднем нужно на топовый меч кузнеца.

Считает по реальному контенту (`content/recipes.json`, `items.json`) и
конфигу `crates/ld2-server/server.example.toml`:
  * шанс успеха крафта (он есть у любого крафта);
  * шанс крита качества q1..q4 (ранг рецепта + «Молот Палента»);
  * провал перекрафта уничтожает вещь и все ресурсы;
  * ожидаемые попытки и ресурсы по ступеням q1..q4.

По умолчанию пишет Markdown в `docs/benchmarks/top-sword.md` (файл —
локальный артефакт, в git не коммитится). `--stdout` — только печать.

Запуск:
    python3 scripts/bench-top-sword.py
    python3 scripts/bench-top-sword.py --stdout
"""

from __future__ import annotations

import argparse
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
CONTENT = ROOT / "content"
CONFIG = ROOT / "crates" / "ld2-server" / "server.example.toml"
DEFAULT_OUT = ROOT / "docs" / "benchmarks" / "top-sword.md"
BASE_RECIPE = "rec_forge_sword_copper"


def load() -> tuple[dict, dict]:
    import json

    with (CONTENT / "recipes.json").open(encoding="utf-8") as fh:
        recipes = {r["id"]: r for r in json.load(fh)["recipes"]}
    with CONFIG.open("rb") as fh:
        cfg = tomllib.load(fh)
    return recipes, cfg


def fnum(value: float, digits: int = 1) -> str:
    """Число для отчёта: тысячи через пробел, мелкие — с дробью."""
    if value == 0:
        return "0"
    if value >= 1000:
        return f"{value:,.0f}".replace(",", " ")
    if value >= 100:
        return f"{value:.1f}"
    return f"{value:.{digits}f}"


def pct(value: float) -> str:
    return f"{value * 100:.1f}%"


class Model:
    def __init__(self, recipes: dict, cfg: dict) -> None:
        self.recipes = recipes
        craft = cfg["gameplay"]["crafting"]
        prof = cfg["gameplay"]["professions"]
        self.q_chances = list(craft["quality_chances"])
        self.q_penalty = float(craft["quality_rank_penalty"])
        self.q_mult = float(craft["quality_artifact_mult"])
        self.q_min = float(craft["quality_chance_min"])
        self.q_max = float(craft["quality_chance_max"])
        self.s_base = float(craft["success_chance_base"])
        self.s_per_level = float(craft["success_chance_per_level"])
        self.s_min = float(craft["success_chance_min"])
        self.gather_base = float(prof["mining_chance_base"])
        self.gather_per_level = float(prof["mining_chance_per_level"])
        self.gather_min = float(prof["mining_chance_min"])
        self.level = 1

    # ── формулы ────────────────────────────────────────────────────────

    def quality(self, target: int, rank: int, artifact: bool) -> float:
        base = self.q_chances[target - 1]
        chance = base - self.q_penalty * max(0, rank - 1)
        chance = min(max(chance, self.q_min), self.q_max)
        if artifact:
            chance = min(chance * self.q_mult, self.q_max)
        return chance

    def success(self, required_level: int) -> float:
        required = max(1, int(required_level))
        level = max(1, self.level)
        diff = max(0, required - level)
        chance = self.s_base - diff * self.s_per_level
        return min(max(chance, self.s_min), self.s_base)

    def gather(self, required_level: int = 1) -> float:
        required = max(1, int(required_level))
        level = max(1, self.level)
        diff = max(0, required - level)
        chance = self.gather_base - diff * self.gather_per_level
        return min(max(chance, self.gather_min), self.gather_base)

    def gather_s(self, required_level: int = 1) -> int:
        required = max(1, int(required_level))
        level = max(1, self.level)
        gap = min(max(0, required - level), 24)
        return 2 + round(gap / 24 * 4)

    @staticmethod
    def resources(recipe: dict, exclude_id: str | None = None) -> dict[str, float]:
        out: dict[str, float] = {}
        for inp in recipe.get("inputs", []):
            if exclude_id and inp.get("id") == exclude_id:
                continue
            key = inp.get("id") or inp.get("type")
            if not key:
                continue
            out[key] = out.get(key, 0.0) + float(inp.get("qty", 1))
        return out

    def recipe_for_output(self, item_type: str) -> dict | None:
        for recipe in self.recipes.values():
            if recipe.get("output", {}).get("type") == item_type:
                return recipe
        return None

    # ── ожидания по цепочке ───────────────────────────────────────────

    def chain(self, base_id: str, target: int, artifact: bool) -> dict:
        base = self.recipes[base_id]
        prev = base["output"]["type"]
        base_res = self.resources(base)
        base_rank = int(base.get("rank", 1))
        base_req = int(base.get("required_level", 1))
        p1 = self.success(base_req) * self.quality(1, base_rank, artifact)

        stages: dict[int, dict] = {}
        p: dict[int, float] = {1: p1}
        for n in range(2, target + 1):
            rec = self.recipes[f"{base_id}_q{n}"]
            res = self.resources(rec, prev)
            rank = int(rec.get("rank", 1))
            req = int(rec.get("required_level", 1))
            p[n] = self.success(req) * self.quality(n, rank, artifact)
            stages[n] = {"recipe": rec, "resources": res, "p": p[n]}
            prev = rec["output"]["type"]

        # Ожидаемое число базовых крафтов и попыток перекрафта:
        # базовый q1 берём критом базового рецепта (q1-перекрафт
        # доминируется: та же вероятность, но ещё гем сверху).
        base_attempts = 1.0
        for n in range(1, target + 1):
            base_attempts /= p[n]

        attempts = {1: base_attempts}
        for i in range(2, target + 1):
            value = 1.0
            for n in range(i, target + 1):
                value /= p[n]
            attempts[i] = value

        res_total: dict[str, float] = {}
        for key, qty in base_res.items():
            res_total[key] = res_total.get(key, 0.0) + qty * base_attempts
        for i in range(2, target + 1):
            for key, qty in stages[i]["resources"].items():
                res_total[key] = res_total.get(key, 0.0) + qty * attempts[i]

        forge_time = float(base.get("time_s", 1)) * base_attempts
        for i in range(2, target + 1):
            forge_time += float(stages[i]["recipe"].get("time_s", 1)) * attempts[i]

        return {
            "target": target,
            "p": p,
            "base_attempts": base_attempts,
            "attempts": attempts,
            "resources": res_total,
            "forge_attempts": sum(attempts.values()),
            "forge_time_s": forge_time,
            "stages": stages,
        }

    def raw_chain(self, result: dict) -> dict:
        """Развернуть промежуточные ресурсы в сырьё и действия."""
        raw = dict(result["resources"])
        ingots_by_type: dict[str, float] = {}
        ore_by_type: dict[str, float] = {}
        smelt_attempts = 0.0
        smelt_time = 0.0
        for key in [k for k in raw if k.startswith("ingot_")]:
            qty = raw.pop(key)
            if qty <= 0:
                continue
            rec = self.recipe_for_output(key)
            if rec is None:
                continue
            chance = self.success(int(rec.get("required_level", 1)))
            attempts = qty / chance
            ins = self.resources(rec)
            ore_key = next(iter(ins), "")
            ore_qty = sum(ins.values())
            ingots_by_type[key] = ingots_by_type.get(key, 0.0) + qty
            if ore_key:
                ore_by_type[ore_key] = (
                    ore_by_type.get(ore_key, 0.0) + attempts * ore_qty
                )
            smelt_attempts += attempts
            smelt_time += float(rec.get("time_s", 1)) * attempts
        ingots = sum(ingots_by_type.values())
        ore = sum(ore_by_type.values())

        # Кожаные накладки: 2 накладки из 2 кожи + 1 обрезков.
        pads = raw.pop("leather_pad", 0.0)
        pad_rec = self.recipe_for_output("leather_pad")
        leather_rec = self.recipe_for_output("leather")
        pad_s = self.success(int(pad_rec.get("required_level", 1)))
        leather_s = self.success(int(leather_rec.get("required_level", 1)))
        pad_out = float(pad_rec["output"].get("qty", 1))
        pad_attempts = pads / (pad_out * pad_s)
        pad_ins = self.resources(pad_rec)
        leather = pad_attempts * pad_ins.get("leather", 0.0)
        scraps = pad_attempts * pad_ins.get("hide_scraps", 0.0)
        leather_attempts = leather / leather_s
        leather_ins = self.resources(leather_rec)
        hides = leather_attempts * leather_ins.get("hide", 0.0)
        leather_time = (
            float(pad_rec.get("time_s", 1)) * pad_attempts
            + float(leather_rec.get("time_s", 1)) * leather_attempts
        )

        # Гранёные камни: raw_stone_damage -> gem_stone_damage_N.
        gem_raw: dict[str, float] = {}
        gem_attempts = 0.0
        gem_time = 0.0
        for key in list(raw):
            if not key.startswith("gem_stone_damage_"):
                continue
            qty = raw.pop(key)
            rec = self.recipe_for_output(key)
            if rec is None:
                continue
            chance = self.success(int(rec.get("required_level", 1)))
            attempts = qty / chance
            gem_attempts += attempts
            gem_time += float(rec.get("time_s", 1)) * attempts
            for raw_key, raw_qty in self.resources(rec).items():
                gem_raw[raw_key] = gem_raw.get(raw_key, 0.0) + raw_qty * attempts

        boss = raw.pop("boss_core_copper", 0.0)
        wood = raw.pop("wood_oak", 0.0)
        gather_s = self.gather()
        wood_attempts = wood / gather_s
        wood_time = self.gather_s(1) * wood_attempts
        ore_attempts = ore / gather_s
        ore_time = self.gather_s(1) * ore_attempts

        raw.update(gem_raw)
        return {
            "raw": raw,
            "ingots": ingots,
            "ingots_by_type": ingots_by_type,
            "ore_by_type": ore_by_type,
            "smelt_attempts": smelt_attempts,
            "ore": ore,
            "ore_attempts": ore_attempts,
            "boss": boss,
            "wood": wood,
            "wood_attempts": wood_attempts,
            "hides": hides,
            "hide_scraps": scraps,
            "leather_attempts": leather_attempts,
            "pad_attempts": pad_attempts,
            "gem_attempts": gem_attempts,
            "smelt_time_s": smelt_time,
            "leather_time_s": leather_time,
            "gem_time_s": gem_time,
            "wood_time_s": wood_time,
            "ore_time_s": ore_time,
        }

    def row(self, base_id: str, target: int, artifact: bool) -> tuple[dict, dict]:
        result = self.chain(base_id, target, artifact)
        return result, self.raw_chain(result)


def render(base_id: str, target: int, recipes: dict, model: Model) -> str:
    chains: dict[bool, tuple[dict, dict]] = {
        False: model.row(base_id, target, False),
        True: model.row(base_id, target, True),
    }
    base = recipes[base_id]
    title = base.get("name") or base_id
    lines: list[str] = []
    lines.append("# Бенчмарк: топовый меч кузнеца")
    lines.append("")
    lines.append(f"Цепочка: **{title}** (`{base_id}`) → q1 → q2 → q3 → q4.")
    lines.append("")
    lines.append("## Допущения")
    lines.append("")
    lines.append(
        "- Уровень кузнеца не ниже уровня всех рецептов цепочки "
        f"({model.level}); поэтому шанс успеха крафта — "
        f"**{pct(model.success(1))}**."
    )
    lines.append(
        "- Шанс успеха крафта: "
        "`clamp(success_chance_base − max(0, уровень рецепта − уровень "
        "профессии) × success_chance_per_level, min, base)`."
    )
    base_rank = int(base.get("rank", 1))
    ranks = [base_rank]
    for q in range(1, 5):
        rec = recipes.get(f"{base_id}_q{q}")
        if rec:
            ranks.append(int(rec.get("rank", 1)))
    lines.append(
        "- Качество: база "
        + ", ".join(f"q{i + 1} {pct(x)}" for i, x in enumerate(model.q_chances))
        + "; «Молот Палента» "
        f"×{model.q_mult:.1f}."
    )
    eff = []
    for q in range(1, 5):
        rec = base if q == 1 else recipes.get(f"{base_id}_q{q}", base)
        eff.append(
            f"q{q} {pct(model.quality(q, int(rec.get('rank', 1)), False))}"
        )
    lines.append(
        "- Ранги рецептов цепочки: "
        + " / ".join(str(r) for r in ranks)
        + "; штраф −2 п.п. за ранг выше первого. Эффективные шансы: "
        + ", ".join(eff)
        + "."
    )
    lines.append(
        "- Перекрафт дешевле базы: q1/q2 — 2/3, q3 — 4/9, q4 — 2/9 "
        "слитков (для меча 30/30/20/10)."
    )
    lines.append(
        "- Провал перекрафта уничтожает предыдущую вещь и **все** ресурсы."
    )
    lines.append(
        "- q1 берётся критом базового рецепта; отдельный q1-перекрафт не "
        "используется — он требует тот же шанс и ещё гем, то есть строго хуже."
    )
    lines.append(
        "- Каждый металл: 4 руды → 1 слиток, плавка тоже может провалиться "
        f"({pct(model.success(1))} успеха)."
    )
    lines.append(
        "- Накладки: 2 кожи + 1 обрезки → 2 накладки; кожа: 2 шкуры → 1 "
        "кожа. Камни: 2/3 сырых камня → 1 гранёный (q2/q3)."
    )
    lines.append(
        "- «Палента» учитывается только надетой и только для кузнечных рецептов."
    )
    lines.append("")
    quality_name = {
        1: "Улучшенный q1",
        2: "Отличный q2",
        3: "Превосходный q3",
        4: "Легендарный q4",
    }.get(target, f"q{target}")
    lines.append(f"## Итог: {quality_name}")
    lines.append("")
    lines.append(
        "| Ресурс / действие | Без Паленты | С Палентой |"
    )
    lines.append("|---|---:|---:|")

    no, no_raw = chains[False]
    yes, yes_raw = chains[True]

    def both(label: str, a: float, b: float) -> None:
        lines.append(f"| {label} | {fnum(a)} | {fnum(b)} |")

    both("Базовых крафтов (q0-попыток)", no["base_attempts"], yes["base_attempts"])
    both("Попыток перекрафта q2", no["attempts"].get(2, 0), yes["attempts"].get(2, 0))
    both("Попыток перекрафта q3", no["attempts"].get(3, 0), yes["attempts"].get(3, 0))
    both("Попыток перекрафта q4", no["attempts"].get(4, 0), yes["attempts"].get(4, 0))
    both("Всего кузнечных действий", no["forge_attempts"], yes["forge_attempts"])
    both("Слитков всего", no_raw["ingots"], yes_raw["ingots"])
    both("Руды всего (с учётом провалов плавки)", no_raw["ore"], yes_raw["ore"])
    both("Попыток плавки", no_raw["smelt_attempts"], yes_raw["smelt_attempts"])
    both("Дубовых брёвен", no_raw["wood"], yes_raw["wood"])
    both("Кожаных накладок", no["resources"].get("leather_pad", 0), yes["resources"].get("leather_pad", 0))
    both("Шкур (сырьё для накладок)", no_raw["hides"], yes_raw["hides"])
    both("Обрезков шкуры", no_raw["hide_scraps"], yes_raw["hide_scraps"])
    both("Гранёных пиропов q2", no["resources"].get("gem_stone_damage_2", 0), yes["resources"].get("gem_stone_damage_2", 0))
    both("Гранёных пиропов q3", no["resources"].get("gem_stone_damage_3", 0), yes["resources"].get("gem_stone_damage_3", 0))
    both("Сырых камней на огранку", no_raw["raw"].get("raw_stone_damage", 0), yes_raw["raw"].get("raw_stone_damage", 0))
    both("Сердец медного стража", no_raw["boss"], yes_raw["boss"])
    both("Время ковки, ч", no["forge_time_s"] / 3600, yes["forge_time_s"] / 3600)
    both("Время плавки, ч", no_raw["smelt_time_s"] / 3600, yes_raw["smelt_time_s"] / 3600)
    both(
        "Время кузнечной цепочки, ч",
        (no["forge_time_s"] + no_raw["smelt_time_s"]) / 3600,
        (yes["forge_time_s"] + yes_raw["smelt_time_s"]) / 3600,
    )
    lines.append("")

    lines.append("## Слитки по металлам (q4)")
    lines.append("")
    metal_order = [
        "ingot_copper",
        "ingot_tin",
        "ingot_bronze",
        "ingot_iron",
        "ingot_silver",
        "ingot_gold",
        "ingot_platinum",
        "ingot_adamantite",
        "ingot_mithril",
    ]
    metal_names = {
        "ingot_copper": "Медь",
        "ingot_tin": "Олово",
        "ingot_bronze": "Бронза",
        "ingot_iron": "Железо",
        "ingot_silver": "Серебро",
        "ingot_gold": "Золото",
        "ingot_platinum": "Платина",
        "ingot_adamantite": "Адамантит",
        "ingot_mithril": "Мифрил",
    }
    keys = [
        k for k in metal_order
        if no_raw["ingots_by_type"].get(k, 0) > 0
        or yes_raw["ingots_by_type"].get(k, 0) > 0
    ]
    lines.append("| Металл | Без Паленты | С Палентой |")
    lines.append("|---|---:|---:|")
    for key in keys:
        both(
            metal_names.get(key, key),
            no_raw["ingots_by_type"].get(key, 0),
            yes_raw["ingots_by_type"].get(key, 0),
        )
    both("Всего", no_raw["ingots"], yes_raw["ingots"])
    lines.append("")

    lines.append("## Только финальный шаг q3 → q4")
    lines.append("")
    lines.append(
        "Сколько тратится на сами попытки q4, если q3-меч уже есть "
        "(сам q3 в этой таблице не учтён)."
    )
    lines.append("")
    lines.append("| На одну попытку / всего | Без Паленты | С Палентой |")
    lines.append("|---|---:|---:|")
    q4n = no["attempts"].get(4, 0.0)
    q4y = yes["attempts"].get(4, 0.0)
    per = no["stages"].get(4, {}).get("resources", {}) if no["stages"].get(4) else {}
    q4_ingots = sum(v for k, v in per.items() if k.startswith("ingot_"))
    both("Попыток q4", q4n, q4y)
    both("Слитков (все металлы)", q4n * q4_ingots, q4y * q4_ingots)
    both("Дубовых брёвен", q4n * per.get("wood_oak", 0), q4y * per.get("wood_oak", 0))
    both("Кожаных накладок", q4n * per.get("leather_pad", 0), q4y * per.get("leather_pad", 0))
    both("Гранёных пиропов q3", q4n * per.get("gem_stone_damage_3", 0), q4y * per.get("gem_stone_damage_3", 0))
    both("Сердец медного стража", q4n * per.get("boss_core_copper", 0), q4y * per.get("boss_core_copper", 0))
    lines.append("")

    lines.append("## По ступеням качества")
    lines.append("")
    for artifact, label in [(False, "Без Паленты"), (True, "С Палентой")]:
        lines.append(f"### {label}")
        lines.append("")
        lines.append(
            "| Цель | Базовых | q2 | q3 | q4 | Всего действий | Слитков | Руды | q2-гемы | q3-гемы | Сердец |"
        )
        lines.append("|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|")
        for n in range(1, target + 1):
            result, raw = model.row(base_id, n, artifact)
            att = result["attempts"]
            lines.append(
                "| q{} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} |".format(
                    n,
                    fnum(att.get(1, 0)),
                    fnum(att.get(2, 0)),
                    fnum(att.get(3, 0)),
                    fnum(att.get(4, 0)),
                    fnum(result["forge_attempts"]),
                    fnum(raw["ingots"]),
                    fnum(raw["ore"]),
                    fnum(result["resources"].get("gem_stone_damage_2", 0)),
                    fnum(result["resources"].get("gem_stone_damage_3", 0)),
                    fnum(raw["boss"]),
                )
            )
        lines.append("")

    lines.append("## Полная сырьевая цепочка для q4")
    lines.append("")
    lines.append(
        "| Сырьё / действие | Без Паленты | С Палентой |"
    )
    lines.append("|---|---:|---:|")
    both("Руда (все металлы)", no_raw["ore"], yes_raw["ore"])
    both("Попыток добычи руды", no_raw["ore_attempts"], yes_raw["ore_attempts"])
    both("Попыток плавки", no_raw["smelt_attempts"], yes_raw["smelt_attempts"])
    both("Дубовые брёвна", no_raw["wood"], yes_raw["wood"])
    both("Попыток рубки дуба", no_raw["wood_attempts"], yes_raw["wood_attempts"])
    both("Шкуры", no_raw["hides"], yes_raw["hides"])
    both("Обрезки шкуры", no_raw["hide_scraps"], yes_raw["hide_scraps"])
    both("Попыток выделки кожи", no_raw["leather_attempts"], yes_raw["leather_attempts"])
    both("Попыток накладок", no_raw["pad_attempts"], yes_raw["pad_attempts"])
    both("Сырые камни", no_raw["raw"].get("raw_stone_damage", 0), yes_raw["raw"].get("raw_stone_damage", 0))
    both("Попыток огранки", no_raw["gem_attempts"], yes_raw["gem_attempts"])
    both("Сердца медного стража", no_raw["boss"], yes_raw["boss"])
    both("Время ковки, ч", no["forge_time_s"] / 3600, yes["forge_time_s"] / 3600)
    both("Время плавки, ч", no_raw["smelt_time_s"] / 3600, yes_raw["smelt_time_s"] / 3600)
    both("Время кузнечной цепочки, ч", (no["forge_time_s"] + no_raw["smelt_time_s"]) / 3600, (yes["forge_time_s"] + yes_raw["smelt_time_s"]) / 3600)
    both(
        "Время добычи руды/дерева и обработки, ч",
        (no_raw["ore_time_s"] + no_raw["wood_time_s"] + no_raw["leather_time_s"] + no_raw["gem_time_s"]) / 3600,
        (yes_raw["ore_time_s"] + yes_raw["wood_time_s"] + yes_raw["leather_time_s"] + yes_raw["gem_time_s"]) / 3600,
    )
    lines.append("")
    lines.append(
        "Сырые камни падают с рудных жил (олово/адамантит/мифрил); "
        "время их фарма и шкуры сюда не входят — это отдельная охота. "
        "Сердце медного стража — боссовый материал (источник в контенте "
        "пока не задан)."
    )
    lines.append("")

    lines.append("## Почему так дорого")
    lines.append("")
    lines.append(
        "Каждый перекрафт qN → qN+1 — это отдельный бросок: "
        "`шанс успеха × шанс качества`. При провале предыдущая вещь и "
        "все ресурсы исчезают. Поэтому ожидаемое число вещей предыдущей "
        "ступени — `1 / p`, а для q4 перемножаются все четыре ступени. "
        f"С учётом штрафов за ранг q4 требует около "
        f"{no['attempts'].get(4, 0):.1f} попыток без артефакта и "
        f"{yes['attempts'].get(4, 0):.1f} с ним, но вся цепочка всё "
        "равно требует сотен действий: без Паленты — долгосрочный "
        "проект, с ней — заметно ближе."
    )
    lines.append("")
    lines.append("## Формулы")
    lines.append("")
    lines.append(
        "- `p_base = success × quality(q1, rank_base)`; "
        "`p_n = success × quality(qn, rank_n)`."
    )
    lines.append(
        "- Ожидаемые базовые крафты: `1 / (p_base × p_2 × … × p_n)`."
    )
    lines.append(
        "- Ожидаемые попытки q_i: `1 / (p_i × … × p_n)`; "
        "ресурсы q_i умножаются на это число."
    )
    lines.append(
        "- Руды: `слитки × 4 / success_плавки`; "
        "попытки добычи: `руда / success_добычи`."
    )
    lines.append(
        "- Ожидание — среднее; распределение «тяжелохвостое»: медиана "
        "ниже среднего, но шанс очень долгой серии реален."
    )
    lines.append("")
    return "\n".join(lines)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--stdout", action="store_true", help="только напечатать")
    parser.add_argument("--out", type=Path, default=DEFAULT_OUT, help="файл отчёта")
    parser.add_argument("--base", default=BASE_RECIPE, help="id базового рецепта")
    parser.add_argument("--target", type=int, default=4, choices=(1, 2, 3, 4))
    parser.add_argument(
        "--level",
        type=int,
        default=0,
        help="уровень кузнеца (0 — авто по максимальному required_level)",
    )
    args = parser.parse_args()

    recipes, cfg = load()
    model = Model(recipes, cfg)
    if args.level > 0:
        model.level = args.level
    else:
        reqs = [int(recipes[args.base].get("required_level", 1))]
        for q in range(1, 5):
            rec = recipes.get(f"{args.base}_q{q}")
            if rec:
                reqs.append(int(rec.get("required_level", 1)))
        model.level = max(reqs)
    text = render(args.base, args.target, recipes, model)
    if args.stdout:
        print(text)
        return 0
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(text + "\n", encoding="utf-8")
    print(f"отчёт: {args.out}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
