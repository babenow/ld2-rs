//! M84: денежные суммы в российском виде — разряды по три разряда.
//!
//! Пример: `1234567` → «1 234 567». Отрицательные значения (−) и ноль
//! форматируются так же; символ валюты добавляет вызывающий экран.

/// M84: разделение разрядов пробелом (1 234 567).
pub(super) fn money(v: i64) -> String {
    let digits = v.unsigned_abs().to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3 + 1);
    if v < 0 {
        out.push('-');
    }
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(' ');
        }
        out.push(ch);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// M84: тысячи, миллионы и отрицательные суммы.
    #[test]
    fn money_groups_every_three_digits() {
        assert_eq!(money(0), "0");
        assert_eq!(money(999), "999");
        assert_eq!(money(1_000), "1 000");
        assert_eq!(money(1_234_567), "1 234 567");
        assert_eq!(money(-1_234), "-1 234");
    }
}
