-- M97: откат деревьев талантов; очки возвращаются к правилу M96
-- (по одному за уровень, начиная с 1-го).
DROP TABLE IF EXISTS character_talents;

DO $$
DECLARE
    rec RECORD;
    lvl INTEGER;
    threshold BIGINT;
BEGIN
    FOR rec IN SELECT id, total_xp FROM characters LOOP
        lvl := 1;
        WHILE lvl < 60 LOOP
            threshold := 50 * lvl * (lvl + 1) * (lvl + 2) / 3;
            EXIT WHEN rec.total_xp < threshold;
            lvl := lvl + 1;
        END LOOP;
        UPDATE characters SET talent_points = GREATEST(0, lvl - 1) WHERE id = rec.id;
    END LOOP;
END $$;
