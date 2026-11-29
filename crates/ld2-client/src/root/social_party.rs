//! M40/F40a: кнопки превращения группы в рейд и обратно.

use gpui::{div, prelude::*, Context, Div};
use ld2_core::l10n::{t, Key, Lang};
use ld2_core::store::Act;
use ld2_protocol::cmd::{PartyConvertParty, PartyConvertRaid};
use ld2_protocol::types::PartyState;

use crate::palette::Palette;

use super::{act_btn, Root, SendSlot};

/// Кнопки конвертации для лидера (иначе — пустой контейнер).
pub(super) fn convert_buttons(
    cx: &mut Context<'_, Root>,
    pal: &Palette,
    lang: Lang,
    party: &PartyState,
    my_id: &str,
    party_max: u32,
) -> Div {
    let mut row = div().flex().flex_row().gap_1().items_center();
    if party.leader != my_id {
        return row;
    }
    if party.is_raid() {
        if party.members.len() as u32 <= party_max {
            row = row.child(act_btn(
                cx,
                t(lang, Key::PartyConvertPartyBtn),
                pal.panel,
                pal.accent,
                |this, cx| {
                    let cmd = PartyConvertParty {};
                    if this.send_or_notice(&cmd, SendSlot::Notice) {
                        this.store.on_sheet_sent(Act::Party)
                    }
                    let _ = cx;
                },
            ));
        }
    } else {
        row = row.child(act_btn(
            cx,
            t(lang, Key::PartyConvertRaidBtn),
            pal.panel,
            pal.accent,
            |this, cx| {
                let cmd = PartyConvertRaid {};
                if this.send_or_notice(&cmd, SendSlot::Notice) {
                    this.store.on_sheet_sent(Act::Party)
                }
                let _ = cx;
            },
        ));
    }
    row
}
