//! Play-state packets for the HUD: scoreboard objectives and scores, teams, the tab list
//! header/footer, boss bars, titles and the action bar.

use super::Packet;
use crate::ProtocolVersion::{self, *};
use crate::buf::{ProtoError, Reader, Result, Writer, put_nbt};
use crate::ids::PacketKind;
use mc_nbt::Tag;
use uuid::Uuid;

fn read_component(r: &mut Reader<'_>) -> Result<Tag> {
    r.nbt()?
        .ok_or(ProtoError::Invalid("missing text component".into()))
}

fn put_component(out: &mut Vec<u8>, t: &Tag) {
    put_nbt(out, Some(t));
}

fn read_opt_component(r: &mut Reader<'_>) -> Result<Option<Tag>> {
    if r.bool()? {
        Ok(Some(read_component(r)?))
    } else {
        Ok(None)
    }
}

fn put_opt_component(out: &mut Vec<u8>, t: &Option<Tag>) {
    out.put_bool(t.is_some());
    if let Some(t) = t {
        put_component(out, t);
    }
}

/// `NumberFormat` (1.20.3+): how a score's number is drawn.
#[derive(Clone, Debug, PartialEq)]
pub enum NumberFormat {
    Blank,
    /// A style compound applied to the number.
    Styled(Tag),
    /// Fixed text instead of the number.
    Fixed(Tag),
}

fn put_opt_number_format(out: &mut Vec<u8>, f: &Option<NumberFormat>) {
    out.put_bool(f.is_some());
    match f {
        None => {}
        Some(NumberFormat::Blank) => out.put_varint(0),
        Some(NumberFormat::Styled(t)) => {
            out.put_varint(1);
            put_nbt(out, Some(t));
        }
        Some(NumberFormat::Fixed(t)) => {
            out.put_varint(2);
            put_component(out, t);
        }
    }
}

fn read_opt_number_format(r: &mut Reader<'_>) -> Result<Option<NumberFormat>> {
    if !r.bool()? {
        return Ok(None);
    }
    Ok(Some(match r.varint()? {
        0 => NumberFormat::Blank,
        1 => NumberFormat::Styled(read_component(r)?),
        2 => NumberFormat::Fixed(read_component(r)?),
        n => return Err(ProtoError::Invalid(format!("number format {n}"))),
    }))
}

/// `set_objective` methods.
#[derive(Clone, Debug, PartialEq)]
pub enum ObjectiveAction {
    /// Create or update: display name, render type (0 integer, 1 hearts), number format.
    Set {
        create: bool,
        title: Tag,
        hearts: bool,
        format: Option<NumberFormat>,
    },
    Remove,
}

/// `minecraft:set_objective`
#[derive(Clone, Debug, PartialEq)]
pub struct SetObjective {
    pub name: String,
    pub action: ObjectiveAction,
}

impl Packet for SetObjective {
    const KIND: PacketKind = PacketKind::PlayClientboundSetObjective;
    fn write(&self, out: &mut Vec<u8>, _: ProtocolVersion) -> Result<()> {
        out.put_string(&self.name);
        match &self.action {
            ObjectiveAction::Remove => out.put_u8(1),
            ObjectiveAction::Set {
                create,
                title,
                hearts,
                format,
            } => {
                out.put_u8(if *create { 0 } else { 2 });
                put_component(out, title);
                out.put_varint(*hearts as i32);
                put_opt_number_format(out, format);
            }
        }
        Ok(())
    }
    fn read(r: &mut Reader<'_>, _: ProtocolVersion) -> Result<Self> {
        let name = r.string(32767)?;
        let action = match r.u8()? {
            1 => ObjectiveAction::Remove,
            m @ (0 | 2) => ObjectiveAction::Set {
                create: m == 0,
                title: read_component(r)?,
                hearts: r.varint()? == 1,
                format: read_opt_number_format(r)?,
            },
            m => return Err(ProtoError::Invalid(format!("objective method {m}"))),
        };
        Ok(Self { name, action })
    }
}

/// Display slots: 0 list, 1 sidebar, 2 below name, 3-18 team sidebars.
pub const SLOT_LIST: i32 = 0;
pub const SLOT_SIDEBAR: i32 = 1;
pub const SLOT_BELOW_NAME: i32 = 2;

/// `minecraft:set_display_objective` (empty name clears the slot).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SetDisplayObjective {
    pub slot: i32,
    pub objective: String,
}

impl Packet for SetDisplayObjective {
    const KIND: PacketKind = PacketKind::PlayClientboundSetDisplayObjective;
    fn write(&self, out: &mut Vec<u8>, _: ProtocolVersion) -> Result<()> {
        out.put_varint(self.slot);
        out.put_string(&self.objective);
        Ok(())
    }
    fn read(r: &mut Reader<'_>, _: ProtocolVersion) -> Result<Self> {
        Ok(Self {
            slot: r.varint()?,
            objective: r.string(32767)?,
        })
    }
}

/// `minecraft:set_score`
#[derive(Clone, Debug, PartialEq)]
pub struct SetScore {
    pub owner: String,
    pub objective: String,
    pub value: i32,
    pub display: Option<Tag>,
    pub format: Option<NumberFormat>,
}

impl Packet for SetScore {
    const KIND: PacketKind = PacketKind::PlayClientboundSetScore;
    fn write(&self, out: &mut Vec<u8>, _: ProtocolVersion) -> Result<()> {
        out.put_string(&self.owner);
        out.put_string(&self.objective);
        out.put_varint(self.value);
        put_opt_component(out, &self.display);
        put_opt_number_format(out, &self.format);
        Ok(())
    }
    fn read(r: &mut Reader<'_>, _: ProtocolVersion) -> Result<Self> {
        Ok(Self {
            owner: r.string(32767)?,
            objective: r.string(32767)?,
            value: r.varint()?,
            display: read_opt_component(r)?,
            format: read_opt_number_format(r)?,
        })
    }
}

/// `minecraft:reset_score` (`None` = every objective).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResetScore {
    pub owner: String,
    pub objective: Option<String>,
}

impl Packet for ResetScore {
    const KIND: PacketKind = PacketKind::PlayClientboundResetScore;
    fn write(&self, out: &mut Vec<u8>, _: ProtocolVersion) -> Result<()> {
        out.put_string(&self.owner);
        out.put_bool(self.objective.is_some());
        if let Some(o) = &self.objective {
            out.put_string(o);
        }
        Ok(())
    }
    fn read(r: &mut Reader<'_>, _: ProtocolVersion) -> Result<Self> {
        let owner = r.string(32767)?;
        let objective = if r.bool()? { Some(r.string(32767)?) } else { None };
        Ok(Self { owner, objective })
    }
}

/// `Team.Visibility` / `Team.CollisionRule` (same four shapes).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TeamRule {
    Always,
    Never,
    OtherTeams,
    OwnTeam,
}

impl TeamRule {
    const ALL: [TeamRule; 4] = [
        TeamRule::Always,
        TeamRule::Never,
        TeamRule::OtherTeams,
        TeamRule::OwnTeam,
    ];
    fn visibility_name(self) -> &'static str {
        ["always", "never", "hideForOtherTeams", "hideForOwnTeam"][self as usize]
    }
    fn collision_name(self) -> &'static str {
        ["always", "never", "pushOtherTeams", "pushOwnTeam"][self as usize]
    }
    /// Ids since 1.21.5, names before.
    fn write(self, out: &mut Vec<u8>, v: ProtocolVersion, collision: bool) {
        if v >= V770 {
            out.put_varint(self as i32);
        } else {
            out.put_string(if collision {
                self.collision_name()
            } else {
                self.visibility_name()
            });
        }
    }
    fn read(r: &mut Reader<'_>, v: ProtocolVersion, collision: bool) -> Result<Self> {
        if v >= V770 {
            let i = r.varint()?;
            return TeamRule::ALL
                .get(i as usize)
                .copied()
                .ok_or_else(|| ProtoError::Invalid(format!("team rule {i}")));
        }
        let s = r.string(40)?;
        TeamRule::ALL
            .into_iter()
            .find(|t| {
                s == if collision {
                    t.collision_name()
                } else {
                    t.visibility_name()
                }
            })
            .ok_or_else(|| ProtoError::Invalid(format!("team rule {s}")))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct TeamParams {
    pub display: Tag,
    /// 0x01 friendly fire, 0x02 see invisible teammates.
    pub options: u8,
    pub nametag: TeamRule,
    pub collision: TeamRule,
    /// `ChatFormatting` ordinal (21 = reset / none).
    pub color: i32,
    pub prefix: Tag,
    pub suffix: Tag,
}

#[derive(Clone, Debug, PartialEq)]
pub enum TeamAction {
    Add(TeamParams, Vec<String>),
    Remove,
    Update(TeamParams),
    Join(Vec<String>),
    Leave(Vec<String>),
}

/// `minecraft:set_player_team`
#[derive(Clone, Debug, PartialEq)]
pub struct SetPlayerTeam {
    pub name: String,
    pub action: TeamAction,
}

impl Packet for SetPlayerTeam {
    const KIND: PacketKind = PacketKind::PlayClientboundSetPlayerTeam;
    fn write(&self, out: &mut Vec<u8>, v: ProtocolVersion) -> Result<()> {
        out.put_string(&self.name);
        let params = |out: &mut Vec<u8>, p: &TeamParams| {
            put_component(out, &p.display);
            if v >= V776 {
                put_component(out, &p.prefix);
                put_component(out, &p.suffix);
                p.nametag.write(out, v, false);
                p.collision.write(out, v, true);
                // Only the 16 real colors are left; anything else is "no color".
                let color = Some(p.color).filter(|c| (0..16).contains(c));
                out.put_bool(color.is_some());
                if let Some(c) = color {
                    out.put_varint(c);
                }
                out.put_u8(p.options);
                return;
            }
            out.put_u8(p.options);
            p.nametag.write(out, v, false);
            p.collision.write(out, v, true);
            out.put_varint(p.color);
            put_component(out, &p.prefix);
            put_component(out, &p.suffix);
        };
        let players = |out: &mut Vec<u8>, list: &[String]| {
            out.put_varint(list.len() as i32);
            for p in list {
                out.put_string(p);
            }
        };
        match &self.action {
            TeamAction::Add(p, list) => {
                out.put_u8(0);
                params(out, p);
                players(out, list);
            }
            TeamAction::Remove => out.put_u8(1),
            TeamAction::Update(p) => {
                out.put_u8(2);
                params(out, p);
            }
            TeamAction::Join(list) => {
                out.put_u8(3);
                players(out, list);
            }
            TeamAction::Leave(list) => {
                out.put_u8(4);
                players(out, list);
            }
        }
        Ok(())
    }
    fn read(r: &mut Reader<'_>, v: ProtocolVersion) -> Result<Self> {
        let name = r.string(32767)?;
        let method = r.u8()?;
        let params = |r: &mut Reader<'_>| -> Result<TeamParams> {
            if v >= V776 {
                let display = read_component(r)?;
                let prefix = read_component(r)?;
                let suffix = read_component(r)?;
                return Ok(TeamParams {
                    display,
                    prefix,
                    suffix,
                    nametag: TeamRule::read(r, v, false)?,
                    collision: TeamRule::read(r, v, true)?,
                    color: r.option(|r| r.varint())?.unwrap_or(21),
                    options: r.u8()?,
                });
            }
            Ok(TeamParams {
                display: read_component(r)?,
                options: r.u8()?,
                nametag: TeamRule::read(r, v, false)?,
                collision: TeamRule::read(r, v, true)?,
                color: r.varint()?,
                prefix: read_component(r)?,
                suffix: read_component(r)?,
            })
        };
        let players = |r: &mut Reader<'_>| -> Result<Vec<String>> {
            let n = r.len(1 << 16)?;
            (0..n).map(|_| r.string(32767)).collect()
        };
        let action = match method {
            0 => {
                let p = params(r)?;
                TeamAction::Add(p, players(r)?)
            }
            1 => TeamAction::Remove,
            2 => TeamAction::Update(params(r)?),
            3 => TeamAction::Join(players(r)?),
            4 => TeamAction::Leave(players(r)?),
            m => return Err(ProtoError::Invalid(format!("team method {m}"))),
        };
        Ok(Self { name, action })
    }
}

/// `minecraft:tab_list`: header and footer.
#[derive(Clone, Debug, PartialEq)]
pub struct TabList {
    pub header: Tag,
    pub footer: Tag,
}

impl Packet for TabList {
    const KIND: PacketKind = PacketKind::PlayClientboundTabList;
    fn write(&self, out: &mut Vec<u8>, _: ProtocolVersion) -> Result<()> {
        put_component(out, &self.header);
        put_component(out, &self.footer);
        Ok(())
    }
    fn read(r: &mut Reader<'_>, _: ProtocolVersion) -> Result<Self> {
        Ok(Self {
            header: read_component(r)?,
            footer: read_component(r)?,
        })
    }
}

/// `BossEvent` operations.
#[derive(Clone, Debug, PartialEq)]
pub enum BossAction {
    /// Title, progress, color (pink, blue, red, green, yellow, purple, white), overlay
    /// (progress, notched 6/10/12/20), flags (darken sky 1, music 2, fog 4).
    Add {
        title: Tag,
        progress: f32,
        color: i32,
        overlay: i32,
        flags: u8,
    },
    Remove,
    Progress(f32),
    Title(Tag),
    Style {
        color: i32,
        overlay: i32,
    },
    Flags(u8),
}

/// `minecraft:boss_event`
#[derive(Clone, Debug, PartialEq)]
pub struct BossEvent {
    pub id: Uuid,
    pub action: BossAction,
}

impl Packet for BossEvent {
    const KIND: PacketKind = PacketKind::PlayClientboundBossEvent;
    fn write(&self, out: &mut Vec<u8>, _: ProtocolVersion) -> Result<()> {
        out.put_uuid(self.id);
        match &self.action {
            BossAction::Add {
                title,
                progress,
                color,
                overlay,
                flags,
            } => {
                out.put_varint(0);
                put_component(out, title);
                out.put_f32(*progress);
                out.put_varint(*color);
                out.put_varint(*overlay);
                out.put_u8(*flags);
            }
            BossAction::Remove => out.put_varint(1),
            BossAction::Progress(p) => {
                out.put_varint(2);
                out.put_f32(*p);
            }
            BossAction::Title(t) => {
                out.put_varint(3);
                put_component(out, t);
            }
            BossAction::Style { color, overlay } => {
                out.put_varint(4);
                out.put_varint(*color);
                out.put_varint(*overlay);
            }
            BossAction::Flags(f) => {
                out.put_varint(5);
                out.put_u8(*f);
            }
        }
        Ok(())
    }
    fn read(r: &mut Reader<'_>, _: ProtocolVersion) -> Result<Self> {
        let id = r.uuid()?;
        let action = match r.varint()? {
            0 => BossAction::Add {
                title: read_component(r)?,
                progress: r.f32()?,
                color: r.varint()?,
                overlay: r.varint()?,
                flags: r.u8()?,
            },
            1 => BossAction::Remove,
            2 => BossAction::Progress(r.f32()?),
            3 => BossAction::Title(read_component(r)?),
            4 => BossAction::Style {
                color: r.varint()?,
                overlay: r.varint()?,
            },
            5 => BossAction::Flags(r.u8()?),
            n => return Err(ProtoError::Invalid(format!("boss event {n}"))),
        };
        Ok(Self { id, action })
    }
}

macro_rules! component_packet {
    ($name:ident, $kind:ident, $doc:literal) => {
        #[doc = $doc]
        #[derive(Clone, Debug, PartialEq)]
        pub struct $name(pub Tag);

        impl Packet for $name {
            const KIND: PacketKind = PacketKind::$kind;
            fn write(&self, out: &mut Vec<u8>, _: ProtocolVersion) -> Result<()> {
                put_component(out, &self.0);
                Ok(())
            }
            fn read(r: &mut Reader<'_>, _: ProtocolVersion) -> Result<Self> {
                Ok(Self(read_component(r)?))
            }
        }
    };
}

component_packet!(
    SetTitleText,
    PlayClientboundSetTitleText,
    "`minecraft:set_title_text`"
);
component_packet!(
    SetSubtitleText,
    PlayClientboundSetSubtitleText,
    "`minecraft:set_subtitle_text`"
);
component_packet!(
    SetActionBarText,
    PlayClientboundSetActionBarText,
    "`minecraft:set_action_bar_text`"
);

/// `minecraft:set_titles_animation` (ticks).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SetTitlesAnimation {
    pub fade_in: i32,
    pub stay: i32,
    pub fade_out: i32,
}

impl Packet for SetTitlesAnimation {
    const KIND: PacketKind = PacketKind::PlayClientboundSetTitlesAnimation;
    fn write(&self, out: &mut Vec<u8>, _: ProtocolVersion) -> Result<()> {
        out.put_i32(self.fade_in);
        out.put_i32(self.stay);
        out.put_i32(self.fade_out);
        Ok(())
    }
    fn read(r: &mut Reader<'_>, _: ProtocolVersion) -> Result<Self> {
        Ok(Self {
            fade_in: r.i32()?,
            stay: r.i32()?,
            fade_out: r.i32()?,
        })
    }
}

/// `minecraft:clear_titles` (`reset` also restores the default times).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClearTitles {
    pub reset: bool,
}

impl Packet for ClearTitles {
    const KIND: PacketKind = PacketKind::PlayClientboundClearTitles;
    fn write(&self, out: &mut Vec<u8>, _: ProtocolVersion) -> Result<()> {
        out.put_bool(self.reset);
        Ok(())
    }
    fn read(r: &mut Reader<'_>, _: ProtocolVersion) -> Result<Self> {
        Ok(Self { reset: r.bool()? })
    }
}

/// `minecraft:initialize_border` (`ClientboundInitializeBorderPacket`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InitializeBorder {
    pub center_x: f64,
    pub center_z: f64,
    pub old_size: f64,
    pub new_size: f64,
    pub lerp_time: i64,
    pub absolute_max_size: i32,
    pub warning_blocks: i32,
    pub warning_time: i32,
}

impl Packet for InitializeBorder {
    const KIND: PacketKind = PacketKind::PlayClientboundInitializeBorder;
    fn write(&self, out: &mut Vec<u8>, _: ProtocolVersion) -> Result<()> {
        out.put_f64(self.center_x);
        out.put_f64(self.center_z);
        out.put_f64(self.old_size);
        out.put_f64(self.new_size);
        out.put_varlong(self.lerp_time);
        out.put_varint(self.absolute_max_size);
        out.put_varint(self.warning_blocks);
        out.put_varint(self.warning_time);
        Ok(())
    }
    fn read(r: &mut Reader<'_>, _: ProtocolVersion) -> Result<Self> {
        Ok(Self {
            center_x: r.f64()?,
            center_z: r.f64()?,
            old_size: r.f64()?,
            new_size: r.f64()?,
            lerp_time: r.varlong()?,
            absolute_max_size: r.varint()?,
            warning_blocks: r.varint()?,
            warning_time: r.varint()?,
        })
    }
}

/// `minecraft:show_dialog` (`1.21.6+`, inline holder NBT).
#[derive(Clone, Debug, PartialEq)]
pub struct ShowDialog {
    pub dialog: Tag,
}

impl Packet for ShowDialog {
    const KIND: PacketKind = PacketKind::PlayClientboundShowDialog;
    fn write(&self, out: &mut Vec<u8>, _: ProtocolVersion) -> Result<()> {
        out.put_varint(0);
        put_nbt(out, Some(&self.dialog));
        Ok(())
    }
    fn read(r: &mut Reader<'_>, _: ProtocolVersion) -> Result<Self> {
        let _holder_kind = r.varint()?;
        let dialog = read_component(r)?;
        Ok(Self { dialog })
    }
}

/// `minecraft:clear_dialog` (`1.21.6+`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClearDialog;

impl Packet for ClearDialog {
    const KIND: PacketKind = PacketKind::PlayClientboundClearDialog;
    fn write(&self, _: &mut Vec<u8>, _: ProtocolVersion) -> Result<()> {
        Ok(())
    }
    fn read(_: &mut Reader<'_>, _: ProtocolVersion) -> Result<Self> {
        Ok(Self)
    }
}
