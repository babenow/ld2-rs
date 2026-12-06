-- M100: все рецепты становятся свитками; старые изученные рецепты
-- (включая базовые `learned_by_default`) конвертируются в свитки при
-- старте сервера, когда синк контента уже засеял `item_defs`.
CREATE TABLE recipe_scroll_migration (
    character_id TEXT NOT NULL REFERENCES characters(id) ON DELETE CASCADE,
    recipe_id    TEXT NOT NULL,
    PRIMARY KEY (character_id, recipe_id)
);

INSERT INTO recipe_scroll_migration (character_id, recipe_id)
SELECT c.id, cr.recipe_id
FROM characters c
JOIN character_recipes cr ON cr.character_id = c.id
ON CONFLICT DO NOTHING;

INSERT INTO recipe_scroll_migration (character_id, recipe_id)
SELECT c.id, r.id
FROM characters c
CROSS JOIN recipes r
WHERE r.learned_by_default
ON CONFLICT DO NOTHING;

DELETE FROM character_recipes;
