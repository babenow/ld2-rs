-- M96: «пул опыта» заменён на очки опыта (тратятся у тренеров навыков)
-- и очки талантов (система талантов — позже). Оба начисляются по +1 за
-- каждый новый уровень персонажа.
--
-- Старый пул квестов в очки не конвертируется 1:1 (квесты больше не дают
-- пул — они дают опыт персонажа): очки пересчитываются по числу уровней.
-- Формула уровня — дефолт конфига `[gameplay.level]`: XP(L) = 50·L² + 50·L,
-- max_level = 60.
ALTER TABLE characters ADD COLUMN xp_points BIGINT NOT NULL DEFAULT 0;
ALTER TABLE characters ADD COLUMN talent_points BIGINT NOT NULL DEFAULT 0;

DO $$
DECLARE
    r RECORD;
    lvl INT;
    rest BIGINT;
    need BIGINT;
BEGIN
    FOR r IN SELECT id, total_xp FROM characters LOOP
        lvl := 1;
        rest := GREATEST(r.total_xp, 0);
        LOOP
            need := round(50.0 * lvl * lvl + 50.0 * lvl);
            EXIT WHEN need <= 0 OR rest < need OR lvl >= 60;
            rest := rest - need;
            lvl := lvl + 1;
        END LOOP;
        UPDATE characters
           SET xp_points = lvl - 1,
               talent_points = lvl - 1
         WHERE id = r.id;
    END LOOP;
END $$;

ALTER TABLE characters DROP COLUMN xp_pool;
