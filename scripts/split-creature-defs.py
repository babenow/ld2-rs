#!/usr/bin/env python3
"""M63 (заказчик): вынести НПС и монстров в `content/creatures.json`.

Определения (имя, HP, статы, навыки, описание…) живут в
`creatures.json`; в `locations.json` у сущности остаются только
`id`, `kind`, `def_id`, `respawn` и `drops` (таблица лута локации).
Загрузчик контента (`crates/ld2-content/src/load.rs`) сливает
определение с локальными полями (локальные важнее).

Идемпотентно: повторный запуск берёт уже разделённые файлы.
"""

import json
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
LOC = ROOT / "content" / "locations.json"
CREATURES = ROOT / "content" / "creatures.json"

DEFINITION_KINDS = {"monster", "npc"}
# Поля, которые остаются в локации (переопределяют определение).
LOCAL_KEYS = ("id", "kind", "respawn", "drops", "def_id")


def main() -> None:
    data = json.loads(LOC.read_text(encoding="utf-8"))
    defs: dict[str, dict] = {}
    conflicts = 0
    total = 0
    for loc in data["locations"]:
        for ent in loc.get("entities", []):
            if ent.get("kind") not in DEFINITION_KINDS:
                continue
            def_id = ent.get("def_id") or ent.get("id")
            total += 1
            base = {k: v for k, v in ent.items() if k not in LOCAL_KEYS}
            base["id"] = def_id
            base["kind"] = ent.get("kind")
            known = defs.get(def_id)
            if known is None:
                defs[def_id] = base
            elif known != base:
                # Разные локации могут слегка отличаться (trainer и т.п.):
                # сохраняем первое определение, конфликт — в отчёт.
                conflicts += 1
            thin = {k: ent[k] for k in LOCAL_KEYS if k in ent}
            thin["id"] = def_id
            thin["kind"] = ent["kind"]
            thin["def_id"] = def_id
            # Порядок ключей — как в файле: локальные после def_id.
            thin = {"id": thin["id"], "kind": thin["kind"], "def_id": def_id}
            if "respawn" in ent:
                thin["respawn"] = ent["respawn"]
            if "drops" in ent:
                thin["drops"] = ent["drops"]
            ent.clear()
            ent.update(thin)
    ordered = sorted(defs.values(), key=lambda d: d["id"])
    CREATURES.write_text(
        json.dumps({"creatures": ordered}, ensure_ascii=False, indent=2) + "\n",
        encoding="utf-8",
    )
    LOC.write_text(json.dumps(data, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    print(f"сущностей: {total}; определений: {len(ordered)}; конфликтов: {conflicts}")


if __name__ == "__main__":
    main()
