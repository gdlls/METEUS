//! METEUS cosmetics catalog (`content/cosmetics.json`), ownership resolution, and
//! paginated chest menu builder.
//!
//! Fixes the Java bug where categories with more than 28 items (e.g. `trail` with 41 items)
//! truncated past slot 28 because there was no pagination.

use crate::lang::Messages;
use mc_text::Component;
use mc_text::minimessage::Placeholder;
use platform_db::profiles::PlayerProfile;
use platform_db::ranks::Rank;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;

/// The 14 cosmetic categories.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CosmeticCategory {
    Trail,
    KillEffect,
    DeathEffect,
    WinCelebration,
    KillMessage,
    KillSound,
    WinSound,
    ProjectileTrail,
    Taunt,
    GlassColor,
    Hat,
    Banner,
    Suit,
    Cloak,
}

impl CosmeticCategory {
    pub const ALL: [CosmeticCategory; 14] = [
        CosmeticCategory::Trail,
        CosmeticCategory::KillEffect,
        CosmeticCategory::DeathEffect,
        CosmeticCategory::WinCelebration,
        CosmeticCategory::KillMessage,
        CosmeticCategory::KillSound,
        CosmeticCategory::WinSound,
        CosmeticCategory::ProjectileTrail,
        CosmeticCategory::Taunt,
        CosmeticCategory::GlassColor,
        CosmeticCategory::Hat,
        CosmeticCategory::Banner,
        CosmeticCategory::Suit,
        CosmeticCategory::Cloak,
    ];

    pub fn key(self) -> &'static str {
        match self {
            CosmeticCategory::Trail => "trail",
            CosmeticCategory::KillEffect => "kill_effect",
            CosmeticCategory::DeathEffect => "death_effect",
            CosmeticCategory::WinCelebration => "win_celebration",
            CosmeticCategory::KillMessage => "kill_message",
            CosmeticCategory::KillSound => "kill_sound",
            CosmeticCategory::WinSound => "win_sound",
            CosmeticCategory::ProjectileTrail => "projectile_trail",
            CosmeticCategory::Taunt => "taunt",
            CosmeticCategory::GlassColor => "glass_color",
            CosmeticCategory::Hat => "hat",
            CosmeticCategory::Banner => "banner",
            CosmeticCategory::Suit => "suit",
            CosmeticCategory::Cloak => "cloak",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            CosmeticCategory::Trail => "이동 파티클",
            CosmeticCategory::KillEffect => "처치 효과",
            CosmeticCategory::DeathEffect => "사망 효과",
            CosmeticCategory::WinCelebration => "승리 축하",
            CosmeticCategory::KillMessage => "킬 메시지",
            CosmeticCategory::KillSound => "킬 사운드",
            CosmeticCategory::WinSound => "승리 사운드",
            CosmeticCategory::ProjectileTrail => "투사체 궤적",
            CosmeticCategory::Taunt => "도발",
            CosmeticCategory::GlassColor => "케이지 유리",
            CosmeticCategory::Hat => "모자",
            CosmeticCategory::Banner => "배너",
            CosmeticCategory::Suit => "슈트",
            CosmeticCategory::Cloak => "망토·오라",
        }
    }

    pub fn color_tag(self) -> &'static str {
        match self {
            CosmeticCategory::Trail | CosmeticCategory::ProjectileTrail => "<aqua>",
            CosmeticCategory::KillEffect | CosmeticCategory::Taunt => "<red>",
            CosmeticCategory::DeathEffect => "<gray>",
            CosmeticCategory::WinCelebration | CosmeticCategory::WinSound | CosmeticCategory::Suit => {
                "<gold>"
            }
            CosmeticCategory::KillMessage => "<yellow>",
            CosmeticCategory::KillSound | CosmeticCategory::Banner => "<light_purple>",
            CosmeticCategory::GlassColor => "<white>",
            CosmeticCategory::Hat => "<green>",
            CosmeticCategory::Cloak => "<dark_purple>",
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            CosmeticCategory::Trail => "BLAZE_POWDER",
            CosmeticCategory::KillEffect => "REDSTONE",
            CosmeticCategory::DeathEffect => "BONE",
            CosmeticCategory::WinCelebration => "FIREWORK_ROCKET",
            CosmeticCategory::KillMessage => "NAME_TAG",
            CosmeticCategory::KillSound => "NOTE_BLOCK",
            CosmeticCategory::WinSound => "JUKEBOX",
            CosmeticCategory::ProjectileTrail => "ARROW",
            CosmeticCategory::Taunt => "FLINT_AND_STEEL",
            CosmeticCategory::GlassColor => "GLASS",
            CosmeticCategory::Hat => "CARVED_PUMPKIN",
            CosmeticCategory::Banner => "WHITE_BANNER",
            CosmeticCategory::Suit => "LEATHER_CHESTPLATE",
            CosmeticCategory::Cloak => "ELYTRA",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LevelUnlock {
    pub game: String,
    pub level: i32,
}

#[derive(Clone, Debug, Deserialize)]
struct RawCatalog {
    cosmetics: Vec<RawCosmetic>,
}

#[derive(Clone, Debug, Deserialize)]
struct RawCosmetic {
    id: String,
    #[serde(rename = "type")]
    category: CosmeticCategory,
    name: String,
    price: i32,
    rank: String,
    icon: String,
    #[serde(default)]
    particle: Option<String>,
    #[serde(default)]
    particles: Vec<String>,
    #[serde(default)]
    color: Option<String>,
    #[serde(default)]
    format: Option<String>,
    #[serde(default)]
    sound: Option<String>,
    #[serde(default)]
    volume: Option<f32>,
    #[serde(default)]
    pitch: Option<f32>,
    #[serde(default)]
    message: Option<String>,
    #[serde(default)]
    block: Option<String>,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    rarity: Option<String>,
    #[serde(default)]
    unlock: Option<LevelUnlock>,
}

#[derive(Clone, Debug)]
pub struct CosmeticDef {
    pub id: String,
    pub category: CosmeticCategory,
    pub name: String,
    pub price: i32,
    pub min_rank: Rank,
    pub icon: String,
    pub particle: Option<String>,
    pub particles: Vec<String>,
    pub color: Option<String>,
    pub format: Option<String>,
    pub sound: Option<String>,
    pub volume: f32,
    pub pitch: f32,
    pub message: Option<String>,
    pub block: Option<String>,
    pub description: Option<String>,
    pub rarity: Option<String>,
    pub unlock: Option<LevelUnlock>,
}

impl CosmeticDef {
    pub fn is_free(&self) -> bool {
        self.price <= 0
    }

    pub fn discounted_price(&self, buyer: Rank) -> i32 {
        self.price * (100 - buyer.shop_discount()) / 100
    }

    pub fn min_sw_level(&self) -> Option<i32> {
        self.unlock
            .as_ref()
            .filter(|u| u.game.eq_ignore_ascii_case("skywars"))
            .map(|u| u.level)
    }

    pub fn level_met(&self, game_levels: &HashMap<String, i32>) -> bool {
        let Some(u) = &self.unlock else {
            return true;
        };
        game_levels.get(&u.game).copied().unwrap_or(0) >= u.level
    }
}

/// SkyWarsReloaded's level from experience points (the 1.8 experience-level curve).
pub fn sky_wars_level(xp: i64) -> i32 {
    let root = |a: f64, b: f64, c: f64| (-b + (b * b - 4.0 * a * c).sqrt()) / (2.0 * a);
    let xp = xp.max(0) as f64;
    let level = if xp <= 352.0 {
        root(1.0, 6.0, -xp)
    } else if xp <= 1507.0 {
        root(2.5, -40.5, 360.0 - xp)
    } else {
        root(4.5, -162.5, 2220.0 - xp)
    };
    level.floor() as i32
}

/// Loaded cosmetic catalog from `content/cosmetics.json`.
#[derive(Clone, Debug)]
pub struct CosmeticCatalog {
    entries: Vec<CosmeticDef>,
    by_id: HashMap<String, usize>,
    by_category: HashMap<CosmeticCategory, Vec<usize>>,
}

impl CosmeticCatalog {
    pub fn load_file(path: &Path) -> Result<Self, String> {
        let src = std::fs::read_to_string(path).map_err(|e| format!("reading {}: {e}", path.display()))?;
        Self::from_json_str(&src)
    }

    pub fn from_json_str(src: &str) -> Result<Self, String> {
        let raw: RawCatalog =
            serde_json::from_str(src).map_err(|e| format!("parsing cosmetics json: {e}"))?;
        let mut entries = Vec::with_capacity(raw.cosmetics.len());
        let mut by_id = HashMap::with_capacity(raw.cosmetics.len());
        let mut by_category: HashMap<CosmeticCategory, Vec<usize>> = HashMap::new();
        for c in raw.cosmetics {
            let min_rank =
                Rank::from_id(&c.rank).ok_or_else(|| format!("unknown rank `{}` for `{}`", c.rank, c.id))?;
            let particles = if c.particles.is_empty() {
                c.particle.clone().into_iter().collect()
            } else {
                c.particles
            };
            let idx = entries.len();
            if by_id.insert(c.id.clone(), idx).is_some() {
                return Err(format!("duplicate cosmetic id `{}`", c.id));
            }
            by_category.entry(c.category).or_default().push(idx);
            entries.push(CosmeticDef {
                id: c.id,
                category: c.category,
                name: c.name,
                price: c.price,
                min_rank,
                icon: c.icon,
                particle: c.particle,
                particles,
                color: c.color,
                format: c.format,
                sound: c.sound,
                volume: c.volume.unwrap_or(1.0),
                pitch: c.pitch.unwrap_or(1.0),
                message: c.message,
                block: c.block,
                description: c.description,
                rarity: c.rarity,
                unlock: c.unlock,
            });
        }
        Ok(Self {
            entries,
            by_id,
            by_category,
        })
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn get(&self, id: &str) -> Option<&CosmeticDef> {
        self.by_id.get(id).map(|&i| &self.entries[i])
    }

    pub fn of(&self, category: CosmeticCategory) -> Vec<&CosmeticDef> {
        self.by_category
            .get(&category)
            .map(|idxs| idxs.iter().map(|&i| &self.entries[i]).collect())
            .unwrap_or_default()
    }

    /// Resolves ownership using `PlayerProfile::owns_cosmetic` (expiry-safe for rank-free items).
    pub fn owns(
        &self,
        profile: &PlayerProfile,
        cosmetic: &CosmeticDef,
        game_levels: &HashMap<String, i32>,
        now_ms: i64,
    ) -> bool {
        let lvl_ok = cosmetic.level_met(game_levels);
        profile.owns_cosmetic(&cosmetic.id, cosmetic.price, cosmetic.min_rank, lvl_ok, now_ms)
    }

    /// Returns the effectively equipped cosmetic (returns `None` if rank expired).
    pub fn equipped<'a>(
        &'a self,
        profile: &PlayerProfile,
        category: CosmeticCategory,
        game_levels: &HashMap<String, i32>,
        now_ms: i64,
    ) -> Option<&'a CosmeticDef> {
        let id = profile.effective_equipped(
            category.key(),
            &|cid| {
                self.get(cid)
                    .map(|c| (c.price, c.min_rank, c.level_met(game_levels)))
            },
            now_ms,
        )?;
        // A stored row can name a cosmetic of another type; it must not act in this slot.
        self.get(id).filter(|c| c.category == category)
    }
}

/// Inner slots of a 6-row (54-slot) chest menu (rows 1..=4, cols 1..=7 = 28 items per page).
pub const PAGE_SLOTS: [usize; 28] = [
    10, 11, 12, 13, 14, 15, 16, 19, 20, 21, 22, 23, 24, 25, 28, 29, 30, 31, 32, 33, 34, 37, 38, 39, 40, 41,
    42, 43,
];

/// Bottom row of a category page. The Java `CosmeticMenu` places back at 45, the coin
/// display at 49 and close at 53; pagination (a Rust addition for >28-item categories)
/// uses the free slots 46 and 52 on either side of the back arrow.
pub const SLOT_BACK_CATEGORIES: usize = 45;
pub const SLOT_PREV_PAGE: usize = 46;
pub const SLOT_COINS: usize = 49;
pub const SLOT_NEXT_PAGE: usize = 52;
pub const SLOT_CLOSE: usize = 53;

/// Slot layout of the 4-row (36-slot) category selector (`CosmeticMenu.categories`).
pub const CATEGORY_ROWS: u8 = 4;
pub const CATEGORY_SLOTS: [usize; 14] = [10, 11, 12, 13, 22, 14, 15, 16, 19, 20, 21, 23, 24, 25];
pub const SLOT_CATEGORY_CLOSE: usize = 31;

/// Formats a coin balance with thousands separators (`String.format("%,d", coins)`).
pub fn format_coins(coins: i64) -> String {
    let digits = coins.unsigned_abs().to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3 + 1);
    if coins < 0 {
        out.push('-');
    }
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

#[derive(Clone, Debug)]
pub struct CosmeticCategoryEntry {
    pub slot: usize,
    pub category: CosmeticCategory,
    pub icon_material: String,
    pub title: Component,
    pub lore: Vec<Component>,
}

/// The 14-category selector shown by `/cosmetics` before a category is opened.
#[derive(Clone, Debug)]
pub struct CosmeticCategoryMenu {
    pub title: Component,
    pub entries: Vec<CosmeticCategoryEntry>,
    pub close_slot: usize,
    pub close_title: Component,
}

impl CosmeticCategoryMenu {
    pub fn build(
        catalog: &CosmeticCatalog,
        profile: &PlayerProfile,
        game_levels: &HashMap<String, i32>,
        now_ms: i64,
        messages: &Messages,
    ) -> Self {
        let entries = CosmeticCategory::ALL
            .iter()
            .enumerate()
            .map(|(i, &category)| {
                let equipped = catalog.equipped(profile, category, game_levels, now_ms);
                let lore = vec![messages.get(
                    "cosmetic.menu.category.lore",
                    &[
                        ("count", Placeholder::Text(catalog.of(category).len().to_string())),
                        (
                            "equipped",
                            Placeholder::Text(equipped.map_or_else(|| "없음".to_owned(), |c| c.name.clone())),
                        ),
                    ],
                )];
                let title = messages.parse(
                    &format!("{}<bold>{}</bold>", category.color_tag(), category.display_name()),
                    &[],
                );
                CosmeticCategoryEntry {
                    slot: CATEGORY_SLOTS[i],
                    category,
                    icon_material: category.icon().to_owned(),
                    title,
                    lore,
                }
            })
            .collect();
        Self {
            title: messages.get("cosmetic.menu.title", &[]),
            entries,
            close_slot: SLOT_CATEGORY_CLOSE,
            close_title: messages.get("cosmetic.menu.close", &[]),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CosmeticSlotState {
    Equipped,
    Owned,
    Purchasable,
    Locked,
}

#[derive(Clone, Debug)]
pub struct CosmeticMenuEntry {
    pub slot: usize,
    pub cosmetic_id: String,
    pub state: CosmeticSlotState,
    pub icon_material: String,
    pub title: Component,
    pub lore: Vec<Component>,
    pub glint: bool,
    pub price_for_buyer: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuNavAction {
    PrevPage(usize),
    BackToCategories,
    NextPage(usize),
}

/// One paginated 54-slot chest page for a cosmetic category.
#[derive(Clone, Debug)]
pub struct CosmeticMenuPage {
    pub category: CosmeticCategory,
    pub page: usize,
    pub total_pages: usize,
    pub title: Component,
    pub entries: Vec<CosmeticMenuEntry>,
    pub nav_buttons: Vec<(usize, MenuNavAction)>,
}

impl CosmeticMenuPage {
    pub fn build(
        catalog: &CosmeticCatalog,
        category: CosmeticCategory,
        profile: &PlayerProfile,
        game_levels: &HashMap<String, i32>,
        now_ms: i64,
        requested_page: usize,
        messages: &Messages,
    ) -> Self {
        let list = catalog.of(category);
        let per_page = PAGE_SLOTS.len();
        let total_pages = list.len().div_ceil(per_page).max(1);
        let page = requested_page.min(total_pages - 1);
        let rank = profile.active_rank(now_ms);
        let equipped = catalog.equipped(profile, category, game_levels, now_ms);

        let start = page * per_page;
        let end = (start + per_page).min(list.len());
        let mut entries = Vec::with_capacity(end - start);

        for (i, c) in list[start..end].iter().enumerate() {
            let is_equipped = equipped.is_some_and(|e| e.id == c.id);
            let is_owned = catalog.owns(profile, c, game_levels, now_ms);
            let level_ok = c.level_met(game_levels);
            let state = if is_equipped {
                CosmeticSlotState::Equipped
            } else if is_owned {
                CosmeticSlotState::Owned
            } else if rank.is_at_least(c.min_rank) && level_ok {
                CosmeticSlotState::Purchasable
            } else {
                CosmeticSlotState::Locked
            };
            let state_key = match state {
                CosmeticSlotState::Equipped => "equipped",
                CosmeticSlotState::Owned => "owned",
                CosmeticSlotState::Purchasable => "buy",
                CosmeticSlotState::Locked => "locked",
            };
            let price_for_buyer = c.discounted_price(rank);
            let mut lore = Vec::new();
            if let Some(desc) = &c.description {
                lore.push(messages.parse(desc, &[]));
            }
            if !c.is_free() {
                let key = if i64::from(price_for_buyer) == i64::from(c.price) {
                    "cosmetic.menu.price"
                } else {
                    "cosmetic.menu.price-reduced"
                };
                lore.push(messages.get(
                    key,
                    &[
                        ("price", Placeholder::Text(format_coins(price_for_buyer.into()))),
                        ("full", Placeholder::Text(format_coins(c.price.into()))),
                        ("discount", Placeholder::Text(rank.shop_discount().to_string())),
                    ],
                ));
            }
            if c.min_rank != Rank::Default {
                lore.push(messages.get(
                    "cosmetic.menu.rank",
                    &[(
                        "rank",
                        Placeholder::Component(messages.parse(c.min_rank.prefix(), &[])),
                    )],
                ));
            }
            if let Some(u) = &c.unlock {
                lore.push(messages.get(
                    "cosmetic.menu.level",
                    &[("level", Placeholder::Text(u.level.to_string()))],
                ));
            }
            lore.push(Component::text(""));
            let state_line = if state == CosmeticSlotState::Locked && !level_ok {
                "locked-level"
            } else {
                state_key
            };
            lore.push(messages.get(&format!("cosmetic.menu.state.{state_line}"), &[]));

            let icon_material = if state == CosmeticSlotState::Locked {
                "GRAY_DYE".to_owned()
            } else {
                c.icon.clone()
            };
            let title = messages.get(
                &format!("cosmetic.menu.name.{state_key}"),
                &[("name", Placeholder::Text(c.name.clone()))],
            );

            entries.push(CosmeticMenuEntry {
                slot: PAGE_SLOTS[i],
                cosmetic_id: c.id.clone(),
                state,
                icon_material,
                title,
                lore,
                glint: is_equipped,
                price_for_buyer,
            });
        }

        let mut nav_buttons = Vec::new();
        if page > 0 {
            nav_buttons.push((SLOT_PREV_PAGE, MenuNavAction::PrevPage(page - 1)));
        }
        nav_buttons.push((SLOT_BACK_CATEGORIES, MenuNavAction::BackToCategories));
        if page + 1 < total_pages {
            nav_buttons.push((SLOT_NEXT_PAGE, MenuNavAction::NextPage(page + 1)));
        }

        let title = if total_pages > 1 {
            messages.parse(
                &format!(
                    "{}{} <gray>({}/{})</gray>",
                    category.color_tag(),
                    category.display_name(),
                    page + 1,
                    total_pages
                ),
                &[],
            )
        } else {
            messages.parse(
                &format!("{}{}", category.color_tag(), category.display_name()),
                &[],
            )
        };

        Self {
            category,
            page,
            total_pages,
            title,
            entries,
            nav_buttons,
        }
    }
}
