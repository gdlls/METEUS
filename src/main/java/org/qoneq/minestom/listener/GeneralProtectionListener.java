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
	public static net.minestom.server.coordinate.Vec getFluidBucketPlacementPosition(
			net.minestom.server.instance.InstanceContainer instance,
			net.minestom.server.coordinate.Vec clicked,
			net.minestom.server.instance.block.BlockFace face) {
		Block block = instance.getBlock(clicked);
		if (!block.isSolid() && !block.isLiquid()) return clicked;
		return switch (face) {
			case EAST -> clicked.add(1, 0, 0);
			case WEST -> clicked.add(-1, 0, 0);
			case TOP -> clicked.add(0, 1, 0);
			case BOTTOM -> clicked.add(0, -1, 0);
			case SOUTH -> clicked.add(0, 0, 1);
			case NORTH -> clicked.add(0, 0, -1);
		};
	}

	public static boolean canPlaceFluidBucket(net.minestom.server.instance.InstanceContainer instance,
			RegionManager regionManager, net.minestom.server.coordinate.Vec target) {
		if (!Boolean.TRUE.equals(instance.getTag(net.minestom.server.tag.Tag.Boolean("can_build")))) return false;
		Block block = instance.getBlock(target);
		return !block.isLiquid() && !block.isSolid()
				&& !regionManager.isProtected(instance, target);
	}

	public static net.minestom.server.coordinate.Point raytraceFluidPlacement(Player player,
			net.minestom.server.instance.InstanceContainer instance, double distance) {
		Pos eye = player.getPosition().add(0, player.getEyeHeight(), 0);
		net.minestom.server.coordinate.Vec direction = eye.direction();
		net.minestom.server.coordinate.Vec previous =
				new net.minestom.server.coordinate.Vec(eye.x(), eye.y(), eye.z());
		int steps = Math.max(1, (int) Math.ceil(distance / 0.05));
		for (int step = 1; step <= steps; step++) {
			double travelled = Math.min(distance, step * 0.05);
			net.minestom.server.coordinate.Vec current = new net.minestom.server.coordinate.Vec(
					eye.x() + direction.x() * travelled,
					eye.y() + direction.y() * travelled,
					eye.z() + direction.z() * travelled);
			Block block = instance.getBlock(current);
			if (!block.isAir() && !block.registry().isReplaceable()) {
				return new net.minestom.server.coordinate.BlockVec(previous);
			}
			previous = current;
		}
		return null;
	}
    private static final double BORDER_RADIUS = 100.0;
    private static final double BORDER_CLAMP_RADIUS = 99.0;
    private static final double VOID_Y = -100.0;

    public static void register(EventNode<Event> node, WorldManager worldManager, RegionManager regionManager, GameManager gameManager, AFKManager afkManager) {
        Instance lobby = worldManager.getLobby();





        node.addListener(PlayerBlockBreakEvent.class, event -> {
            if (WoodAxeBuilderTool.handleBreak(event.getPlayer(), event.getBlockPosition())) {
                event.setCancelled(true);
                return;
            }
            if (event.getPlayer().getGameMode() == net.minestom.server.entity.GameMode.CREATIVE) return;

            // Prevent block breaking during countdown
            if (org.qoneq.minestom.manager.CountdownManager.isCountdowning(event.getPlayer())) {
                event.setCancelled(true);
                return;
            }

            Instance instance = event.getInstance();
            if (instance == null) return;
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
            if (instance == null) return;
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
            if (WoodAxeBuilderTool.handleInteract(event.getPlayer(), event.getBlockPosition())) {
                event.setCancelled(true);
                return;
            }
            if (event.getPlayer().getGameMode() == net.minestom.server.entity.GameMode.CREATIVE) return;
            if (event.getInstance() == lobby) {
                event.setCancelled(true);
            }
        });

        node.addListener(PlayerSpawnEvent.class, event -> {
            Player player = event.getPlayer();
            org.qoneq.minestom.util.FoodPolicy.lock(player);
            if (event.getInstance() == lobby) {
                player.setInvulnerable(true);
            } else {
                player.setInvulnerable(false);
            }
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
                if (!(instance instanceof net.minestom.server.instance.InstanceContainer container)) return;
                net.minestom.server.coordinate.Point traced =
                        raytraceFluidPlacement(player, container, 5.0);
                if (traced == null) return;
                net.minestom.server.coordinate.Vec placementPos =
                        new net.minestom.server.coordinate.Vec(traced.blockX(), traced.blockY(), traced.blockZ());

                if (instance == lobby || worldManager.isFfaInstance(instance)) {
                    Boolean canBuildTag = instance.getTag(net.minestom.server.tag.Tag.Boolean("can_build"));
                    if (canBuildTag == null || !canBuildTag) {
                        event.setCancelled(true);
                        return;
                    }
                }
                
                if (!canPlaceFluidBucket(container, regionManager, placementPos)) {
                    event.setCancelled(true);
                    return;
                }

                // Manually set the block
                if (mat == Material.WATER_BUCKET) {
                    FluidSimulation.placeWater(instance, placementPos);
                } else {
                    FluidSimulation.placeLava(instance, placementPos);
                }
                player.setItemInHand(event.getHand(), ItemStack.of(Material.BUCKET));
            }
        });

        // Consolidated Boundary, Void, and AFK check
        node.addListener(PlayerMoveEvent.class, event -> {
            Player player = event.getPlayer();
            Instance instance = event.getInstance();
            Pos previousPos = player.getPosition();
            Pos newPos = event.getNewPosition();

            if (previousPos.samePoint(newPos)) return;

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
        if (instance == null) return new Pos(0, 0, 0);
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
