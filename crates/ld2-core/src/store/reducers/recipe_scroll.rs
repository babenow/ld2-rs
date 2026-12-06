//! M100: ack'и свитков рецептов — «рецепт уже изучен» в журнал.

use super::super::*;

/// Повторное использование свитка изученного рецепта: свиток не тратится,
/// в журнал уходит строка с названием рецепта.
pub(super) fn drop_known(store: &mut AppStore, payload: Option<&serde_json::Value>) {
    let Some(payload) = payload else { return };
    if payload.get("already_known").and_then(|v| v.as_bool()) != Some(true) {
        return;
    }
    let name = payload
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_string();
    store.push_log(
        LogKind::Loot,
        crate::l10n::tf(store.lang, Key::RecipeKnownLog, &[("{name}", &name)]),
    );
}
