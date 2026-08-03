package org.qoneq.minestom.rule;

import net.minestom.server.instance.block.Block;
import net.minestom.server.instance.block.rule.BlockPlacementRule;
import org.qoneq.minestom.util.VanillaBlockUpdater;
import net.minestom.server.coordinate.Point;

public class VanillaPlacementRule extends BlockPlacementRule {
    public VanillaPlacementRule(Block block) {
        super(block);
    }

    @Override
    public Block blockPlace(PlacementState placementState) {
        Block.Getter instance = placementState.instance();
        Point pos = placementState.placePosition();
        Block block = placementState.block();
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
