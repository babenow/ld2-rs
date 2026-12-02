//! Поддержка окна крафта: нормализация количества изделий.
//! Вынесено из craft.rs (бюджет RF0e: файлы > 600 строк — под ратчетом).

/// Единая нормализация количества крафта: всегда 1..=max
/// (при max<=0 поле удерживается в 1..=1, кнопки крафта неактивны).
pub(super) fn clamped(value: i64, max: i64) -> i64 {
    value.clamp(1, max.max(1))
}

#[cfg(test)]
mod tests {
    use super::clamped;

    #[test]
    fn craft_qty_clamps_to_max() {
        assert_eq!(clamped(500, 5), 5);
        assert_eq!(clamped(5, 5), 5);
        assert_eq!(clamped(3, 99), 3);
    }

    #[test]
    fn craft_qty_floors_at_one() {
        assert_eq!(clamped(0, 5), 1);
        assert_eq!(clamped(-3, 5), 1);
        assert_eq!(clamped(1, 5), 1);
    }

    #[test]
    fn craft_qty_without_materials_stays_one() {
        // max=0: кнопки крафта неактивны, поле удерживается в 1..=1.
        assert_eq!(clamped(7, 0), 1);
        assert_eq!(clamped(1, 0), 1);
    }
}
