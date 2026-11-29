DROP INDEX IF EXISTS quest_cooldowns_until_idx;
DROP TABLE IF EXISTS quest_cooldowns;
ALTER TABLE quests DROP COLUMN IF EXISTS cooldown_s;
ALTER TABLE quests DROP COLUMN IF EXISTS shared;
