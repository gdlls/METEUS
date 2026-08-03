package org.qoneq.minestom.listener;

import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.serializer.legacy.LegacyComponentSerializer;
import net.minestom.server.entity.Player;
import net.minestom.server.entity.attribute.Attribute;
import net.minestom.server.event.Event;
import net.minestom.server.event.EventNode;
import net.minestom.server.event.entity.EntityAttackEvent;
import net.minestom.server.event.entity.EntityDamageEvent;
import net.minestom.server.entity.damage.Damage;
import org.qoneq.minestom.manager.WorldManager;
import org.qoneq.minestom.party.PartyManager;
import org.qoneq.minestom.duel.DuelArena;
import org.qoneq.minestom.manager.DuelManager;
import net.minestom.server.entity.Entity;

import java.util.Map;
import java.util.UUID;
import java.util.concurrent.ConcurrentHashMap;

import org.qoneq.minestom.game.GameManager;
import org.qoneq.minestom.game.FFAMode;

import io.github.togar2.pvp.damage.DamageTypeInfo;
import io.github.togar2.pvp.entity.explosion.CrystalEntity;

public class CombatListener {
    private final PartyManager partyManager;
    private final WorldManager worldManager;
    private final GameManager gameManager;
    private final org.qoneq.minestom.manager.BlockManager blockManager;
    private DuelManager duelManager;

    private final Map<UUID, Long> combatTags = new ConcurrentHashMap<>(); // Expiry time
    private final Map<UUID, CombatSession> activeSessions = new ConcurrentHashMap<>();
    
    // 64 striped locks for fine-grained locking based on UUID hashcode
    private final Object[] sessionLocks = new Object[64];
    {
        for (int i = 0; i < sessionLocks.length; i++) {
            sessionLocks[i] = new Object();
        }
    }
    
    private Object getLockFor(UUID uuid) {
        return sessionLocks[Math.abs(uuid.hashCode()) % sessionLocks.length];
    }

    private final long combatTagDurationMillis;

    private static class CombatSession {
        final UUID p1, p2;
        long lastHitTime;

        CombatSession(UUID p1, UUID p2) {
            this.p1 = p1;
            this.p2 = p2;
            this.lastHitTime = System.currentTimeMillis();
        }
    }

    public void onDisconnect(Player player) {
        UUID uuid = player.getUuid();
        removeSessionInternal(uuid);
        combatTags.remove(uuid);
        GLOBAL_LAST_ATTACKER.remove(uuid);
        GLOBAL_LAST_ATTACKER.values().removeIf(attackerId -> attackerId.equals(uuid));
    }

    public CombatListener(PartyManager partyManager, WorldManager worldManager,
            GameManager gameManager, org.qoneq.minestom.manager.BlockManager blockManager, DuelManager duelManager,
            long combatTagDurationMillis) {
        this.partyManager = partyManager;
        this.worldManager = worldManager;
        this.gameManager = gameManager;
        this.blockManager = blockManager;
        this.duelManager = duelManager;
        this.combatTagDurationMillis = Math.max(0L, combatTagDurationMillis);
    }

    private static final LegacyComponentSerializer LEGACY_SERIALIZER = LegacyComponentSerializer.legacySection();

    private Component legacy(String text) {
        return LEGACY_SERIALIZER.deserialize(text);
    }

    public void setDuelManager(DuelManager duelManager) {
        this.duelManager = duelManager;
    }

    public void register(EventNode<Event> node) {
        EventNode<Event> authorizationNode = EventNode.all("server-combat-authorization");
        authorizationNode.setPriority(-100);
        node.addChild(authorizationNode);

        authorizationNode.addListener(io.github.togar2.pvp.events.PrepareAttackEvent.class, event -> {
            if (!(event.getEntity() instanceof Player attacker) || !(event.getTarget() instanceof Player victim)) return;

            if (attacker.getInstance() == worldManager.getLobby() || victim.getInstance() == worldManager.getLobby()) {
                event.setCancelled(true);
                return;
            }

            if (org.qoneq.minestom.manager.CountdownManager.isCountdowning(attacker) ||
                    org.qoneq.minestom.manager.CountdownManager.isCountdowning(victim)) {
                attacker.sendMessage(legacy("§c[!] 카운트다운 중에는 공격할 수 없습니다."));
                event.setCancelled(true);
                return;
            }

            if (blockManager != null && (blockManager.isBlocked(attacker.getUuid(), victim.getUuid()) ||
                    blockManager.isBlocked(victim.getUuid(), attacker.getUuid()))) {
                event.setCancelled(true);
                return;
            }

            if (partyManager.areInSameParty(attacker.getUuid(), victim.getUuid())) {
                attacker.sendMessage(legacy("§c[!] 파티원을 공격할 수 없습니다."));
                event.setCancelled(true);
                return;
            }

            DuelArena a1 = getArena(attacker);
            DuelArena a2 = getArena(victim);
            boolean bothInDuel = a1 != null && a2 != null && a1 == a2;
            boolean bothInFfaCombat = isFfaCombatPair(attacker, victim);

            if (isFFAWorld(attacker) && isFFAWorld(victim) && !bothInDuel && !bothInFfaCombat) {
                if (gameManager.getGameMode("ffa") instanceof FFAMode ffa && !ffa.canAttack(attacker, victim)) {
                    handleFfaChallengeHit(ffa, attacker, victim);
                    event.setCancelled(true);
                    return;
                }
            }

            if (!isFFAWorld(victim) && !bothInDuel && !bothInFfaCombat) {
                event.setCancelled(true);
            }
        });

        node.addListener(EntityAttackEvent.class, event -> {
            if (event.getTarget() instanceof CrystalEntity) return;

            if (!(event.getEntity() instanceof Player attacker) || !(event.getTarget() instanceof Player victim))
                return;

            // Prevent PVP during countdown (cancel attack event)
            if (org.qoneq.minestom.manager.CountdownManager.isCountdowning(attacker) ||
                org.qoneq.minestom.manager.CountdownManager.isCountdowning(victim)) {
                attacker.sendMessage(legacy("§c[!] 카운트다운 중에는 공격할 수 없습니다."));
                return;
            }

            if (blockManager != null && (blockManager.isBlocked(attacker.getUuid(), victim.getUuid()) ||
                                       blockManager.isBlocked(victim.getUuid(), attacker.getUuid()))) {
                return;
            }

            if (partyManager.areInSameParty(attacker.getUuid(), victim.getUuid())) {
                attacker.sendMessage(legacy("§c[!] 파티원을 공격할 수 없습니다."));
                return;
            }
            
            // Combat isolation: In shared maps, only fighting players can interact
            if (isInSharedMap(attacker) && isInSharedMap(victim)) {
                if (!areFightingEachOther(attacker, victim)) {
                    // One is fighting someone else, or neither is fighting - block interaction
                    if (isInCombat(attacker) || isInCombat(victim)) {
                        // Can't cancel attack event, but we can prevent damage in damage event
                        // Just return here - actual blocking happens in EntityDamageEvent
                        return;
                    }
                }
            }
        });

        // Damage authorization must run before the vanilla damage feature.
        // Otherwise a later cancellation can still leave armor wear, shield
        // cooldowns, knockback, sounds, combat tracking, or exhaustion behind.
        authorizationNode.addListener(EntityDamageEvent.class, event -> {
            if (event.getEntity() instanceof CrystalEntity) return;
            
            if (!(event.getEntity() instanceof Player victim)) return;

            // 로비에서는 모든 데미지 취소
            Damage damage = event.getDamage();

            // 로비에서는 폭발 피해 포함 모든 데미지 취소 (보호)
            if (victim.getInstance() == worldManager.getLobby()) {
                event.setCancelled(true);
                return;
            }
            
            Entity attackerEntity = damage.getAttacker();
            
            // Extract actual attacker from projectiles, crystals, TNT, etc.
            Player actualAttacker = resolvePlayer(attackerEntity);

            if (actualAttacker != null && actualAttacker == victim) {
                return;
            }

            if (actualAttacker != null) {
                if (org.qoneq.minestom.manager.CountdownManager.isCountdowning(actualAttacker) ||
                        org.qoneq.minestom.manager.CountdownManager.isCountdowning(victim)) {
                    event.setCancelled(true);
                    return;
                }
                if (partyManager.areInSameParty(actualAttacker.getUuid(), victim.getUuid())) {
                    event.setCancelled(true);
                    return;
                }
                if (blockManager != null && (blockManager.isBlocked(actualAttacker.getUuid(), victim.getUuid()) || 
                                           blockManager.isBlocked(victim.getUuid(), actualAttacker.getUuid()))) {
                    event.setCancelled(true);
                    return;
                }
            }

            Boolean canBuild = victim.getInstance() == null ? null
                    : victim.getInstance().getTag(net.minestom.server.tag.Tag.Boolean("can_build"));
            if (DamageTypeInfo.of(damage.getType()).explosive() && Boolean.TRUE.equals(canBuild)) {
                if (actualAttacker != null) {
                    tagPair(actualAttacker, victim);
                }
                return;
            }
            
            // Check if players are in a duel - duel takes precedence over FFA logic
            DuelArena duelAttackersArena = getArena(actualAttacker);
            DuelArena duelVictimsArena = getArena(victim);
            boolean bothInDuel = duelAttackersArena != null && duelVictimsArena != null && duelAttackersArena == duelVictimsArena;
            boolean bothInFfaCombat = actualAttacker != null && isFfaCombatPair(actualAttacker, victim);

            if (isFFAWorld(victim)) {
                if (!(gameManager.getGameMode("ffa") instanceof FFAMode ffa)) return;

                if (actualAttacker != null) {
                    // If both players are in the same duel, skip FFA challenge logic
                    if (bothInDuel) {
                        tagPair(actualAttacker, victim);
                        return;
                    }

                    if (!ffa.canAttack(actualAttacker, victim)) {
                        UUID attackerId = actualAttacker.getUuid();
                        UUID victimId = victim.getUuid();
                        
                        // Check for mutual pending hits (both players must hit each other)
                        if (ffa.getPendingHit(victimId) != null && ffa.getPendingHit(victimId).equals(attackerId)) {
                            // Victim already has a pending hit from attacker - mutual agreement!
                            ffa.clearPendingHit(attackerId);
                            ffa.clearPendingHit(victimId);
                            ffa.startCombat(actualAttacker, victim);
                            actualAttacker.sendMessage(legacy("§a[!] 전투가 시작되었습니다!"));
                            victim.sendMessage(legacy("§a[!] 전투가 시작되었습니다!"));
                            event.setCancelled(true);
                        } else {
                            // Set pending hit from attacker to victim
                            ffa.setPendingHit(attackerId, victimId);
                            actualAttacker.sendMessage(legacy("§e" + victim.getUsername() + "님에게 결투를 신청했습니다! (서로가 서로를 때려야 시작됩니다)"));
                            victim.sendMessage(legacy("§e" + actualAttacker.getUsername() + "님이 결투를 신청했습니다! (때려서 수락하세요)"));
                            event.setCancelled(true);
                        }
                        return;
                    }
                    tagPair(actualAttacker, victim);
                } else {
                    if (victim.isInvulnerable()) {
                        event.setCancelled(true);
                    }
                }
            } else {
                // Non-FFA worlds (duels, party battles) - always track combat
                if (actualAttacker != null) {
                    if (!bothInDuel && !bothInFfaCombat) {
                        event.setCancelled(true);
                        return;
                    }
                    tagPair(actualAttacker, victim);
                }
            }
        });

        node.addListener(net.minestom.server.event.player.PlayerDeathEvent.class, event -> {
            Player victim = event.getPlayer();
            victim.getInventory().clear();
            org.qoneq.minestom.util.PlayerUtils.clearEquipment(victim);
            if (getArena(victim) != null) return;
            
            if (isFFAWorld(victim)) return;
            
            victim.respawn();
            victim.setHealth((float) victim.getAttributeValue(Attribute.MAX_HEALTH));
            org.qoneq.minestom.util.FoodPolicy.lock(victim);
            victim.clearEffects();
            victim.setFireTicks(0);
        });

        node.addListener(io.github.togar2.pvp.events.FinalDamageEvent.class, event -> {
            if (!(event.getEntity() instanceof Player victim)) return;
            
            org.qoneq.minestom.kit.PVPKit victimKit = getPlayerKit(victim);
            if (victimKit == org.qoneq.minestom.kit.PVPKit.SUMO) {
                event.getDamage().setAmount(0f);
            }
            
            Entity attackerEntity = event.getDamage().getAttacker();
            Player actualAttacker = resolvePlayer(attackerEntity);
            if (actualAttacker != null) {
                org.qoneq.minestom.kit.PVPKit attackerKit = getPlayerKit(actualAttacker);
                if (attackerKit == org.qoneq.minestom.kit.PVPKit.ONEHIT) {
                    event.getDamage().setAmount(9999f);
                }
            }
        });
        node.addListener(io.github.togar2.pvp.events.PickupEntityEvent.class, event -> {
            Player player = event.getPlayer();
            if (gameManager.isWaitingInFFA(player)) {
                event.setCancelled(true);
                return;
            }
            if (!org.qoneq.minestom.util.CombatEntityOwnership.canCollect(event.getEntity(), player)) {
                event.setCancelled(true);
            }
        });

        node.addListener(net.minestom.server.event.item.PickupItemEvent.class, event -> {
            if (event.getLivingEntity() instanceof Player player) {
                if (gameManager.isWaitingInFFA(player)) {
                    event.setCancelled(true);
                    return;
                }
                if (!org.qoneq.minestom.util.CombatEntityOwnership.canCollect(event.getItemEntity(), player)) {
                    event.setCancelled(true);
                }
            }
        });


        node.addListener(net.minestom.server.event.player.PlayerMoveEvent.class, event -> {
            Player player = event.getPlayer();
            if (player.getInstance() == null || player.getInstance() == worldManager.getLobby()) return;
            
            org.qoneq.minestom.kit.PVPKit kit = getPlayerKit(player);
            if (kit == org.qoneq.minestom.kit.PVPKit.SUMO) {
                net.minestom.server.coordinate.Pos center = null;
                DuelArena duelArena = getArena(player);
                if (duelArena != null) {
                    net.minestom.server.coordinate.Pos s1 = duelArena.getSpawn1();
                    net.minestom.server.coordinate.Pos s2 = duelArena.getSpawn2();
                    if (s1 != null && s2 != null) {
                        center = new net.minestom.server.coordinate.Pos((s1.x() + s2.x()) / 2.0, (s1.y() + s2.y()) / 2.0, (s1.z() + s2.z()) / 2.0);
                    } else if (s1 != null) {
                        center = s1;
                    }
                } else if (gameManager.isInGame(player)) {
                    center = worldManager.isFfaInstance(player.getInstance()) 
                        ? worldManager.getKitArenaSpawn() 
                        : worldManager.getPvpArenaSpawn();
                }

                if (center != null) {
                    double dx = event.getNewPosition().x() - center.x();
                    double dz = event.getNewPosition().z() - center.z();
                    double distSq = dx * dx + dz * dz;
                    double deathRadius = 13.0; // 반지름 10m 경기장에서 조금 벗어나면 탈락 (약 3블럭 여유)

                    // 경기장에서 몇블럭 벗어나거나 아래로 떨어지면 사망
                    if (distSq > deathRadius * deathRadius || event.getNewPosition().y() < center.y() - 4.0) {
                        if (player.getHealth() > 0) {
                            player.setHealth(0f);
                        }
                    }
                }
            }
        });

        node.addListener(net.minestom.server.event.instance.AddEntityToInstanceEvent.class, event -> {
            Entity entity = event.getEntity();
            if (entity instanceof Player) return;
            
            Player owner = resolvePlayer(entity);
            if (owner != null && isFFAWorld(owner)) {
                // If the owner is in an FFA world and is in combat, isolate their spawned entities
                // (like projectiles, fishing hooks, etc.) so only they and their opponent can see them.
                if (gameManager.getGameMode("ffa") instanceof FFAMode ffa) {
                    if (ffa.isInCombat(owner)) {
                        entity.updateViewableRule(viewer -> {
                            if (!(viewer instanceof Player other)) return true;
                            return owner.equals(other) || ffa.isFighting(owner, other);
                        });
                    } else {
                        // If owner is not in combat (e.g. waiting in FFA), they shouldn't be spawning combat entities anyway,
                        // but just in case, hide it from people in combat.
                        entity.updateViewableRule(viewer -> {
                            if (!(viewer instanceof Player other)) return true;
                            return !ffa.isInCombat(other);
                        });
                    }
                }
            }
        });
    }

    private boolean isFFAWorld(Player player) {
        return player.getInstance() != null && worldManager.isFfaInstance(player.getInstance());
    }

    /**
     * Authorizes indirect combat effects before they collide or apply. Direct
     * attacks are still checked by the event listeners above; this closes the
     * equivalent projectile, explosion and area-effect paths.
     */
    public boolean canCombatEffect(Entity source, Entity target) {
        Player sourcePlayer = resolvePlayer(source);
        Player targetPlayer = resolvePlayer(target);
        if (sourcePlayer == null || targetPlayer == null || sourcePlayer == targetPlayer) return true;
        if (sourcePlayer.getGameMode() == net.minestom.server.entity.GameMode.SPECTATOR
                || targetPlayer.getGameMode() == net.minestom.server.entity.GameMode.SPECTATOR) return false;
        if (sourcePlayer.getInstance() == null || sourcePlayer.getInstance() != targetPlayer.getInstance()) return false;
        if (sourcePlayer.getInstance() == worldManager.getLobby()) return false;
        if (org.qoneq.minestom.manager.CountdownManager.isCountdowning(sourcePlayer)
                || org.qoneq.minestom.manager.CountdownManager.isCountdowning(targetPlayer)) return false;
        if (blockManager != null && (blockManager.isBlocked(sourcePlayer.getUuid(), targetPlayer.getUuid())
                || blockManager.isBlocked(targetPlayer.getUuid(), sourcePlayer.getUuid()))) return false;
        if (partyManager.areInSameParty(sourcePlayer.getUuid(), targetPlayer.getUuid())) return false;

        DuelArena sourceArena = getArena(sourcePlayer);
        DuelArena targetArena = getArena(targetPlayer);
        if (sourceArena != null || targetArena != null) {
            return sourceArena != null && sourceArena == targetArena;
        }
        if (isFFAWorld(sourcePlayer)) {
            return isFfaCombatPair(sourcePlayer, targetPlayer);
        }
        if (isInSharedMap(sourcePlayer) || isInSharedMap(targetPlayer)) {
            return areFightingEachOther(sourcePlayer, targetPlayer);
        }
        return true;
    }

    private Player resolvePlayer(Entity entity) {
        if (entity instanceof Player player) return player;
        if (entity instanceof io.github.togar2.pvp.entity.projectile.CustomEntityProjectile projectile
                && projectile.getShooter() instanceof Player shooter) return shooter;
        UUID owner = org.qoneq.minestom.util.CombatEntityOwnership.ownerOf(entity);
        return owner == null ? null : net.minestom.server.MinecraftServer.getConnectionManager()
                .getOnlinePlayerByUuid(owner);
    }

    private static final Map<UUID, UUID> GLOBAL_LAST_ATTACKER = new java.util.concurrent.ConcurrentHashMap<>();

    public static UUID getLastAttacker(UUID uuid) {
        return GLOBAL_LAST_ATTACKER.get(uuid);
    }

    public static void clearGlobalLastAttacker(UUID uuid) {
        GLOBAL_LAST_ATTACKER.remove(uuid);
    }

    /**
     * Set the last attacker for {@code victim} to {@code attacker}.  Used by
     * the vanilla 1.21.11 combat engine so {@link DeathMessageListener} can
     * see who landed the killing blow without duplicating the bookkeeping.
     */
    public static void markLastAttacker(UUID victim, UUID attacker) {
        GLOBAL_LAST_ATTACKER.put(victim, attacker);
    }

    /**
     * Drop a "last attacker" pointer from a single direction.  Inverse of
     * {@link #markLastAttacker} for cleanup paths.
     */
    public static void clearLastAttackerFrom(UUID attacker) {
        GLOBAL_LAST_ATTACKER.values().removeIf(attacker::equals);
    }

    public void tagPair(Player p1, Player p2) {
        UUID u1 = p1.getUuid();
        UUID u2 = p2.getUuid();
        long now = System.currentTimeMillis();
        long expiry = now + combatTagDurationMillis;

        // Fast path for existing correct session without locking
        CombatSession s1 = activeSessions.get(u1);
        CombatSession s2 = activeSessions.get(u2);
        if (s1 != null && s1 == s2) {
            s1.lastHitTime = now;
            combatTags.put(u1, expiry);
            combatTags.put(u2, expiry);
            GLOBAL_LAST_ATTACKER.put(u2, u1);
            return;
        }

        // Lock ordering to prevent deadlocks
        UUID first = u1.compareTo(u2) < 0 ? u1 : u2;
        UUID second = u1.compareTo(u2) < 0 ? u2 : u1;
        
        Object lock1 = getLockFor(first);
        Object lock2 = getLockFor(second);

        // Striped locking to allow parallel combats
        synchronized (lock1) {
            synchronized (lock2 == lock1 ? new Object() : lock2) { // prevent re-locking same object
                // Double check after acquiring lock
                CombatSession currentS1 = activeSessions.get(u1);
                CombatSession currentS2 = activeSessions.get(u2);
                if (currentS1 != null && currentS1 == currentS2) {
                    currentS1.lastHitTime = now;
                    combatTags.put(u1, expiry);
                    combatTags.put(u2, expiry);
                    GLOBAL_LAST_ATTACKER.put(u2, u1);
                    return;
                }

                removeSessionInternalUnsafe(u1);
                removeSessionInternalUnsafe(u2);
                
                combatTags.put(u1, expiry);
                combatTags.put(u2, expiry);
                GLOBAL_LAST_ATTACKER.put(u2, u1);

                CombatSession newSession = new CombatSession(u1, u2);
                newSession.lastHitTime = now;
                activeSessions.put(u1, newSession);
                activeSessions.put(u2, newSession);
            }
        }
    }

    public void removeSession(UUID playerId) {
        removeSessionInternal(playerId);
    }

    private void removeSessionInternal(UUID playerId) {
        Object lock = getLockFor(playerId);
        synchronized (lock) {
            removeSessionInternalUnsafe(playerId);
        }
    }

    private void removeSessionInternalUnsafe(UUID playerId) {
        CombatSession session = activeSessions.remove(playerId);
        if (session == null) return;
        UUID opponentUuid = session.p1.equals(playerId) ? session.p2 : session.p1;
        activeSessions.remove(opponentUuid, session);
        combatTags.remove(playerId);
        // Do NOT remove opponent's combat tag - let it expire naturally
    }

    public static UUID getGlobalLastAttacker(UUID uuid) {
        return GLOBAL_LAST_ATTACKER.get(uuid);
    }

    public boolean isInCombat(Player player) {
        Long expiry = combatTags.get(player.getUuid());
        return expiry != null && expiry > System.currentTimeMillis();
    }

    public Player getCombatOpponent(Player player) {
        CombatSession session = activeSessions.get(player.getUuid());
        if (session == null) return null;
        UUID opponentUuid = session.p1.equals(player.getUuid()) ? session.p2 : session.p1;
        return net.minestom.server.MinecraftServer.getConnectionManager().getOnlinePlayerByUuid(opponentUuid);
    }

    public void endCombat(Player p1, Player p2) {
        if (p1 != null) removeSessionInternal(p1.getUuid());
        if (p2 != null) removeSessionInternal(p2.getUuid());
        
        if (p1 != null) {
            clearGlobalLastAttacker(p1.getUuid());
        }
        if (p2 != null) {
            clearGlobalLastAttacker(p2.getUuid());
        }
        p1.sendMessage(legacy("§a[!] 전투가 종료되었습니다."));
        if (p2 != null) p2.sendMessage(legacy("§a[!] 전투가 종료되었습니다."));
    }

    public void forceLoss(Player player) {
        if (!isInCombat(player)) return;
        CombatSession session = activeSessions.get(player.getUuid());
        UUID opponentUuid = (session != null) ? (session.p1.equals(player.getUuid()) ? session.p2 : session.p1) : null;
        Player opponent = opponentUuid != null ? net.minestom.server.MinecraftServer.getConnectionManager().getOnlinePlayerByUuid(opponentUuid) : null;
        if (opponent != null) player.damage(Damage.fromEntity(opponent, 1000f));
        else player.damage(Damage.fromEntity(player, 1000f));
    }

    public DuelArena getArena(Player player) {
        if (player == null || duelManager == null) return null;
        return duelManager.getPlayerArena(player);
    }
    
    public org.qoneq.minestom.kit.PVPKit getPlayerKit(Player player) {
        if (gameManager != null && gameManager.isInGame(player)) {
            var mode = gameManager.getPlayerGame(player);
            if (mode instanceof org.qoneq.minestom.game.FFAMode ffa) {
                return ffa.getKit(player);
            }
        }
        DuelArena duelArena = getArena(player);
        if (duelArena != null) {
            return duelArena.getKit();
        }
        return null;
    }
    
    /**
     * Check if player is in a shared map (FFA or shared duel instance).
     */
    private boolean isInSharedMap(Player player) {
        if (player.getInstance() == null) return false;
        
        // FFA worlds are shared
        if (worldManager.isFfaInstance(player.getInstance())) {
            return true;
        }
        
        // Check if in a shared duel instance
        DuelArena arena = getArena(player);
        if (arena != null && arena.isSharedInstance()) {
            return true;
        }
        
        return false;
    }

    private boolean isFfaCombatPair(Player p1, Player p2) {
        if (!(gameManager.getGameMode("ffa") instanceof FFAMode ffa)) {
            return false;
        }
        return ffa.isFighting(p1, p2);
    }

    private void handleFfaChallengeHit(FFAMode ffa, Player attacker, Player victim) {
        UUID attackerId = attacker.getUuid();
        UUID victimId = victim.getUuid();

        if (ffa.getPendingHit(victimId) != null && ffa.getPendingHit(victimId).equals(attackerId)) {
            ffa.clearPendingHit(attackerId);
            ffa.clearPendingHit(victimId);
            ffa.startCombat(attacker, victim);
            attacker.sendMessage(legacy("§a[!] 전투가 시작되었습니다."));
            victim.sendMessage(legacy("§a[!] 전투가 시작되었습니다."));
            return;
        }

        if (!ffa.canStartCombat(attacker, victim)) {
            return;
        }

        ffa.setPendingHit(attackerId, victimId);
        attacker.sendMessage(legacy("§e" + victim.getUsername() + "님에게 결투를 요청했습니다! 서로가 서로를 때리면 시작합니다."));
        victim.sendMessage(legacy("§e" + attacker.getUsername() + "님이 결투를 요청했습니다! 때려서 수락하세요."));
    }
    
    /**
     * Check if two players are currently fighting each other.
     */
    private boolean areFightingEachOther(Player p1, Player p2) {
        CombatSession s1 = activeSessions.get(p1.getUuid());
        CombatSession s2 = activeSessions.get(p2.getUuid());
        return s1 != null && s1 == s2;
    }
}
