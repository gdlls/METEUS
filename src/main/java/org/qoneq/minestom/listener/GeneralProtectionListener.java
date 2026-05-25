package org.qoneq.minestom.listener;

import net.minestom.server.MinecraftServer;
import net.minestom.server.event.Event;
import net.minestom.server.event.EventNode;
import net.minestom.server.event.player.PlayerBlockInteractEvent;
import net.minestom.server.event.player.PlayerBlockBreakEvent;
import net.minestom.server.event.player.PlayerBlockPlaceEvent;
import net.minestom.server.event.player.PlayerSpawnEvent;
import net.minestom.server.event.player.PlayerMoveEvent;
import net.minestom.server.event.player.PlayerUseItemEvent;
import net.minestom.server.instance.Instance;
import net.minestom.server.instance.block.Block;
import org.qoneq.minestom.manager.RegionManager;
import org.qoneq.minestom.manager.WorldManager;
import org.qoneq.minestom.util.FluidSimulation;

import net.minestom.server.entity.Player;
import net.minestom.server.coordinate.Pos;
import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.NamedTextColor;
import io.github.togar2.pvp.events.PlayerRegenerateEvent;
import net.minestom.server.item.Material;
import net.minestom.server.item.ItemStack;

import org.qoneq.minestom.game.GameManager;
import org.qoneq.minestom.manager.AFKManager;

public class GeneralProtectionListener {
    private static final double BORDER_RADIUS = 100.0;
    private static final double BORDER_CLAMP_RADIUS = 99.0;
    private static final double VOID_Y = -100.0;

    public static void register(EventNode<Event> node, WorldManager worldManager, RegionManager regionManager, GameManager gameManager, AFKManager afkManager) {
        Instance lobby = worldManager.getLobby();

        node.addListener(PlayerRegenerateEvent.class, event -> {
            event.setCancelled(true);
        });



        node.addListener(PlayerBlockBreakEvent.class, event -> {
            if (event.getPlayer().getGameMode() == net.minestom.server.entity.GameMode.CREATIVE) return;

            // Prevent block breaking during countdown
            if (org.qoneq.minestom.manager.CountdownManager.isCountdowning(event.getPlayer())) {
                event.setCancelled(true);
                return;
            }

            Instance instance = event.getInstance();
            Boolean canBuild = instance.getTag(net.minestom.server.tag.Tag.Boolean("can_build"));
            boolean canBuildValue = canBuild != null && canBuild;

            // If can_build is true, always allow block breaking (for UHC/Crystal)
            if (canBuildValue) {
                return;
            }

            if (instance == lobby
                    || worldManager.isFfaInstance(instance)
                    || regionManager.isProtected(instance, event.getBlockPosition())) {
                event.setCancelled(true);
            }
        });

        node.addListener(PlayerBlockPlaceEvent.class, event -> {
            if (event.getPlayer().getGameMode() == net.minestom.server.entity.GameMode.CREATIVE) return;
            Player player = event.getPlayer();

            // Prevent block placement during countdown
            if (org.qoneq.minestom.manager.CountdownManager.isCountdowning(player)) {
                event.setCancelled(true);
                return;
            }

            // Prevent placing cosmetic menu chest (decorative box)
            if (event.getBlock().compare(Block.CHEST)) {
                // Check if player is holding a cosmetic menu item (has custom name)
                net.minestom.server.item.ItemStack mainHand = player.getItemInMainHand();
                net.minestom.server.item.ItemStack offHand = player.getItemInOffHand();
                if (mainHand.material() == net.minestom.server.item.Material.CHEST ||
                    offHand.material() == net.minestom.server.item.Material.CHEST) {
                    // Cancel placing decorative chest items
                    event.setCancelled(true);
                    player.sendMessage(Component.text("§c치장품 메뉴는 설치할 수 없습니다!"));
                    return;
                }
            }

            Instance instance = event.getInstance();
            Boolean canBuild = instance.getTag(net.minestom.server.tag.Tag.Boolean("can_build"));
            boolean canBuildValue = canBuild != null && canBuild;

            // If can_build is true, always allow block placement (for UHC/Crystal)
            if (canBuildValue) {
                // Check if placed block is a fluid - trigger spreading simulation
                Block placed = event.getBlock();
                if (placed.compare(Block.WATER)) {
                    FluidSimulation.placeWater(instance, event.getBlockPosition());
                } else if (placed.compare(Block.LAVA)) {
                    FluidSimulation.placeLava(instance, event.getBlockPosition());
                }
                return;
            }

            if (instance == lobby
                    || worldManager.isFfaInstance(instance)
                    || regionManager.isProtected(instance, event.getBlockPosition())) {
                event.setCancelled(true);
            }
        });

        node.addListener(PlayerBlockInteractEvent.class, event -> {
            if (event.getPlayer().getGameMode() == net.minestom.server.entity.GameMode.CREATIVE) return;
            if (event.getInstance() == lobby) {
                event.setCancelled(true);
            }
        });

        node.addListener(PlayerSpawnEvent.class, event -> {
            org.qoneq.minestom.util.FoodPolicy.lock(event.getPlayer());
        });

        // Fluid bucket pickup for UHC/Crystal (can_build instances)
        node.addListener(PlayerUseItemEvent.class, event -> {
            if (event.getPlayer().getGameMode() == net.minestom.server.entity.GameMode.CREATIVE) return;
            Instance instance = event.getInstance();
            Boolean canBuild = instance.getTag(net.minestom.server.tag.Tag.Boolean("can_build"));
            Player player = event.getPlayer();
            Material mat = event.getItemStack().material();

            if (mat == Material.BUCKET) {
                // Empty bucket on fluid - pick it up
                net.minestom.server.coordinate.Point pos = player.getTargetBlockPosition(5);
                if (pos == null) return;
                Block block = player.getInstance().getBlock(pos);

                if ((block.compare(Block.WATER) || block.compare(Block.LAVA)) && isFluidSource(block)) {
                    if (instance == lobby || worldManager.isFfaInstance(instance) || regionManager.isProtected(instance, pos)) {
                        event.setCancelled(true);
                        return;
                    }
                    FluidSimulation.removeFluid(player.getInstance(), pos);
                }
            } else if (mat == Material.WATER_BUCKET || mat == Material.LAVA_BUCKET) {
                // Fluid placement via bucket
                net.minestom.server.coordinate.Point targetPos = player.getTargetBlockPosition(5);
                if (targetPos == null) return;
                
                // Simplified placement: if targeted block is solid, place on top. If air, place there.
                net.minestom.server.coordinate.Point placementPos = instance.getBlock(targetPos).isAir() ? targetPos : targetPos.add(0, 1, 0);

                if (instance == lobby || worldManager.isFfaInstance(instance)) {
                    Boolean canBuildTag = instance.getTag(net.minestom.server.tag.Tag.Boolean("can_build"));
                    if (canBuildTag == null || !canBuildTag) {
                        event.setCancelled(true);
                        return;
                    }
                }
                
                if (regionManager.isProtected(instance, placementPos)) {
                    event.setCancelled(true);
                    return;
                }

                // Manually set the block
                if (mat == Material.WATER_BUCKET) {
                    FluidSimulation.placeWater(instance, placementPos);
                } else {
                    FluidSimulation.placeLava(instance, placementPos);
                }
            }
        });

        // Consolidated Boundary, Void, and AFK check
        node.addListener(PlayerMoveEvent.class, event -> {
            Player player = event.getPlayer();
            Instance instance = event.getInstance();
            Pos previousPos = player.getPosition();
            Pos newPos = event.getNewPosition();

            if (previousPos.samePoint(newPos)) return;

            // Update AFK activity
            afkManager.updateActivity(player);

            if (instance == lobby) {
                if (newPos.y() < VOID_Y) {
                    event.setNewPosition(worldManager.getLobbySpawn());
                }
            } else {
                Pos borderCenter = getBorderCenter(worldManager, instance);
                double deltaX = newPos.x() - borderCenter.x();
                double deltaZ = newPos.z() - borderCenter.z();
                if (Math.abs(deltaX) > BORDER_RADIUS || Math.abs(deltaZ) > BORDER_RADIUS) {
                    double safeX = borderCenter.x() + Math.max(-BORDER_CLAMP_RADIUS, Math.min(BORDER_CLAMP_RADIUS, deltaX));
                    double safeZ = borderCenter.z() + Math.max(-BORDER_CLAMP_RADIUS, Math.min(BORDER_CLAMP_RADIUS, deltaZ));
                    event.setNewPosition(new Pos(safeX, newPos.y(), safeZ, newPos.yaw(), newPos.pitch()));
                    player.sendMessage(Component.text("§c경기 구역 밖으로 나갈 수 없습니다!", NamedTextColor.RED));
                }

                if (newPos.y() < getVoidY(worldManager, instance)) {
                    if (gameManager.isInGame(player)) {
                        // Game-specific void death handling
                        gameManager.getPlayerGame(player).handleDeath(player);
                    } else {
                        event.setNewPosition(worldManager.getLobbySpawn());
                    }
                }
            }
        });
    }

    private static Pos getBorderCenter(WorldManager worldManager, Instance instance) {
        Boolean canBuild = instance.getTag(net.minestom.server.tag.Tag.Boolean("can_build"));
        if (canBuild != null && canBuild) {
            return new Pos(0, 2.0, 0);
        }
        if (worldManager.isFfaInstance(instance)) {
            return worldManager.getKitArenaSpawn();
        }
        return worldManager.getPvpArenaSpawn();
    }

    private static double getVoidY(WorldManager worldManager, Instance instance) {
        return VOID_Y;
    }

    private static boolean isFluidSource(Block block) {
        String level = block.getProperty("level");
        return level == null || level.equals("0");
    }
}
