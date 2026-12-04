//! Типы NPC-диалога и их методы (`NpcNode`, `NpcDialogView`, `Dialog`
//! и вспомогательные) — вынесены из `store.rs` (RF4b). Поведение не
//! менялось: только перенос.

use super::*;

/// M18/F37/F42: узел диалога — строка NPC + её видимые ответы (тексты уже
/// отрендерены сервером, `{name}` подставлен).
#[derive(Debug, Clone, PartialEq, Default, serde::Serialize, serde::Deserialize)]
pub struct NpcNode {
    pub id: String,
    pub text: String,
    /// Квест, который предлагает узел (секция «Квесты» окна).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quest: Option<String>,
    #[serde(default)]
    pub replies: Vec<NpcReplyOption>,
}

impl NpcNode {
    /// M18/F42: абсолютные дедлайны кулдауна реплик — по ним UI ведёт
    /// живой отсчёт `(мм:сс)` (ADR-008). Вызывается при разборе payload.
    pub fn stamp_wait_deadlines(&mut self) {
        let now = local_epoch_ms();
        for reply in &mut self.replies {
            if let Some(wait_s) = reply.wait_s {
                reply.wait_until_ms = Some(now + (wait_s as i64) * crate::domain::MS_PER_SECOND);
            }
        }
    }
}

/// M18/F37/F42: ответ персонажа, видимый в текущем узле (`id` — ключ
/// `cmd/npc.reply`).
#[derive(Debug, Clone, PartialEq, Default, serde::Serialize, serde::Deserialize)]
pub struct NpcReplyOption {
    pub id: String,
    pub text: String,
    /// M18/F42: секунды до конца кулдауна целевой строки — ответ
    /// показывается неактивным с таймером (ADR-008); `None` — активен.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wait_s: Option<u64>,
    /// M18/F42: абсолютный дедлайн кулдауна (epoch-мс) — ставится при
    /// разборе payload, живой отсчёт таймера в UI (wire не несёт).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wait_until_ms: Option<i64>,
    /// M18/F43: действие ответа (`"shop"`) — клиент открывает магазин
    /// вместо перехода по ветке; `None` — обычный ответ.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action: Option<String>,
}

/// M18/F37: строка транскрипта окна диалога — лента NPC ↔ персонаж.
#[derive(Debug, Clone, PartialEq, Default, serde::Serialize, serde::Deserialize)]
pub struct NpcTranscriptLine {
    /// `true` — реплика персонажа (ответ).
    pub me: bool,
    pub text: String,
}

/// M18/F39: товар магазина в цене активной валютной вкладки.
#[derive(Debug, Clone, PartialEq, Default, serde::Serialize, serde::Deserialize)]
pub struct NpcShopItem {
    pub def_id: String,
    pub name: String,
    #[serde(default)]
    pub rarity: String,
    /// Цена за партию в единицах валюты вкладки.
    pub price: i64,
    /// Размер партии (qty из контента, ≥1).
    #[serde(default = "shop_item_qty")]
    pub qty: i64,
    /// M70: сколько партий есть у торговца (склад респавнится).
    #[serde(default = "shop_item_qty")]
    pub stock: i64,
    /// M18/F40: полный снапшот — карточка информации по клику строки.
    #[serde(default)]
    pub item: Option<ld2_protocol::types::ItemSnapshot>,
}

fn shop_item_qty() -> i64 {
    1
}

/// M69: дефолт курса вкладки — 1:1 (золото).
fn shop_tab_rate() -> f64 {
    1.0
}

/// M70b: лот выкупа — проданная торговцу вещь с ценой наценки.
#[derive(Debug, Clone, PartialEq, Default, serde::Serialize, serde::Deserialize)]
pub struct NpcBuybackLot {
    /// id лота для `cmd/shop.buyback`.
    pub id: String,
    #[serde(default)]
    pub currency: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub rarity: String,
    #[serde(default = "shop_item_qty")]
    pub price: i64,
    #[serde(default = "shop_item_qty")]
    pub qty: i64,
    /// Снапшот проданного экземпляра — для карточки/тултипа.
    #[serde(default)]
    pub item: Option<ld2_protocol::types::ItemSnapshot>,
}

/// M80: убрать выкупленный лот из открытого списка по ack `shop.buyback`
/// (иначе игрок видит уже купленный товар до повторного `shop.list`).
pub(crate) fn remove_bought_lot(dialog: &mut Option<NpcDialogView>, ack: &ld2_protocol::Ack) {
    let Some(id) = ack.payload.as_ref().and_then(|p| p["lot_id"].as_str()) else {
        return;
    };
    if let Some(shop) = dialog.as_mut().and_then(|d| d.shop.as_mut()) {
        shop.buyback.retain(|lot| lot.id != id);
    }
}

/// M18/F39: валютная вкладка магазина.
#[derive(Debug, Clone, PartialEq, Default, serde::Serialize, serde::Deserialize)]
pub struct NpcShopTab {
    /// `def_id` валюты (для баланса и `cmd/shop.buy`).
    pub currency: String,
    pub currency_name: String,
    /// M69: единиц валюты за золото (для цены продажи в этой вкладке).
    #[serde(default = "shop_tab_rate")]
    pub rate: f64,
    #[serde(default)]
    pub items: Vec<NpcShopItem>,
}

/// M18/F39: открытый магазин NPC (внутри окна диалога — очищается
/// вместе с `npc_dialog` на всех путях закрытия).
#[derive(Debug, Clone, PartialEq, Default, serde::Serialize, serde::Deserialize)]
pub struct NpcShopView {
    #[serde(default)]
    pub tabs: Vec<NpcShopTab>,
    /// M69/M70e: доля цены покупки, которую торговец платит при продаже
    /// (`[gameplay.shop].sell_ratio`; 0.8 по умолчанию).
    #[serde(default = "default_sell_ratio")]
    pub sell_ratio: f64,
    /// M70e: цена продажи за штуку по-def (валюта первой вкладки).
    #[serde(default)]
    pub sell: std::collections::HashMap<String, i64>,
    /// M70: секунд до респавна склада (для таймера).
    #[serde(default)]
    pub restock_in_s: i64,
    /// M70: момент респавна склада, epoch-мс (по часам сервера).
    #[serde(default)]
    pub restock_at: i64,
    /// M73: полный период респавна, сек (для кругового прогресса).
    #[serde(default)]
    pub restock_s: i64,
    /// M70b: последние проданные вещи (свежие первыми).
    #[serde(default)]
    pub buyback: Vec<NpcBuybackLot>,
}

/// M69/M70e: дефолт доли продажи (паритет серверного дефолта).
pub fn default_sell_ratio() -> f64 {
    0.8
}

/// M18/F35/F37/F42: открытое окно диалога NPC — payload ack
/// `cmd/npc.talk` `{dialog: {id, name}, node, quests, actions}`
/// (`greeting` убран — ADR-008); транскрипт накапливает ленту
/// (узлы ↔ ответы персонажа).
#[derive(Debug, Clone, PartialEq, Default, serde::Serialize, serde::Deserialize)]
pub struct NpcDialogView {
    pub id: String,
    pub name: String,
    /// Текущий узел; `None` — диалог не начат/закончен.
    #[serde(default)]
    pub node: Option<NpcNode>,
    #[serde(default)]
    pub transcript: Vec<NpcTranscriptLine>,
    #[serde(default)]
    pub quests: Vec<ld2_protocol::types::QuestState>,
    /// M18/F38: контекстные кнопки статус-бара от сервера — только
    /// реально существующие системы (`quests`/`train`/`shop`).
    #[serde(default)]
    pub actions: Vec<String>,
    /// M18/F39: открытый магазин (по кнопке — `cmd/shop.list`).
    #[serde(default)]
    pub shop: Option<NpcShopView>,
    /// M18/F39: активная валютная вкладка магазина.
    #[serde(default)]
    pub shop_currency: Option<String>,
    /// M18/F44: обучение у этого NPC (ADR-009) — навыки с ценой.
    #[serde(default)]
    pub training: Vec<NpcTraining>,
    /// M21: профессии этого NPC с ценой (изучение — craft.learn).
    #[serde(default)]
    pub professions: Vec<NpcProfession>,
    /// M43e: редкие рецепты, которые продаёт тренер.
    #[serde(default)]
    pub recipes: Vec<NpcRecipe>,
    /// M43e: заказы в работе (ремонт) — прогресс-бар внизу диалога.
    #[serde(default)]
    pub orders: Vec<NpcOrder>,
    /// M18/F44: открыта ли панель обучения (реплика `action=train`,
    /// паритет магазина); чистится вместе с окном диалога.
    #[serde(default)]
    pub training_open: bool,
    /// M22: открыта ли ИСТОРИЯ диалога (полная лента по кнопке в
    /// статусбаре окна); в самом диалоге — только текущая реплика.
    #[serde(default)]
    pub history_open: bool,
}

/// M18/F44: обучение навыку у NPC в диалоге (ADR-009) — повышение ранга
/// стоит очков опыта (пул) + платы из контента.
#[derive(Debug, Clone, PartialEq, Default, serde::Serialize, serde::Deserialize)]
pub struct NpcTraining {
    pub skill: String,
    /// Плата очками опыта (пул квестов).
    pub points: i64,
    /// Плата золотом (монеты); 0 — без золота.
    #[serde(default)]
    pub gold: i64,
    /// Плата предметами.
    #[serde(default)]
    pub items: Vec<NpcTrainingItem>,
}

/// M21: профессия, которой обучает NPC в диалоге — цена золотом
/// (`price_profession`); изучение — `cmd/craft.learn`.
#[derive(Debug, Clone, PartialEq, Default, serde::Serialize, serde::Deserialize)]
pub struct NpcProfession {
    pub id: String,
    /// Цена обучения золотом; старый сервер без поля →0.
    #[serde(default)]
    pub gold: i64,
}

/// M43e: редкий рецепт у тренера (покупка — `cmd/craft.learn_recipe`).
#[derive(Debug, Clone, PartialEq, Default, serde::Serialize, serde::Deserialize)]
pub struct NpcRecipe {
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub rank: i32,
    #[serde(default)]
    pub gold: i64,
    #[serde(default)]
    pub learned: bool,
}

/// M43e: заказ в работе у исполнителя (ремонт) — общий прогресс.
#[derive(Debug, Clone, PartialEq, Default, serde::Serialize, serde::Deserialize)]
pub struct NpcOrder {
    pub quest_id: String,
    #[serde(default)]
    pub title: String,
    /// Начало работы, epoch-мс.
    #[serde(default)]
    pub started_ms: i64,
    /// Конец работы, epoch-мс.
    #[serde(default)]
    pub until_ms: i64,
}

/// M18/F44: предмет платы за обучение.
#[derive(Debug, Clone, PartialEq, Default, serde::Serialize, serde::Deserialize)]
pub struct NpcTrainingItem {
    pub def_id: String,
    #[serde(default = "shop_item_qty")]
    pub qty: i64,
}

impl NpcDialogView {
    /// M75: применить свежую витрину, сохранив выбранную валюту, если она
    /// ещё есть у торговца (авто-обновление склада не дёргает вкладку).
    pub(crate) fn apply_shop(&mut self, shop: NpcShopView) {
        let keep = self
            .shop_currency
            .take()
            .filter(|cur| shop.tabs.iter().any(|tab| &tab.currency == cur));
        self.shop_currency = keep.or_else(|| shop.tabs.first().map(|tab| tab.currency.clone()));
        self.shop = Some(shop);
    }

    /// Разбор payload ack (`None` — нет `dialog`; лента — корневой узел,
    /// `quests`/`actions` без поля → пусто; `greeting` больше нет —
    /// ADR-008).
    pub fn from_payload(payload: &serde_json::Value) -> Option<Self> {
        let dialog = payload.get("dialog")?;
        let mut node = match payload.get("node") {
            Some(value) if !value.is_null() => {
                serde_json::from_value::<NpcNode>(value.clone()).ok()
            }
            _ => None,
        };
        // M18/F42: дедлайны для живого отсчёта таймеров реплик.
        node.as_mut().map(NpcNode::stamp_wait_deadlines);
        let mut transcript = Vec::new();
        if let Some(node) = &node {
            transcript.push(NpcTranscriptLine {
                me: false,
                text: node.text.clone(),
            });
        }
        Some(Self {
            id: dialog["id"].as_str()?.into(),
            name: dialog["name"].as_str()?.into(),
            node,
            transcript,
            quests: serde_json::from_value(payload.get("quests")?.clone()).unwrap_or_default(),
            actions: serde_json::from_value(payload.get("actions").cloned().unwrap_or_default())
                .unwrap_or_default(),
            shop: None,
            shop_currency: None,
            training: serde_json::from_value(payload.get("training").cloned().unwrap_or_default())
                .unwrap_or_default(),
            professions: serde_json::from_value(
                payload.get("professions").cloned().unwrap_or_default(),
            )
            .unwrap_or_default(),
            recipes: serde_json::from_value(payload.get("recipes").cloned().unwrap_or_default())
                .unwrap_or_default(),
            orders: serde_json::from_value(payload.get("orders").cloned().unwrap_or_default())
                .unwrap_or_default(),
            // M18/F44: панель обучения закрыта — открывает реплика.
            training_open: false,
            // M22: история закрыта — открывает кнопка в статусбаре.
            history_open: false,
        })
    }
}

/// M11: какой всплывающий диалог активен. Приоритет и гейт экрана — здесь
/// же их читает UI-диспетчер gpui-клиента (E2E-тест вехи M11.6).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dialog {
    /// ФР-06: смерть — закрывается только серверным подтверждением.
    Death,
    Examine,
    Loot,
    PartyInvite,
    GuildInvite,
    Trade,
    /// M17/F30a: выбор оружия под инкрустацию руны/самоцвета.
    Inscribe,
    Create,
    Delete,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_trainer_recipes_and_order_progress() {
        let payload = serde_json::json!({
            "dialog": { "id": "npc_rax", "name": "Ракс" },
            "node": null,
            "quests": [],
            "recipes": [{ "id": "rec_forge_tongs", "name": "Клещи", "rank": 1, "gold": 100, "learned": false }],
            "orders": [{ "quest_id": "q_lock_return", "title": "Замок", "started_ms": 1000, "until_ms": 61000 }]
        });
        let view = NpcDialogView::from_payload(&payload).expect("диалог");
        assert_eq!(view.recipes.len(), 1);
        assert!(!view.recipes[0].learned);
        assert_eq!(view.orders.len(), 1);
        assert_eq!(view.orders[0].quest_id, "q_lock_return");
        assert_eq!(view.orders[0].until_ms - view.orders[0].started_ms, 60_000);
    }
}
