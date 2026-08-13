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
            if (event.getPlayer().getGameMode() == net.minestom.server.entity.GameMode.CREATIVE) {
                removeDoorOtherHalf(event);
                return;
            }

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
                removeDoorOtherHalf(event);
                return;
            }

            if (instance == lobby
                    || worldManager.isFfaInstance(instance)
                    || regionManager.isProtected(instance, event.getBlockPosition())) {
                event.setCancelled(true);
            }
        });

        node.addListener(PlayerBlockPlaceEvent.class, event -> {
            if (event.getPlayer().getGameMode() == net.minestom.server.entity.GameMode.CREATIVE) {
                handleDoorTopHalf(event);
                return;
            }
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
                // Doors need their upper half placed manually (Minestom has no double-block support)
                handleDoorTopHalf(event);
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
            Player player = event.getPlayer();
            Instance instance = event.getInstance();
            Block block = event.getBlock();

            if (WoodAxeBuilderTool.handleInteract(player, event.getBlockPosition())) {
                event.setCancelled(true);
                return;
            }

            String name = block.name();
            if (name.endsWith("_door") || name.endsWith("_trapdoor") || name.endsWith("_fence_gate")) {
                if (instance == lobby || worldManager.isFfaInstance(instance)) {
                    Boolean canBuild = instance.getTag(net.minestom.server.tag.Tag.Boolean("can_build"));
                    if (canBuild != null && canBuild) {
                        String openProp = block.getProperty("open");
                        if (openProp != null) {
                            boolean newOpen = !Boolean.parseBoolean(openProp);
                            instance.setBlock(event.getBlockPosition(), block.withProperty("open", String.valueOf(newOpen)));
                            
                            if (name.endsWith("_door")) {
                                String half = block.getProperty("half");
                                if ("lower".equals(half)) {
                                    Block upper = instance.getBlock(event.getBlockPosition().add(0, 1, 0));
                                    if (upper.name().endsWith("_door")) instance.setBlock(event.getBlockPosition().add(0, 1, 0), upper.withProperty("open", String.valueOf(newOpen)));
                                } else if ("upper".equals(half)) {
                                    Block lower = instance.getBlock(event.getBlockPosition().add(0, -1, 0));
                                    if (lower.name().endsWith("_door")) instance.setBlock(event.getBlockPosition().add(0, -1, 0), lower.withProperty("open", String.valueOf(newOpen)));
                                }
                            }
                            
                            net.minestom.server.sound.SoundEvent sound = name.endsWith("_fence_gate") ? (newOpen ? net.minestom.server.sound.SoundEvent.BLOCK_FENCE_GATE_OPEN : net.minestom.server.sound.SoundEvent.BLOCK_FENCE_GATE_CLOSE) :
                                name.endsWith("_trapdoor") ? (name.contains("iron") ? (newOpen ? net.minestom.server.sound.SoundEvent.BLOCK_IRON_TRAPDOOR_OPEN : net.minestom.server.sound.SoundEvent.BLOCK_IRON_TRAPDOOR_CLOSE) : (newOpen ? net.minestom.server.sound.SoundEvent.BLOCK_WOODEN_TRAPDOOR_OPEN : net.minestom.server.sound.SoundEvent.BLOCK_WOODEN_TRAPDOOR_CLOSE)) :
                                (name.contains("iron") ? (newOpen ? net.minestom.server.sound.SoundEvent.BLOCK_IRON_DOOR_OPEN : net.minestom.server.sound.SoundEvent.BLOCK_IRON_DOOR_CLOSE) : (newOpen ? net.minestom.server.sound.SoundEvent.BLOCK_WOODEN_DOOR_OPEN : net.minestom.server.sound.SoundEvent.BLOCK_WOODEN_DOOR_CLOSE));
                            instance.playSound(net.kyori.adventure.sound.Sound.sound(sound, net.kyori.adventure.sound.Sound.Source.BLOCK, 1.0f, newOpen ? 1.0f : 0.9f), event.getBlockPosition());
                        }
                    }
                } else {
                    String openProp = block.getProperty("open");
                    if (openProp != null) {
                        boolean newOpen = !Boolean.parseBoolean(openProp);
                        instance.setBlock(event.getBlockPosition(), block.withProperty("open", String.valueOf(newOpen)));
                        
                        if (name.endsWith("_door")) {
                            String half = block.getProperty("half");
                            if ("lower".equals(half)) {
                                Block upper = instance.getBlock(event.getBlockPosition().add(0, 1, 0));
                                if (upper.name().endsWith("_door")) instance.setBlock(event.getBlockPosition().add(0, 1, 0), upper.withProperty("open", String.valueOf(newOpen)));
                            } else if ("upper".equals(half)) {
                                Block lower = instance.getBlock(event.getBlockPosition().add(0, -1, 0));
                                if (lower.name().endsWith("_door")) instance.setBlock(event.getBlockPosition().add(0, -1, 0), lower.withProperty("open", String.valueOf(newOpen)));
                            }
                        }
                        
                        net.minestom.server.sound.SoundEvent sound = name.endsWith("_fence_gate") ? (newOpen ? net.minestom.server.sound.SoundEvent.BLOCK_FENCE_GATE_OPEN : net.minestom.server.sound.SoundEvent.BLOCK_FENCE_GATE_CLOSE) :
                            name.endsWith("_trapdoor") ? (name.contains("iron") ? (newOpen ? net.minestom.server.sound.SoundEvent.BLOCK_IRON_TRAPDOOR_OPEN : net.minestom.server.sound.SoundEvent.BLOCK_IRON_TRAPDOOR_CLOSE) : (newOpen ? net.minestom.server.sound.SoundEvent.BLOCK_WOODEN_TRAPDOOR_OPEN : net.minestom.server.sound.SoundEvent.BLOCK_WOODEN_TRAPDOOR_CLOSE)) :
                            (name.contains("iron") ? (newOpen ? net.minestom.server.sound.SoundEvent.BLOCK_IRON_DOOR_OPEN : net.minestom.server.sound.SoundEvent.BLOCK_IRON_DOOR_CLOSE) : (newOpen ? net.minestom.server.sound.SoundEvent.BLOCK_WOODEN_DOOR_OPEN : net.minestom.server.sound.SoundEvent.BLOCK_WOODEN_DOOR_CLOSE));
                        instance.playSound(net.kyori.adventure.sound.Sound.sound(sound, net.kyori.adventure.sound.Sound.Source.BLOCK, 1.0f, newOpen ? 1.0f : 0.9f), event.getBlockPosition());
                    }
                }
            }

            if (player.getGameMode() == net.minestom.server.entity.GameMode.CREATIVE) return;
            if (instance == lobby) {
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

            // Anti-glitch: Minestom client physics glitch (e.g. from closing doors) can send NaN or huge movements
            if (Double.isNaN(newPos.x()) || Double.isNaN(newPos.y()) || Double.isNaN(newPos.z()) ||
                previousPos.distanceSquared(newPos) > 400.0) { // 20 blocks in one tick
                event.setNewPosition(previousPos);
                return;
            }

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
                    double prevDeltaX = previousPos.x() - borderCenter.x();
                    double prevDeltaZ = previousPos.z() - borderCenter.z();
                    if (Math.abs(prevDeltaX) <= BORDER_RADIUS && Math.abs(prevDeltaZ) <= BORDER_RADIUS) {
                        event.setNewPosition(previousPos); // Revert to valid position
                    } else {
                        double safeX = borderCenter.x() + Math.max(-BORDER_CLAMP_RADIUS, Math.min(BORDER_CLAMP_RADIUS, deltaX));
                        double safeZ = borderCenter.z() + Math.max(-BORDER_CLAMP_RADIUS, Math.min(BORDER_CLAMP_RADIUS, deltaZ));
                        event.setNewPosition(new Pos(safeX, newPos.y(), safeZ, newPos.yaw(), newPos.pitch()));
                    }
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

    /**
     * Places the UPPER half of a door above the block the player just placed.
     * Vanilla behaviour: the space above must be replaceable, otherwise the
     * placement is cancelled entirely (no item is consumed).
     */
    private static void handleDoorTopHalf(PlayerBlockPlaceEvent event) {
        Block placed = event.getBlock();
        if (!placed.name().endsWith("_door")) return;

        Instance instance = event.getInstance();
        if (instance == null) return;
        net.minestom.server.coordinate.Point pos = event.getBlockPosition();
        net.minestom.server.coordinate.Point topPos = pos.add(0, 1, 0);

        Block above = instance.getBlock(topPos);
        if (!above.registry().isReplaceable()) {
            event.setCancelled(true);
            return;
        }

        Block bottom = org.qoneq.minestom.util.VanillaBlockUpdater.doorPlacement(
                instance, pos, placed, event.getPlayer().getPosition(),
                event.getBlockFace(), event.getCursorPosition());
        Block top = bottom.withProperty("half", "upper");
        instance.setBlock(topPos, top);
    }

    /** Removes the other half of a broken door so no floating door half remains. */
    private static void removeDoorOtherHalf(PlayerBlockBreakEvent event) {
        Instance instance = event.getInstance();
        if (instance == null) return;
        net.minestom.server.coordinate.Point pos = event.getBlockPosition();
        Block broken = instance.getBlock(pos);
        if (!broken.name().endsWith("_door")) return;

        String half = broken.getProperty("half");
        if ("upper".equals(half)) {
            net.minestom.server.coordinate.Point below = pos.sub(0, 1, 0);
            Block other = instance.getBlock(below);
            if (other.name().endsWith("_door") && "lower".equals(other.getProperty("half"))) {
                instance.setBlock(below, Block.AIR);
            }
        } else if ("lower".equals(half)) {
            net.minestom.server.coordinate.Point above = pos.add(0, 1, 0);
            Block other = instance.getBlock(above);
            if (other.name().endsWith("_door") && "upper".equals(other.getProperty("half"))) {
                instance.setBlock(above, Block.AIR);
            }
        }
    }
}
