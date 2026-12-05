-- Откат M96: очки опыта снова становятся пулом, очки талантов теряются.
ALTER TABLE characters ADD COLUMN xp_pool BIGINT NOT NULL DEFAULT 0;
UPDATE characters SET xp_pool = xp_points;
ALTER TABLE characters DROP COLUMN talent_points;
ALTER TABLE characters DROP COLUMN xp_points;
