-- M43e: изучение рецептов (тренер/свитки). Базовые рецепты известны
-- сразу (learned_by_default = TRUE), редкие — покупаются/изучаются.
ALTER TABLE recipes ADD COLUMN learned_by_default BOOLEAN NOT NULL DEFAULT TRUE;

CREATE TABLE character_recipes (
    character_id TEXT NOT NULL REFERENCES characters (id) ON DELETE CASCADE,
    recipe_id    TEXT NOT NULL REFERENCES recipes (id) ON DELETE CASCADE,
    learned_at   TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (character_id, recipe_id)
);
