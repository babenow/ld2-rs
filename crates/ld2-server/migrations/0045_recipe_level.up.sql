-- M43e: у рецепта есть минимальный уровень профессии (аналог жилы).
ALTER TABLE recipes ADD COLUMN required_level INT NOT NULL DEFAULT 1;
