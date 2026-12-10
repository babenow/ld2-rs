-- Откат: снять только автоматически выданный ранг 1 без опыта.
DELETE FROM character_skills cs
USING characters c
WHERE cs.character_id = c.id AND c.profile = 'warrior'
  AND cs.skill_id = 'dual_wield' AND cs.rank = 1 AND cs.xp = 0;
