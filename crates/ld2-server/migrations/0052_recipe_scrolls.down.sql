INSERT INTO character_recipes (character_id, recipe_id)
SELECT character_id, recipe_id FROM recipe_scroll_migration
ON CONFLICT DO NOTHING;

DROP TABLE recipe_scroll_migration;
