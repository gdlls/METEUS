//! Sign block entities: placement, editor ownership and client text submissions.

use super::Instance;
use crate::hooks as hk;
use mc_data::blocks::BlockState;
use mc_nbt::{Compound, List, Tag};
use mc_proto::packets::play::{BlockEntityData, OpenSignEditor, SignUpdate};
use mc_types::{BlockPos, ChunkPos};
use uuid::Uuid;

fn text(lines: &[String; 4]) -> Compound {
    let mut text = Compound::new();
    let messages: List = lines.iter().cloned().map(Tag::String).collect();
    text.insert("messages", messages);
    text.insert("color", "black");
    text.insert("has_glowing_text", 0i8);
    text
}

/// Editing replaces the literal contents while retaining each line's style and the
/// side's dye/glow settings (`SignBlockEntity.setMessages`).
fn edited_text(old: Option<&Compound>, lines: &[String; 4]) -> Compound {
    let mut side = old.cloned().unwrap_or_else(|| text(lines));
    let old_messages = side.get_list("messages");
    let styled = old_messages.is_some_and(|list| list.compounds().next().is_some());
    let messages: List = lines
        .iter()
        .enumerate()
        .map(|(i, line)| {
            if styled {
                let mut message = old_messages
                    .and_then(|list| list.get(i))
                    .and_then(Tag::as_compound)
                    .cloned()
                    .unwrap_or_default();
                for key in [
                    "translate",
                    "fallback",
                    "with",
                    "extra",
                    "score",
                    "selector",
                    "keybind",
                    "nbt",
                    "type",
                    "interpret",
                    "separator",
                    "block",
                    "entity",
                    "storage",
                ] {
                    message.remove(key);
                }
                message.insert("text", line.as_str());
                Tag::Compound(message)
            } else {
                Tag::String(line.clone())
            }
        })
        .collect();
    side.insert("messages", messages);
    side.remove("filtered_messages");
    side
}

fn empty_data(pos: BlockPos, id: &str) -> Compound {
    let blank = [String::new(), String::new(), String::new(), String::new()];
    let mut data = Compound::new();
    data.insert("id", id);
    data.insert("x", pos.x);
    data.insert("y", pos.y);
    data.insert("z", pos.z);
    data.insert("front_text", text(&blank));
    data.insert("back_text", text(&blank));
    data.insert("is_waxed", 0i8);
    data
}

fn clean_line(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut chars = line.chars();
    while let Some(ch) = chars.next() {
        if ch == '\u{00a7}' {
            chars.next();
        } else if ch >= ' ' && ch != '\u{007f}' {
            out.push(ch);
        }
    }
    out.chars().take(384).collect()
}

impl Instance {
    fn sign_kind(&self, state: BlockState) -> Option<&str> {
        match self.maps.blocks.block_of(state).block_entity.as_deref() {
            Some(id @ ("minecraft:sign" | "minecraft:hanging_sign")) => Some(id),
            _ => None,
        }
    }

    fn sign_front(&self, i: usize, pos: BlockPos) -> bool {
        let st = self.st(self.block_at(pos));
        let p = &self.players[i];
        let dx = p.pos[0] - (pos.x as f64 + 0.5);
        let dz = p.pos[2] - (pos.z as f64 + 0.5);
        let (fx, fz) = if let Some(facing) = st.get("facing") {
            match facing {
                "north" => (0.0, -1.0),
                "south" => (0.0, 1.0),
                "west" => (-1.0, 0.0),
                _ => (1.0, 0.0),
            }
        } else {
            let rotation = st
                .get("rotation")
                .and_then(|v| v.parse::<f64>().ok())
                .unwrap_or(0.0);
            let angle = rotation * std::f64::consts::TAU / 16.0;
            (-angle.sin(), angle.cos())
        };
        dx * fx + dz * fz >= 0.0
    }

    fn open_sign_editor(&mut self, i: usize, pos: BlockPos, front: bool) -> bool {
        let player = self.players[i].uuid();
        if self.sign_kind(self.block_at(pos)).is_none()
            || self.sign_is_waxed(pos)
            || self
                .sign_editors
                .get(&pos)
                .is_some_and(|(owner, _)| *owner != player)
        {
            return false;
        }
        self.sign_editors.insert(pos, (player, front));
        // Vanilla refreshes the block immediately before opening the editor.
        self.send_block(i, pos);
        self.players[i].send(&OpenSignEditor { pos, front });
        true
    }

    fn sign_is_waxed(&self, pos: BlockPos) -> bool {
        self.world
            .block_entity(pos.x, pos.y, pos.z)
            .and_then(|be| be.data.get_i32("is_waxed"))
            .is_some_and(|waxed| waxed != 0)
    }

    /// `SignBlock.useWithoutItem`: signs consume an ordinary click and open their editor.
    pub(super) fn use_sign(&mut self, i: usize, hand: i32, pos: BlockPos) -> bool {
        let player = &self.players[i];
        let has_items = !player.inventory.selected_item().is_empty()
            || !player.inventory.items[crate::menu::OFFHAND].is_empty();
        if (player.sneaking && has_items) || self.sign_kind(self.block_at(pos)).is_none() {
            return false;
        }
        // Adventure players can edit signs too; only spectators (and waxed signs) cannot.
        if player.game_mode == 3 || self.sign_is_waxed(pos) {
            return true;
        }
        let front = self.sign_front(i, pos);
        if self.apply_sign_item(i, hand, pos, front) {
            return true;
        }
        let key = if front { "front_text" } else { "back_text" };
        if self
            .world
            .block_entity(pos.x, pos.y, pos.z)
            .and_then(|be| be.data.get_compound(key))
            .and_then(|side| side.get_list("messages"))
            .is_some_and(|messages| {
                messages.iter().any(|message| {
                    message.as_compound().is_some_and(|component| {
                        ["translate", "score", "selector", "keybind", "nbt"]
                            .iter()
                            .any(|key| component.contains_key(key))
                    })
                })
            })
        {
            return false;
        }
        self.open_sign_editor(i, pos, front)
    }

    /// Vanilla SignApplicator items act on the clicked side and consume one item only
    /// when the sign actually changed (creative players keep their stack).
    fn apply_sign_item(&mut self, i: usize, hand: i32, pos: BlockPos, front: bool) -> bool {
        let player = &self.players[i];
        if self
            .sign_editors
            .get(&pos)
            .is_some_and(|(owner, _)| *owner != player.uuid())
        {
            return false;
        }
        let slot = if hand == 1 {
            crate::menu::OFFHAND
        } else {
            player.inventory.selected
        };
        let stack = &player.inventory.items[slot];
        if stack.is_empty() {
            return false;
        }
        let name = self.globals.items.info(stack.item).name.clone();
        let Some(mut be) = self.world.block_entity(pos.x, pos.y, pos.z).cloned() else {
            return false;
        };
        let key = if front { "front_text" } else { "back_text" };
        let mut side = be.data.get_compound(key).cloned().unwrap_or_default();
        // Applicators other than honeycomb need at least one nonempty message.
        let has_text = side.get_list("messages").is_some_and(|messages| {
            messages.iter().any(|message| {
                message.as_str().is_some_and(|line| !line.is_empty())
                    || message
                        .as_compound()
                        .and_then(|line| line.get_str("text"))
                        .is_some_and(|line| !line.is_empty())
            })
        });
        let sound = match name.as_str() {
            "minecraft:honeycomb" => {
                be.data.insert("is_waxed", 1i8);
                None
            }
            "minecraft:glow_ink_sac" if has_text && side.get_i32("has_glowing_text").unwrap_or(0) == 0 => {
                side.insert("has_glowing_text", 1i8);
                Some("minecraft:item.glow_ink_sac.use")
            }
            "minecraft:ink_sac" if has_text && side.get_i32("has_glowing_text").unwrap_or(0) != 0 => {
                side.insert("has_glowing_text", 0i8);
                Some("minecraft:item.ink_sac.use")
            }
            _ => {
                let Some(color) = name
                    .strip_prefix("minecraft:")
                    .and_then(|name| name.strip_suffix("_dye"))
                else {
                    return false;
                };
                if !has_text || side.get_str("color").unwrap_or("black") == color {
                    return false;
                }
                side.insert("color", color);
                Some("minecraft:item.dye.use")
            }
        };
        be.data.insert(key, side);
        self.world.set_block_entity(be);
        self.broadcast_sign(pos);
        let at = [pos.x as f64 + 0.5, pos.y as f64 + 0.5, pos.z as f64 + 0.5];
        if let Some(sound) = sound {
            self.play_sound(at, sound, 4, 1.0, 1.0);
        } else {
            for player in &self.players {
                if player.view.sent.contains(&ChunkPos::new(pos.x >> 4, pos.z >> 4)) {
                    player.send(&mc_proto::packets::play::LevelEvent {
                        event: 3003,
                        pos,
                        data: 0,
                        global: false,
                    });
                }
            }
        }
        if self.players[i].game_mode != 1 {
            self.players[i].inventory.items[slot].shrink(1);
        }
        true
    }

    /// `SignBlockItem.updateCustomBlockEntityTag`: a newly placed sign gets both text
    /// sides and immediately opens the side facing its placer.
    pub(super) fn placed_sign(&mut self, i: usize, pos: BlockPos, state: BlockState) {
        let Some(id) = self.sign_kind(state).map(str::to_owned) else {
            return;
        };
        self.world.set_block_entity(mc_world::chunk::BlockEntity {
            x: pos.x,
            y: pos.y,
            z: pos.z,
            id: id.clone(),
            data: empty_data(pos, &id),
        });
        let front = self.sign_front(i, pos);
        self.open_sign_editor(i, pos, front);
    }

    fn sign_packet(&self, pos: BlockPos, protocol: mc_proto::ProtocolVersion) -> Option<BlockEntityData> {
        let be = self.world.block_entity(pos.x, pos.y, pos.z)?;
        let kind = *self.maps.tables[&protocol].block_entity_types.get(&be.id)?;
        let mut data = be.data.clone();
        for key in ["id", "x", "y", "z", "keepPacked"] {
            data.remove(key);
        }
        Some(BlockEntityData { pos, kind, data })
    }

    fn broadcast_sign(&self, pos: BlockPos) {
        let chunk = ChunkPos::new(pos.x >> 4, pos.z >> 4);
        for player in &self.players {
            if player.view.sent.contains(&chunk)
                && let Some(packet) = self.sign_packet(pos, player.carry.version)
            {
                player.send(&packet);
            }
        }
    }

    /// Sends the block entity data at `pos` to players viewing its chunk.
    pub(super) fn broadcast_block_entity(&self, pos: BlockPos) {
        self.broadcast_sign(pos);
    }

    pub(super) fn update_sign(&mut self, i: usize, packet: SignUpdate) {
        let player = self.players[i].uuid();
        if self.sign_editors.get(&packet.pos) != Some(&(player, packet.front))
            || self.sign_kind(self.block_at(packet.pos)).is_none()
            || self.sign_is_waxed(packet.pos)
            || !self.near_block(i, packet.pos)
        {
            return;
        }
        self.sign_editors.remove(&packet.pos);
        let mut event = hk::SignChange {
            player,
            pos: packet.pos,
            front: packet.front,
            lines: packet.lines.map(|line| clean_line(&line)),
            cancelled: false,
        };
        self.fire(&mut event);
        let Some(i) = self.index(player) else { return };
        if event.cancelled {
            if let Some(update) = self.sign_packet(packet.pos, self.players[i].carry.version) {
                self.players[i].send(&update);
            }
            return;
        }
        let Some(mut be) = self
            .world
            .block_entity(packet.pos.x, packet.pos.y, packet.pos.z)
            .cloned()
        else {
            return;
        };
        let side = if event.front { "front_text" } else { "back_text" };
        let updated = edited_text(be.data.get_compound(side), &event.lines);
        be.data.insert(side, updated);
        self.world.set_block_entity(be);
        self.broadcast_sign(packet.pos);
    }

    pub(super) fn world_block_entity_removed(&mut self, pos: BlockPos, old: BlockState, new: BlockState) {
        let old_kind = self.maps.blocks.block_of(old).block_entity.as_deref();
        let new_kind = self.maps.blocks.block_of(new).block_entity.as_deref();
        if old_kind.is_some() && old_kind != new_kind {
            self.world.remove_block_entity(pos.x, pos.y, pos.z);
            self.sign_editors.remove(&pos);
        }
    }

    /// `SignBlockEntity.tick`: an editor who went away no longer keeps others from the sign.
    pub(super) fn check_sign_editors(&mut self) {
        if self.sign_editors.is_empty() {
            return;
        }
        let gone: Vec<BlockPos> = self
            .sign_editors
            .iter()
            .filter(|(pos, (owner, _))| self.index(*owner).is_none_or(|i| !self.near_block(i, **pos)))
            .map(|(pos, _)| *pos)
            .collect();
        for pos in gone {
            self.sign_editors.remove(&pos);
        }
    }

    pub(super) fn clear_sign_editor(&mut self, player: Uuid) {
        self.sign_editors.retain(|_, (owner, _)| *owner != player);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn editing_preserves_dye_glow_and_line_style() {
        let lines = ["new".into(), "two".into(), "three".into(), "four".into()];
        let mut old = text(&lines);
        old.insert("color", "blue");
        old.insert("has_glowing_text", 1i8);
        let messages: List = (0..4)
            .map(|_| {
                let mut message = Compound::new();
                message.insert("text", "old");
                message.insert("bold", 1i8);
                message.insert("extra", List::new());
                Tag::Compound(message)
            })
            .collect();
        old.insert("messages", messages.clone());
        old.insert("filtered_messages", messages);
        let result = edited_text(Some(&old), &lines);
        assert_eq!(result.get_str("color"), Some("blue"));
        assert_eq!(result.get_i32("has_glowing_text"), Some(1));
        assert!(!result.contains_key("filtered_messages"));
        for (message, line) in result.get_list("messages").unwrap().compounds().zip(&lines) {
            assert_eq!(message.get_str("text"), Some(line.as_str()));
            assert_eq!(message.get_i32("bold"), Some(1));
            assert!(!message.contains_key("extra"));
        }
        assert_eq!(
            old.get_list("messages")
                .unwrap()
                .compounds()
                .next()
                .unwrap()
                .get_str("text"),
            Some("old")
        );
    }

    #[test]
    fn adventure_players_open_sign_editors_but_spectators_do_not() {
        let mut inst = crate::instance::containers::test_support::instance();
        let pos = BlockPos::new(0, 70, 0);
        let sign = inst
            .maps
            .blocks
            .state("minecraft:oak_sign", &[("rotation".into(), "0".into())])
            .unwrap();
        inst.set_block(pos, sign);
        crate::instance::containers::test_support::attach(&mut inst, "Adv", [0.5, 70.0, 2.5], 2);
        assert!(inst.use_sign(0, 0, pos));
        assert!(
            inst.sign_editors.contains_key(&pos),
            "adventure players must be able to edit signs"
        );
        inst.sign_editors.clear();
        crate::instance::containers::test_support::attach(&mut inst, "Spec", [0.5, 70.0, 2.5], 3);
        assert!(inst.use_sign(1, 0, pos));
        assert!(
            !inst.sign_editors.contains_key(&pos),
            "spectators must not open the sign editor"
        );
    }
}
