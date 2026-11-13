package com.meteus.listener;

import com.meteus.arena.ArenaService;
import com.meteus.arena.Cell;
import com.meteus.game.FFAManager;
import com.meteus.game.FightSession;
import com.meteus.kit.FoodPolicy;
import com.meteus.kit.Kit;
import org.bukkit.Bukkit;
import org.bukkit.Location;
import org.bukkit.Material;
import org.bukkit.inventory.ItemStack;
import org.bukkit.entity.Entity;
import org.bukkit.entity.LivingEntity;
import org.bukkit.entity.Player;
import org.bukkit.entity.Projectile;
import org.bukkit.event.EventHandler;
import org.bukkit.event.EventPriority;
import org.bukkit.event.entity.EntityDamageByEntityEvent;
import org.bukkit.event.entity.EntityDamageEvent;
import org.bukkit.event.entity.EntityRegainHealthEvent;
import org.bukkit.event.entity.FoodLevelChangeEvent;
import org.bukkit.event.entity.PlayerDeathEvent;
import org.bukkit.event.entity.PotionSplashEvent;
import org.bukkit.event.Listener;
import org.bukkit.plugin.Plugin;
import org.bukkit.projectiles.ProjectileSource;

import org.bukkit.event.entity.ProjectileHitEvent;

import java.util.ArrayList;
import com.meteus.util.FastMath;
import com.meteus.util.NmsUtil;
import com.meteus.util.Players;
import java.util.UUID;

public final class CombatListener implements Listener {

    private final Plugin plugin;
    private final FFAManager ffa;
    private final ArenaService arena;

    /**
     * 파티 배틀 연동. 배틀 참가자는 1v1 세션이 아니므로 아래 "전투 중이 아니면 전부 취소"
     * 로직에 걸려 피해가 통째로 막힌다. 그래서 가장 먼저 배틀 쪽에 판정을 넘긴다.
     */
    private com.meteus.battle.PartyBattleService partyBattle;

    public CombatListener(Plugin plugin, FFAManager ffa, ArenaService arena) {
        this.plugin = plugin;
        this.ffa = ffa;
        this.arena = arena;
    }

    public void setPartyBattle(com.meteus.battle.PartyBattleService partyBattle) {
        this.partyBattle = partyBattle;
    }

    @EventHandler(priority = EventPriority.HIGH, ignoreCancelled = false)
    public void onDamage(EntityDamageEvent event) {
        if (event.isCancelled()) return;
        if (!(event.getEntity() instanceof Player victim)) return;

        Player attacker = attackerOf(event);

        // --- 파티 배틀: 팀 판정·탈락 처리를 배틀 서비스가 전담한다. ---
        if (partyBattle != null && partyBattle.isInBattle(victim)) {
            partyBattle.handleDamage(event, victim, attacker);
            return;
        }

        if (!arena.isArenaWorld(victim.getWorld())) return;

        FightSession session = ffa.getFight(victim);
        boolean fighting = session != null && session.isFighting();

        if (!fighting) {
            event.setCancelled(true);
            event.setDamage(0);
            if (event.getCause() == EntityDamageEvent.DamageCause.FALL) {
                victim.setFallDistance(0f);
            }

            if (event.getCause() == EntityDamageEvent.DamageCause.VOID) {
                if (session != null) {
                    Location spawn = session.roundSpawnOf(victim.getUniqueId());
                    victim.setFallDistance(0f);
                    victim.teleport(spawn != null ? spawn : arena.hubSpawn());
                } else {
                    ffa.returnToHub(victim);
                }
                return;
            }

            if (attacker != null && session == null
                    && ffa.isWaitingInHub(victim) && ffa.isWaitingInHub(attacker)) {
                ffa.handleChallengeHit(attacker, victim);
            }
            return;
        }

        if (attacker != null && !attacker.equals(victim) && !ffa.areOpponents(victim, attacker)) {
            event.setCancelled(true);
            return;
        }

        // 방패 방어 및 방패스턴 처리 (Paper skip-vanilla-damage-tick-when-shield-blocked 연동)
        if (attacker != null && event instanceof EntityDamageByEntityEvent byEntity) {
            handleShieldStun(attacker, victim, session, byEntity);
        }

        Kit kit = session.kit() != null ? session.kit() : ffa.getKit(victim);

        // 모든 PvP 킷의 타격 수를 기록한다. (랭크전 어뷰징 판정이 totalHitsOf를 사용하는데
        // 기존에는 BOXING에서만 기록해 비복싱 랭크전이 항상 "무타격 패작"으로 오판됐다.)
        if (attacker != null && !attacker.equals(victim)) {
            session.addHit(attacker.getUniqueId());
        }
        // COMBO: 공격 쿨다운 없이 100% 공격력 연타 + 피격 무적 틱(noDamageTicks) 제거
        if (kit != null && kit.id().equalsIgnoreCase("COMBO")) {
            victim.setNoDamageTicks(0);
            if (attacker != null) {
                NmsUtil.setAttackCooldownFull(attacker);
            }
        }

        // BOXING: 100타 선승제, 모든 타격 대미지 0 고정, 실시간 액션바
        if (kit != null && kit.id().equalsIgnoreCase("BOXING")) {
            event.setDamage(0.0f);
            if (attacker != null && !attacker.equals(victim)) {
                int myHits = session.hitsOf(attacker.getUniqueId());
                int oppHits = session.hitsOf(victim.getUniqueId());
                int diff = myHits - oppHits;
                String diffStr = diff > 0 ? ("<green>+" + diff + "</green>") : (diff < 0 ? ("<red>" + diff + "</red>") : "<gray>0</gray>");
                attacker.sendActionBar(com.meteus.util.Text.mini("<yellow><bold>나:</bold> <green>" + myHits + "</green></yellow> <gray>|</gray> <gold><bold>상대:</bold> <red>" + oppHits + "</red></gold> <gray>(" + diffStr + ")</gray> <dark_gray>[<aqua>목표: 100</aqua>]</dark_gray>"));

                int oppDiff = oppHits - myHits;
                String oppDiffStr = oppDiff > 0 ? ("<green>+" + oppDiff + "</green>") : (oppDiff < 0 ? ("<red>" + oppDiff + "</red>") : "<gray>0</gray>");
                victim.sendActionBar(com.meteus.util.Text.mini("<yellow><bold>나:</bold> <green>" + oppHits + "</green></yellow> <gray>|</gray> <gold><bold>상대:</bold> <red>" + myHits + "</red></gold> <gray>(" + oppDiffStr + ")</gray> <dark_gray>[<aqua>목표: 100</aqua>]</dark_gray>"));

                if (myHits >= 100) {
                    ffa.handleRoundDefeat(victim, attacker);
                }
            }
            return;
        }

        // 불사(Undying) 킷 (SUMO 포함): 데미지만 0으로 만들고, 이벤트는 살려둔다.
        // knockback / 히트 사운드 / hurt 애니메이션은 Paper 기본이 한 번 처리하고, HP는 줄지 않는다.
        // 데미지 0이 lastHurt로 남으면 다음 클릭마다 수직 넉백이 다시 들어가 COMBO처럼 하늘로 뜬다.
        if (kit != null && kit.isUndying()) {
            double incoming = event.getDamage();
            event.setDamage(0);
            Players.keepPaperHitIFrames(plugin, victim, incoming);
            return;
        }

        // 치명적 데미지(Lethal damage) 감지 시: 바닐라 사망 화면(You Died!)을 띄우지 않고
        // 즉시 라운드 패배/승리 로직으로 인계하여 부드러운 다음 라운드 진행 보장
        // getFinalDamage()는 흡수(absorption) 감소분이 이미 반영된 값이므로 체력과 직접 비교한다.
        // (흡수량을 더해 비교하면 흡수가 소진되는 실제 치명타를 놓쳐 사망 화면이 뜬다.
        //  Paper 구현상 체력 감소량 = getFinalDamage()이고, 흡수분은 별도로 차감된다.)
        // 회복량은 하드코딩 20 대신 최대 체력 속성을 사용한다(최대 체력이 다른 킷 대응).
        if (event.getFinalDamage() >= victim.getHealth()) {
            event.setCancelled(true);
            event.setDamage(0);
            Players.heal(victim);
            victim.setFireTicks(0);
            victim.setFallDistance(0);
            // 자기 투사체(화살 자해 등)로 쓰러진 경우 킬 크레딧이 자신에게 돌아가지 않도록 killer를 null로 넘긴다.
            // handleRoundDefeat은 killer == null이면 상대를 승자로 간주한다.
            ffa.handleRoundDefeat(victim, attacker != null && !attacker.equals(victim) ? attacker : null);
        }
    }

    private void handleShieldStun(Player attacker, Player victim, FightSession session, EntityDamageByEntityEvent event) {
        if (!victim.isBlocking()) return;
        boolean stunEnabled;
        if (session != null) {
            stunEnabled = session.settings().shieldStun();
        } else {
            Kit kit = ffa.getKit(victim);
            stunEnabled = kit == null || kit.isShieldStun();
        }

        if (stunEnabled) {
            // 방패스턴 활성화: Paper의 skip-vanilla-damage-tick-when-shield-blocked와 연동하여
            // 방패 피격 시 발생하는 바닐라 무적 틱(i-frame)을 없애 즉시 후속타가 들어가도록 보장
            victim.setNoDamageTicks(0);
        } else {
            // 해당 킷에서 방패스턴이 비활성화된 경우 바닐라 무적 틱(20틱) 부여
            victim.setNoDamageTicks(20);
        }
    }

    private Player attackerOf(EntityDamageEvent event) {
        if (event instanceof EntityDamageByEntityEvent byEntity) {
            Entity damager = byEntity.getDamager();
            if (damager instanceof Player p) return p;
            if (damager instanceof Projectile proj && proj.getShooter() instanceof Player p) return p;
        }
        return null;
    }

    @EventHandler
    public void onDeath(PlayerDeathEvent event) {
        Player player = event.getPlayer();
        // 아레나/듀얼 사망에만 적용한다. 난투장·POT 사망 드랍은 UhcPotCombatListener 가 막는다.
        if (!arena.isArenaWorld(player.getWorld()) && ffa.getFight(player) == null) return;
        event.deathMessage(null);
        event.getDrops().clear();
        event.setDroppedExp(0);
        ffa.handleDeath(player);
    }

    @EventHandler(ignoreCancelled = true)
    public void onRegainHealth(EntityRegainHealthEvent event) {
        if (!(event.getEntity() instanceof Player player)) return;
        if (!arena.isArenaWorld(player.getWorld())) return;

        if (partyBattle != null && partyBattle.isInBattle(player)) {
            if (event.getRegainReason() == EntityRegainHealthEvent.RegainReason.SATIATED) {
                Kit kit = partyBattle.kitOf(player);
                boolean naturalRegen = partyBattle.isFighting(player) && (kit == null || kit.isNaturalRegen());
                if (!naturalRegen) event.setCancelled(true);
            }
            return;
        }

        if (event.getRegainReason() == EntityRegainHealthEvent.RegainReason.SATIATED) {
            FightSession session = ffa.getFight(player);
            boolean naturalRegen;
            if (session != null) {
                naturalRegen = session.settings().naturalRegen();
            } else {
                Kit kit = ffa.getKit(player);
                naturalRegen = kit == null || kit.isNaturalRegen();
            }
            if (!naturalRegen) {
                event.setCancelled(true);
            }
        }
    }

    @EventHandler(ignoreCancelled = true)
    public void onFood(FoodLevelChangeEvent event) {
        if (!(event.getEntity() instanceof Player player)) return;
        if (!arena.isArenaWorld(player.getWorld())) return;

        if (partyBattle != null && partyBattle.isInBattle(player)) {
            Kit battleKit = partyBattle.kitOf(player);
            boolean battleHungerLocked = !partyBattle.isFighting(player)
                    || (battleKit != null && battleKit.isHungerLocked());
            if (battleHungerLocked) {
                event.setCancelled(true);
                player.setFoodLevel(20);
            }
            return;
        }

        FightSession session = ffa.getFight(player);
        if (session == null) {
            event.setCancelled(true);
            player.setFoodLevel(20);
            return;
        }
        boolean hungerLocked = session.settings().hungerLocked();
        if (hungerLocked) {
            event.setCancelled(true);
            player.setFoodLevel(20);
        }
    }

    @EventHandler
    public void onInteract(org.bukkit.event.player.PlayerInteractEvent event) {
        Player player = event.getPlayer();
        if (!arena.isArenaWorld(player.getWorld())) return;

        var action = event.getAction();
        if (event.getHand() == null) return;
        if (action != org.bukkit.event.block.Action.RIGHT_CLICK_AIR && action != org.bukkit.event.block.Action.RIGHT_CLICK_BLOCK) return;

        ItemStack item = event.getItem();
        if (!Players.isGoldenHead(item)) return;

        event.setCancelled(true);

        FightSession session = ffa.getFight(player);
        if (session == null || !session.isFighting() || ffa.isFrozen(player)) {
            return;
        }

        if (player.hasCooldown(Material.PLAYER_HEAD)) {
            int remaining = player.getCooldown(Material.PLAYER_HEAD);
            player.sendActionBar(com.meteus.util.Text.mini("<red>골든 헤드 재사용 대기 중: " + String.format("%.1f", remaining / 20.0) + "초</red>"));
            player.playSound(player.getLocation(), org.bukkit.Sound.BLOCK_NOTE_BLOCK_BASS, 0.8f, 1f);
            return;
        }

        if (item.getAmount() <= 1) {
            player.getInventory().setItem(event.getHand(), null);
        } else {
            item.setAmount(item.getAmount() - 1);
            player.getInventory().setItem(event.getHand(), item);
        }
        player.setCooldown(Material.PLAYER_HEAD, 200); // 10초 쿨타임 (200틱)
        player.addPotionEffect(new org.bukkit.potion.PotionEffect(org.bukkit.potion.PotionEffectType.REGENERATION, 5 * 20, 1, false, true, true)); // 재생 II 5초
        player.addPotionEffect(new org.bukkit.potion.PotionEffect(org.bukkit.potion.PotionEffectType.ABSORPTION, 120 * 20, 0, false, true, true)); // 흡수 I 2분 (120초)
        player.playSound(player.getLocation(), org.bukkit.Sound.ENTITY_PLAYER_BURP, 1f, 1.2f);
        player.playSound(player.getLocation(), org.bukkit.Sound.ITEM_TOTEM_USE, 0.35f, 1.8f);
        player.sendActionBar(com.meteus.util.Text.mini("<gold><bold>골든 헤드</bold>를 섭취했습니다! <gray>(재생 II 5초, 흡수 I 2분)</gray></gold>"));
    }

    @EventHandler(ignoreCancelled = true)
    public void onSplash(PotionSplashEvent event) {
        if (!arena.isArenaWorld(event.getEntity().getWorld())) return;
        ProjectileSource source = event.getPotion().getShooter();
        if (!(source instanceof Player thrower)) return;

        FightSession session = ffa.getFight(thrower);
        boolean fighting = session != null && session.isFighting();
        boolean inPartyBattle = partyBattle != null && partyBattle.isFighting(thrower);

        if (!fighting && !inPartyBattle) {
            for (LivingEntity affected : event.getAffectedEntities()) {
                event.setIntensity(affected, 0);
            }
            return;
        }

        // MEPER 연동 가시성 기반 격리:
        // 던진 사람(thrower) 기준으로 보이지 않는 대상(다른 셀의 1v1 결투 유저, 관전자, 차단 유저 등)은
        // 스플래시 효과 강도를 0으로 하여 완전 격리한다.
        for (LivingEntity affected : new ArrayList<>(event.getAffectedEntities())) {
            if (affected.equals(thrower)) continue;
            if (affected instanceof Player targetPlayer) {
                if (!thrower.canSee(targetPlayer)) {
                    event.setIntensity(affected, 0);
                    continue;
                }
                // 1v1 결투 중인 경우 결투 상대방만 적용 (그 외 관전자나 기타 엔티티 제외)
                if (session != null) {
                    UUID opponentId = session.opponentOf(thrower.getUniqueId());
                    if (!targetPlayer.getUniqueId().equals(opponentId)) {
                        event.setIntensity(affected, 0);
                    }
                }
            }
        }
    }

    @EventHandler(priority = EventPriority.HIGHEST, ignoreCancelled = true)
    public void onProjectileHit(ProjectileHitEvent event) {
        if (event.getHitEntity() instanceof Player player) {
            if (ffa.isSpectating(player)) {
                event.setCancelled(true);
                return;
            }
            // MEPER 연동: 발사자가 피해자를 볼 수 없는 경우 (다른 셀의 1v1 결투자, 관전자 등) 피격 무효화
            if (event.getEntity().getShooter() instanceof Player shooter && !shooter.canSee(player)) {
                event.setCancelled(true);
            }
        }
    }

    @EventHandler(priority = EventPriority.HIGH, ignoreCancelled = true)
    public void onProjectileLaunch(org.bukkit.event.entity.ProjectileLaunchEvent event) {
        if (!(event.getEntity().getShooter() instanceof Player shooter)) return;
        if (!arena.isArenaWorld(shooter.getWorld())) return;

        FightSession session = ffa.getFight(shooter);
        boolean fighting = session != null && session.isFighting();
        boolean inPartyBattle = partyBattle != null && partyBattle.isFighting(shooter);

        if (!fighting && !inPartyBattle) {
            event.setCancelled(true);
            shooter.updateInventory();
            // 허브에서 킷을 든 채 던질 때는 카운트다운 안내가 아니라 "전투 중이 아님" 안내를 보여 준다.
            shooter.sendMessage(session == null
                    ? com.meteus.util.Messages.cannotAttackWaiting()
                    : com.meteus.util.Messages.combatBlockedCountdown());
            return;
        }

        // MEPER 투사체 격리 및 관전자/참가자 렌더링 최적화:
        // 투사체를 기본 숨김(setVisibleByDefault(false)) 처리하여 다른 1v1 셀의 유저에게 보이지 않게 하고,
        // 해당 교전의 관련자(결투 상대, 파티 배틀 멤버, 관전자)에게만 showEntity로 표시한다.
        org.bukkit.entity.Projectile projectile = event.getEntity();
        projectile.setVisibleByDefault(false);
        shooter.showEntity(plugin, projectile);

        if (session != null) {
            Player opponent = Bukkit.getPlayer(session.opponentOf(shooter.getUniqueId()));
            if (opponent != null && opponent.isOnline()) {
                opponent.showEntity(plugin, projectile);
            }
            // 1v1 아레나 관전자들에게도 투사체 표시 (MEPER가 충돌/대미지는 자동 배제)
            for (UUID specId : ffa.spectators()) {
                Player spec = Bukkit.getPlayer(specId);
                if (spec != null && spec.isOnline() && spec.getWorld().equals(shooter.getWorld())) {
                    spec.showEntity(plugin, projectile);
                }
            }
        } else if (inPartyBattle && partyBattle != null) {
            var battleSession = partyBattle.sessionOf(shooter);
            if (battleSession != null) {
                for (UUID memberId : battleSession.allMembers()) {
                    Player p = Bukkit.getPlayer(memberId);
                    if (p != null && p.isOnline() && !p.equals(shooter)) {
                        p.showEntity(plugin, projectile);
                    }
                }
            }
        }
    }

    @EventHandler(priority = EventPriority.MONITOR, ignoreCancelled = true)
    public void onItemHeld(org.bukkit.event.player.PlayerItemHeldEvent event) {
        Player player = event.getPlayer();
        if (!arena.isArenaWorld(player.getWorld())) return;

        FightSession session = ffa.getFight(player);
        if (session == null || !session.isFighting()) return;

        boolean attributeSwap = session.settings() != null ? session.settings().attributeSwap() : (session.kit() == null || session.kit().isAttributeSwap());
        if (!attributeSwap) return;

        float previousCooldown = player.getAttackCooldown();
        // 스왑 직후 쿨다운 게이지 보존 / 완충 (다음 틱에 적용)
        Bukkit.getScheduler().runTask(plugin, () -> {
            if (!player.isOnline()) return;
            if (previousCooldown >= 0.85f) {
                NmsUtil.setAttackCooldownFull(player);
            } else {
                int ticks = (int) (previousCooldown * 20.0f);
                NmsUtil.setAttackStrengthTicker(player, Math.max(ticks, 10));
            }
        });
    }

    @EventHandler(priority = EventPriority.HIGH)
    public void onExpBottle(org.bukkit.event.entity.ExpBottleEvent event) {
        if (!arena.isArenaWorld(event.getEntity().getWorld())) return;
        ProjectileSource source = event.getEntity().getShooter();
        if (!(source instanceof Player player)) return;

        FightSession session = ffa.getFight(player);
        boolean expAbsorption;
        if (session != null && session.settings() != null) {
            expAbsorption = session.settings().expAbsorption();
        } else {
            Kit kit = session != null ? session.kit() : ffa.getKit(player);
            expAbsorption = (kit == null || kit.isExpAbsorption());
        }

        if (!expAbsorption) {
            event.setExperience(0);
            event.setShowEffect(false);
            return;
        }

        // 기본적으로 빠릿빠릿한 경험치 흡수: 병이 깨지는 순간 즉시 경험치 및 수선(Mending) 적용
        int exp = event.getExperience();
        if (exp > 0) {
            player.giveExp(exp, true);
            player.playSound(player.getLocation(), org.bukkit.Sound.ENTITY_EXPERIENCE_ORB_PICKUP, 0.5f, 1.2f);
            event.setExperience(0);
            event.setShowEffect(false);
        }
    }

    @EventHandler(priority = EventPriority.MONITOR, ignoreCancelled = true)
    public void onSumoMove(org.bukkit.event.player.PlayerMoveEvent event) {
        if (!event.hasChangedPosition()) return;
        Player player = event.getPlayer();
        if (!arena.isArenaWorld(player.getWorld())) return;
        FightSession session = ffa.getFight(player);
        if (session == null || !session.isFighting()) return;
        Kit kit = session.kit();
        if (kit == null || !kit.id().equalsIgnoreCase("SUMO")) return;

        Location to = event.getTo();
        Cell cell = session.cell();
        Location sumoCenter = arena != null ? arena.sumoCenter() : null;
        double cx = cell != null ? (cell.centerX() + 0.5) : (sumoCenter != null ? sumoCenter.getX() : 500.5);
        double cz = cell != null ? (cell.centerZ() + 0.5) : (sumoCenter != null ? sumoCenter.getZ() : 0.5);
        double floorY = cell != null ? cell.floorY() : arena.floorY();

        double dx = to.getX() - cx;
        double dz = to.getZ() - cz;
        double distSq = FastMath.distanceSq(to.getX(), to.getZ(), cx, cz);

        // 원형 플랫폼 중심 기준 플랫폼 반경 밖으로 밀려나거나 바닥 기준 4블록 아래(Y < 기준-4)로 추락 시 즉시 패배 처리
        // 반경은 셀 설정을 따른다 (하드코딩 시 격리 반경 변경 후 판정이 어긋난다).
        double ring = cell != null ? Math.max(5, cell.radius()) : 13.0;
        if (distSq > (ring * ring) || to.getY() < (floorY - 4.0)) {
            UUID oppId = session.opponentOf(player.getUniqueId());
            Player opponent = Bukkit.getPlayer(oppId);
            ffa.handleRoundDefeat(player, opponent);
        }
    }
}
