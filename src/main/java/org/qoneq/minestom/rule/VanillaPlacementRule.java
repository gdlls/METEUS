package org.qoneq.minestom.rule;

import net.minestom.server.coordinate.Point;
import net.minestom.server.coordinate.Pos;
import net.minestom.server.instance.block.Block;
import net.minestom.server.instance.block.BlockFace;
import net.minestom.server.instance.block.rule.BlockPlacementRule;
import org.qoneq.minestom.util.VanillaBlockUpdater;

public class VanillaPlacementRule extends BlockPlacementRule {
    public VanillaPlacementRule(Block block) {
        super(block);
    }

    @Override
    public Block blockPlace(PlacementState placementState) {
        Block.Getter instance = placementState.instance();
        Point pos = placementState.placePosition();
        Block block = placementState.block();
        String name = block.name();

        // Vanilla rotation: stairs and fence gates depend on the player's
        // position, the clicked face, and the cursor height.
        if (name.endsWith("_stairs")) {
            return VanillaBlockUpdater.stairPlacement(instance, pos, block,
                    placementState.blockFace(), placementState.cursorPosition(),
                    placementState.playerPosition());
        }
        if (name.endsWith("_fence_gate")) {
            return VanillaBlockUpdater.fenceGatePlacement(instance, pos, block,
                    placementState.playerPosition());
        }
        // Doors, trapdoors, buttons, levers and wall torches rotate too.
        if (name.endsWith("_door")) {
            return VanillaBlockUpdater.doorPlacement(instance, pos, block,
                    placementState.playerPosition(), placementState.blockFace(),
                    placementState.cursorPosition());
        }
        if (name.endsWith("_trapdoor")) {
            return VanillaBlockUpdater.trapdoorPlacement(instance, pos, block,
                    placementState.blockFace(), placementState.cursorPosition(),
                    placementState.playerPosition());
        }
        if (name.endsWith("_button")) {
            return VanillaBlockUpdater.buttonPlacement(pos, block,
                    placementState.blockFace(), placementState.playerPosition());
        }
        if (name.equals("minecraft:lever")) {
            return VanillaBlockUpdater.leverPlacement(pos, block,
                    placementState.blockFace(), placementState.playerPosition());
        }
        if (name.endsWith("_wall_torch")) {
            return VanillaBlockUpdater.wallTorchPlacement(block, placementState.blockFace());
        }
        return VanillaBlockUpdater.updateBlock(instance, pos.blockX(), pos.blockY(), pos.blockZ(), block);
    }

    @Override
    public Block blockUpdate(UpdateState updateState) {
        Block.Getter instance = updateState.instance();
        Point pos = updateState.blockPosition();
        Block currentBlock = updateState.currentBlock();
        return VanillaBlockUpdater.updateBlock(instance, pos.blockX(), pos.blockY(), pos.blockZ(), currentBlock);
    }
}
