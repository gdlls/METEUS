//! Cosmetics in a running instance, and `/setrank`.

use mc_proto::ids::PacketKind;
use mc_proto::packets::login::GameProfile;
use mc_proto::packets::play::{LevelParticles, Sound, SystemChat};
use mc_proto::packets::{Packet, decode, split};
use mc_proto::{Direction, ProtocolVersion, State};
use mc_world::chunk::{Dimension, Template};
use meteus_hub::HubService;
use meteus_hub::cosmetics::{self, KillLine, Policy};
use meteus_hub::rank_command::{self, RankActor, RankError};
use meteus_hub::runtime::SharedHub;
use meteus_net::{OutMsg, SessionTx};
use meteus_runtime::Runnable;
use meteus_sim::globals::Globals;
use meteus_sim::hooks::{self as hk, Setup};
use meteus_sim::instance::Instance;
use meteus_sim::item::{Comp, FireworkExplosion, FireworkShape, Fireworks, ItemStack};
use meteus_sim::maps::MapStore;
use meteus_sim::profile::SimProfile;
use meteus_sim::{CarryCore, InMsg, PlayerCarry, Services, SimContext};
use parking_lot::Mutex;
use platform_db::economy::{CounterOp, MatchParticipant, MatchRecord};
use platform_db::profiles::PlayerProfile;
use platform_db::ranks::{Rank, RankGrant};
use platform_ui::cosmetics::{CosmeticCatalog, CosmeticCategory};
use platform_ui::lang::Messages;
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};
use tokio::sync::mpsc::UnboundedReceiver;
use uuid::Uuid;

const LATEST: ProtocolVersion = ProtocolVersion::LATEST;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn sim_ctx() -> &'static SimContext {
    static CTX: OnceLock<SimContext> = OnceLock::new();
    CTX.get_or_init(|| {
        let sched = meteus_runtime::Scheduler::start(1, |_| {});
        sched.shutdown();
        let (data, content) = (root().join("data"), root().join("content"));
        SimContext {
            sched,
            globals: Globals::shared(&data).unwrap(),
            maps: MapStore::shared(&data, &content).unwrap(),
            hub: crossbeam_channel::unbounded().0,
        }
    })
}

fn new_hub() -> Arc<SharedHub> {
    let messages = Messages::load_dir(&root().join("content/lang")).unwrap();
    Arc::new(Mutex::new(HubService::new(Arc::new(messages))))
}

struct World {
    inst: Instance,
    hub: Arc<SharedHub>,
}

struct Client {
    id: Uuid,
    version: ProtocolVersion,
    rx: UnboundedReceiver<OutMsg>,
}

impl World {
    fn new() -> Self {
        let hub = new_hub();
        let mut services = Services::default();
        services.insert(hub.clone());
        services.install(meteus_hub::runtime::install);
        let void = |pos| Arc::new(sim_ctx().maps.void_chunk(pos, Dimension::OVERWORLD));
        let template = Arc::new(Template {
            name: "cosmetics".into(),
            dim: Dimension::OVERWORLD,
            chunks: Arc::new(
                (-2..=2)
                    .flat_map(|x| (-2..=2).map(move |z| mc_types::ChunkPos::new(x, z)))
                    .map(|pos| (pos, void(pos)))
                    .collect(),
            ),
            void_biome: 0,
            unknown_blocks: 0,
        });
        let setup = Setup {
            profile: SimProfile::arena(),
            // Everyone stands in the middle of a firework explosion.
            install: |r| {
                r.hooks.firework_explode.on(|inst, ev| {
                    for p in inst.players() {
                        inst.teleport(p, ev.pos, None);
                    }
                });
            },
            init: |_| {},
            guard: || Box::new(meteus_sim::guard::NoGuard),
        };
        let spawn = ([0.5, 70.0, 0.5], 0.0);
        let inst =
            Instance::new_with_services(sim_ctx(), "lobby-1", template, spawn, &setup, Arc::new(services));
        Self { inst, hub }
    }

    fn join_as(&mut self, n: u128, equipped: &[&str], version: ProtocolVersion) -> Client {
        let id = Uuid::from_u128(n);
        let name = format!("Player{n}");
        let catalog = cosmetics::catalog().unwrap();
        let mut profile = PlayerProfile::new(id, &name);
        for id in equipped {
            let def = catalog.get(id).unwrap();
            profile.owned_cosmetics.insert(def.id.clone());
            profile
                .equipped_cosmetics
                .insert(def.category.key().into(), def.id.clone());
        }
        // Level 100 unlocks every SkyWars cosmetic.
        profile.game_xp.insert("skywars".into(), 40_000);
        self.hub.lock().cache_profile(profile);
        let (tx, rx) = SessionTx::channel(version);
        let core = CarryCore {
            profile: GameProfile {
                id,
                name,
                properties: Vec::new(),
            },
            version,
            client_info: meteus_net::ClientInformation::default(),
            tx,
            entity_id: sim_ctx().globals.allocate_entity_ids(1),
            perms: 0,
        };
        let mut carry = PlayerCarry::fresh(&core);
        carry.joined = true;
        self.inst.push_input(InMsg::Attach(Box::new(carry)));
        self.inst.drain();
        Client { id, version, rx }
    }

    fn join(&mut self, n: u128, equipped: &[&str]) -> Client {
        self.join_as(n, equipped, LATEST)
    }

    fn ticks(&mut self, n: usize) {
        for _ in 0..n {
            self.inst.tick();
        }
    }

    /// Ticks while `p` moves away from the spawn.
    fn walk(&mut self, p: Uuid, n: usize) {
        for i in 1..=n {
            self.inst.teleport(p, [0.5 + i as f64 * 0.1, 70.0, 0.5], None);
            self.inst.tick();
        }
    }

    fn sneak_twice(&mut self, p: Uuid) {
        for _ in 0..2 {
            self.inst.fire(&mut hk::Sneak {
                player: p,
                sneaking: true,
                cancelled: false,
            });
        }
    }
}

impl Client {
    fn packets(&mut self) -> Vec<Vec<u8>> {
        let mut out = Vec::new();
        while let Ok(msg) = self.rx.try_recv() {
            if let OutMsg::Body(body) = msg {
                out.push(body.to_vec());
            }
        }
        out
    }

    fn decode<P: Packet>(&self, packets: &[Vec<u8>]) -> Vec<P> {
        packets
            .iter()
            .filter_map(|body| {
                let (kind, reader) = split(body, self.version, State::Play, Direction::Clientbound).ok()?;
                (kind == P::KIND).then(|| decode::<P>(reader, self.version).unwrap())
            })
            .collect()
    }

    fn particles(&mut self) -> usize {
        let packets = self.packets();
        self.decode::<LevelParticles>(&packets).len()
    }

    fn chat(&mut self) -> String {
        let packets = self.packets();
        let lines = self.decode::<SystemChat>(&packets);
        lines
            .iter()
            .map(|l| mc_text::tag_to_json(&l.content))
            .collect::<Vec<_>>()
            .join("\n")
    }
}

/// Nothing in `cosmetics.json` may be bought and then do nothing, on any supported version.
#[test]
fn every_cosmetic_has_what_its_effect_needs_on_every_version() {
    let catalog = CosmeticCatalog::load_file(&root().join("content/cosmetics.json")).unwrap();
    let globals = &sim_ctx().globals;
    let blocks = &sim_ctx().maps.blocks;
    let name = |s: &str| format!("minecraft:{}", s.to_ascii_lowercase());
    let mut checked = 0;
    for category in CosmeticCategory::ALL {
        for c in catalog.of(category) {
            use CosmeticCategory as C;
            checked += 1;
            assert!(globals.items.get(&name(&c.icon)).is_some(), "{} icon", c.id);
            let needs_particle = matches!(
                category,
                C::Trail | C::KillEffect | C::DeathEffect | C::ProjectileTrail | C::Cloak | C::Taunt
            );
            assert!(!needs_particle || !c.particles.is_empty(), "{} particle", c.id);
            let needs_sound = matches!(category, C::KillSound | C::WinSound | C::Taunt);
            assert!(!needs_sound || c.sound.is_some(), "{} sound", c.id);
            assert!(
                category != C::KillMessage || c.format.is_some(),
                "{} format",
                c.id
            );
            assert!(category != C::Suit || c.color.is_some(), "{} colour", c.id);
            if category == C::GlassColor {
                let block = name(c.block.as_deref().unwrap());
                assert!(blocks.state(&block, &[]).is_some(), "{} block", c.id);
            }
            for v in ProtocolVersion::ALL {
                let ids = &globals.ids[&v];
                for p in &c.particles {
                    assert!(
                        ids.particles.get(&name(p)).is_some_and(|&i| i >= 0),
                        "{} {p} {v:?}",
                        c.id
                    );
                }
                if let Some(s) = &c.sound {
                    assert!(ids.sounds.contains_key(&s_name(s)), "{} {s} {v:?}", c.id);
                }
            }
        }
    }
    assert_eq!(checked, catalog.len());
}

fn s_name(sound: &str) -> String {
    format!("minecraft:{sound}")
}

#[test]
fn a_trail_follows_movement_visibility_and_settings() {
    let mut w = World::new();
    let mut owner = w.join(1, &["trail_redstone"]);
    let mut viewer = w.join(2, &[]);
    let mut hidden = w.join(3, &[]);
    let mut off = w.join(4, &[]);
    let mut old = w.join_as(5, &[], ProtocolVersion::V765);
    w.inst.set_visible(hidden.id, owner.id, false);
    w.hub.lock().profile_mut(off.id).unwrap().settings.particles = false;
    w.ticks(21);
    for c in [&mut owner, &mut viewer, &mut hidden, &mut off, &mut old] {
        c.packets();
    }

    w.walk(owner.id, 20);
    let packets = viewer.packets();
    let seen = viewer.decode::<LevelParticles>(&packets);
    assert_eq!(seen.len(), 4, "one burst every five ticks");
    assert_eq!(seen[0].extra.len(), 8, "dust colour and scale");
    let packets = old.packets();
    let seen = old.decode::<LevelParticles>(&packets);
    assert_eq!(
        (seen.len(), seen[0].extra.len()),
        (4, 16),
        "1.20.4 sends float colours"
    );
    assert_eq!(owner.particles(), 4);
    assert_eq!(hidden.particles(), 0, "hidden from this viewer");
    assert_eq!(off.particles(), 0, "particles turned off");

    w.ticks(20);
    viewer.packets();
    w.ticks(20);
    assert_eq!(viewer.particles(), 0, "standing still");

    w.inst.set_player_invisible(owner.id, true);
    w.walk(owner.id, 20);
    assert_eq!(viewer.particles(), 0, "an invisible player leaves no trail");
    w.inst.set_player_invisible(owner.id, false);
    w.inst.set_game_mode_of(owner.id, 3);
    w.walk(owner.id, 20);
    assert_eq!(viewer.particles(), 0, "neither does a spectator");
}

#[test]
fn a_crowd_of_trails_stays_within_each_viewers_budget() {
    let mut w = World::new();
    let mut clients: Vec<Client> = (1..=60)
        .map(|n| w.join(n, &["trail_hearts", "gm_aura_flame"]))
        .collect();
    w.ticks(21);
    clients[0].packets();
    w.ticks(20);
    let seen = clients[0].particles();
    assert!(seen > 100, "still lively: {seen}");
    assert!(seen <= 5 * 64, "{seen}");
}

#[test]
fn kills_play_effects_and_the_killers_message() {
    let mut w = World::new();
    let killer = w.join(
        1,
        &["kill_heart", "sw_kill_sound_pigdeath", "kill_message_legend"],
    );
    let victim = w.join(2, &["death_angel"]);
    let mut viewer = w.join(3, &[]);
    let mut quiet = w.join(4, &[]);
    w.hub.lock().profile_mut(quiet.id).unwrap().settings.sound_effects = false;
    w.ticks(21);
    viewer.packets();
    quiet.packets();

    cosmetics::on_kill(&mut w.inst, Some(killer.id), victim.id, KillLine::Everyone);
    let packets = viewer.packets();
    let bursts = viewer.decode::<LevelParticles>(&packets);
    assert_eq!(bursts.iter().map(|b| b.count).collect::<Vec<_>>(), [25, 20]);
    assert_eq!(viewer.decode::<Sound>(&packets).len(), 1);
    let line = mc_text::tag_to_json(&viewer.decode::<SystemChat>(&packets)[0].content);
    for part in ["⚡", "Player1", "Player2", "20.0"] {
        assert!(line.contains(part), "{part} in {line}");
    }
    let packets = quiet.packets();
    assert!(quiet.decode::<Sound>(&packets).is_empty(), "sound effects off");

    // Without an equipped style only `Everyone` falls back to the default line.
    cosmetics::on_kill(&mut w.inst, Some(victim.id), killer.id, KillLine::Equipped);
    assert_eq!(viewer.chat(), "");
    cosmetics::on_kill(&mut w.inst, Some(victim.id), killer.id, KillLine::Everyone);
    assert!(viewer.chat().contains("살해당했습니다"));
    // A death without a killer, or by one's own hand, has no message.
    cosmetics::on_kill(&mut w.inst, Some(killer.id), killer.id, KillLine::Everyone);
    cosmetics::on_kill(&mut w.inst, None, killer.id, KillLine::Everyone);
    assert_eq!(viewer.chat(), "");
}

#[test]
fn wearables_are_only_shown_never_owned() {
    let mut w = World::new();
    let p = w.join(1, &["gm_suit_frog", "gm_hat_smile"]).id;
    w.ticks(21);
    assert!(
        w.inst.cosmetic_armor(p).is_none(),
        "not where the game allows fighting"
    );

    w.inst.insert_resource(Policy {
        wearables: |_, _| true,
        ..Policy::default()
    });
    w.ticks(20);
    let name = |inst: &Instance, s: &ItemStack| inst.item_table().info(s.item).name.clone();
    let worn: Vec<String> = w
        .inst
        .cosmetic_armor(p)
        .unwrap()
        .iter()
        .map(|s| name(&w.inst, s))
        .collect();
    assert_eq!(
        worn,
        [
            "minecraft:leather_boots",
            "minecraft:leather_leggings",
            "minecraft:leather_chestplate",
            "minecraft:beacon"
        ]
    );
    assert!(w.inst.inventory(p).unwrap().items.iter().all(ItemStack::is_empty));

    w.inst.set_player_invisible(p, true);
    w.ticks(20);
    assert!(w.inst.cosmetic_armor(p).is_none(), "nothing floats around");
    w.inst.set_player_invisible(p, false);

    let hub = w.hub.clone();
    hub.lock().unequip_cosmetic(p, "hat");
    cosmetics::refresh_player(&mut w.inst, p);
    let head = w.inst.cosmetic_armor(p).unwrap()[3].clone();
    assert_eq!(name(&w.inst, &head), "minecraft:leather_helmet");
    hub.lock().unequip_cosmetic(p, "suit");
    cosmetics::refresh_player(&mut w.inst, p);
    assert!(w.inst.cosmetic_armor(p).is_none());
}

#[test]
fn a_celebration_rocket_hurts_nobody() {
    let mut w = World::new();
    let winner = w.join(1, &["win_fireworks", "sw_win_sound_wolfhowl"]);
    let mut other = w.join(2, &[]);
    w.ticks(80);
    other.packets();
    cosmetics::on_win(&mut w.inst, &[winner.id]);
    let mut blast = false;
    for _ in 0..60 {
        w.inst.tick();
        blast |= other.packets().iter().any(|b| {
            split(b, LATEST, State::Play, Direction::Clientbound).is_ok_and(|(kind, mut r)| {
                kind == PacketKind::PlayClientboundEntityEvent && r.rest().last() == Some(&17)
            })
        });
    }
    assert!(blast, "the rocket went off");
    for p in [winner.id, other.id] {
        assert_eq!(w.inst.health(p), Some(20.0));
    }
    // A rocket that is not a celebration still does.
    let rocket = w.inst.item_table().get("minecraft:firework_rocket").unwrap();
    let star = FireworkExplosion {
        shape: FireworkShape::Star,
        colors: vec![0xFF0000],
        fade_colors: Vec::new(),
        trail: false,
        twinkle: false,
    };
    let item = ItemStack::new(rocket, 1).with(Comp::Fireworks(Fireworks::new(1, vec![star]).unwrap()));
    w.inst.spawn_firework(winner.id, [0.5, 71.0, 0.5], item);
    w.ticks(60);
    assert!(w.inst.health(other.id) < Some(20.0));
}

#[test]
fn taunts_need_two_sneaks_a_policy_and_a_cooldown() {
    let mut w = World::new();
    let mut p = w.join(1, &["sw_taunt_chicken"]);
    let mut viewer = w.join(2, &[]);
    w.ticks(21);
    p.packets();
    viewer.packets();
    w.sneak_twice(p.id);
    assert_eq!(viewer.chat(), "", "off by default");

    w.inst.insert_resource(Policy {
        taunts: |_, _| true,
        ..Policy::default()
    });
    w.ticks(20);
    w.sneak_twice(p.id);
    assert!(viewer.chat().contains("겁쟁이"));
    p.packets();
    w.sneak_twice(p.id);
    assert_eq!(viewer.chat(), "", "cooling down");
    assert!(p.chat().contains("10"));
    w.ticks(200);
    w.sneak_twice(p.id);
    assert!(viewer.chat().contains("겁쟁이"));
}

#[test]
fn skywars_experience_unlocks_levels() {
    let hub = new_hub();
    let p = Uuid::from_u128(9);
    let mut h = hub.lock();
    let mut profile = PlayerProfile::new(p, "Leveler");
    profile.game_xp.insert("skywars".into(), 6);
    h.cache_profile(profile);
    assert_eq!(h.game_levels(p)["skywars"], 0);
    // Matches report experience as a counter of their record.
    h.record_match(&MatchRecord {
        match_id: Uuid::from_u128(77),
        mode: "skywars:solo".into(),
        map: None,
        server: "skywars".into(),
        started_at_ms: 0,
        ended_at_ms: 1,
        data: serde_json::Value::Null,
        participants: vec![MatchParticipant {
            uuid: p,
            team: None,
            placement: 1,
            elo_before: None,
            elo_after: None,
            won: true,
            coins: 0,
            counters: vec![("skywars".into(), "xp".into(), CounterOp::Add, 1)],
        }],
    });
    assert_eq!(h.game_levels(p)["skywars"], 1);
    // A login that read an older row than this process knows keeps the progress.
    let mut stale = PlayerProfile::new(p, "Leveler");
    stale.game_xp.insert("skywars".into(), 2);
    h.cache_profile(stale);
    assert_eq!(h.game_levels(p)["skywars"], 1);
    let catalog = cosmetics::catalog().unwrap();
    let levels = h.game_levels(p);
    let clicked = h.click_cosmetic(p, catalog, "sw_glass_color_white", &levels, 0);
    assert!(matches!(
        clicked,
        meteus_hub::CosmeticClickOutcome::Equipped { .. }
    ));
}

// ---- /setrank -----------------------------------------------------------------------------------

fn grant(rank: Rank, expires_at_ms: Option<i64>) -> RankGrant {
    RankGrant {
        rank,
        source: "console".into(),
        granted_by: None,
        expires_at_ms,
    }
}

fn console() -> (RankActor, Arc<Mutex<Vec<String>>>) {
    let lines: Arc<Mutex<Vec<String>>> = Arc::default();
    let sink = lines.clone();
    (
        RankActor::Console(Arc::new(move |l| sink.lock().push(l.plain()))),
        lines,
    )
}

#[test]
fn setrank_belongs_to_the_owner_and_the_console() {
    let mut w = World::new();
    let mut boss = w.join(1, &[]);
    let mut admin = w.join(2, &[]);
    let mut target = w.join(3, &[]);
    {
        let mut h = w.hub.lock();
        h.profile_mut(boss.id).unwrap().ranks = vec![grant(Rank::Owner, None)];
        // Lower staff, and an owner title that has run out.
        h.profile_mut(admin.id).unwrap().ranks = vec![grant(Rank::Admin, None), grant(Rank::Owner, Some(1))];
    }
    let rank = |w: &World, p: Uuid| w.hub.lock().rank(p);
    let owner_only = meteus_sim::perms::OWNER;
    // As their join would have done it.
    w.inst.set_perms(boss.id, owner_only);

    for command in [
        "setrank Player2 owner",
        "rankadmin Player2 owner",
        "랭크지급 Player3 admin",
    ] {
        w.inst.execute_command(admin.id, command);
        w.inst.execute_command(target.id, command);
    }
    w.ticks(1);
    assert_eq!(
        (rank(&w, admin.id), rank(&w, target.id)),
        (Rank::Admin, Rank::Default)
    );
    assert!(
        admin.chat().contains("command.unknown"),
        "the command does not exist for others"
    );
    // Even with the command unlocked the live rank decides.
    w.inst.set_perms(admin.id, owner_only);
    w.inst.execute_command(admin.id, "setrank Player2 owner");
    w.ticks(1);
    assert_eq!(rank(&w, admin.id), Rank::Admin);
    assert!(admin.chat().contains("권한이 없습니다"));
    w.inst.set_perms(admin.id, 0);
    // The API refuses as well, whoever calls it.
    let by_admin = RankActor::Player(admin.id);
    let refused = w
        .hub
        .lock()
        .set_rank(&by_admin, admin.id, "Player2", &[], Rank::Owner);
    assert_eq!(refused, Err(RankError::NotAllowed));

    boss.packets();
    target.packets();
    for (command, expected) in [
        ("setrank player3 유튜버", Rank::Youtuber),
        ("rankgive Player3 ADMIN", Rank::Admin),
        // Lowering replaces the higher title instead of adding one below it.
        ("랭크설정 Player3 mod", Rank::Moderator),
        ("setrank Player3 vip", Rank::Moderator),
        ("setrank Player3", Rank::Moderator),
        ("setrank Player3 owner now", Rank::Moderator),
        ("setrank Nobody admin", Rank::Moderator),
        ("setrank Player3 default", Rank::Default),
    ] {
        w.inst.execute_command(boss.id, command);
        w.ticks(1);
        assert_eq!(rank(&w, target.id), expected, "{command}");
        let shown = w.hub.lock().snapshot.read().players[&target.id].rank;
        assert_eq!(shown, expected, "{command} reaches the online list");
    }
    let replies = boss.chat();
    for part in [
        "알 수 없는 랭크",
        "사용법",
        "접속한 적이 없습니다",
        "변경했습니다",
    ] {
        assert!(replies.contains(part), "{part} in {replies}");
    }
    assert!(target.chat().contains("랭크가"), "the target is told");

    let (actor, lines) = console();
    rank_command::run(&w.hub, &actor, "Player2 owner");
    assert_eq!(rank(&w, admin.id), Rank::Owner);
    w.ticks(1);
    assert_eq!(
        w.inst.perms(admin.id) & owner_only,
        owner_only,
        "a new owner gets the command at once"
    );
    assert!(lines.lock()[0].contains("Player2"));
    rank_command::run(&w.hub, &actor, "Player2 owner");
    assert!(lines.lock()[1].contains("이미"));
}
