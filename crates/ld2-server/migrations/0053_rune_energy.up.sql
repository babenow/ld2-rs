-- M102: общий запас рунной энергии персонажа (прок и каст рун).
ALTER TABLE characters
    ADD COLUMN rune_energy INTEGER NOT NULL DEFAULT 8;
