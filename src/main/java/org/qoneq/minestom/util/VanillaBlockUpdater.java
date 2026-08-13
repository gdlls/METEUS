package org.qoneq.minestom.util;

import net.minestom.server.coordinate.Point;
import net.minestom.server.coordinate.Pos;
import net.minestom.server.instance.Instance;
import net.minestom.server.instance.block.Block;
import net.minestom.server.instance.block.BlockFace;
import net.minestom.server.instance.Chunk;

public class VanillaBlockUpdater {

    public static void updateInstance(Instance instance) {
        // Not practical to loop over the entire instance at once if it's huge,
        // but for Lobby and Kit Arena which are small, we can just update all loaded chunks.
        for (Chunk chunk : instance.getChunks()) {
            updateChunk(instance, chunk);
        }
    }

    public static void updateChunk(Instance instance, Chunk chunk) {
        int minX = chunk.getChunkX() * 16;
        int minZ = chunk.getChunkZ() * 16;
        int maxX = minX + 16;
        int maxZ = minZ + 16;
        
        for (int x = minX; x < maxX; x++) {
            for (int z = minZ; z < maxZ; z++) {
                // Determine limits dynamically based on the chunk or just use reasonable limits
                for (int y = -64; y < 320; y++) {
                    try {
                        Block block = instance.getBlock(x, y, z, Block.Getter.Condition.TYPE);
                        if (block.isAir()) continue;

                        Block updated = updateBlock(instance, x, y, z, block);
                        if (updated != block) {
                            instance.setBlock(x, y, z, updated);
                        }
                    } catch (Exception e) {
                        // ignore unloaded chunks bounds
                    }
                }
            }
        }
    }

    public static Block updateBlock(Block.Getter instance, int x, int y, int z, Block block) {
        String name = block.name();
        
        // Fences
        if (name.endsWith("_fence")) {
            return updateFence(instance, x, y, z, block);
        }
        // Glass Panes and Iron Bars
        if (name.endsWith("_pane") || name.equals("minecraft:iron_bars")) {
            return updatePane(instance, x, y, z, block);
        }
        // Walls
        if (name.endsWith("_wall")) {
            return updateWall(instance, x, y, z, block);
        }
        // Stairs
        if (name.endsWith("_stairs")) {
            return updateStairs(instance, x, y, z, block);
        }
        // Fence gates
        if (name.endsWith("_fence_gate")) {
            return updateFenceGate(instance, x, y, z, block);
        }
        
        return block;
    }

    // ------------------------------------------------------------------
    // Placement helpers (called from BlockPlacementRule with player data)
    // ------------------------------------------------------------------

    /**
     * Vanilla 1.21.11 StairsBlock.getPlacementState: FACING is always the
     * player's horizontal facing (the 1.19.3+ "face the player" change), HALF
     * comes from the clicked side and the cursor height within the clicked
     * block, and sneaking no longer flips the half. The inner/outer corner
     * shape is then recomputed from neighbours.
     */
    public static Block stairPlacement(Block.Getter instance, Point pos, Block block,
            BlockFace blockFace, Point cursor, Pos playerPos) {
        String facing = "north";
        if (playerPos != null) {
            facing = directionFromPlayerToBlock(pos, playerPos);
        }

        // half: BOTTOM when clicking the upper face or the lower half of a side;
        // TOP when clicking the bottom face or the upper half of a side.
        boolean top;
        if (blockFace == BlockFace.TOP) {
            top = false;
        } else if (blockFace == BlockFace.BOTTOM) {
            top = true;
        } else {
            top = cursor != null && cursor.y() > 0.5;
        }

        block = block.withProperty("facing", facing)
                .withProperty("half", top ? "top" : "bottom");
        return updateStairs(instance, pos.blockX(), pos.blockY(), pos.blockZ(), block);
    }

    /**
     * Vanilla fence gate placement: facing = the direction the player is standing
     * relative to the gate (the gate "faces" the player), in_wall = a wall is
     * present on either perpendicular side.
     */
    public static Block fenceGatePlacement(Block.Getter instance, Point pos, Block block, Pos playerPos) {
        String facing = block.getProperty("facing");
        if (facing == null) facing = "north";
        if (playerPos != null) {
            // Vanilla: fence gates face the player's direction (player -> block)
            facing = directionFromPlayerToBlock(pos, playerPos);
        }

        boolean inWall = hasWallPerpendicular(instance, pos.blockX(), pos.blockY(), pos.blockZ(), facing);
        block = withPropertyIfPresent(block, "facing", facing);
        block = withPropertyIfPresent(block, "in_wall", String.valueOf(inWall));
        block = withPropertyIfPresent(block, "open", "false");
        block = withPropertyIfPresent(block, "powered", "false");
        return block;
    }

    /**
     * Vanilla 1.21.11 DoorBlock.getPlacementState: the placed block is the LOWER
     * half. FACING = the player's horizontal facing; HINGE is computed from
     * neighbouring full cubes / doors / click position (DoorBlock.getHinge).
     * The UPPER half is placed by the block-place listener in
     * GeneralProtectionListener (Minestom has no built-in double-block support).
     */
    public static Block doorPlacement(Block.Getter instance, Point pos, Block block, Pos playerPos,
                                      BlockFace blockFace, Point cursor) {
        String facing = block.getProperty("facing");
        if (facing == null) facing = "north";
        if (playerPos != null) {
            facing = directionFromPlayerToBlock(pos, playerPos);
        }
        String hinge = doorHinge(instance, pos.blockX(), pos.blockY(), pos.blockZ(),
                facing, blockFace, cursor);
        block = withPropertyIfPresent(block, "facing", facing);
        block = withPropertyIfPresent(block, "hinge", hinge);
        block = withPropertyIfPresent(block, "half", "lower");
        block = withPropertyIfPresent(block, "open", "false");
        block = withPropertyIfPresent(block, "powered", "false");
        return waterloggedIfNeeded(instance, pos.blockX(), pos.blockY(), pos.blockZ(), block);
    }

    /** Vanilla DoorBlock.getHinge (1.21.11). */
    private static String doorHinge(Block.Getter instance, int x, int y, int z,
                                    String facing, BlockFace blockFace, Point cursor) {
        String left = rotateYCounterclockwise(facing);
        String right = opposite(left);
        int ldx = directionDx(left), ldz = directionDz(left);
        int rdx = directionDx(right), rdz = directionDz(right);

        // Full cubes beside the door pull the hinge away: left side -1, right side +1.
        int score = 0;
        if (isFullCube(instance, x + ldx, y, z + ldz,
                instance.getBlock(x + ldx, y, z + ldz, Block.Getter.Condition.TYPE))) score--;
        if (isFullCube(instance, x + ldx, y + 1, z + ldz,
                instance.getBlock(x + ldx, y + 1, z + ldz, Block.Getter.Condition.TYPE))) score--;
        if (isFullCube(instance, x + rdx, y, z + rdz,
                instance.getBlock(x + rdx, y, z + rdz, Block.Getter.Condition.TYPE))) score++;
        if (isFullCube(instance, x + rdx, y + 1, z + rdz,
                instance.getBlock(x + rdx, y + 1, z + rdz, Block.Getter.Condition.TYPE))) score++;

        boolean leftIsDoor = isLowerDoor(instance, x + ldx, y, z + ldz);
        boolean rightIsDoor = isLowerDoor(instance, x + rdx, y, z + rdz);

        if ((!leftIsDoor || rightIsDoor) && score <= 0) {
            if ((!rightIsDoor || leftIsDoor) && score >= 0) {
                if (cursor != null && blockFace != null) {
                    // Click-position heuristic. The hit is on the clicked block;
                    // the placement block is offset by the clicked face.
                    double hitX = cursor.x() - faceOffsetX(blockFace);
                    double hitZ = cursor.z() - faceOffsetZ(blockFace);
                    int dx = directionDx(facing);
                    int dz = directionDz(facing);
                    boolean leftHinge = (dx >= 0 || hitZ >= 0.5) && (dx <= 0 || hitZ <= 0.5)
                            && (dz >= 0 || hitX <= 0.5) && (dz <= 0 || hitX >= 0.5);
                    return leftHinge ? "left" : "right";
                }
                return "right";
            }
            return "right";
        }
        return "left";
    }

    private static boolean isLowerDoor(Block.Getter instance, int x, int y, int z) {
        Block block = instance.getBlock(x, y, z, Block.Getter.Condition.TYPE);
        return block.name().endsWith("_door") && "lower".equals(block.getProperty("half"));
    }

    private static int faceOffsetX(BlockFace face) {
        return switch (face) {
            case EAST -> 1;
            case WEST -> -1;
            default -> 0;
        };
    }

    private static int faceOffsetZ(BlockFace face) {
        return switch (face) {
            case SOUTH -> 1;
            case NORTH -> -1;
            default -> 0;
        };
    }

    /**
     * Vanilla 1.21.11 TrapdoorBlock.getPlacementState:
     * <ul>
     *   <li>side face click: facing = the clicked face, half = cursor height
     *       within the clicked block (upper half of the face -> top).</li>
     *   <li>top/bottom face click: facing = the opposite of the player's
     *       facing (direction from block to player), half = bottom on a top
     *       face click, top on a bottom face click.</li>
     * </ul>
     */
    public static Block trapdoorPlacement(Block.Getter instance, Point pos, Block block,
            BlockFace blockFace, Point cursor, Pos playerPos) {
        String facing = block.getProperty("facing");
        if (facing == null) facing = "north";
        String half = block.getProperty("half");
        if (half == null) half = "bottom";

        if (blockFace == BlockFace.TOP || blockFace == BlockFace.BOTTOM) {
            if (playerPos != null) {
                facing = directionFromBlockToPlayer(pos, playerPos);
            }
            half = blockFace == BlockFace.TOP ? "bottom" : "top";
        } else if (blockFace != null) {
            facing = faceName(blockFace);
            half = cursor != null && cursor.y() > 0.5 ? "top" : "bottom";
        }

        block = withPropertyIfPresent(block, "facing", facing);
        block = withPropertyIfPresent(block, "half", half);
        block = withPropertyIfPresent(block, "open", "false");
        block = withPropertyIfPresent(block, "powered", "false");
        return waterloggedIfNeeded(instance, pos.blockX(), pos.blockY(), pos.blockZ(), block);
    }

    /**
     * Vanilla button placement: face (floor/wall/ceiling) from the clicked face;
     * facing = the horizontal direction from the player to the block for
     * floor/ceiling buttons, or the clicked wall face for wall buttons.
     */
    public static Block buttonPlacement(Point pos, Block block, BlockFace blockFace, Pos playerPos) {
        String face = blockFace == BlockFace.TOP ? "floor"
                : blockFace == BlockFace.BOTTOM ? "ceiling"
                : "wall";
        String facing = "north";
        if (blockFace != null && blockFace != BlockFace.TOP && blockFace != BlockFace.BOTTOM) {
            facing = faceName(blockFace);
        } else if (playerPos != null) {
            facing = directionFromPlayerToBlock(pos, playerPos);
        }
        block = withPropertyIfPresent(block, "face", face);
        block = withPropertyIfPresent(block, "facing", facing);
        block = withPropertyIfPresent(block, "powered", "false");
        return block;
    }

    /**
     * Vanilla 1.21.11 WallMountedBlock.getPlacementState: wall levers face the
     * clicked wall face; floor/ceiling levers keep the player's horizontal
     * facing (never up/down).
     */
    public static Block leverPlacement(Point pos, Block block, BlockFace blockFace, Pos playerPos) {
        String facing = "north";
        if (blockFace != null && blockFace != BlockFace.TOP && blockFace != BlockFace.BOTTOM) {
            facing = faceName(blockFace);
        } else if (playerPos != null) {
            facing = directionFromPlayerToBlock(pos, playerPos);
        }
        block = withPropertyIfPresent(block, "facing", facing);
        block = withPropertyIfPresent(block, "powered", "false");
        return block;
    }

    /** Vanilla wall torch placement: facing = opposite of the clicked wall face. */
    public static Block wallTorchPlacement(Block block, BlockFace blockFace) {
        String facing = "north";
        if (blockFace != null && blockFace != BlockFace.TOP && blockFace != BlockFace.BOTTOM) {
            facing = oppositeFaceName(blockFace);
        }
        return withPropertyIfPresent(block, "facing", facing);
    }

    /** Sets a property only when the block actually declares it (registry-safe). */
    private static Block withPropertyIfPresent(Block block, String property, String value) {
        try {
            return block.withProperty(property, value);
        } catch (IllegalArgumentException e) {
            // Property not present in this registry variant - keep the block as-is.
            return block;
        }
    }

    /** Sets waterlogged=true when the block is placed into a water block (vanilla behaviour). */
    private static Block waterloggedIfNeeded(Block.Getter instance, int x, int y, int z, Block block) {
        Block current = instance.getBlock(x, y, z, Block.Getter.Condition.TYPE);
        if (current.compare(Block.WATER) && block.getProperty("waterlogged") != null) {
            return withPropertyIfPresent(block, "waterlogged", "true");
        }
        return block;
    }

    // ------------------------------------------------------------------
    // Connection state updates
    // ------------------------------------------------------------------

    private static Block updateFence(Block.Getter instance, int x, int y, int z, Block block) {
        boolean selfNether = block.name().equals("minecraft:nether_brick_fence");
        boolean north = connectsToFence(instance, x, y, z - 1, "north", selfNether);
        boolean south = connectsToFence(instance, x, y, z + 1, "south", selfNether);
        boolean west = connectsToFence(instance, x - 1, y, z, "west", selfNether);
        boolean east = connectsToFence(instance, x + 1, y, z, "east", selfNether);

        return block.withProperty("north", String.valueOf(north))
                .withProperty("south", String.valueOf(south))
                .withProperty("west", String.valueOf(west))
                .withProperty("east", String.valueOf(east));
    }

    /**
     * Vanilla FenceBlock.canConnect: a fence connects to full-square neighbours
     * (unless a "cannot connect" block), to other fences of the same type
     * (wooden fences to wooden fences, nether brick to nether brick), and to
     * fence gates whose facing axis is perpendicular to the connection.
     */
    private static boolean connectsToFence(Block.Getter instance, int x, int y, int z,
                                           String dir, boolean selfNether) {
        Block target = instance.getBlock(x, y, z, Block.Getter.Condition.TYPE);
        if (isFullCube(instance, x, y, z, target)) return true;
        if (target.name().endsWith("_fence")) {
            // fences.json = #wooden_fences + nether_brick_fence; the only non-wooden
            // fence is nether_brick_fence, so group equality is nether-ness equality.
            boolean targetNether = target.name().equals("minecraft:nether_brick_fence");
            return targetNether == selfNether;
        }
        if (target.name().endsWith("_fence_gate")) {
            return canWallConnect(target.getProperty("facing"), dir);
        }
        return false;
    }

    private static Block updatePane(Block.Getter instance, int x, int y, int z, Block block) {
        boolean north = connectsToPane(instance, x, y, z - 1);
        boolean south = connectsToPane(instance, x, y, z + 1);
        boolean west = connectsToPane(instance, x - 1, y, z);
        boolean east = connectsToPane(instance, x + 1, y, z);

        return block.withProperty("north", String.valueOf(north))
                .withProperty("south", String.valueOf(south))
                .withProperty("west", String.valueOf(west))
                .withProperty("east", String.valueOf(east));
    }

    /**
     * Vanilla PaneBlock.connectsTo: panes/bars connect to other panes/bars,
     * full-square neighbours, and walls.
     */
    private static boolean connectsToPane(Block.Getter instance, int x, int y, int z) {
        Block target = instance.getBlock(x, y, z, Block.Getter.Condition.TYPE);
        if (target.name().endsWith("_pane") || target.name().equals("minecraft:iron_bars")) return true;
        if (target.name().endsWith("_wall")) return true;
        return isFullCube(instance, x, y, z, target);
    }

    private static Block updateWall(Block.Getter instance, int x, int y, int z, Block block) {
        boolean north = connectsToWall(instance, x, y, z - 1, "north");
        boolean south = connectsToWall(instance, x, y, z + 1, "south");
        boolean west = connectsToWall(instance, x - 1, y, z, "west");
        boolean east = connectsToWall(instance, x + 1, y, z, "east");

        // Vanilla WallBlock.getWallShape: a side is TALL only when the block above
        // the wall spans the full 16px wall height (a full cube); otherwise LOW.
        Block above = instance.getBlock(x, y + 1, z, Block.Getter.Condition.TYPE);
        boolean fullAbove = isFullCube(instance, x, y + 1, z, above);
        String northShape = wallShape(north, fullAbove);
        String southShape = wallShape(south, fullAbove);
        String westShape = wallShape(west, fullAbove);
        String eastShape = wallShape(east, fullAbove);

        boolean up = shouldHavePost(instance, x, y, z, above, fullAbove,
                northShape, southShape, eastShape, westShape);

        return block.withProperty("north", northShape)
                .withProperty("south", southShape)
                .withProperty("west", westShape)
                .withProperty("east", eastShape)
                .withProperty("up", String.valueOf(up));
    }

    private static String wallShape(boolean connected, boolean fullAbove) {
        return connected ? (fullAbove ? "tall" : "low") : "none";
    }

    /**
     * Vanilla WallBlock.shouldConnectTo: walls connect to other walls, full-square
     * neighbours, panes/bars, and perpendicular fence gates. (Fences do NOT connect.)
     */
    private static boolean connectsToWall(Block.Getter instance, int x, int y, int z, String dir) {
        Block target = instance.getBlock(x, y, z, Block.Getter.Condition.TYPE);
        if (target.name().endsWith("_wall")) return true;
        if (isFullCube(instance, x, y, z, target)) return true;
        if (target.name().endsWith("_pane") || target.name().equals("minecraft:iron_bars")) return true;
        if (target.name().endsWith("_fence_gate")) {
            return canWallConnect(target.getProperty("facing"), dir);
        }
        return false;
    }

    /**
     * Vanilla WallBlock.shouldHavePost (1.21.11): a post when a wall with UP=true
     * sits above, when the side combination forces one (no connections, or
     * north != south, or east != west), or when the block above is a wall-post
     * override (torch, tripwire, sign, banner, pressure plate, cactus flower) or
     * spans the full 16px post height; no post on a straight TALL run.
     */
    private static boolean shouldHavePost(Block.Getter instance, int x, int y, int z, Block above,
                                          boolean fullAbove, String north, String south,
                                          String east, String west) {
        if (above.name().endsWith("_wall")
                && Boolean.parseBoolean(above.getProperty("up"))) return true;

        boolean northNone = "none".equals(north);
        boolean southNone = "none".equals(south);
        boolean eastNone = "none".equals(east);
        boolean westNone = "none".equals(west);
        boolean forcedPost = (northNone && southNone && eastNone && westNone)
                || northNone != southNone || eastNone != westNone;
        if (forcedPost) return true;

        boolean straightTall = ("tall".equals(north) && "tall".equals(south))
                || ("tall".equals(east) && "tall".equals(west));
        if (straightTall) return false;

        return isWallPostOverride(above) || fullAbove;
    }

    /** Vanilla wall_post_override tag: torch, tripwire, signs, banners, pressure plates, cactus flower. */
    private static boolean isWallPostOverride(Block block) {
        String name = block.name();
        if (name.endsWith("_wall_torch")) return false;
        return name.endsWith("_torch") || name.equals("minecraft:tripwire")
                || name.endsWith("_sign") || name.endsWith("_banner")
                || name.endsWith("_pressure_plate")
                || name.equals("minecraft:cactus_flower");
    }

    /** Vanilla FenceGateBlock.canWallConnect: gate facing axis perpendicular to the connection direction. */
    private static boolean canWallConnect(String gateFacing, String dir) {
        if (gateFacing == null) return false;
        boolean gateX = "east".equals(gateFacing) || "west".equals(gateFacing);
        boolean dirX = "east".equals(dir) || "west".equals(dir);
        return gateX != dirX;
    }

    private static Block updateFenceGate(Block.Getter instance, int x, int y, int z, Block block) {
        String facing = block.getProperty("facing");
        if (facing == null) return block;
        boolean inWall = hasWallPerpendicular(instance, x, y, z, facing);
        return block.withProperty("in_wall", String.valueOf(inWall));
    }

    private static Block updateStairs(Block.Getter instance, int x, int y, int z, Block block) {
        String facing = block.getProperty("facing");
        String half = block.getProperty("half");
        if (facing == null || half == null) return block;

        int fx = directionDx(facing);
        int fz = directionDz(facing);
        Block front = instance.getBlock(x + fx, y, z + fz, Block.Getter.Condition.TYPE);

        // Vanilla StairsBlock.getStairShape: first the block in front (facing dir),
        // then the block behind. Outer/inner shapes only apply when the neighbour
        // stair faces perpendicular AND the block on its far side is a different
        // orientation (isDifferentOrientation guard).
        String shape = "straight";
        if (isStairsWithHalf(front, half)) {
            String frontFacing = front.getProperty("facing");
            if (frontFacing != null && isPerpendicular(facing, frontFacing)) {
                String opposite = opposite(frontFacing);
                if (isDifferentOrientation(instance, x + directionDx(opposite),
                        y, z + directionDz(opposite), facing, half)) {
                    shape = frontFacing.equals(rotateYCounterclockwise(facing))
                            ? "outer_left" : "outer_right";
                }
            }
        }

        if (shape.equals("straight")) {
            Block back = instance.getBlock(x - fx, y, z - fz, Block.Getter.Condition.TYPE);
            if (isStairsWithHalf(back, half)) {
                String backFacing = back.getProperty("facing");
                if (backFacing != null && isPerpendicular(facing, backFacing)) {
                    if (isDifferentOrientation(instance, x + directionDx(backFacing),
                            y, z + directionDz(backFacing), facing, half)) {
                        shape = backFacing.equals(rotateYCounterclockwise(facing))
                                ? "inner_left" : "inner_right";
                    }
                }
            }
        }

        return block.withProperty("shape", shape);
    }

    private static boolean isStairsWithHalf(Block block, String half) {
        return block.name().endsWith("_stairs") && half.equals(block.getProperty("half"));
    }

    /** Vanilla StairsBlock.isDifferentOrientation: the side block must not be a stair
     *  with the same facing and half as the placed stair. */
    private static boolean isDifferentOrientation(Block.Getter instance, int x, int y, int z,
                                                  String facing, String half) {
        Block side = instance.getBlock(x, y, z, Block.Getter.Condition.TYPE);
        return !side.name().endsWith("_stairs")
                || !facing.equals(side.getProperty("facing"))
                || !half.equals(side.getProperty("half"));
    }

    private static boolean isPerpendicular(String facing, String other) {
        return "east".equals(facing) || "west".equals(facing)
                ? "north".equals(other) || "south".equals(other)
                : "east".equals(other) || "west".equals(other);
    }

    private static String opposite(String dir) {
        return switch (dir) {
            case "north" -> "south";
            case "south" -> "north";
            case "east" -> "west";
            case "west" -> "east";
            default -> dir;
        };
    }

    private static String rotateYCounterclockwise(String dir) {
        return switch (dir) {
            case "north" -> "west";
            case "west" -> "south";
            case "south" -> "east";
            case "east" -> "north";
            default -> dir;
        };
    }

    private static int directionDx(String dir) {
        return "east".equals(dir) ? 1 : "west".equals(dir) ? -1 : 0;
    }

    private static int directionDz(String dir) {
        return "south".equals(dir) ? 1 : "north".equals(dir) ? -1 : 0;
    }

    // ------------------------------------------------------------------
    // Small helpers
    // ------------------------------------------------------------------

    /** Nearest cardinal direction from the placement block toward the player (block -> player). */
    private static String directionFromBlockToPlayer(Point from, Pos player) {
        double dx = player.x() - (from.blockX() + 0.5);
        double dz = player.z() - (from.blockZ() + 0.5);
        if (Math.abs(dx) > Math.abs(dz)) return dx > 0 ? "east" : "west";
        return dz > 0 ? "south" : "north";
    }

    /** Nearest cardinal direction from the player toward the placement block (player -> block). */
    private static String directionFromPlayerToBlock(Point from, Pos player) {
        double dx = (from.blockX() + 0.5) - player.x();
        double dz = (from.blockZ() + 0.5) - player.z();
        if (Math.abs(dx) > Math.abs(dz)) return dx > 0 ? "east" : "west";
        return dz > 0 ? "south" : "north";
    }

    private static String faceName(BlockFace face) {
        return switch (face) {
            case NORTH -> "north";
            case SOUTH -> "south";
            case EAST -> "east";
            case WEST -> "west";
            default -> "north";
        };
    }

    private static String oppositeFaceName(BlockFace face) {
        return switch (face) {
            case NORTH -> "south";
            case SOUTH -> "north";
            case EAST -> "west";
            case WEST -> "east";
            default -> "north";
        };
    }

    /** A wall exists on either side perpendicular to the gate's facing axis. */
    private static boolean hasWallPerpendicular(Block.Getter instance, int x, int y, int z, String facing) {
        boolean zAxis = facing.equals("north") || facing.equals("south");
        if (zAxis) {
            return isWall(instance.getBlock(x - 1, y, z, Block.Getter.Condition.TYPE))
                    || isWall(instance.getBlock(x + 1, y, z, Block.Getter.Condition.TYPE));
        }
        return isWall(instance.getBlock(x, y, z - 1, Block.Getter.Condition.TYPE))
                || isWall(instance.getBlock(x, y, z + 1, Block.Getter.Condition.TYPE));
    }

    private static boolean isWall(Block block) {
        return block.name().endsWith("_wall");
    }

    /**
     * Approximates vanilla isSideSolidFullSquare for connection logic: the block is
     * solid and full-cube shaped. Vanilla Block.cannotConnect blocks (leaves,
     * shulker boxes, melon, pumpkin) never count, matching fence/wall/pane logic.
     */
    private static boolean isFullCube(Block.Getter instance, int x, int y, int z, Block block) {
        if (!block.isSolid()) return false;
        // vanilla Block.cannotConnect: leaves, shulker boxes, melon, pumpkin
        String name = block.name();
        if (name.endsWith("_leaves") || name.contains("shulker_box")
                || name.equals("minecraft:melon") || name.equals("minecraft:pumpkin")) {
            return false;
        }
        // Partial / non-full shapes should not force a connection
        if (name.endsWith("_stairs") || name.endsWith("_slab")
                || name.endsWith("_fence") || name.endsWith("_fence_gate")
                || name.endsWith("_wall") || name.endsWith("_pane")
                || name.endsWith("_door") || name.endsWith("_trapdoor")
                || name.endsWith("_button") || name.endsWith("_sign")
                || name.endsWith("_torch") || name.endsWith("_carpet")
                || name.contains("chest") || name.endsWith("_head")) {
            return false;
        }
        return true;
    }
}
