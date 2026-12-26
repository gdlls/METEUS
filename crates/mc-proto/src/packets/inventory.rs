//! Play-state packets for inventories, menus and block interaction.
//!
//! Item stacks: the server sends [`WireStack`]s whose component data is already encoded for
//! the target protocol by the item layer (`meteus-sim::item`); this module only frames them.
//! Stacks from clients arrive as [`ClientStack`]: 1.21.5+ clicks carry hashes (always
//! decodable); older full stacks are decodable unless they carry data components, which only
//! the item layer understands — those make the containing list [`Decoded::Unknown`] and the
//! server resynchronizes, exactly like a hash mismatch.

use super::Packet;
use crate::ProtocolVersion::{self, *};
use crate::buf::{ProtoError, Reader, Result, Writer, put_nbt};
use crate::ids::PacketKind;
use mc_nbt::Tag;
use mc_types::BlockPos;

/// A server item stack encoded for one protocol.
#[derive(Clone, Debug, PartialEq)]
pub struct WireStack {
    /// Protocol item id.
    pub id: i32,
    pub count: i32,
    /// 1.20.5+: the component patch (VarInt added count, VarInt removed count, entries).
    /// 1.20.3/4: the item's NBT tag in network form (empty = no tag).
    pub data: Vec<u8>,
}

pub fn put_slot(out: &mut Vec<u8>, s: Option<&WireStack>, v: ProtocolVersion) {
    match s.filter(|s| s.count > 0) {
        None => {
            if v >= V766 {
                out.put_varint(0);
            } else {
                out.put_bool(false);
            }
        }
        Some(s) => {
            if v >= V766 {
                out.put_varint(s.count);
                out.put_varint(s.id);
                if s.data.is_empty() {
                    out.put_slice(&[0, 0]);
                } else {
                    out.put_slice(&s.data);
                }
            } else {
                out.put_bool(true);
                out.put_varint(s.id);
                out.put_i8(s.count as i8);
                if s.data.is_empty() {
                    out.put_u8(0);
                } else {
                    out.put_slice(&s.data);
                }
            }
        }
    }
}

/// `ItemStackTemplate`: the form of stacks inside item components since 26.1 (id, count,
/// patch). Older protocols nest whole stacks.
pub fn put_template(out: &mut Vec<u8>, s: &WireStack, v: ProtocolVersion) {
    if v < ProtocolVersion::V775 {
        return put_slot(out, Some(s), v);
    }
    out.put_varint(s.id);
    out.put_varint(s.count);
    if s.data.is_empty() {
        out.put_slice(&[0, 0]);
    } else {
        out.put_slice(&s.data);
    }
}

/// Component patch of a stack sent by a client.
#[derive(Clone, Debug, PartialEq)]
pub enum ClientPatch {
    None,
    /// 1.20.3/4 item NBT.
    Nbt(Tag),
    /// 1.21.5+ hashed patch: (component type id, CRC32C hash) and removed type ids.
    Hashed {
        added: Vec<(i32, i32)>,
        removed: Vec<i32>,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub enum ClientStack {
    Empty,
    Item { id: i32, count: i32, patch: ClientPatch },
}

/// A client list that may contain stacks this layer cannot decode.
#[derive(Clone, Debug, PartialEq)]
pub enum Decoded<T> {
    Known(T),
    Unknown,
}

/// Full (non-hashed) stack: `Err(Unknown)` when it carries 1.20.5+ components.
fn read_full_stack(r: &mut Reader<'_>, v: ProtocolVersion) -> Result<std::result::Result<ClientStack, ()>> {
    if v >= V766 {
        let count = r.varint()?;
        if count <= 0 {
            return Ok(Ok(ClientStack::Empty));
        }
        let id = r.varint()?;
        let (added, removed) = (r.varint()?, r.varint()?);
        if added != 0 || removed != 0 {
            return Ok(Err(()));
        }
        Ok(Ok(ClientStack::Item {
            id,
            count,
            patch: ClientPatch::None,
        }))
    } else {
        if !r.bool()? {
            return Ok(Ok(ClientStack::Empty));
        }
        let id = r.varint()?;
        let count = r.i8()? as i32;
        let patch = match r.nbt()? {
            Some(t) => ClientPatch::Nbt(t),
            None => ClientPatch::None,
        };
        Ok(Ok(ClientStack::Item { id, count, patch }))
    }
}

fn write_full_stack(out: &mut Vec<u8>, s: &ClientStack, v: ProtocolVersion) {
    match s {
        ClientStack::Empty => put_slot(out, None, v),
        ClientStack::Item { id, count, patch } => {
            let data = match patch {
                ClientPatch::Nbt(t) if v < V766 => {
                    let mut d = Vec::new();
                    put_nbt(&mut d, Some(t));
                    d
                }
                _ => Vec::new(),
            };
            put_slot(
                out,
                Some(&WireStack {
                    id: *id,
                    count: *count,
                    data,
                }),
                v,
            );
        }
    }
}

fn read_hashed_stack(r: &mut Reader<'_>) -> Result<ClientStack> {
    if !r.bool()? {
        return Ok(ClientStack::Empty);
    }
    let id = r.varint()?;
    let count = r.varint()?;
    let n = r.len(256)?;
    let mut added = Vec::with_capacity(n);
    for _ in 0..n {
        added.push((r.varint()?, r.i32()?));
    }
    let n = r.len(256)?;
    let mut removed = Vec::with_capacity(n);
    for _ in 0..n {
        removed.push(r.varint()?);
    }
    Ok(ClientStack::Item {
        id,
        count,
        patch: ClientPatch::Hashed { added, removed },
    })
}

fn write_hashed_stack(out: &mut Vec<u8>, s: &ClientStack) {
    match s {
        ClientStack::Empty => out.put_bool(false),
        ClientStack::Item { id, count, patch } => {
            out.put_bool(true);
            out.put_varint(*id);
            out.put_varint(*count);
            let (added, removed): (&[(i32, i32)], &[i32]) = match patch {
                ClientPatch::Hashed { added, removed } => (added, removed),
                _ => (&[], &[]),
            };
            out.put_varint(added.len() as i32);
            for (t, h) in added {
                out.put_varint(*t);
                out.put_i32(*h);
            }
            out.put_varint(removed.len() as i32);
            for t in removed {
                out.put_varint(*t);
            }
        }
    }
}

/// Container ids: a byte before 1.21.2, a VarInt since.
fn put_container_id(out: &mut Vec<u8>, id: i32, v: ProtocolVersion) {
    if v >= V768 {
        out.put_varint(id);
    } else {
        out.put_u8(id as u8);
    }
}

fn read_container_id(r: &mut Reader<'_>, v: ProtocolVersion) -> Result<i32> {
    if v >= V768 { r.varint() } else { Ok(r.i8()? as i32) }
}

// ------------------------------------------------------------------ clientbound

/// `minecraft:container_set_content`
#[derive(Clone, Debug, PartialEq)]
pub struct ContainerSetContent {
    pub container_id: i32,
    pub state_id: i32,
    pub items: Vec<Option<WireStack>>,
    pub carried: Option<WireStack>,
}

impl Packet for ContainerSetContent {
    const KIND: PacketKind = PacketKind::PlayClientboundContainerSetContent;
    fn write(&self, out: &mut Vec<u8>, v: ProtocolVersion) -> Result<()> {
        put_container_id(out, self.container_id, v);
        out.put_varint(self.state_id);
        out.put_varint(self.items.len() as i32);
        for i in &self.items {
            put_slot(out, i.as_ref(), v);
        }
        put_slot(out, self.carried.as_ref(), v);
        Ok(())
    }
    fn read(_: &mut Reader<'_>, _: ProtocolVersion) -> Result<Self> {
        Err(ProtoError::Invalid(
            "container_set_content: server stacks are write-only here".into(),
        ))
    }
}

/// `minecraft:container_set_slot` (container -1 / slot -1 = cursor before 1.21.2).
#[derive(Clone, Debug, PartialEq)]
pub struct ContainerSetSlot {
    pub container_id: i32,
    pub state_id: i32,
    pub slot: i16,
    pub item: Option<WireStack>,
}

impl Packet for ContainerSetSlot {
    const KIND: PacketKind = PacketKind::PlayClientboundContainerSetSlot;
    fn write(&self, out: &mut Vec<u8>, v: ProtocolVersion) -> Result<()> {
        put_container_id(out, self.container_id, v);
        out.put_varint(self.state_id);
        out.put_i16(self.slot);
        put_slot(out, self.item.as_ref(), v);
        Ok(())
    }
    fn read(_: &mut Reader<'_>, _: ProtocolVersion) -> Result<Self> {
        Err(ProtoError::Invalid("container_set_slot: write-only".into()))
    }
}

/// `minecraft:set_cursor_item` (1.21.2+).
#[derive(Clone, Debug, PartialEq)]
pub struct SetCursorItem(pub Option<WireStack>);

impl Packet for SetCursorItem {
    const KIND: PacketKind = PacketKind::PlayClientboundSetCursorItem;
    fn write(&self, out: &mut Vec<u8>, v: ProtocolVersion) -> Result<()> {
        put_slot(out, self.0.as_ref(), v);
        Ok(())
    }
    fn read(_: &mut Reader<'_>, _: ProtocolVersion) -> Result<Self> {
        Err(ProtoError::Invalid("set_cursor_item: write-only".into()))
    }
}

/// `minecraft:set_player_inventory` (1.21.2+): inventory index (0-8 hotbar, 9-35 main,
/// 36-39 armor, 40 offhand).
#[derive(Clone, Debug, PartialEq)]
pub struct SetPlayerInventory {
    pub slot: i32,
    pub item: Option<WireStack>,
}

impl Packet for SetPlayerInventory {
    const KIND: PacketKind = PacketKind::PlayClientboundSetPlayerInventory;
    fn write(&self, out: &mut Vec<u8>, v: ProtocolVersion) -> Result<()> {
        out.put_varint(self.slot);
        put_slot(out, self.item.as_ref(), v);
        Ok(())
    }
    fn read(_: &mut Reader<'_>, _: ProtocolVersion) -> Result<Self> {
        Err(ProtoError::Invalid("set_player_inventory: write-only".into()))
    }
}

/// `minecraft:set_held_slot` (1.21.2+, VarInt) / `minecraft:set_carried_item` (byte).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SetHeldSlot(pub i32);

impl Packet for SetHeldSlot {
    const KIND: PacketKind = PacketKind::PlayClientboundSetHeldSlot;
    fn kind_for(v: ProtocolVersion) -> PacketKind {
        if v >= V768 {
            PacketKind::PlayClientboundSetHeldSlot
        } else {
            PacketKind::PlayClientboundSetCarriedItem
        }
    }
    fn write(&self, out: &mut Vec<u8>, v: ProtocolVersion) -> Result<()> {
        if v >= V768 {
            out.put_varint(self.0);
        } else {
            out.put_u8(self.0 as u8);
        }
        Ok(())
    }
    fn read(r: &mut Reader<'_>, v: ProtocolVersion) -> Result<Self> {
        Ok(Self(if v >= V768 { r.varint()? } else { r.i8()? as i32 }))
    }
}

/// `minecraft:open_screen`
#[derive(Clone, Debug, PartialEq)]
pub struct OpenScreen {
    pub container_id: i32,
    /// `minecraft:menu` registry id.
    pub menu: i32,
    pub title: Tag,
}

impl Packet for OpenScreen {
    const KIND: PacketKind = PacketKind::PlayClientboundOpenScreen;
    fn write(&self, out: &mut Vec<u8>, _: ProtocolVersion) -> Result<()> {
        out.put_varint(self.container_id);
        out.put_varint(self.menu);
        put_nbt(out, Some(&self.title));
        Ok(())
    }
    fn read(r: &mut Reader<'_>, _: ProtocolVersion) -> Result<Self> {
        Ok(Self {
            container_id: r.varint()?,
            menu: r.varint()?,
            title: r
                .nbt()?
                .ok_or(ProtoError::Invalid("open_screen without title".into()))?,
        })
    }
}

/// `minecraft:container_close`, both directions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ContainerCloseOut(pub i32);

impl Packet for ContainerCloseOut {
    const KIND: PacketKind = PacketKind::PlayClientboundContainerClose;
    fn write(&self, out: &mut Vec<u8>, v: ProtocolVersion) -> Result<()> {
        put_container_id(out, self.0, v);
        Ok(())
    }
    fn read(r: &mut Reader<'_>, v: ProtocolVersion) -> Result<Self> {
        Ok(Self(if v >= V768 { r.varint()? } else { r.u8()? as i32 }))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ContainerCloseIn(pub i32);

impl Packet for ContainerCloseIn {
    const KIND: PacketKind = PacketKind::PlayServerboundContainerClose;
    fn write(&self, out: &mut Vec<u8>, v: ProtocolVersion) -> Result<()> {
        put_container_id(out, self.0, v);
        Ok(())
    }
    fn read(r: &mut Reader<'_>, v: ProtocolVersion) -> Result<Self> {
        Ok(Self(if v >= V768 { r.varint()? } else { r.u8()? as i32 }))
    }
}

/// `minecraft:container_set_data`
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ContainerSetData {
    pub container_id: i32,
    pub id: i16,
    pub value: i16,
}

impl Packet for ContainerSetData {
    const KIND: PacketKind = PacketKind::PlayClientboundContainerSetData;
    fn write(&self, out: &mut Vec<u8>, v: ProtocolVersion) -> Result<()> {
        put_container_id(out, self.container_id, v);
        out.put_i16(self.id);
        out.put_i16(self.value);
        Ok(())
    }
    fn read(r: &mut Reader<'_>, v: ProtocolVersion) -> Result<Self> {
        Ok(Self {
            container_id: if v >= V768 { r.varint()? } else { r.u8()? as i32 },
            id: r.i16()?,
            value: r.i16()?,
        })
    }
}

/// `minecraft:block_changed_ack`
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BlockChangedAck(pub i32);

impl Packet for BlockChangedAck {
    const KIND: PacketKind = PacketKind::PlayClientboundBlockChangedAck;
    fn write(&self, out: &mut Vec<u8>, _: ProtocolVersion) -> Result<()> {
        out.put_varint(self.0);
        Ok(())
    }
    fn read(r: &mut Reader<'_>, _: ProtocolVersion) -> Result<Self> {
        Ok(Self(r.varint()?))
    }
}

/// `minecraft:block_update`
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BlockUpdate {
    pub pos: BlockPos,
    /// Protocol block state id.
    pub state: i32,
}

impl Packet for BlockUpdate {
    const KIND: PacketKind = PacketKind::PlayClientboundBlockUpdate;
    fn write(&self, out: &mut Vec<u8>, _: ProtocolVersion) -> Result<()> {
        out.put_block_pos(self.pos);
        out.put_varint(self.state);
        Ok(())
    }
    fn read(r: &mut Reader<'_>, _: ProtocolVersion) -> Result<Self> {
        Ok(Self {
            pos: r.block_pos()?,
            state: r.varint()?,
        })
    }
}

// ------------------------------------------------------------------ serverbound

/// `ClickType`
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClickType {
    Pickup,
    QuickMove,
    Swap,
    Clone,
    Throw,
    QuickCraft,
    PickupAll,
}

impl ClickType {
    const ALL: [ClickType; 7] = [
        ClickType::Pickup,
        ClickType::QuickMove,
        ClickType::Swap,
        ClickType::Clone,
        ClickType::Throw,
        ClickType::QuickCraft,
        ClickType::PickupAll,
    ];
}

/// `minecraft:container_click`
#[derive(Clone, Debug, PartialEq)]
pub struct ContainerClick {
    pub container_id: i32,
    pub state_id: i32,
    pub slot: i16,
    pub button: i8,
    pub click: ClickType,
    pub changed: Decoded<Vec<(i16, ClientStack)>>,
    pub carried: Decoded<ClientStack>,
}

impl Packet for ContainerClick {
    const KIND: PacketKind = PacketKind::PlayServerboundContainerClick;
    fn write(&self, out: &mut Vec<u8>, v: ProtocolVersion) -> Result<()> {
        put_container_id(out, self.container_id, v);
        out.put_varint(self.state_id);
        out.put_i16(self.slot);
        out.put_i8(self.button);
        out.put_varint(ClickType::ALL.iter().position(|c| *c == self.click).unwrap_or(0) as i32);
        let changed: &[(i16, ClientStack)] = match &self.changed {
            Decoded::Known(c) => c,
            Decoded::Unknown => &[],
        };
        out.put_varint(changed.len() as i32);
        for (slot, s) in changed {
            out.put_i16(*slot);
            if v >= V770 {
                write_hashed_stack(out, s);
            } else {
                write_full_stack(out, s, v);
            }
        }
        let carried = match &self.carried {
            Decoded::Known(c) => c.clone(),
            Decoded::Unknown => ClientStack::Empty,
        };
        if v >= V770 {
            write_hashed_stack(out, &carried);
        } else {
            write_full_stack(out, &carried, v);
        }
        Ok(())
    }
    fn read(r: &mut Reader<'_>, v: ProtocolVersion) -> Result<Self> {
        let container_id = read_container_id(r, v)?;
        let state_id = r.varint()?;
        let slot = r.i16()?;
        let button = r.i8()?;
        let c = r.varint()?;
        let click = *ClickType::ALL
            .get(c as usize)
            .ok_or_else(|| ProtoError::Invalid(format!("click type {c}")))?;
        let n = r.len(128)?;
        let mut list = Vec::with_capacity(n);
        if v >= V770 {
            for _ in 0..n {
                list.push((r.i16()?, read_hashed_stack(r)?));
            }
            let carried = read_hashed_stack(r)?;
            return Ok(Self {
                container_id,
                state_id,
                slot,
                button,
                click,
                changed: Decoded::Known(list),
                carried: Decoded::Known(carried),
            });
        }
        for _ in 0..n {
            let s = r.i16()?;
            match read_full_stack(r, v)? {
                Ok(st) => list.push((s, st)),
                Err(()) => {
                    // The rest cannot be framed; the server resynchronizes everything.
                    let _ = r.rest();
                    return Ok(Self {
                        container_id,
                        state_id,
                        slot,
                        button,
                        click,
                        changed: Decoded::Unknown,
                        carried: Decoded::Unknown,
                    });
                }
            }
        }
        let carried = match read_full_stack(r, v)? {
            Ok(s) => Decoded::Known(s),
            Err(()) => {
                let _ = r.rest();
                Decoded::Unknown
            }
        };
        Ok(Self {
            container_id,
            state_id,
            slot,
            button,
            click,
            changed: Decoded::Known(list),
            carried,
        })
    }
}

/// `minecraft:set_carried_item` (serverbound): selected hotbar slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SetCarriedItemIn(pub i16);

impl Packet for SetCarriedItemIn {
    const KIND: PacketKind = PacketKind::PlayServerboundSetCarriedItem;
    fn write(&self, out: &mut Vec<u8>, _: ProtocolVersion) -> Result<()> {
        out.put_i16(self.0);
        Ok(())
    }
    fn read(r: &mut Reader<'_>, _: ProtocolVersion) -> Result<Self> {
        Ok(Self(r.i16()?))
    }
}

/// `minecraft:set_creative_mode_slot`
#[derive(Clone, Debug, PartialEq)]
pub struct SetCreativeModeSlot {
    pub slot: i16,
    pub item: Decoded<ClientStack>,
}

impl Packet for SetCreativeModeSlot {
    const KIND: PacketKind = PacketKind::PlayServerboundSetCreativeModeSlot;
    fn write(&self, out: &mut Vec<u8>, v: ProtocolVersion) -> Result<()> {
        out.put_i16(self.slot);
        match &self.item {
            Decoded::Known(s) => write_full_stack(out, s, v),
            Decoded::Unknown => put_slot(out, None, v),
        }
        Ok(())
    }
    fn read(r: &mut Reader<'_>, v: ProtocolVersion) -> Result<Self> {
        let slot = r.i16()?;
        let item = match read_full_stack(r, v)? {
            Ok(s) => Decoded::Known(s),
            Err(()) => {
                let _ = r.rest();
                Decoded::Unknown
            }
        };
        Ok(Self { slot, item })
    }
}

/// `ServerboundPlayerActionPacket.Action`
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DigAction {
    StartDestroy,
    AbortDestroy,
    StopDestroy,
    DropAll,
    DropItem,
    ReleaseUseItem,
    SwapHands,
    /// 1.21.11 spear stab.
    Stab,
    /// 26.3+: the player now hits another face of the block being broken.
    ChangeDestroyDirection,
    /// 26.4+: the item in use was given up without the effect of releasing it.
    CancelUseItem,
}

impl DigAction {
    const ALL: [DigAction; 8] = [
        DigAction::StartDestroy,
        DigAction::AbortDestroy,
        DigAction::StopDestroy,
        DigAction::DropAll,
        DigAction::DropItem,
        DigAction::ReleaseUseItem,
        DigAction::SwapHands,
        DigAction::Stab,
    ];
    /// 26.3.
    const V777: [DigAction; 9] = [
        DigAction::StartDestroy,
        DigAction::ChangeDestroyDirection,
        DigAction::AbortDestroy,
        DigAction::StopDestroy,
        DigAction::DropAll,
        DigAction::DropItem,
        DigAction::ReleaseUseItem,
        DigAction::SwapHands,
        DigAction::Stab,
    ];
    /// 26.4+.
    const V778: [DigAction; 10] = [
        DigAction::StartDestroy,
        DigAction::ChangeDestroyDirection,
        DigAction::AbortDestroy,
        DigAction::StopDestroy,
        DigAction::DropAll,
        DigAction::DropItem,
        DigAction::ReleaseUseItem,
        DigAction::CancelUseItem,
        DigAction::SwapHands,
        DigAction::Stab,
    ];

    fn table(v: ProtocolVersion) -> &'static [DigAction] {
        match v {
            v if v >= V778 => &Self::V778,
            V777 => &Self::V777,
            v if v >= V774 => &Self::ALL,
            _ => &Self::ALL[..7],
        }
    }
}

/// `minecraft:player_action`
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlayerActionIn {
    pub action: DigAction,
    pub pos: BlockPos,
    /// `Direction` 3D data value (down, up, north, south, west, east).
    pub face: u8,
    pub sequence: i32,
}

impl Packet for PlayerActionIn {
    const KIND: PacketKind = PacketKind::PlayServerboundPlayerAction;
    fn write(&self, out: &mut Vec<u8>, v: ProtocolVersion) -> Result<()> {
        let action = DigAction::table(v).iter().position(|a| *a == self.action);
        out.put_varint(action.ok_or(ProtoError::NotInVersion("dig action"))? as i32);
        out.put_block_pos(self.pos);
        out.put_u8(self.face);
        out.put_varint(self.sequence);
        Ok(())
    }
    fn read(r: &mut Reader<'_>, v: ProtocolVersion) -> Result<Self> {
        let a = r.varint()?;
        let action = *DigAction::table(v)
            .get(a as usize)
            .ok_or_else(|| ProtoError::Invalid(format!("dig action {a}")))?;
        Ok(Self {
            action,
            pos: r.block_pos()?,
            face: r.u8()?,
            sequence: r.varint()?,
        })
    }
}

/// `minecraft:use_item_on`
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UseItemOn {
    /// 0 main hand, 1 off hand.
    pub hand: i32,
    pub pos: BlockPos,
    pub face: i32,
    /// Hit location relative to the block.
    pub cursor: [f32; 3],
    pub inside: bool,
    /// 1.21.2+.
    pub world_border_hit: bool,
    pub sequence: i32,
}

impl Packet for UseItemOn {
    const KIND: PacketKind = PacketKind::PlayServerboundUseItemOn;
    fn write(&self, out: &mut Vec<u8>, v: ProtocolVersion) -> Result<()> {
        out.put_varint(self.hand);
        out.put_block_pos(self.pos);
        out.put_varint(self.face);
        for c in self.cursor {
            out.put_f32(c);
        }
        out.put_bool(self.inside);
        if v >= V768 {
            out.put_bool(self.world_border_hit);
        }
        out.put_varint(self.sequence);
        Ok(())
    }
    fn read(r: &mut Reader<'_>, v: ProtocolVersion) -> Result<Self> {
        let hand = r.varint()?;
        let pos = r.block_pos()?;
        let face = r.varint()?;
        let cursor = [r.f32()?, r.f32()?, r.f32()?];
        let inside = r.bool()?;
        let world_border_hit = if v >= V768 { r.bool()? } else { false };
        Ok(Self {
            hand,
            pos,
            face,
            cursor,
            inside,
            world_border_hit,
            sequence: r.varint()?,
        })
    }
}

/// `minecraft:use_item` (rotation since 1.21).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UseItem {
    pub hand: i32,
    pub sequence: i32,
    pub yaw: f32,
    pub pitch: f32,
}

impl Packet for UseItem {
    const KIND: PacketKind = PacketKind::PlayServerboundUseItem;
    fn write(&self, out: &mut Vec<u8>, v: ProtocolVersion) -> Result<()> {
        out.put_varint(self.hand);
        out.put_varint(self.sequence);
        if v >= V767 {
            out.put_f32(self.yaw);
            out.put_f32(self.pitch);
        }
        Ok(())
    }
    fn read(r: &mut Reader<'_>, v: ProtocolVersion) -> Result<Self> {
        let hand = r.varint()?;
        let sequence = r.varint()?;
        let (yaw, pitch) = if v >= V767 {
            (r.f32()?, r.f32()?)
        } else {
            (0.0, 0.0)
        };
        Ok(Self {
            hand,
            sequence,
            yaw,
            pitch,
        })
    }
}

/// `minecraft:block_destruction`: crack stage 0-9 of a block someone is breaking (other
/// values remove it).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BlockDestruction {
    pub id: i32,
    pub pos: BlockPos,
    pub progress: i8,
}

impl Packet for BlockDestruction {
    const KIND: PacketKind = PacketKind::PlayClientboundBlockDestruction;
    fn write(&self, out: &mut Vec<u8>, _: ProtocolVersion) -> Result<()> {
        out.put_varint(self.id);
        out.put_block_pos(self.pos);
        out.put_i8(self.progress);
        Ok(())
    }
    fn read(r: &mut Reader<'_>, _: ProtocolVersion) -> Result<Self> {
        Ok(Self {
            id: r.varint()?,
            pos: r.block_pos()?,
            progress: r.i8()?,
        })
    }
}

/// `minecraft:section_blocks_update`: several changed blocks of one 16³ section.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SectionBlocksUpdate {
    /// Section coordinates.
    pub section: [i32; 3],
    /// (local x, y, z packed as `x << 8 | z << 4 | y`, protocol block state id).
    pub blocks: Vec<(u16, i32)>,
}

impl Packet for SectionBlocksUpdate {
    const KIND: PacketKind = PacketKind::PlayClientboundSectionBlocksUpdate;
    fn write(&self, out: &mut Vec<u8>, _: ProtocolVersion) -> Result<()> {
        let [x, y, z] = self.section;
        let packed =
            (((x as i64) & 0x3F_FFFF) << 42) | ((y as i64) & 0xF_FFFF) | (((z as i64) & 0x3F_FFFF) << 20);
        out.put_i64(packed);
        out.put_varint(self.blocks.len() as i32);
        for (pos, state) in &self.blocks {
            out.put_varlong(((*state as i64) << 12) | (*pos as i64 & 0xFFF));
        }
        Ok(())
    }
    fn read(r: &mut Reader<'_>, _: ProtocolVersion) -> Result<Self> {
        let p = r.i64()?;
        let section = [(p >> 42) as i32, (p << 44 >> 44) as i32, (p << 22 >> 42) as i32];
        let n = r.len(4096)?;
        let mut blocks = Vec::with_capacity(n);
        for _ in 0..n {
            let e = r.varlong()?;
            blocks.push(((e & 0xFFF) as u16, (e >> 12) as i32));
        }
        Ok(Self { section, blocks })
    }
}

/// `minecraft:set_equipment`: updates equipment slots shown for another living entity
/// (slots: 0=mainhand, 1=offhand, 2=feet, 3=legs, 4=chest, 5=head).
#[derive(Clone, Debug, PartialEq)]
pub struct SetEquipment {
    pub entity_id: i32,
    pub slots: Vec<(u8, Option<WireStack>)>,
}

impl Packet for SetEquipment {
    const KIND: PacketKind = PacketKind::PlayClientboundSetEquipment;
    fn write(&self, out: &mut Vec<u8>, v: ProtocolVersion) -> Result<()> {
        out.put_varint(self.entity_id);
        let len = self.slots.len();
        for (i, (slot, item)) in self.slots.iter().enumerate() {
            let byte = if i + 1 < len { *slot | 0x80 } else { *slot & 0x7F };
            out.put_u8(byte);
            put_slot(out, item.as_ref(), v);
        }
        Ok(())
    }
    fn read(_: &mut Reader<'_>, _: ProtocolVersion) -> Result<Self> {
        Err(ProtoError::Invalid("set_equipment: write-only".into()))
    }
}
