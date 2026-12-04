-- M75: склад торговцев переживает перезапуск сервера — один общий
-- таймер и остатки на торговца для всего мира (вместо памяти процесса).
CREATE TABLE shop_stock (
    npc_id     TEXT PRIMARY KEY,
    restock_at BIGINT NOT NULL,
    stock      JSONB NOT NULL,
    updated_at BIGINT NOT NULL
);
