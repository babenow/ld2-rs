-- M56: одна общая сумка — надетые сумки дают только слоты, отдельных
-- контейнеров у них больше нет. Предметы из контейнеров-сумм
-- переносим в рюкзак; позиции сбрасываем — сервер разложит их
-- (`db::items::place_unplaced`) при следующем входе персонажа.
UPDATE items
   SET container = 'backpack',
       slot_index = NULL
 WHERE container NOT IN ('backpack', 'bags');
