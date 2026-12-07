//! M83: категории товаров для витрины и продажи — общая таксономия
//! клиента, сервера и валидатора контента (без wire-типов).

/// Категории — те же группы, что вкладки рюкзака.
pub const TRADE_WEAPON: &str = "weapon";
pub const TRADE_ARMOR: &str = "armor";
pub const TRADE_POTION: &str = "potion";
pub const TRADE_MAGIC: &str = "magic";
pub const TRADE_MATERIAL: &str = "material";
pub const TRADE_TOOL: &str = "tool";
pub const TRADE_BAG: &str = "bag";
pub const TRADE_ARTIFACT: &str = "artifact";
pub const TRADE_GEM: &str = "gem";
/// M101: свитки-рецепты — отдельная категория рюкзака/витрины.
pub const TRADE_RECIPE: &str = "recipe";
pub const TRADE_MONEY: &str = "money";
pub const TRADE_OTHER: &str = "other";

/// Все категории (для валидации `buys` в контенте).
pub const TRADE_CATEGORIES: [&str; 12] = [
    TRADE_WEAPON,
    TRADE_ARMOR,
    TRADE_POTION,
    TRADE_MAGIC,
    TRADE_MATERIAL,
    TRADE_TOOL,
    TRADE_BAG,
    TRADE_ARTIFACT,
    TRADE_GEM,
    TRADE_RECIPE,
    TRADE_MONEY,
    TRADE_OTHER,
];

/// Тип предмета контента → категория витрины/продажи.
pub fn trade_category(item_type: &str) -> &'static str {
    match item_type {
        t if t.starts_with("ore_")
            || t.starts_with("raw_")
            || t.starts_with("ingot_")
            || t == "boss_material" =>
        {
            TRADE_MATERIAL
        }
        "weapon" | "staff" | "wand" => TRADE_WEAPON,
        "potion" | "bandage" => TRADE_POTION,
        "rune" | "rune_word" | "scroll" => TRADE_MAGIC,
        "recipe" => TRADE_RECIPE,
        "herb" | "material" | "wood_oak" | "parchment" | "ink" | "ore_copper" | "branches"
        | "hide_scraps" | "hide" | "meat" | "offal" | "ammo" | "key" | "wool" | "cloth"
        | "leather" | "leather_pad" | "quest" => TRADE_MATERIAL,
        "flask" | "chisel" | "quill" | "upgrade_stone" | "axe" | "pickaxe" | "sickle"
        | "skinning_knife" | "needle" | "hammer" | "tongs" => TRADE_TOOL,
        "bag" => TRADE_BAG,
        "money" => TRADE_MONEY,
        "armor" | "shield" => TRADE_ARMOR,
        "artifact" => TRADE_ARTIFACT,
        "gem" => TRADE_GEM,
        _ => TRADE_OTHER,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn categories_cover_reference_item_types() {
        assert_eq!(trade_category("potion"), TRADE_POTION);
        assert_eq!(trade_category("sword_short"), TRADE_OTHER);
        assert_eq!(trade_category("weapon"), TRADE_WEAPON);
        assert_eq!(trade_category("armor"), TRADE_ARMOR);
        assert_eq!(trade_category("rune"), TRADE_MAGIC);
        assert_eq!(trade_category("ore_copper"), TRADE_MATERIAL);
        assert_eq!(trade_category("pickaxe"), TRADE_TOOL);
        assert_eq!(trade_category("gem"), TRADE_GEM);
        assert_eq!(trade_category("recipe"), TRADE_RECIPE);
        assert_eq!(trade_category("gold_coin"), TRADE_OTHER);
    }
}
