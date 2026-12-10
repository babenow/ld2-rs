-- M109: воин рождается с «Парным оружием» (ранг 1) — выдаём и уже созданным.
INSERT INTO character_skills (character_id, skill_id, xp, rank)
SELECT c.id, 'dual_wield', 0, 1 FROM characters c
WHERE c.profile = 'warrior' AND c.deleted_at IS NULL
ON CONFLICT (character_id, skill_id) DO NOTHING;
