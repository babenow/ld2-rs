-- M69: откат колонок истории изготовления.
ALTER TABLE items
    DROP COLUMN IF EXISTS owner,
    DROP COLUMN IF EXISTS history;
