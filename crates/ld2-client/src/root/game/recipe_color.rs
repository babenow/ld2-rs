//! M101: цвет названия рецепта в обучении — по рангу рецепта.

use super::*;

use crate::root::sheet::rarity_color;

/// Цвет ранга рецепта: 1 белый, 2 зелёный, 3 синий, 4 оранжевый,
/// 5 фиолетовый — та же палитра, что у редкости предмета.
fn rank_rarity(rank: i32) -> &'static str {
    match rank {
        2 => domain::RARITY_UNCOMMON,
        3 => domain::RARITY_RARE,
        4 => domain::RARITY_EPIC,
        5 => domain::RARITY_LEGENDARY,
        _ => domain::RARITY_COMMON,
    }
}

/// Строка «Название · ранг N» цветом ранга рецепта.
pub(super) fn rank_name(text: &str, rank: i32, pal: &Palette) -> impl IntoElement {
    div()
        .flex_grow_1()
        .min_w_0()
        .text_color(rgb(rarity_color(rank_rarity(rank), pal)))
        .child(text.to_string())
}

#[cfg(test)]
mod tests {
    use super::rank_rarity;

    #[test]
    fn rank_colors_follow_rarity_order() {
        assert_eq!(rank_rarity(1), "common");
        assert_eq!(rank_rarity(2), "uncommon");
        assert_eq!(rank_rarity(3), "rare");
        assert_eq!(rank_rarity(4), "epic");
        assert_eq!(rank_rarity(5), "legendary");
        assert_eq!(rank_rarity(0), "common");
    }
}
