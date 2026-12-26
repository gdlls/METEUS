//! Play-state packets for fighting: entity interaction, damage feedback, attributes, death
//! and respawn.

use super::Packet;
use crate::ProtocolVersion::{self, *};
use crate::buf::{ProtoError, Reader, Result, Writer, put_nbt};
use crate::ids::PacketKind;
use mc_nbt::Tag;

/// `ServerboundInteractPacket` actions.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum InteractAction {
    Interact { hand: i32 },
    Attack,
    InteractAt { pos: [f32; 3], hand: i32 },
}

/// `minecraft:interact` (use or attack an entity). Since 26.1 attacks are their own packet
/// (`minecraft:attack`, only the entity) and one `interact` replaces the pair of `Interact`
/// and `InteractAt`; it is read as `InteractAt`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InteractEntity {
    pub entity_id: i32,
    pub action: InteractAction,
    pub sneaking: bool,
}

impl Packet for InteractEntity {
    const KIND: PacketKind = PacketKind::PlayServerboundInteract;
    fn wire_kind(&self, v: ProtocolVersion) -> PacketKind {
        if v >= V775 && self.action == InteractAction::Attack {
            PacketKind::PlayServerboundAttack
        } else {
            Self::KIND
        }
    }
    fn write(&self, out: &mut Vec<u8>, v: ProtocolVersion) -> Result<()> {
        out.put_varint(self.entity_id);
        if v >= V775 {
            let (pos, hand) = match self.action {
                InteractAction::Attack => return Ok(()),
                InteractAction::Interact { hand } => ([0.0; 3], hand),
                InteractAction::InteractAt { pos, hand } => (pos, hand),
            };
            out.put_varint(hand);
            crate::buf::lp_vec3::write(out, pos.map(f64::from));
            out.put_bool(self.sneaking);
            return Ok(());
        }
        match self.action {
            InteractAction::Interact { hand } => {
                out.put_varint(0);
                out.put_varint(hand);
            }
            InteractAction::Attack => out.put_varint(1),
            InteractAction::InteractAt { pos, hand } => {
                out.put_varint(2);
                pos.iter().for_each(|c| out.put_f32(*c));
                out.put_varint(hand);
            }
        }
        out.put_bool(self.sneaking);
        Ok(())
    }
    fn read(r: &mut Reader<'_>, v: ProtocolVersion) -> Result<Self> {
        let entity_id = r.varint()?;
        if v >= V775 {
            let hand = r.varint()?;
            let pos = crate::buf::lp_vec3::read(r)?.map(|c| c as f32);
            return Ok(Self {
                entity_id,
                action: InteractAction::InteractAt { pos, hand },
                sneaking: r.bool()?,
            });
        }
        let action = match r.varint()? {
            0 => InteractAction::Interact { hand: r.varint()? },
            1 => InteractAction::Attack,
            2 => InteractAction::InteractAt {
                pos: [r.f32()?, r.f32()?, r.f32()?],
                hand: r.varint()?,
            },
            n => return Err(ProtoError::Invalid(format!("interact action {n}"))),
        };
        Ok(Self {
            entity_id,
            action,
            sneaking: r.bool()?,
        })
    }
}

/// `minecraft:attack` (26.1+).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AttackEntity {
    pub entity_id: i32,
}

impl Packet for AttackEntity {
    const KIND: PacketKind = PacketKind::PlayServerboundAttack;
    fn write(&self, out: &mut Vec<u8>, _: ProtocolVersion) -> Result<()> {
        out.put_varint(self.entity_id);
        Ok(())
    }
    fn read(r: &mut Reader<'_>, _: ProtocolVersion) -> Result<Self> {
        Ok(Self {
            entity_id: r.varint()?,
        })
    }
}

/// `minecraft:spectate_entity` (26.1, 26.2) / `minecraft:spectator_action` (26.3+): a
/// spectator's left click, which older clients send as an attack.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SpectateEntity {
    /// `None` (26.2+) = clicked into the air.
    pub entity_id: Option<i32>,
}

impl Packet for SpectateEntity {
    const KIND: PacketKind = PacketKind::PlayServerboundSpectateEntity;
    fn kind_for(v: ProtocolVersion) -> PacketKind {
        if v >= V777 {
            PacketKind::PlayServerboundSpectatorAction
        } else {
            PacketKind::PlayServerboundSpectateEntity
        }
    }
    fn write(&self, out: &mut Vec<u8>, v: ProtocolVersion) -> Result<()> {
        match self.entity_id {
            Some(id) if v < V776 => out.put_varint(id),
            Some(id) => out.put_varint(id.wrapping_add(1)),
            None if v < V776 => return Err(ProtoError::NotInVersion("spectating nothing")),
            None => out.put_varint(0),
        }
        Ok(())
    }
    fn read(r: &mut Reader<'_>, v: ProtocolVersion) -> Result<Self> {
        let id = r.varint()?;
        Ok(Self {
            entity_id: match id {
                0 if v >= V776 => None,
                _ if v >= V776 => Some(id.wrapping_sub(1)),
                _ => Some(id),
            },
        })
    }
}

/// `minecraft:damage_event`: hurt animation, sound and tilt direction for an entity.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DamageEvent {
    pub entity_id: i32,
    /// `minecraft:damage_type` registry id.
    pub source_type: i32,
    pub cause: Option<i32>,
    pub direct: Option<i32>,
    pub position: Option<[f64; 3]>,
}

impl Packet for DamageEvent {
    const KIND: PacketKind = PacketKind::PlayClientboundDamageEvent;
    fn write(&self, out: &mut Vec<u8>, _: ProtocolVersion) -> Result<()> {
        out.put_varint(self.entity_id);
        out.put_varint(self.source_type);
        out.put_varint(self.cause.map_or(0, |c| c + 1));
        out.put_varint(self.direct.map_or(0, |c| c + 1));
        out.put_bool(self.position.is_some());
        if let Some(p) = self.position {
            p.iter().for_each(|c| out.put_f64(*c));
        }
        Ok(())
    }
    fn read(r: &mut Reader<'_>, _: ProtocolVersion) -> Result<Self> {
        let entity_id = r.varint()?;
        let source_type = r.varint()?;
        let opt = |v: i32| if v == 0 { None } else { Some(v - 1) };
        let cause = opt(r.varint()?);
        let direct = opt(r.varint()?);
        let position = if r.bool()? {
            Some([r.f64()?, r.f64()?, r.f64()?])
        } else {
            None
        };
        Ok(Self {
            entity_id,
            source_type,
            cause,
            direct,
            position,
        })
    }
}

/// `minecraft:entity_event` (3 = death animation, 2 = hurt (legacy), 35 = totem, ...).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EntityEvent {
    pub entity_id: i32,
    pub event: i8,
}

impl Packet for EntityEvent {
    const KIND: PacketKind = PacketKind::PlayClientboundEntityEvent;
    fn write(&self, out: &mut Vec<u8>, _: ProtocolVersion) -> Result<()> {
        out.put_i32(self.entity_id);
        out.put_i8(self.event);
        Ok(())
    }
    fn read(r: &mut Reader<'_>, _: ProtocolVersion) -> Result<Self> {
        Ok(Self {
            entity_id: r.i32()?,
            event: r.i8()?,
        })
    }
}

/// `minecraft:player_combat_kill`: opens the death screen with a message.
#[derive(Clone, Debug, PartialEq)]
pub struct PlayerCombatKill {
    pub player_id: i32,
    pub message: Tag,
}

impl Packet for PlayerCombatKill {
    const KIND: PacketKind = PacketKind::PlayClientboundPlayerCombatKill;
    fn write(&self, out: &mut Vec<u8>, _: ProtocolVersion) -> Result<()> {
        out.put_varint(self.player_id);
        put_nbt(out, Some(&self.message));
        Ok(())
    }
    fn read(r: &mut Reader<'_>, _: ProtocolVersion) -> Result<Self> {
        Ok(Self {
            player_id: r.varint()?,
            message: r.nbt()?.ok_or(ProtoError::Invalid("no message".into()))?,
        })
    }
}

/// `minecraft:client_command`: 0 = respawn, 1 = request statistics, 2 = request game rules (26.1+).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClientCommand(pub i32);

impl Packet for ClientCommand {
    const KIND: PacketKind = PacketKind::PlayServerboundClientCommand;
    fn write(&self, out: &mut Vec<u8>, _: ProtocolVersion) -> Result<()> {
        out.put_varint(self.0);
        Ok(())
    }
    fn read(r: &mut Reader<'_>, _: ProtocolVersion) -> Result<Self> {
        Ok(Self(r.varint()?))
    }
}

/// One attribute of `update_attributes`.
#[derive(Clone, Debug, PartialEq)]
pub struct AttributeSnapshot {
    /// 1.20.5+: `minecraft:attribute` registry id.
    pub id: i32,
    /// 1.20.3/4: attribute name (`minecraft:generic.attack_speed`).
    pub name: String,
    pub base: f64,
    /// (modifier id, amount, operation 0-2). Ids are sent as UUIDs before 1.21.
    pub modifiers: Vec<(String, f64, u8)>,
}

/// Stable UUID for a modifier id (1.20.3-1.20.6 send UUIDs).
fn modifier_uuid(id: &str) -> u128 {
    // `LivingEntity.SPEED_MODIFIER_SPRINTING_UUID`: the client adds and removes this one itself.
    if id == "minecraft:sprinting" {
        return 0x662A_6B8D_DA3E_4C1C_8813_96EA_6097_278D;
    }
    // `SPEED_MODIFIER_POWDER_SNOW_UUID`: the same for freezing.
    if id == "minecraft:powder_snow" {
        return 0x1EAF_83FF_7207_4596_B37A_D7A0_7B3E_C4CE;
    }
    let mut a: u64 = 0xcbf2_9ce4_8422_2325;
    let mut b: u64 = 0x8422_2325_cbf2_9ce4;
    for byte in id.bytes() {
        a = (a ^ byte as u64).wrapping_mul(0x0100_0000_01b3);
        b = (b ^ byte as u64).wrapping_mul(0x0000_0100_0000_01b3 ^ 0x9e37);
    }
    ((a as u128) << 64) | b as u128
}

/// `minecraft:update_attributes`
#[derive(Clone, Debug, PartialEq)]
pub struct UpdateAttributes {
    pub entity_id: i32,
    pub attributes: Vec<AttributeSnapshot>,
}

impl Packet for UpdateAttributes {
    const KIND: PacketKind = PacketKind::PlayClientboundUpdateAttributes;
    fn write(&self, out: &mut Vec<u8>, v: ProtocolVersion) -> Result<()> {
        out.put_varint(self.entity_id);
        out.put_varint(self.attributes.len() as i32);
        for a in &self.attributes {
            if v >= V766 {
                out.put_varint(a.id);
            } else {
                out.put_string(&a.name);
            }
            out.put_f64(a.base);
            out.put_varint(a.modifiers.len() as i32);
            for (id, amount, op) in &a.modifiers {
                if v >= V767 {
                    out.put_string(id);
                } else {
                    // A UUID read off the wire is stored as its string form; keep it exact
                    // instead of re-hashing, while symbolic ids keep their stable hash.
                    let uuid = uuid::Uuid::parse_str(id)
                        .unwrap_or_else(|_| uuid::Uuid::from_u128(modifier_uuid(id)));
                    out.put_uuid(uuid);
                }
                out.put_f64(*amount);
                out.put_u8(*op);
            }
        }
        Ok(())
    }
    fn read(r: &mut Reader<'_>, v: ProtocolVersion) -> Result<Self> {
        let entity_id = r.varint()?;
        let n = r.len(1024)?;
        let mut attributes = Vec::with_capacity(n);
        for _ in 0..n {
            let (id, name) = if v >= V766 {
                (r.varint()?, String::new())
            } else {
                (0, r.string(32767)?)
            };
            let base = r.f64()?;
            let m = r.len(1024)?;
            let mut modifiers = Vec::with_capacity(m);
            for _ in 0..m {
                let mid = if v >= V767 {
                    r.string(32767)?
                } else {
                    r.uuid()?.to_string()
                };
                modifiers.push((mid, r.f64()?, r.u8()?));
            }
            attributes.push(AttributeSnapshot {
                id,
                name,
                base,
                modifiers,
            });
        }
        Ok(Self {
            entity_id,
            attributes,
        })
    }
}

/// `minecraft:update_mob_effect`
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UpdateMobEffect {
    pub entity_id: i32,
    /// `minecraft:mob_effect` registry id.
    pub effect: i32,
    pub amplifier: i32,
    /// Ticks; -1 = infinite.
    pub duration: i32,
    /// 0x01 ambient, 0x02 particles visible, 0x04 icon, 0x08 blend.
    pub flags: u8,
}

impl Packet for UpdateMobEffect {
    const KIND: PacketKind = PacketKind::PlayClientboundUpdateMobEffect;
    fn write(&self, out: &mut Vec<u8>, v: ProtocolVersion) -> Result<()> {
        out.put_varint(self.entity_id);
        out.put_varint(self.effect);
        if v >= V766 {
            out.put_varint(self.amplifier);
        } else {
            out.put_i8(self.amplifier as i8);
        }
        out.put_varint(self.duration);
        out.put_u8(self.flags);
        if v < V766 {
            out.put_bool(false); // no factor data
        }
        Ok(())
    }
    fn read(r: &mut Reader<'_>, v: ProtocolVersion) -> Result<Self> {
        let entity_id = r.varint()?;
        let effect = r.varint()?;
        let amplifier = if v >= V766 { r.varint()? } else { r.i8()? as i32 };
        let duration = r.varint()?;
        let flags = r.u8()?;
        if v < V766 && r.bool()? {
            r.nbt()?;
        }
        Ok(Self {
            entity_id,
            effect,
            amplifier,
            duration,
            flags,
        })
    }
}

/// `minecraft:remove_mob_effect`
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RemoveMobEffect {
    pub entity_id: i32,
    pub effect: i32,
}

impl Packet for RemoveMobEffect {
    const KIND: PacketKind = PacketKind::PlayClientboundRemoveMobEffect;
    fn write(&self, out: &mut Vec<u8>, _: ProtocolVersion) -> Result<()> {
        out.put_varint(self.entity_id);
        out.put_varint(self.effect);
        Ok(())
    }
    fn read(r: &mut Reader<'_>, _: ProtocolVersion) -> Result<Self> {
        Ok(Self {
            entity_id: r.varint()?,
            effect: r.varint()?,
        })
    }
}

/// `minecraft:cooldown`: an item (before 1.21.2) or cooldown group (1.21.2+) is unusable.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cooldown {
    /// Protocol item id (before 1.21.2).
    pub item: i32,
    /// Cooldown group, usually the item id (1.21.2+).
    pub group: String,
    pub ticks: i32,
}

impl Packet for Cooldown {
    const KIND: PacketKind = PacketKind::PlayClientboundCooldown;
    fn write(&self, out: &mut Vec<u8>, v: ProtocolVersion) -> Result<()> {
        if v >= V768 {
            out.put_string(&self.group);
        } else {
            out.put_varint(self.item);
        }
        out.put_varint(self.ticks);
        Ok(())
    }
    fn read(r: &mut Reader<'_>, v: ProtocolVersion) -> Result<Self> {
        let (item, group) = if v >= V768 {
            (0, r.identifier()?)
        } else {
            (r.varint()?, String::new())
        };
        Ok(Self {
            item,
            group,
            ticks: r.varint()?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn attribute_modifier_uuids_round_trip_before_v767() {
        let wire_uuid = uuid::Uuid::from_u128(0x0123_4567_89ab_cdef_fedc_ba98_7654_3210);
        for v in [V765, V766] {
            let mut raw = Vec::new();
            raw.put_varint(42);
            raw.put_varint(1);
            if v >= V766 {
                raw.put_varint(5);
            } else {
                raw.put_string("minecraft:generic.movement_speed");
            }
            raw.put_f64(0.1);
            raw.put_varint(1);
            raw.put_uuid(wire_uuid);
            raw.put_f64(0.25);
            raw.put_u8(0);
            let decoded = UpdateAttributes::read(&mut Reader::new(&raw), v).unwrap();
            assert_eq!(decoded.attributes[0].modifiers[0].0, wire_uuid.to_string());
            let mut out = Vec::new();
            decoded.write(&mut out, v).unwrap();
            assert_eq!(out, raw, "v={v:?}");
        }
    }

    #[test]
    fn symbolic_attribute_modifier_ids_keep_their_stable_uuid() {
        let packet = UpdateAttributes {
            entity_id: 7,
            attributes: vec![AttributeSnapshot {
                id: 0,
                name: "minecraft:generic.movement_speed".into(),
                base: 0.1,
                modifiers: vec![("sprint_bonus".into(), 0.3, 2)],
            }],
        };
        let mut out = Vec::new();
        packet.write(&mut out, V765).unwrap();
        let decoded = UpdateAttributes::read(&mut Reader::new(&out), V765).unwrap();
        assert_eq!(
            decoded.attributes[0].modifiers[0].0,
            uuid::Uuid::from_u128(modifier_uuid("sprint_bonus")).to_string()
        );
        let mut again = Vec::new();
        decoded.write(&mut again, V765).unwrap();
        assert_eq!(again, out);
    }
}
