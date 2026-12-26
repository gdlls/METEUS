//! Client-visible virtual entities for `pvp_lobby`:
//! - Full-body skinned NPCs (`minecraft:mannequin` on 1.21.9+ / fake `minecraft:player` on 1.20.4–1.21.8),
//!   including per-viewer self-skin for the Stats NPC (`STATS`).
//! - Title (`2.4x`) & online-count (`1.0x`) `TextDisplay` holograms + `1.0 x 2.0` `Interaction` hitbox.
//! - 4 interactive 15-line Leaderboard `TextDisplay` holograms (`0.9x`) + `2.2 x 5.05` `Interaction` hitbox.

use crate::lobby::{PvpLeaderboard, PvpNpcKind};
use crate::network::context;
use crate::ranked::{KitRating, OverallRating, Tier, TierPolicy};
use mc_proto::ProtocolVersion;
use mc_proto::buf::Writer;
use mc_proto::packets::login::{GameProfile, Property};
use mc_proto::packets::play::{
    AddEntity, DataEntry, DataValue, PlayerInfoEntry, PlayerInfoRemove, PlayerInfoUpdate, RemoveEntities,
    RotateHead, SetEntityData, info_action,
};
use mc_text::Component;
use mc_text::minimessage::parse as mini;
use meteus_sim::instance::Instance;
use std::collections::{HashMap, HashSet};
use uuid::Uuid;

const LINE_COUNT: usize = 15;
const LB_BASE_Y_OFFSET: f64 = 1.8;
const LB_LINE_SPACING: f64 = 0.25;
const LB_TEXT_SCALE: f32 = 0.9;
const SEPARATOR: &str = "<dark_gray>────────────</dark_gray>";

struct SignedSkin {
    uuid: Uuid,
    name: &'static str,
    textures: &'static str,
    signature: &'static str,
}

fn fixed_skin(kind: PvpNpcKind) -> Option<SignedSkin> {
    match kind {
        PvpNpcKind::FieldFight => Some(SignedSkin {
            uuid: Uuid::from_u128(0x4308cd22_935e_493f_9c6f_36693c56ad68),
            name: "DES_346",
            textures: "ewogICJ0aW1lc3RhbXAiIDogMTc5Njg5Nzg2Njg4NywKICAicHJvZmlsZUlkIiA6ICI0MzA4Y2QyMjkzNWU0OTNmOWM2ZjM2NjkzYzU2YWQ2OCIsCiAgInByb2ZpbGVOYW1lIiA6ICJERVNfMzQ2IiwKICAic2lnbmF0dXJlUmVxdWlyZWQiIDogdHJ1ZSwKICAidGV4dHVyZXMiIDogewogICAgIlNLSU4iIDogewogICAgICAidXJsIiA6ICJodHRwOi8vdGV4dHVyZXMubWluZWNyYWZ0Lm5ldC90ZXh0dXJlLzdhMWI1MzljNzcxNzZhODE1ODhkOTU4NTEyYmNiM2YzMTYwYzc4N2JiY2ZjNzM2NzZjNjVlZWJlMjRjZjE4N2EiCiAgICB9LAogICAgIkNBUEUiIDogewogICAgICAidXJsIiA6ICJodHRwOi8vdGV4dHVyZXMubWluZWNyYWZ0Lm5ldC90ZXh0dXJlLzFkZTIxNDE5MDA5ZGI0ODM5MDBkYTYyOThhMWU2Y2JmOWYxYmMxNTIzYTBkY2RjMTYyNjNmYWIxNTA2OTNlZGQiCiAgICB9CiAgfQp9",
            signature: "pHi9Vru2r/jowUNjo3KvxBEKC9g7my1kJDV8b8ovkHvlqp2oSAPg62QdVIp4ChFZD1DoGd4InZEkCCdcBMOr0K7h8xHEn+lb6ldvuY2RS1KnmvRP0kbN4cF1i+zlaOYRoCgsApfvONRYO1MthKhy4jC5+vzDYec7Fd2lTVx6PPUzmOhvHF85MNasMZcZoXK1tJyoxicxrmzHLNDBCraYAmH8ef+K4S6NwKmn/jr6CJASxYKI0thcRxf6RuGk+c7PiYtoQE02X1R2pdg6BeJ9vXDMpjCr6ZKoAg2KJL8xIjIGqIeWK0z6E9uzAxh+kUpW6ECrv5uyW+0LbqAyN6s9G+DTR7hhQdRJHQEHgP4qH6HHlM4ANFZkkLkxqMiGoUIOuanJO2aCUK4KVd+fLnRteLbgGxsCiXnVTY6KkzZ3n/B5B6UnC1oM/8rWZ/3i4+n3tBYmK8dRcXVxPXwlGYbRLK/NYGWhlWUGpkko+vZtrkdE56hotkpDyjH7M0lxX/OjT6rKJokYgwkKI8vLA1/umD5ez02+Q3/C4DtvQBnk5L+aFJupaQxA//v2DwKq4tK5TI5XFxz8/Vr+94A8E/8AMkv+Z2yxMuAugjqPglJc6Q03CrlaTxL2IHtNgRzF7WVWLcLHhkrxVg+1NYJiGn3hFPg8ABQiBIy0O5uEFTlZz6M=",
        }),
        PvpNpcKind::Ranked => Some(SignedSkin {
            uuid: Uuid::from_u128(0x216340cd_20fd_468c_bd5a_3de6c55e8bcc),
            name: "venhit",
            textures: "ewogICJ0aW1lc3RhbXAiIDogMTc5Njg5Nzg2NzMwMSwKICAicHJvZmlsZUlkIiA6ICIyMTYzNDBjZDIwZmQ0NjhjYmQ1YTNkZTZjNTVlOGJjYyIsCiAgInByb2ZpbGVOYW1lIiA6ICJ2ZW5oaXQiLAogICJzaWduYXR1cmVSZXF1aXJlZCIgOiB0cnVlLAogICJ0ZXh0dXJlcyIgOiB7CiAgICAiU0tJTiIgOiB7CiAgICAgICJ1cmwiIDogImh0dHA6Ly90ZXh0dXJlcy5taW5lY3JhZnQubmV0L3RleHR1cmUvOGMwZWQ0MTZiOGUwMzAyMzA2YjA5ODc4MmUxNjM5NmRhZWY4NDI5NjdhMmRiNTJlMjQ1ZjNhYjExMWJkNTU2NSIsCiAgICAgICJtZXRhZGF0YSIgOiB7CiAgICAgICAgIm1vZGVsIiA6ICJzbGltIgogICAgICB9CiAgICB9CiAgfQp9",
            signature: "XpBbe0ZoYf5c0uvbGP275zbdPbDbilAe0odQ81Wdao5/dNBvCoqjtwOFoIa2ePbLL1Dkd4c3Em+PvzOaxTd4k5o9SGo24bzFqkBIX/8nOzpEKcxJ7/GjAsJkWe2qaCDNc+4lFMO80NblvzlkDzw4jCiMHYjJ+CQFhI9Br0yFnTRWExELCgpSkk9Rviz6ae6hSu/yOLuJoBCDkJUkAMnrFG85n4SewMJ79QwzExTD/3AfsvDn6sgP9auK3bAPc8ghmzBOk8vSJNno+zKRbpHfC+ODqjxlrNQId7Suacqs/xoDbQkVCTHKtj1QKS8JHmRzhAM7dWzQqnJLxc5K+qzcpkvm9lJs8lPPSwoE2xB1kefMKZ4ZLdI6ptTtOvlM/Oi4R/Vlxuzlq5+HT3w/+aU89XiZwACzuQAdV6ewxQ1FGViqwz36/RYZjnvudXw0HJ1g3IlZC/x6n0TrsaBjp3ySV2TNWg2Db0FpYy1Rhrg5aJs5qBpnrduJCCjHxh6hSY0jC4zHU9JegWH0+fIoC4EcuOmPOHPQz+Jke9x53fVuRPCvJOKIE7/p422/gWRBLdzC1Cmwg+py8T5UQg72abPPtJ2qi1F5NTgurxmnBq/dvC84TL4/i8zMuN9sRIZmPuT8bIRkjqkSPnqyRwsFCYuBy/hC6S+9jMOn3HI5r5Lds6I=",
        }),
        PvpNpcKind::Ffa => Some(SignedSkin {
            uuid: Uuid::from_u128(0xcfa89f8f_b08d_4e66_8bec_4b800fb963fa),
            name: "NoName_kr",
            textures: "ewogICJ0aW1lc3RhbXAiIDogMTc5Njg5Nzg2NzgzMywKICAicHJvZmlsZUlkIiA6ICJjZmE4OWY4ZmIwOGQ0ZTY2OGJlYzRiODAwZmI5NjNmYSIsCiAgInByb2ZpbGVOYW1lIiA6ICJOb05hbWVfa3IiLAogICJzaWduYXR1cmVSZXF1aXJlZCIgOiB0cnVlLAogICJ0ZXh0dXJlcyIgOiB7CiAgICAiU0tJTiIgOiB7CiAgICAgICJ1cmwiIDogImh0dHA6Ly90ZXh0dXJlcy5taW5lY3JhZnQubmV0L3RleHR1cmUvYmNhZjk5ZTU1MTRiMzI4ZDQ0NzNkNWYyNmEwZDVhNDM2NjhmZjU3OGVkNmVjYzY2N2I5YjQyMDJjYjM3OTQzIgogICAgfQogIH0KfQ==",
            signature: "UhMSQhTNOtpf73emSryNODWoiMGdXSmc9OxhDrHFMwAmkIWJDcJINiJjKN1w2tpyIvYH2mf/V10I13EVrzZNZryRGiOZscSRdLZMRelLFO4RbZidMU4y5VyaEbQGBFP99KP+ijcmq+HLxybULCsU4VHzeFW4SD7VR2u2x1XmG3aMB1KG+2FRZXWKyALaCTNysn9KSbb+NEOL2OFLmMpGgfnfxgj5/S+1FIkIQxTYqP32dkk62D9/1lBtzY2b2CnyiEU9MrJLrRSW0Yee5xUcaCY+X3I5M04QfGpwrRJfH7dZHCvC0yEWXFwj9vPo/VG+iJck4rJGL30SNWSP/1Gh/U2+u/OtUAXUr0LFdnm3+Rv4YAHZimw+ZYm4S34dino7R9jbmjQA803hWZXgApxqqEL4i5K965HMtHjRFoLnNzXJ67rhLHzAQsxVomDl6wPVEvsHCXqK0wiYF4q36oI4ytRMvJ+mr+Ap/RRtkqNjCx5GGe7Tr1ze2JosuJnHXdNQMhgBBNlhtoGrSHMkgc4/tCtjIBT5rPisexHhhhDCYV7qlRpxFGJ0OA1l1O5hfqmop9IGxhJa5EiE2B+vUdSDp5Llx00+aLZbsmh2np9qn7Tl4BKOtHufsqQCvdSHM+fPf3I9KR4q9Z7UDwQBYuYqCGjEiJSS0YvWjnHhkxLpIQ4=",
        }),
        PvpNpcKind::Pot => Some(SignedSkin {
            uuid: Uuid::from_u128(0x9180a8d7_eaae_4302_8d73_61ce61214c74),
            name: "terry_taner",
            textures: "ewogICJ0aW1lc3RhbXAiIDogMTc5Njg5Nzg2ODc1NCwKICAicHJvZmlsZUlkIiA6ICI5MTgwYThkN2VhYWU0MzAyOGQ3MzYxY2U2MTIxNGM3NCIsCiAgInByb2ZpbGVOYW1lIiA6ICJ0ZXJyeV90YW5lciIsCiAgInNpZ25hdHVyZVJlcXVpcmVkIiA6IHRydWUsCiAgInRleHR1cmVzIiA6IHsKICAgICJTS0lOIiA6IHsKICAgICAgInVybCIgOiAiaHR0cDovL3RleHR1cmVzLm1pbmVjcmFmdC5uZXQvdGV4dHVyZS9lMjFlNGUxN2QyZjAwMzFkMmI1MjFiNjQ3NDFhYWEyNzZlZmU4NWU4OTgzM2UwMGE3YTdhOTQ0N2M5MjA4NmVhIgogICAgfSwKICAgICJDQVBFIiA6IHsKICAgICAgInVybCIgOiAiaHR0cDovL3RleHR1cmVzLm1pbmVjcmFmdC5uZXQvdGV4dHVyZS8yMzQwYzBlMDNkZDI0YTExYjE1YThiMzNjMmE3ZTllMzJhYmIyMDUxYjI0ODFkMGJhN2RlZmQ2MzVjYTdhOTMzIgogICAgfQogIH0KfQ==",
            signature: "pCExbUjdhM8AFAjvzWxvvIRDBXUGE5QYy8sUoTmgXxik91JFFiZ4k7X5h4MPwhf9zM7Pij6tQtUi1nmK11aMoGzslRbrvQBCxPSCqIG9Lx2FLHJW/lgu1Z2EhTIGx9DhTMSUH4uUfn2gzHcctgOjVoYvrUtCrPQM6ZasEZq6xla/OFRlrGr8gw5y0L4sJ9Dy6xzt6Owg4qbIPHRVK1Rn1c9GadZXGc4gycnu2lHOx1DQO4i6dnJRRyfYklYhKVX4aYcd5T0WMm8FH0JJ2F4cFgriuHU41ZIvmI7/UKGIciwHdXYg7I9l6vwZX/QcdweQp4g+xj0vW/xGiJ0F0CPgw55B3okPdMLXRcrc0j7uTUh1AA2P1yXQd+TchaoFvejpxsjL9/S2sMegOqXC5mjnpU9wb8q2WXRnnp8JTtGG+JSBPQ+/NvUj5jupBCgn+Bl7LbXgIYFrJDWJibZmKdTOiiux5DpGRe9hbqfBLl9s2Othl+tR/62LKDx2Bws5ZeIY1P6P3+ujuxIIXVBFOz5mnxjhofV4nGCVnxh6p0OQkoH6r5Sip4rjIIY9DUX+ELZe60M9maW+FFYxGd8ySTb3BsvIowvanJ/uvKIqia5n5NsOS5/8LWY7ODYYgHQxQGCjyrlIyqVEL6uzbcXu7x+0RCuwklO7UlRmHpL85b8ooSo=",
        }),
        PvpNpcKind::Underwater => Some(SignedSkin {
            uuid: Uuid::from_u128(0x0e098853_82ca_49e9_8152_6c6995cc2af0),
            name: "R1oe",
            textures: "ewogICJ0aW1lc3RhbXAiIDogMTc5Njg5Nzg2OTI2MCwKICAicHJvZmlsZUlkIiA6ICIwZTA5ODg1MzgyY2E0OWU5ODE1MjZjNjk5NWNjMmFmMCIsCiAgInByb2ZpbGVOYW1lIiA6ICJSMW9lIiwKICAic2lnbmF0dXJlUmVxdWlyZWQiIDogdHJ1ZSwKICAidGV4dHVyZXMiIDogewogICAgIlNLSU4iIDogewogICAgICAidXJsIiA6ICJodHRwOi8vdGV4dHVyZXMubWluZWNyYWZ0Lm5ldC90ZXh0dXJlLzVmMTk1MmEzMjVjNTdmODM1ZjQyNzkwNWEwYmJjZjExNzdmMGI1OGY2ZGY5MTIxNjJiYjUxOGJhM2Y5NWI1NDQiLAogICAgICAibWV0YWRhdGEiIDogewogICAgICAgICJtb2RlbCIgOiAic2xpbSIKICAgICAgfQogICAgfQogIH0KfQ==",
            signature: "tvUrtKNcMBU7JTgzvqXbpDXqi9TKjvfaTBbE/ltP0+F5yNcorwEwMQa07vnP4ob/hmZUnNJn5dmuttiG8Ag2ESqbQOpwVYZU8Dt2bcSCFYnRKkA6AR+vv9XE9nFzwlJ0VsD3+5o7C59b8I3SWYHMBT2FFZjEXRxEOi1f0iLUVidAFluERJ5R9Zk5IADyf3d/qtlkH7vJxBYF/HIYsYCMFcKuavEJtZNdcNjrOOVeA3tUkxncjPGcn+f/Qe/3uKs2o7QOt0EH1Ea5+EO1Xf+5BFn6/MrJrqNfM3sk+GNNE2QnfHbq96lfXWUNXyFdzsuE2+ycUcjojJZ1OeagskZJOtVhGBvcKKMvjtR8y8hmm1eF0eewHC8V1Nxikj1o4fZiTONVrYFRM70fhKJEXAyPPoItxTislZAwbDCyFpZmnf6N5qf7wiCICGeU0OFMIsZhwKVL0U6cvUFbtxXuUKiyMizjpSjxTyiDoPJYZb4g9zHnn7/cnoRJWIDznf595/ei/2pfbII6H8WUASBRfIJu00n56Dms0oHqJ6AVx2ljwVDnxtsoK9zSiJrfCEBr5gwIYk7+/Ldo2wXSPeVZedrF0yCjHjqzXkpNGsaOGDS+Db63K8FzkKljFHzYA0mpBu//aVg/gPchg9djxIfksBDIinV/okDQz3B3gD6KMJXBtho=",
        }),
        PvpNpcKind::Stats => None,
    }
}

fn pack_degrees(deg: f32) -> u8 {
    ((deg.rem_euclid(360.0) * 256.0 / 360.0).round() as u32 & 0xFF) as u8
}

fn escape_mm(s: &str) -> String {
    s.replace('\\', "\\\\").replace('<', "\\<")
}

fn vec3_serializer(v: ProtocolVersion) -> i32 {
    if v >= ProtocolVersion::V774 {
        35
    } else if v >= ProtocolVersion::V773 {
        34
    } else if v >= ProtocolVersion::V770 {
        33
    } else if v >= ProtocolVersion::V766 {
        29
    } else {
        26
    }
}

fn resolvable_profile_serializer(v: ProtocolVersion) -> i32 {
    if v >= ProtocolVersion::V774 { 37 } else { 36 }
}

fn encode_resolvable_profile(profile: &GameProfile) -> Vec<u8> {
    let mut out = Vec::with_capacity(128);
    // ResolvableProfile.Static = true (Either.left)
    out.put_bool(true);
    profile.write(&mut out);
    // No texture, cape, elytra, or model overrides (4 empty optionals)
    out.extend([0; 4]);
    out
}

fn npc_uuid(kind: PvpNpcKind, viewer: Option<Uuid>) -> Uuid {
    let base = match kind {
        PvpNpcKind::FieldFight => 1u128,
        PvpNpcKind::Ranked => 2,
        PvpNpcKind::Ffa => 3,
        PvpNpcKind::Pot => 4,
        PvpNpcKind::Underwater => 5,
        PvpNpcKind::Stats => 6,
    };
    let v_bits = viewer.map_or(0, |u| u.as_u128() & 0xffff_ffff_ffff_ffff);
    let raw = ((base << 96) | 0x4d45_544e_5043_0000_0000_0000_0000u128) ^ v_bits;
    Uuid::from_u128((raw & !(0xf000 << 64) & !(0xc000 << 48)) | (0x3000 << 64) | (0x8000 << 48))
}

#[derive(Clone, Debug)]
pub struct NpcEntitySlot {
    pub kind: PvpNpcKind,
    pub body_id: i32,
    pub title_id: i32,
    pub count_id: i32,
    pub interact_id: i32,
    pub last_count: usize,
}

#[derive(Clone, Debug)]
pub struct LeaderboardEntitySlot {
    pub id: String,
    pub interact_id: i32,
    pub line_ids: [i32; LINE_COUNT],
    pub last_lines: Vec<Component>,
}

/// Manages client-visible virtual NPCs and Leaderboard holograms for `pvp_lobby`.
#[derive(Debug, Default)]
pub struct LobbyVisuals {
    pub npcs: Vec<NpcEntitySlot>,
    pub leaderboards: Vec<LeaderboardEntitySlot>,
    pub entity_to_npc: HashMap<i32, PvpNpcKind>,
    pub entity_to_lb: HashMap<i32, String>,
    pub spawned_for: HashSet<Uuid>,
    pub fake_players_unlisted_at: HashMap<Uuid, Vec<(Uuid, u64)>>,
}

impl LobbyVisuals {
    pub fn init(
        &mut self,
        base_id: i32,
        npcs: &HashMap<PvpNpcKind, i32>,
        leaderboards: &HashMap<String, i32>,
    ) {
        self.npcs.clear();
        self.leaderboards.clear();
        self.entity_to_npc.clear();
        self.entity_to_lb.clear();

        let mut next = base_id;
        let mut alloc = || {
            let id = next;
            next += 1;
            id
        };

        for kind in PvpNpcKind::ALL {
            let interact_id = *npcs.get(&kind).unwrap_or(&base_id);
            let interact_id = if npcs.contains_key(&kind) {
                interact_id
            } else {
                alloc()
            };
            let body_id = alloc();
            let title_id = alloc();
            let count_id = alloc();
            for eid in [interact_id, body_id, title_id, count_id] {
                self.entity_to_npc.insert(eid, kind);
            }
            self.npcs.push(NpcEntitySlot {
                kind,
                body_id,
                title_id,
                count_id,
                interact_id,
                last_count: usize::MAX,
            });
        }

        for id in ["kills", "streak", "category_rating", "overall_rating"] {
            let interact_id = *leaderboards.get(id).unwrap_or(&0);
            let interact_id = if interact_id != 0 { interact_id } else { alloc() };
            self.entity_to_lb.insert(interact_id, id.to_owned());
            let mut line_ids = [0i32; LINE_COUNT];
            for slot in &mut line_ids {
                let eid = alloc();
                *slot = eid;
                self.entity_to_lb.insert(eid, id.to_owned());
            }
            self.leaderboards.push(LeaderboardEntitySlot {
                id: id.to_owned(),
                interact_id,
                line_ids,
                last_lines: Vec::new(),
            });
        }
    }

    pub fn despawn_for(&mut self, inst: &Instance, viewer: Uuid) {
        self.spawned_for.remove(&viewer);
        self.fake_players_unlisted_at.remove(&viewer);
        let mut ids = Vec::new();
        for n in &self.npcs {
            ids.extend([n.body_id, n.title_id, n.count_id, n.interact_id]);
        }
        for lb in &self.leaderboards {
            ids.push(lb.interact_id);
            ids.extend(lb.line_ids);
        }
        if !ids.is_empty() {
            inst.send_packet_to(viewer, &RemoveEntities(ids));
        }
    }

    pub fn spawn_all_for(
        &mut self,
        inst: &Instance,
        viewer: Uuid,
        npc_counts: &HashMap<PvpNpcKind, usize>,
        lb_lines: &HashMap<String, Vec<Component>>,
    ) {
        let Some(v) = inst.player_version(viewer) else {
            return;
        };
        if !self.spawned_for.insert(viewer) {
            self.despawn_for(inst, viewer);
            self.spawned_for.insert(viewer);
        }

        for slot in &mut self.npcs {
            let count = *npc_counts.get(&slot.kind).unwrap_or(&0);
            slot.last_count = count;
            spawn_npc_for_viewer(inst, viewer, v, slot, count, &mut self.fake_players_unlisted_at);
        }

        for lb in &mut self.leaderboards {
            let Some(pos) = leaderboard_pos(&lb.id) else {
                continue;
            };
            let lines = lb_lines.get(&lb.id).cloned().unwrap_or_default();
            spawn_lb_for_viewer(inst, viewer, v, lb, pos, &lines);
            if lb.last_lines.is_empty() {
                lb.last_lines = lines;
            }
        }
    }

    /// Refreshes changed NPC online-count TextDisplays and Leaderboard lines.
    pub fn tick_sync(
        &mut self,
        inst: &Instance,
        npc_counts: &HashMap<PvpNpcKind, usize>,
        lb_lines: &HashMap<String, Vec<Component>>,
        update_npcs: bool,
        update_lbs: bool,
    ) {
        // Remove legacy tab entries shortly after spawn (lets client fetch skin first).
        let now_tick = inst.ticks();
        for (viewer, entries) in &mut self.fake_players_unlisted_at {
            let mut remove_uuids = Vec::new();
            entries.retain(|(u, at)| {
                if now_tick >= *at {
                    remove_uuids.push(*u);
                    false
                } else {
                    true
                }
            });
            if !remove_uuids.is_empty() {
                inst.send_packet_to(*viewer, &PlayerInfoRemove(remove_uuids));
            }
        }
        // Drop viewers with nothing left to unlist so the lobby tick can skip `tick_sync`.
        self.fake_players_unlisted_at
            .retain(|_, entries| !entries.is_empty());

        if update_npcs {
            for slot in &mut self.npcs {
                let count = *npc_counts.get(&slot.kind).unwrap_or(&0);
                if count != slot.last_count {
                    slot.last_count = count;
                    let text = slot.kind.subtitle_component(count);
                    for viewer in &self.spawned_for {
                        if let Some(v) = inst.player_version(*viewer) {
                            inst.send_packet_to(
                                *viewer,
                                &SetEntityData {
                                    entity_id: slot.count_id,
                                    entries: vec![text_entry(v, &text)],
                                },
                            );
                        }
                    }
                }
            }
        }

        if update_lbs {
            for lb in &mut self.leaderboards {
                let Some(next) = lb_lines.get(&lb.id) else {
                    continue;
                };
                for (i, line) in next.iter().take(LINE_COUNT).enumerate() {
                    if lb.last_lines.get(i) != Some(line) {
                        for viewer in &self.spawned_for {
                            if let Some(v) = inst.player_version(*viewer) {
                                inst.send_packet_to(
                                    *viewer,
                                    &SetEntityData {
                                        entity_id: lb.line_ids[i],
                                        entries: vec![text_entry(v, line)],
                                    },
                                );
                            }
                        }
                    }
                }
                lb.last_lines = next.clone();
            }
        }
    }
}

fn spawn_npc_for_viewer(
    inst: &Instance,
    viewer: Uuid,
    v: ProtocolVersion,
    slot: &NpcEntitySlot,
    count: usize,
    pending_remove: &mut HashMap<Uuid, Vec<(Uuid, u64)>>,
) {
    let (pos, yaw) = slot.kind.default_pos();
    let yaw_byte = pack_degrees(yaw);

    // Build GameProfile (signed skin for fixed NPCs, viewer's own profile for Stats NPC).
    let profile = if let Some(s) = fixed_skin(slot.kind) {
        GameProfile {
            id: s.uuid,
            name: s.name.to_owned(),
            properties: vec![Property {
                name: "textures".to_owned(),
                value: s.textures.to_owned(),
                signature: Some(s.signature.to_owned()),
            }],
        }
    } else if let Some(vp) = inst.game_profile(viewer) {
        GameProfile {
            id: npc_uuid(slot.kind, Some(viewer)),
            name: vp.name.clone(),
            properties: vp.properties.clone(),
        }
    } else {
        GameProfile {
            id: npc_uuid(slot.kind, Some(viewer)),
            name: "Player".to_owned(),
            properties: Vec::new(),
        }
    };

    // 1. Body (`Mannequin` on 1.21.9+, fake `Player` on < 1.21.9).
    if v >= ProtocolVersion::V773 {
        if let Some(entity_type) = inst.entity_type_id_for(viewer, "minecraft:mannequin") {
            let uuid = npc_uuid(slot.kind, (slot.kind == PvpNpcKind::Stats).then_some(viewer));
            inst.send_packet_to(
                viewer,
                &AddEntity {
                    id: slot.body_id,
                    uuid,
                    entity_type,
                    pos,
                    velocity: [0.0; 3],
                    pitch: 0,
                    yaw: yaw_byte,
                    head_yaw: yaw_byte,
                    data: 0,
                },
            );
            inst.send_packet_to(
                viewer,
                &SetEntityData {
                    entity_id: slot.body_id,
                    entries: vec![
                        DataEntry {
                            index: 16,
                            serializer: 0,
                            value: DataValue::Byte(0x7F),
                        },
                        DataEntry {
                            index: 17,
                            serializer: resolvable_profile_serializer(v),
                            value: DataValue::Raw(encode_resolvable_profile(&profile)),
                        },
                        DataEntry {
                            index: 18,
                            serializer: 8,
                            value: DataValue::Bool(true),
                        },
                        DataEntry {
                            index: 19,
                            serializer: 6,
                            value: DataValue::OptComponent(None),
                        },
                    ],
                },
            );
            inst.send_packet_to(
                viewer,
                &RotateHead {
                    id: slot.body_id,
                    head_yaw: yaw_byte,
                },
            );
        }
    } else if let Some(entity_type) = inst.entity_type_id_for(viewer, "minecraft:player") {
        let mut fake = profile;
        fake.id = npc_uuid(slot.kind, (slot.kind == PvpNpcKind::Stats).then_some(viewer));
        let fake_uuid = fake.id;
        inst.send_packet_to(
            viewer,
            &PlayerInfoUpdate {
                actions: info_action::ADD_PLAYER | info_action::UPDATE_LISTED,
                entries: vec![PlayerInfoEntry {
                    uuid: fake_uuid,
                    profile: Some(fake),
                    game_mode: 2,
                    listed: false,
                    latency: 0,
                    display_name: None,
                    list_order: 0,
                    show_hat: true,
                }],
            },
        );
        inst.send_packet_to(
            viewer,
            &AddEntity {
                id: slot.body_id,
                uuid: fake_uuid,
                entity_type,
                pos,
                velocity: [0.0; 3],
                pitch: 0,
                yaw: yaw_byte,
                head_yaw: yaw_byte,
                data: 0,
            },
        );
        inst.send_packet_to(
            viewer,
            &SetEntityData {
                entity_id: slot.body_id,
                entries: vec![DataEntry {
                    index: 17,
                    serializer: 0,
                    value: DataValue::Byte(0x7F),
                }],
            },
        );
        inst.send_packet_to(
            viewer,
            &RotateHead {
                id: slot.body_id,
                head_yaw: yaw_byte,
            },
        );
        pending_remove
            .entry(viewer)
            .or_default()
            .push((fake_uuid, inst.ticks() + 20));
    }

    // 2. Title TextDisplay (2.4x scale at +2.50y).
    spawn_text_display(
        inst,
        viewer,
        v,
        slot.title_id,
        [pos[0], pos[1] + 2.50, pos[2]],
        2.4,
        &slot.kind.title_component(),
    );

    // 3. Online count / subtitle TextDisplay (1.0x scale at +2.12y).
    spawn_text_display(
        inst,
        viewer,
        v,
        slot.count_id,
        [pos[0], pos[1] + 2.12, pos[2]],
        1.0,
        &slot.kind.subtitle_component(count),
    );

    // 4. Click box (`minecraft:interaction` 1.0 x 2.0).
    spawn_interaction(inst, viewer, slot.interact_id, pos, 1.0, 2.0);
}

fn spawn_lb_for_viewer(
    inst: &Instance,
    viewer: Uuid,
    v: ProtocolVersion,
    lb: &LeaderboardEntitySlot,
    pos: [f64; 3],
    lines: &[Component],
) {
    let count = LINE_COUNT;
    for (i, &eid) in lb.line_ids.iter().enumerate() {
        let y = pos[1] + LB_BASE_Y_OFFSET + ((count - 1 - i) as f64) * LB_LINE_SPACING;
        let line = lines.get(i).cloned().unwrap_or_else(|| Component::text(""));
        spawn_text_display(inst, viewer, v, eid, [pos[0], y, pos[2]], LB_TEXT_SCALE, &line);
    }
    let height = (LB_BASE_Y_OFFSET - 0.5 + (count as f64) * LB_LINE_SPACING) as f32;
    spawn_interaction(
        inst,
        viewer,
        lb.interact_id,
        [pos[0], pos[1] + 0.5, pos[2]],
        2.2,
        height,
    );
}

fn spawn_text_display(
    inst: &Instance,
    viewer: Uuid,
    v: ProtocolVersion,
    entity_id: i32,
    pos: [f64; 3],
    scale: f32,
    text: &Component,
) {
    let Some(entity_type) = inst.entity_type_id_for(viewer, "minecraft:text_display") else {
        return;
    };
    let uuid = Uuid::from_u128(0x5445_5854_0000_0000_0000_0000_0000_0000u128 | (entity_id as u64 as u128));
    inst.send_packet_to(
        viewer,
        &AddEntity {
            id: entity_id,
            uuid,
            entity_type,
            pos,
            velocity: [0.0; 3],
            pitch: 0,
            yaw: 0,
            head_yaw: 0,
            data: 0,
        },
    );
    let mut entries = vec![
        DataEntry {
            index: 12,
            serializer: vec3_serializer(v),
            value: DataValue::Vector3([scale, scale, scale]),
        },
        DataEntry {
            index: 15,
            serializer: 0,
            value: DataValue::Byte(3), // Billboard = CENTER
        },
        text_entry(v, text),
        DataEntry {
            index: 24,
            serializer: 1,
            value: DataValue::Int(200),
        },
        DataEntry {
            index: 25,
            serializer: 1,
            value: DataValue::Int(0), // Transparent background
        },
        DataEntry {
            index: 27,
            serializer: 0,
            value: DataValue::Byte(0x01), // Shadowed = true
        },
    ];
    entries.sort_by_key(|e| e.index);
    inst.send_packet_to(viewer, &SetEntityData { entity_id, entries });
}

fn spawn_interaction(inst: &Instance, viewer: Uuid, entity_id: i32, pos: [f64; 3], width: f32, height: f32) {
    let Some(entity_type) = inst.entity_type_id_for(viewer, "minecraft:interaction") else {
        return;
    };
    let uuid = Uuid::from_u128(0x494e_5452_0000_0000_0000_0000_0000_0000u128 | (entity_id as u64 as u128));
    inst.send_packet_to(
        viewer,
        &AddEntity {
            id: entity_id,
            uuid,
            entity_type,
            pos,
            velocity: [0.0; 3],
            pitch: 0,
            yaw: 0,
            head_yaw: 0,
            data: 0,
        },
    );
    inst.send_packet_to(
        viewer,
        &SetEntityData {
            entity_id,
            entries: vec![
                DataEntry {
                    index: 8,
                    serializer: 3,
                    value: DataValue::Float(width),
                },
                DataEntry {
                    index: 9,
                    serializer: 3,
                    value: DataValue::Float(height),
                },
                DataEntry {
                    index: 10,
                    serializer: 8,
                    value: DataValue::Bool(true),
                },
            ],
        },
    );
}

fn text_entry(v: ProtocolVersion, text: &Component) -> DataEntry {
    DataEntry {
        index: 23,
        serializer: 5,
        value: DataValue::Raw({
            let mut buf = Vec::new();
            mc_proto::buf::put_nbt(&mut buf, Some(&text.to_nbt(v.number())));
            buf
        }),
    }
}

pub fn leaderboard_pos(id: &str) -> Option<[f64; 3]> {
    match id {
        "kills" => Some([585.5, 89.0, -45.5]),
        "streak" => Some([589.5, 89.0, -45.5]),
        "category_rating" => Some([585.5, 89.0, -34.5]),
        "overall_rating" => Some([589.0, 89.0, -34.5]),
        _ => None,
    }
}

/// Builds the exact 15 MiniMessage lines (`LeaderboardService.java`) for a lobby leaderboard.
pub fn build_leaderboard_lines(inst: &Instance, lb: &PvpLeaderboard, now_ms: i64) -> Vec<Component> {
    let ctx = context(inst);
    let hub = ctx.hub.lock();
    let game = ctx.game.lock();

    let name_of = |uuid: Uuid| -> String {
        hub.profile(uuid)
            .map(|p| p.name.clone())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "Player".to_owned())
    };

    let mut rows: Vec<(String, i64, String, bool)> = Vec::new();
    match lb.id.as_str() {
        "kills" => {
            let mut entries: Vec<(Uuid, u64)> = game
                .stats
                .iter()
                .filter_map(|(&u, st)| (st.kills > 0).then_some((u, st.kills)))
                .collect();
            entries.sort_by_key(|e| std::cmp::Reverse(e.1));
            for (u, v) in entries.into_iter().take(10) {
                rows.push((name_of(u), v as i64, "킬".into(), false));
            }
        }
        "streak" => {
            let mut entries: Vec<(Uuid, u64)> = game
                .stats
                .iter()
                .filter_map(|(&u, st)| (st.best_streak > 0).then_some((u, st.best_streak)))
                .collect();
            entries.sort_by_key(|e| std::cmp::Reverse(e.1));
            for (u, v) in entries.into_iter().take(10) {
                rows.push((name_of(u), v as i64, "연킬".into(), false));
            }
        }
        "category_rating" => {
            let kit = lb.current_filter();
            let ranked = &game.ranked;
            let cfg = &ranked.config;
            let thresholds = ranked.thresholds_for(kit);
            let mut entries: Vec<(Uuid, i64, String)> = ranked
                .profiles
                .iter()
                .filter_map(|(&u, kits)| {
                    let kr: &KitRating = kits.get(kit)?;
                    if kr.games() == 0 {
                        return None;
                    }
                    let input = TierPolicy::kit_input(kr, cfg);
                    let seat = ranked.seats.get(kit).and_then(|s| s.seat_of(u));
                    let view = TierPolicy::view(
                        &input,
                        &thresholds,
                        cfg.demotion_buffer,
                        cfg.retired_after_days,
                        seat,
                        now_ms,
                    );
                    Some((u, view.rating.round() as i64, legacy_tier_badge(view.tier)))
                })
                .collect();
            entries.sort_by_key(|e| std::cmp::Reverse(e.1));
            for (u, rating, badge) in entries.into_iter().take(10) {
                rows.push((name_of(u), rating, badge, true));
            }
        }
        "overall_rating" => {
            let ranked = &game.ranked;
            let cfg = &ranked.config;
            let mut entries: Vec<(Uuid, i64, String)> = ranked
                .profiles
                .iter()
                .filter_map(|(&u, kits)| {
                    let total_games: i32 = kits.values().map(KitRating::games).sum();
                    if total_games == 0 {
                        return None;
                    }
                    let res = OverallRating::compute(kits, cfg, now_ms);
                    let thresholds = ranked.overall_thresholds_for(kits, now_ms);
                    let input = OverallRating::input(&res, 0, cfg);
                    let view = TierPolicy::view(
                        &input,
                        &thresholds,
                        cfg.demotion_buffer,
                        cfg.retired_after_days,
                        None,
                        now_ms,
                    );
                    Some((u, view.rating.round() as i64, legacy_tier_badge(view.tier)))
                })
                .collect();
            entries.sort_by_key(|e| std::cmp::Reverse(e.1));
            for (u, rating, badge) in entries.into_iter().take(10) {
                rows.push((name_of(u), rating, badge, true));
            }
        }
        _ => {}
    }

    let title = match lb.id.as_str() {
        "kills" => "<gradient:#FF5555:#FFAA00><bold>⚔ 킬 수 리더보드 ⚔</bold></gradient>",
        "streak" => "<gradient:#FF4500:#FFD700><bold>🔥 연킬 수 리더보드 🔥</bold></gradient>",
        "category_rating" => "<gradient:#00FFFF:#55FF55><bold>🛡 종목별 레이팅 🛡</bold></gradient>",
        "overall_rating" => "<gradient:#FFAA00:#FF5500><bold>👑 전체 레이팅 👑</bold></gradient>",
        _ => "<white>리더보드</white>",
    };

    let current = lb.current_filter();
    let mut tabs = String::new();
    for (i, f) in lb.filters.iter().enumerate() {
        if i > 0 {
            tabs.push(' ');
        }
        if f == current {
            tabs.push_str("<yellow><bold><u>");
            tabs.push_str(f);
            tabs.push_str("</u></bold></yellow>");
        } else {
            tabs.push_str("<dark_gray>");
            tabs.push_str(f);
            tabs.push_str("</dark_gray>");
        }
    }

    let mut out = Vec::with_capacity(LINE_COUNT);
    out.push(mini(title));
    out.push(mini(&tabs));
    out.push(mini(SEPARATOR));
    for i in 0..10 {
        if let Some((name, val, detail, is_rating)) = rows.get(i) {
            let rank = i + 1;
            let color = match rank {
                1 => "gold",
                2 => "gray",
                3 => "yellow",
                _ => "dark_gray",
            };
            let esc = escape_mm(name);
            if *is_rating {
                out.push(mini(&format!(
                    "<{color}>{rank}</{color}> {detail} <white>{esc}</white> <aqua>{val}</aqua>"
                )));
            } else {
                out.push(mini(&format!(
                    "<{color}>{rank}</{color}> <white>{esc}</white> <yellow>{val}{detail}</yellow>"
                )));
            }
        } else if rows.is_empty() && i == 0 {
            out.push(mini("<gray>아직 기록이 없습니다.</gray>"));
        } else {
            out.push(Component::text(""));
        }
    }
    out.push(mini(SEPARATOR));
    out.push(mini(if lb.filters.len() > 1 {
        "<gray>클릭하여 분류 변경</gray>"
    } else {
        "<gray>실시간 자동 갱신</gray>"
    }));
    out
}

fn legacy_tier_badge(tier: Tier) -> String {
    match tier {
        Tier::Ht1 => "<gold><bold>[HT1]</bold></gold>".into(),
        Tier::Lt1 => "<gold>[LT1]</gold>".into(),
        Tier::Ht2 => "<yellow><bold>[HT2]</bold></yellow>".into(),
        Tier::Lt2 => "<yellow>[LT2]</yellow>".into(),
        Tier::Ht3 => "<aqua><bold>[HT3]</bold></aqua>".into(),
        Tier::Lt3 => "<aqua>[LT3]</aqua>".into(),
        Tier::Ht4 => "<green>[HT4]</green>".into(),
        Tier::Lt4 => "<green>[LT4]</green>".into(),
        Tier::Ht5 => "<gray>[HT5]</gray>".into(),
        Tier::Lt5 => "<dark_gray>[LT5]</dark_gray>".into(),
        Tier::Unranked => "<gray>[배치]</gray>".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lobby::{HUB_SPAWN, HUB_YAW, PvpLobbyState};
    use crate::test_support::{attach, spawn_instance};

    #[test]
    fn tick_sync_drops_empty_fake_player_entries_and_keeps_pending() {
        let mut inst = spawn_instance("pvp_lobby", crate::setup_lobby(), (HUB_SPAWN, HUB_YAW));
        let viewer = attach(&mut inst, "VisViewer");
        let fake = Uuid::new_v4();
        let now = inst.ticks();
        inst.resource_scope(|inst, st: &mut PvpLobbyState| {
            st.visuals
                .fake_players_unlisted_at
                .insert(viewer, vec![(fake, now)]);
            st.visuals
                .tick_sync(inst, &HashMap::new(), &HashMap::new(), false, false);
            assert!(
                !st.visuals.fake_players_unlisted_at.contains_key(&viewer),
                "expired unlist entry must drop the viewer map entry"
            );

            st.visuals
                .fake_players_unlisted_at
                .insert(viewer, vec![(fake, inst.ticks() + 20)]);
            st.visuals
                .tick_sync(inst, &HashMap::new(), &HashMap::new(), false, false);
            assert_eq!(
                st.visuals.fake_players_unlisted_at.get(&viewer).map(Vec::len),
                Some(1),
                "pending unlist entries stay registered"
            );
        });
    }
}
