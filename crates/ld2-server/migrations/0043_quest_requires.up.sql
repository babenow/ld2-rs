-- M43e: цепочки поручений — следующий квест открывается только после
-- сдачи предыдущего (q_lock_give → q_lock_return).
ALTER TABLE quests ADD COLUMN requires_quest TEXT;
