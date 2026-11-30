-- M43e: заказы (ремонт) — кулдаун-строка может быть «заказом в работе»,
-- тогда у исполнителя в диалоге виден прогресс-бар (для всех игроков).
ALTER TABLE quest_cooldowns ADD COLUMN reason TEXT NOT NULL DEFAULT 'cooldown';
