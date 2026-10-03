package org.qoneq.minestom.combat;

import io.github.togar2.pvp.entity.explosion.TntEntity;
import net.kyori.adventure.nbt.CompoundBinaryTag;
import net.minestom.server.ServerFlag;
import net.minestom.server.coordinate.BlockVec;
import net.minestom.server.coordinate.Point;
import net.minestom.server.coordinate.Pos;
import net.minestom.server.coordinate.Vec;
import net.minestom.server.entity.Entity;
import net.minestom.server.entity.GameMode;
import net.minestom.server.entity.ItemEntity;
import net.minestom.server.entity.LivingEntity;
import net.minestom.server.entity.Player;
import net.minestom.server.entity.attribute.Attribute;
import net.minestom.server.entity.damage.Damage;
import net.minestom.server.entity.damage.DamageType;
import net.minestom.server.instance.Explosion;
import net.minestom.server.instance.ExplosionSupplier;
import net.minestom.server.instance.Instance;
import net.minestom.server.instance.block.Block;
import net.minestom.server.item.ItemStack;
import net.minestom.server.item.Material;
import net.minestom.server.network.packet.server.play.ExplosionPacket;
import net.minestom.server.particle.Particle;
import net.minestom.server.sound.SoundEvent;
import net.minestom.server.utils.WeightedList;
import org.qoneq.minestom.util.VanillaExplosionUtils;

import java.util.ArrayList;
import java.util.HashMap;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.UUID;
import java.util.concurrent.ThreadLocalRandom;

public class Vanilla121ExplosionSupplier implements ExplosionSupplier {
    private static final WeightedList<ExplosionPacket.BlockParticleInfo> PARTICLES = WeightedList.of(
            new WeightedList.Entry<>(new ExplosionPacket.BlockParticleInfo(Particle.POOF, 0.5f, 1.0f), 1),
            new WeightedList.Entry<>(new ExplosionPacket.BlockParticleInfo(Particle.SMOKE, 1.0f, 1.0f), 1)
    );

    @Override
    public Explosion createExplosion(float centerX, float centerY, float centerZ,
                                     float strength, CompoundBinaryTag additionalData) {
        return new Explosion(centerX, centerY, centerZ, strength) {
            private final Map<Player, Vec> playerKnockback = new HashMap<>();
            private final boolean createsFire = additionalData != null
                    && additionalData.keySet().contains("fire")
                    && additionalData.getBoolean("fire");

            @Override
            protected List<Point> prepare(Instance instance) {
                Set<Point> blocks = collectBlocks(instance);
                Pos centerPos = new Pos(centerX, centerY, centerZ);
                double radius = strength * 2.0D;

                List<Entity> entities = collectPotentiallyAffectedEntities(instance, radius);
                Entity causingEntity = getCausingEntity(instance, additionalData);
                boolean anchor = additionalData != null
                        && additionalData.keySet().contains("anchor")
                        && additionalData.getBoolean("anchor");
                var damageType = anchor ? DamageType.BAD_RESPAWN_POINT
                        : (causingEntity != null ? DamageType.PLAYER_EXPLOSION : DamageType.EXPLOSION);
                // Vanilla DamageSource.getSourcePosition() for crystals/TNT/anchors is the explosion center,
                // so shields block based on where the explosion is, not where the attacker stands.
                Damage damageObj = new Damage(damageType, causingEntity, causingEntity, centerPos, 0);

                io.github.togar2.pvp.events.ExplosionEvent explosionEvent =
                        new io.github.togar2.pvp.events.ExplosionEvent(instance, new ArrayList<>(blocks), entities, damageObj);
                net.minestom.server.event.EventDispatcher.call(explosionEvent);
                if (explosionEvent.isCancelled()) return null;

                List<Point> affectedBlocks = explosionEvent.getAffectedBlocks();
                entities = explosionEvent.getAffectedEntities();
                damageObj = explosionEvent.getDamageObject();

                for (Entity entity : entities) {
                    if (!io.github.togar2.pvp.utils.CombatTargetFilter.canAffect(causingEntity, entity)) continue;
                    double normalizedDistance = entity.getPosition().distance(centerPos) / radius;
                    if (normalizedDistance > 1.0D) continue;

                    double dx = entity.getPosition().x() - centerPos.x();
                    double dy = (entity.getEntityType() == net.minestom.server.entity.EntityType.TNT
                            ? entity.getPosition().y()
                            : entity.getPosition().y() + entity.getEyeHeight()) - centerPos.y();
                    double dz = entity.getPosition().z() - centerPos.z();
                    double distance = Math.sqrt(dx * dx + dy * dy + dz * dz);

                    double exposure = VanillaExplosionUtils.getExposure(centerPos, entity);
                    double impact = (1.0D - normalizedDistance) * exposure;
                    if (impact <= 0.0D) continue;

                    // Vanilla Player.ignoreExplosion: creative + flying players are fully unaffected.
                    if (entity instanceof Player player && player.getGameMode() == GameMode.CREATIVE && player.isFlying()) {
                        continue;
                    }

                    double knockbackStrength = impact;
                    if (entity instanceof LivingEntity victim) {
                        double damage = (impact * impact + impact) / 2.0D * 7.0D * radius + 1.0D;
                        if (victim instanceof Player player && shouldForceExplosionDamage(instance, player)) {
                            player.setInvulnerable(false);
                        }

                        Damage entityDamage = new Damage(
                                damageObj.getType(),
                                damageObj.getSource(),
                                damageObj.getAttacker(),
                                damageObj.getSourcePosition(),
                                (float) damage
                        );
                        victim.damage(entityDamage);
                        knockbackStrength = getExplosionKnockback(victim, impact);
                    }
                    if (knockbackStrength <= 0.0D) continue;

                    // Vanilla Vec3.normalize() returns ZERO for a zero-length vector; damage still applies.
                    Vec knockback = distance < 1.0E-5D ? Vec.ZERO
                            : new Vec(dx / distance, dy / distance, dz / distance).mul(knockbackStrength);
                    if (entity instanceof Player player) {
                        // Vanilla: only non-spectator players (and non-flying creative) get knockback sync.
                        if (player.getGameMode() != GameMode.SPECTATOR
                                && (player.getGameMode() != GameMode.CREATIVE || !player.isFlying())) {
                            playerKnockback.put(player, knockback);
                            player.setVelocity(player.getVelocity().add(knockback.mul(ServerFlag.SERVER_TICKS_PER_SECOND)));
                        }
                    } else {
                        entity.setVelocity(entity.getVelocity().add(knockback.mul(ServerFlag.SERVER_TICKS_PER_SECOND)));
                    }
                }

                return affectedBlocks;
            }

            @Override
            public void apply(Instance instance) {
                List<Point> blocks = prepare(instance);
                if (blocks == null) return;

                Entity causingEntity = getCausingEntity(instance, additionalData);
                for (Point pos : blocks) {
                    Block block = instance.getBlock(pos);
                    if (block.compare(Block.TNT)) {
                        TntEntity tnt = new TntEntity(causingEntity);
                        tnt.setFuse(ThreadLocalRandom.current().nextInt(20) + 10);
                        tnt.setInstance(instance, pos.add(0.5D, 0.0D, 0.5D));
                    } else {
                        dropBlockItem(instance, block, pos);
                    }
                    instance.setBlock(pos, Block.AIR);
                }

                instance.getPlayers().forEach(player -> {
                    Vec knockback = playerKnockback.getOrDefault(player, Vec.ZERO);
                    player.sendPacket(new ExplosionPacket(
                            new Vec(centerX, centerY, centerZ),
                            strength,
                            blocks.size(),
                            knockback,
                            Particle.EXPLOSION,
                            SoundEvent.ENTITY_GENERIC_EXPLODE,
                            PARTICLES
                    ));
                });
                playerKnockback.clear();

                if (createsFire) {
                    ThreadLocalRandom random = ThreadLocalRandom.current();
                    for (Point point : blocks) {
                        if (random.nextInt(3) != 0
                                || !instance.getBlock(point).isAir()
                                || !instance.getBlock(point.sub(0, 1, 0)).isSolid()) {
                            continue;
                        }
                        instance.setBlock(point, Block.FIRE);
                    }
                }

                postSend(instance, blocks);
            }

            private Set<Point> collectBlocks(Instance instance) {
                Set<Point> blocks = new LinkedHashSet<>();
                boolean breakBlocks = additionalData == null
                        || !additionalData.keySet().contains("breakBlocks")
                        || additionalData.getBoolean("breakBlocks");
                if (!breakBlocks) return blocks;

                ThreadLocalRandom random = ThreadLocalRandom.current();
                for (int x = 0; x < 16; ++x) {
                    for (int y = 0; y < 16; ++y) {
                        for (int z = 0; z < 16; ++z) {
                            if (x != 0 && x != 15 && y != 0 && y != 15 && z != 0 && z != 15) continue;

                            double xLength = (float) x / 15.0F * 2.0F - 1.0F;
                            double yLength = (float) y / 15.0F * 2.0F - 1.0F;
                            double zLength = (float) z / 15.0F * 2.0F - 1.0F;
                            double length = Math.sqrt(xLength * xLength + yLength * yLength + zLength * zLength);
                            xLength /= length;
                            yLength /= length;
                            zLength /= length;

                            double currX = centerX;
                            double currY = centerY;
                            double currZ = centerZ;
                            float strengthLeft = strength * (0.7F + random.nextFloat() * 0.6F);

                            for (; strengthLeft > 0.0F; strengthLeft -= 0.225F) {
                                Point pos = new Vec(currX, currY, currZ);
                                Block block = instance.getBlock(pos);
                                if (!block.isAir()) {
                                    strengthLeft -= (block.registry().explosionResistance() + 0.3F) * 0.3F;
                                    if (strengthLeft > 0.0F) {
                                        blocks.add(new BlockVec(pos));
                                    }
                                }

                                currX += xLength * 0.30000001192092896D;
                                currY += yLength * 0.30000001192092896D;
                                currZ += zLength * 0.30000001192092896D;
                            }
                        }
                    }
                }
                return blocks;
            }

            private List<Entity> collectPotentiallyAffectedEntities(Instance instance, double radius) {
                return new ArrayList<>(instance.getNearbyEntities(new Pos(centerX, centerY, centerZ), radius + 1.0D));
            }
        };
    }

    private Entity getCausingEntity(Instance instance, CompoundBinaryTag additionalData) {
        if (additionalData == null) {
            return null;
        }
        if (additionalData.keySet().contains("causingEntityId")) {
            int entityId = additionalData.getInt("causingEntityId");
            for (Entity entity : instance.getEntities()) {
                if (entity.getEntityId() == entityId) return entity;
            }
            return null;
        }
        if (additionalData.keySet().contains("causingEntity")) {
            UUID uuid = UUID.fromString(additionalData.getString("causingEntity"));
            for (Entity entity : instance.getEntities()) {
                if (entity.getUuid().equals(uuid)) return entity;
            }
            return null;
        }
        return null;
    }

    private void dropBlockItem(Instance instance, Block block, Point pos) {
        Material material = block.registry().material();
        if (material == null) return;
        // Vanilla loot tables: grass and dirt path drop dirt when broken without a tool.
        if (block.compare(Block.GRASS_BLOCK) || block.compare(Block.DIRT_PATH)) {
            material = Material.DIRT;
        }
        ItemEntity item = new ItemEntity(ItemStack.of(material));
        item.setInstance(instance, pos.add(0.5D, 0.0D, 0.5D));
    }

    private double getExplosionKnockback(LivingEntity entity, double impact) {
        // Vanilla: knockback is reduced only by the EXPLOSION_KNOCKBACK_RESISTANCE attribute.
        // Blast Protection reduces damage (handled by the damage pipeline), not knockback.
        double resistance = Math.clamp(entity.getAttributeValue(Attribute.EXPLOSION_KNOCKBACK_RESISTANCE), 0.0D, 1.0D);
        return impact * (1.0D - resistance);
    }

    private boolean shouldForceExplosionDamage(Instance instance, Player player) {
        Boolean canBuild = instance.getTag(net.minestom.server.tag.Tag.Boolean("can_build"));
        return player.isInvulnerable() && !player.getGameMode().invulnerable() && canBuild != null && canBuild;
    }
}
