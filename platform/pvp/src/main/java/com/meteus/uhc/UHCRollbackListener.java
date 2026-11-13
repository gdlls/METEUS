package com.meteus.uhc;

import org.bukkit.Material;
import org.bukkit.block.Block;
import org.bukkit.block.BlockState;
import org.bukkit.event.EventHandler;
import org.bukkit.event.EventPriority;
import org.bukkit.event.Listener;
import org.bukkit.event.block.BlockBreakEvent;
import org.bukkit.event.block.BlockBurnEvent;
import org.bukkit.event.block.BlockExplodeEvent;
import org.bukkit.event.block.BlockFadeEvent;
import org.bukkit.event.block.BlockFormEvent;
import org.bukkit.event.block.BlockFromToEvent;
import org.bukkit.event.block.BlockIgniteEvent;
import org.bukkit.event.block.BlockPlaceEvent;
import org.bukkit.event.block.BlockSpreadEvent;
import org.bukkit.event.entity.EntityExplodeEvent;
import org.bukkit.event.player.PlayerBucketEmptyEvent;
import org.bukkit.event.player.PlayerBucketFillEvent;
import org.bukkit.event.world.StructureGrowEvent;

/**
 * UHC 월드 내 모든 블록 변경(설치/파괴/흐름/화재/폭발/양동이) 실시간 추적 리스너.
 * 최초 원본 상태만 보존하여, 10분 주기 리셋 시 완벽한 초기 상태로 원상복구.
 */
public final class UHCRollbackListener implements Listener {

    private final UHCService uhcService;
    private final UHCRollbackService rollbackService;

    public UHCRollbackListener(UHCService uhcService, UHCRollbackService rollbackService) {
        this.uhcService = uhcService;
        this.rollbackService = rollbackService;
    }

    @EventHandler(priority = EventPriority.MONITOR, ignoreCancelled = true)
    public void onPlace(BlockPlaceEvent event) {
        Block b = event.getBlock();
        if (!uhcService.isUhcWorld(b.getWorld())) return;
        if (event instanceof org.bukkit.event.block.BlockMultiPlaceEvent multi) {
            // 침대/문 등 2칸 블록은 나머지 칸의 원본도 보존해야 리셋 후 반쪽 블록이 남지 않는다.
            for (BlockState replaced : multi.getReplacedBlockStates()) {
                rollbackService.record(replaced.getX(), replaced.getY(), replaced.getZ(), replaced.getBlockData());
            }
        }
        rollbackService.record(b.getX(), b.getY(), b.getZ(), event.getBlockReplacedState().getBlockData());
    }

    @EventHandler(priority = EventPriority.HIGH)
    public void onBreak(BlockBreakEvent event) {
        Block b = event.getBlock();
        if (!uhcService.isUhcWorld(b.getWorld())) return;

        // 경계 배리어 및 기반암 파괴 방지
        if (b.getType() == Material.BARRIER || b.getType() == Material.BEDROCK) {
            event.setCancelled(true);
            return;
        }

        if (!event.isCancelled()) {
            rollbackService.record(b);
            int bx = b.getX(), by = b.getY(), bz = b.getZ();
            org.bukkit.World w = b.getWorld();
            // 부서진 블록에 붙어 있던 블록(꽃/풀/횃불/덩굴/문 윗칸 등)은 물리 연산으로 이벤트 없이 사라진다.
            // 이웃 칸의 원본도 함께 보존해야 리셋 때 복구된다. (변하지 않은 칸은 같은 값으로 복원될 뿐 무해)
            for (org.bukkit.block.BlockFace face : NEIGHBORS) {
                int nx = bx + face.getModX();
                int ny = by + face.getModY();
                int nz = bz + face.getModZ();
                // 공기 칸은 복원해도 아무 변화가 없다 → 스냅샷/복원 예산 낭비를 막는다.
                if (w.getType(nx, ny, nz).isAir()) continue;
                rollbackService.record(w, nx, ny, nz);
            }
        }
    }

    private static final org.bukkit.block.BlockFace[] NEIGHBORS = {
            org.bukkit.block.BlockFace.UP, org.bukkit.block.BlockFace.DOWN,
            org.bukkit.block.BlockFace.NORTH, org.bukkit.block.BlockFace.SOUTH,
            org.bukkit.block.BlockFace.EAST, org.bukkit.block.BlockFace.WEST
    };

    @EventHandler(priority = EventPriority.MONITOR, ignoreCancelled = true)
    public void onBucketEmpty(PlayerBucketEmptyEvent event) {
        // getBlock()은 이미 액체가 놓일 칸(물 채움 블록이면 클릭한 블록 자체)이다.
        // 여기서 다시 getRelative를 하면 한 칸 바깥을 기록해 실제 설치된 물/용암 원천이 리셋되지 않는다.
        Block target = event.getBlock();
        if (!uhcService.isUhcWorld(target.getWorld())) return;
        rollbackService.record(target);
    }

    @EventHandler(priority = EventPriority.MONITOR, ignoreCancelled = true)
    public void onBucketFill(PlayerBucketFillEvent event) {
        Block b = event.getBlock();
        if (!uhcService.isUhcWorld(b.getWorld())) return;
        rollbackService.record(b);
    }

    @EventHandler(priority = EventPriority.MONITOR, ignoreCancelled = true)
    public void onFluidFlow(BlockFromToEvent event) {
        Block to = event.getToBlock();
        if (!uhcService.isUhcWorld(to.getWorld())) return;
        rollbackService.record(to);
    }

    @EventHandler(priority = EventPriority.MONITOR, ignoreCancelled = true)
    public void onBlockForm(BlockFormEvent event) {
        Block b = event.getBlock();
        if (!uhcService.isUhcWorld(b.getWorld())) return;
        rollbackService.record(b);
    }

    @EventHandler(priority = EventPriority.MONITOR, ignoreCancelled = true)
    public void onIgnite(BlockIgniteEvent event) {
        Block b = event.getBlock();
        if (!uhcService.isUhcWorld(b.getWorld())) return;
        rollbackService.record(b);
    }

    @EventHandler(priority = EventPriority.MONITOR, ignoreCancelled = true)
    public void onBurn(BlockBurnEvent event) {
        Block b = event.getBlock();
        if (!uhcService.isUhcWorld(b.getWorld())) return;
        rollbackService.record(b);
    }

    @EventHandler(priority = EventPriority.MONITOR, ignoreCancelled = true)
    public void onSpread(BlockSpreadEvent event) {
        Block b = event.getBlock();
        if (!uhcService.isUhcWorld(b.getWorld())) return;
        rollbackService.record(b);
    }

    @EventHandler(priority = EventPriority.MONITOR, ignoreCancelled = true)
    public void onFade(BlockFadeEvent event) {
        Block b = event.getBlock();
        if (!uhcService.isUhcWorld(b.getWorld())) return;
        rollbackService.record(b);
    }

    @EventHandler(priority = EventPriority.MONITOR, ignoreCancelled = true)
    public void onEntityExplode(EntityExplodeEvent event) {
        if (!uhcService.isUhcWorld(event.getLocation().getWorld())) return;
        for (Block b : event.blockList()) {
            rollbackService.record(b);
        }
    }

    @EventHandler(priority = EventPriority.MONITOR, ignoreCancelled = true)
    public void onBlockExplode(BlockExplodeEvent event) {
        if (!uhcService.isUhcWorld(event.getBlock().getWorld())) return;
        for (Block b : event.blockList()) {
            rollbackService.record(b);
        }
    }

    @EventHandler(priority = EventPriority.MONITOR, ignoreCancelled = true)
    public void onStructureGrow(StructureGrowEvent event) {
        if (!uhcService.isUhcWorld(event.getLocation().getWorld())) return;
        // getBlocks() 는 자라난 뒤의 상태다. 그걸 원본으로 남기면 리셋이 나무를 다시 심는다.
        org.bukkit.World world = event.getWorld();
        for (BlockState bs : event.getBlocks()) {
            rollbackService.record(world, bs.getX(), bs.getY(), bs.getZ());
        }
    }

    @EventHandler(priority = EventPriority.MONITOR, ignoreCancelled = true)
    public void onEntityChangeBlock(org.bukkit.event.entity.EntityChangeBlockEvent event) {
        Block b = event.getBlock();
        if (!uhcService.isUhcWorld(b.getWorld())) return;
        // 낙하 모래/자갈, 엔더맨 등이 옮기는 블록도 원상복구 대상에 포함.
        rollbackService.record(b);
    }

    @EventHandler(priority = EventPriority.MONITOR, ignoreCancelled = true)
    public void onPistonExtend(org.bukkit.event.block.BlockPistonExtendEvent event) {
        if (!uhcService.isUhcWorld(event.getBlock().getWorld())) return;
        recordPiston(event.getBlock(), event.getDirection(), event.getBlocks());
    }

    @EventHandler(priority = EventPriority.MONITOR, ignoreCancelled = true)
    public void onPistonRetract(org.bukkit.event.block.BlockPistonRetractEvent event) {
        if (!uhcService.isUhcWorld(event.getBlock().getWorld())) return;
        recordPiston(event.getBlock(), event.getDirection(), event.getBlocks());
    }

    /**
     * 피스톤이 밀거나 당길 때 변하는 모든 칸을 기록한다.
     * (확장/수축의 방향 표기가 달라도 이동 전 위치 + 양쪽 이웃을 모두 남긴다)
     */
    private void recordPiston(Block piston, org.bukkit.block.BlockFace dir, java.util.List<Block> moved) {
        org.bukkit.World w = piston.getWorld();
        int px = piston.getX(), py = piston.getY(), pz = piston.getZ();
        rollbackService.record(w, px, py, pz);
        rollbackService.record(w, px + dir.getModX(), py + dir.getModY(), pz + dir.getModZ());
        for (Block b : moved) {
            int bx = b.getX(), by = b.getY(), bz = b.getZ();
            rollbackService.record(w, bx, by, bz);
            rollbackService.record(w, bx + dir.getModX(), by + dir.getModY(), bz + dir.getModZ());
            rollbackService.record(w, bx - dir.getModX(), by - dir.getModY(), bz - dir.getModZ());
        }
    }
}
