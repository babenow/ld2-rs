-- M42: крит/перекрафт рецептов — q1-выход, целевая ступень и уничтожение при провале.
ALTER TABLE recipes ADD COLUMN crit_output TEXT;
ALTER TABLE recipes ADD COLUMN quality_target SMALLINT;
ALTER TABLE recipes ADD COLUMN destroy_on_fail BOOLEAN NOT NULL DEFAULT FALSE;
