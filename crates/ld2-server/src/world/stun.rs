//! M109: оглушение моба активным приёмом (оглушающие навыки/таланты).

use super::World;

impl World {
    /// Продлить стан моба до `until_ms` (не сокращая уже наложенный).
    pub fn stun_mob(&mut self, mob_id: &str, until_ms: i64) {
        if let Some(mob) = self.mobs.get_mut(mob_id) {
            mob.stun_until = mob.stun_until.max(until_ms);
        }
    }
}
