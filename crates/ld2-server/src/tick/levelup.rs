//! M96: очки опыта и талантов за новый уровень персонажа.

use ld2_protocol::{evt::CharLevelUp, names};
use tracing::warn;

use crate::state::SharedState;

/// Начислить очки за новые уровни и разослать `evt/char/level_up`.
#[allow(clippy::too_many_arguments)]
pub(super) async fn grant_level_points(
    state: &SharedState,
    char_id: &str,
    char_name: &str,
    gender: String,
    level_after: u32,
    old_level: u32,
    total_xp: i64,
    gain: i64,
    xp_to_next: i64,
) {
    let (xp_points, talent_points) = match crate::db::characters::add_level_points(
        &state.pool,
        char_id,
        i64::from(level_after - old_level),
    )
    .await
    {
        Ok(points) => points,
        Err(e) => {
            warn!("очки за уровень {char_id}: {e}");
            (0, 0)
        }
    };
    let payload = CharLevelUp {
        char_id: char_id.to_string(),
        name: char_name.to_string(),
        gender,
        level: level_after,
        xp_points: Some(xp_points),
        talent_points: Some(talent_points),
        total_xp: Some(total_xp + gain),
        xp_to_next: Some(xp_to_next),
    };
    let text = crate::session::event_text(
        names::EVT_CHAR_LEVEL_UP,
        None,
        serde_json::to_value(payload).unwrap_or_default(),
    );
    if text.is_empty() {
        return;
    }
    let world = state.world.lock().expect("мир");
    if let Some(loc) = world.char_location(char_id) {
        for addr in world.chars_in_location(&loc) {
            world.send_to_char(&addr, text.clone());
        }
    }
}
