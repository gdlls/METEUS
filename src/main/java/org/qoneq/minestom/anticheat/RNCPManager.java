package org.qoneq.minestom.anticheat;

import net.minestom.server.MinecraftServer;
import net.minestom.server.coordinate.Pos;
import net.minestom.server.entity.GameMode;
import net.minestom.server.entity.Player;
import net.minestom.server.event.GlobalEventHandler;
import net.minestom.server.event.entity.EntityAttackEvent;
import net.minestom.server.event.player.PlayerDisconnectEvent;
import net.minestom.server.event.player.PlayerMoveEvent;
import net.minestom.server.event.player.PlayerPacketEvent;
import net.minestom.server.event.player.PlayerTickEndEvent;
import net.minestom.server.network.packet.client.common.ClientKeepAlivePacket;
import org.qoneq.minestom.anticheat.check.Check;
import org.qoneq.minestom.anticheat.check.CheckType;
import org.qoneq.minestom.anticheat.check.combat.*;
import org.qoneq.minestom.anticheat.check.movement.*;
import org.qoneq.minestom.anticheat.check.player.*;
import org.qoneq.minestom.anticheat.compensated.CompensatedEntityTracker;
import org.qoneq.minestom.anticheat.compensated.LatencyHandler;
import org.qoneq.minestom.anticheat.prediction.OffsetHandler;
import org.qoneq.minestom.anticheat.prediction.PredictionEngine;
import org.qoneq.minestom.anticheat.prediction.SetbackHandler;
import org.qoneq.minestom.config.Config;
import org.qoneq.minestom.manager.OpManager;

import java.util.*;
import java.util.concurrent.ConcurrentHashMap;

public class RNCPManager {
    private final Config config;
    private final OpManager opManager;
    private final ViolationHandler violationHandler;
    private final Map<UUID, PlayerData> playerDataMap = new ConcurrentHashMap<>();
    private final Map<CheckType, List<Check>> checks = new HashMap<>();
    private final Map<String, List<Check>> checksByCategory = new HashMap<>();
    private boolean enabled;

    // === 새 아키텍처 컴포넌트 (Grim/MLSAC 참조) ===
    private final LatencyHandler latencyHandler;
    private final CompensatedEntityTracker compensatedEntityTracker;
    private final OffsetHandler offsetHandler;
    private final SetbackHandler setbackHandler;
    
    public RNCPManager(Config config, OpManager opManager) {
        this.config = config;
        this.opManager = opManager;
        this.enabled = config.getBoolean("anticheat.enabled", false);
        
        int kickThreshold = config.getInt("anticheat.kick-threshold", 50);
        int alertInterval = config.getInt("anticheat.alert-interval", 5);
        
        this.violationHandler = new ViolationHandler(opManager, kickThreshold, alertInterval, enabled);
        
        // 새 컴포넌트 초기화
        this.latencyHandler = new LatencyHandler();
        this.compensatedEntityTracker = new CompensatedEntityTracker();
        this.offsetHandler = new OffsetHandler(violationHandler);
        this.setbackHandler = new SetbackHandler();
        
        // LatencyHandler와 CompensatedEntityTracker 연결
        this.latencyHandler.setPlayerDataMap(playerDataMap);
        this.compensatedEntityTracker.setLatencyHandler(latencyHandler);
        
        if (enabled) {
            initializeChecks();
            registerEvents();
            startDecayTask();
            System.out.println("[RNCP] AntiCheat system initialized with " + getTotalCheckCount() + " checks.");
            System.out.println("[RNCP] Advanced prediction engine initialized.");
        } else {
            System.out.println("[RNCP] AntiCheat system is disabled in config.");
        }
    }
    
    private void initializeChecks() {
        // Combat Checks
        registerCombatCheck(new AimCheck(this, "A", violationHandler));
        registerCombatCheck(new AimCheck(this, "B", violationHandler));
        registerCombatCheck(new AimCheck(this, "C", violationHandler));
        registerCombatCheck(new AimCheck(this, "D", violationHandler));
        registerCombatCheck(new AimCheck(this, "E", violationHandler));
        registerCombatCheck(new AutoClickerCheck(this, "A", violationHandler));
        registerCombatCheck(new AutoClickerCheck(this, "B", violationHandler));
        registerCombatCheck(new ReachCheck(this, "A", violationHandler));
        registerCombatCheck(new ReachCheck(this, "B", violationHandler));
        registerCombatCheck(new KillAuraCheck(this, "A", violationHandler));
        registerCombatCheck(new KillAuraCheck(this, "B", violationHandler));
        registerCombatCheck(new VelocityCheck(this, "A", violationHandler));
        registerCombatCheck(new VelocityCheck(this, "B", violationHandler));
        registerCombatCheck(new CriticalsCheck(this, "A", violationHandler));
        registerCombatCheck(new CriticalsCheck(this, "B", violationHandler));
        registerCombatCheck(new HitboxCheck(this, "A", violationHandler));
        registerCombatCheck(new HitboxCheck(this, "B", violationHandler));
        registerCombatCheck(new AutoBlockCheck(this, "A", violationHandler));
        registerCombatCheck(new AutoBlockCheck(this, "B", violationHandler));
        registerCombatCheck(new AutoBlockCheck(this, "C", violationHandler));
        
        // Movement Checks
        registerMovementCheck(new FlightCheck(this, "A", violationHandler));
        registerMovementCheck(new FlightCheck(this, "B", violationHandler));
        registerMovementCheck(new FlightCheck(this, "C", violationHandler));
        registerMovementCheck(new FlightCheck(this, "D", violationHandler));
        registerMovementCheck(new FlightCheck(this, "E", violationHandler));
        registerMovementCheck(new SpeedCheck(this, "A", violationHandler));
        registerMovementCheck(new SpeedCheck(this, "B", violationHandler));
        registerMovementCheck(new SpeedCheck(this, "C", violationHandler));
        registerMovementCheck(new SpeedCheck(this, "D", violationHandler));
        registerMovementCheck(new MotionCheck(this, "A", violationHandler));
        registerMovementCheck(new MotionCheck(this, "B", violationHandler));
        registerMovementCheck(new MotionCheck(this, "C", violationHandler));
        registerMovementCheck(new MotionCheck(this, "D", violationHandler));
        registerMovementCheck(new MotionCheck(this, "E", violationHandler));
        registerMovementCheck(new MotionCheck(this, "F", violationHandler));
        registerMovementCheck(new JesusCheck(this, "A", violationHandler));
        registerMovementCheck(new JesusCheck(this, "B", violationHandler));
        registerMovementCheck(new JesusCheck(this, "C", violationHandler));
        registerMovementCheck(new JesusCheck(this, "D", violationHandler));
        registerMovementCheck(new JesusCheck(this, "E", violationHandler));
        registerMovementCheck(new NoSlowCheck(this, "A", violationHandler));
        registerMovementCheck(new NoSlowCheck(this, "B", violationHandler));
        registerMovementCheck(new NoSlowCheck(this, "C", violationHandler));
        registerMovementCheck(new SprintCheck(this, "A", violationHandler));
        registerMovementCheck(new SprintCheck(this, "B", violationHandler));
        registerMovementCheck(new SprintCheck(this, "C", violationHandler));
        registerMovementCheck(new SprintCheck(this, "D", violationHandler));
        registerMovementCheck(new StepCheck(this, "A", violationHandler));
        registerMovementCheck(new StepCheck(this, "B", violationHandler));
        registerMovementCheck(new StepCheck(this, "C", violationHandler));
        registerMovementCheck(new StrafeCheck(this, "A", violationHandler));
        registerMovementCheck(new StrafeCheck(this, "B", violationHandler));
        registerMovementCheck(new JumpCheck(this, "A", violationHandler));
        registerMovementCheck(new JumpCheck(this, "B", violationHandler));
        registerMovementCheck(new BoatFlyCheck(this, "A", violationHandler));
        registerMovementCheck(new BoatFlyCheck(this, "B", violationHandler));
        registerMovementCheck(new EntitySpeedCheck(this, "A", violationHandler));
        registerMovementCheck(new ElytraCheck(this, "A", violationHandler));
        registerMovementCheck(new FastClimbCheck(this, "A", violationHandler));
        registerMovementCheck(new WallClimbCheck(this, "A", violationHandler));
        registerMovementCheck(new PhysicsCheck(this, "A", violationHandler));
        
        // Player Checks
        registerPlayerCheck(new BadPacketsCheck(this, "A", violationHandler));
        registerPlayerCheck(new BadPacketsCheck(this, "B", violationHandler));
        registerPlayerCheck(new BadPacketsCheck(this, "C", violationHandler));
        registerPlayerCheck(new BadPacketsCheck(this, "D", violationHandler));
        registerPlayerCheck(new BadPacketsCheck(this, "E", violationHandler));
        registerPlayerCheck(new BadPacketsCheck(this, "F", violationHandler));
        registerPlayerCheck(new BadPacketsCheck(this, "G", violationHandler));
        registerPlayerCheck(new ScaffoldCheck(this, "A", violationHandler));
        registerPlayerCheck(new ScaffoldCheck(this, "B", violationHandler));
        registerPlayerCheck(new ScaffoldCheck(this, "C", violationHandler));
        registerPlayerCheck(new TimerCheck(this, "A", violationHandler));
        registerPlayerCheck(new TimerCheck(this, "B", violationHandler));
        registerPlayerCheck(new InventoryCheck(this, "A", violationHandler));
        registerPlayerCheck(new InventoryCheck(this, "B", violationHandler));
        registerPlayerCheck(new GroundSpoofCheck(this, "A", violationHandler));
        registerPlayerCheck(new PingSpoofCheck(this, "A", violationHandler));
        registerPlayerCheck(new FastBreakCheck(this, "A", violationHandler));
        registerPlayerCheck(new FastPlaceCheck(this, "A", violationHandler));
        registerPlayerCheck(new FastUseCheck(this, "A", violationHandler));
        registerPlayerCheck(new TowerCheck(this, "A", violationHandler));
        registerPlayerCheck(new BaritoneCheck(this, "A", violationHandler));
        registerPlayerCheck(new HackedClientCheck(this, "A", violationHandler));
        registerPlayerCheck(new CrashCheck(this, "A", violationHandler));
        registerPlayerCheck(new InvalidCheck(this, "A", violationHandler));
        registerPlayerCheck(new ImprobableCheck(this, "A", violationHandler));
        registerPlayerCheck(new ImprobableCheck(this, "B", violationHandler));
        registerPlayerCheck(new ImprobableCheck(this, "C", violationHandler));
        registerPlayerCheck(new ImprobableCheck(this, "D", violationHandler));
    }
    
    private void registerCombatCheck(Check check) {
        CheckType type = check.getType();
        String configKey = "anticheat.checks.combat." + type.getName().toLowerCase().replace("_", "_");
        boolean enabled = config.getBoolean(configKey, true);
        check.setEnabled(enabled);
        checks.computeIfAbsent(type, k -> new ArrayList<>()).add(check);
        checksByCategory.computeIfAbsent("combat", k -> new ArrayList<>()).add(check);
    }
    
    private void registerMovementCheck(Check check) {
        CheckType type = check.getType();
        String configKey = "anticheat.checks.movement." + type.getName().toLowerCase().replace("_", "_");
        boolean enabled = config.getBoolean(configKey, true);
        check.setEnabled(enabled);
        checks.computeIfAbsent(type, k -> new ArrayList<>()).add(check);
        checksByCategory.computeIfAbsent("movement", k -> new ArrayList<>()).add(check);
    }
    
    private void registerPlayerCheck(Check check) {
        CheckType type = check.getType();
        String configKey = "anticheat.checks.player." + type.getName().toLowerCase().replace("_", "_");
        boolean enabled = config.getBoolean(configKey, true);
        check.setEnabled(enabled);
        checks.computeIfAbsent(type, k -> new ArrayList<>()).add(check);
        checksByCategory.computeIfAbsent("player", k -> new ArrayList<>()).add(check);
    }
    
    private void registerEvents() {
        GlobalEventHandler handler = MinecraftServer.getGlobalEventHandler();
        
        // 패킷 이벤트 - 플레이어 체크만 실행 (빈도 제한됨)
        handler.addListener(PlayerPacketEvent.class, event -> {
            Player player = event.getPlayer();
            if (!shouldCheck(player)) return;
            
            PlayerData data = getPlayerData(player);
            
            // 패킷 타임스탬프 기록 (타이머 체크용)
            long now = System.currentTimeMillis();
            data.recordPacket(now);
            
            // KeepAlive 패킷 처리 (핑 추정)
            if (event.getPacket() instanceof ClientKeepAlivePacket keepAlive) {
                latencyHandler.handleKeepAliveResponse(player, keepAlive);
            }
            
            // 플레이어 체크만 여기서 실행 (2초마다 1회 - 500명 확장성 최적화)
            if (data.shouldRunPlayerCheck(now, 2000)) {
                runChecks(data, "player", event);
            }
        });
        
        handler.addListener(PlayerMoveEvent.class, event -> {
            Player player = event.getPlayer();
            if (!shouldCheck(player)) return;
            
            // 미미한 이동 무시
            Pos from = player.getPosition();
            Pos to = event.getNewPosition();
            if (from.sameBlock(to)) return;
            
            PlayerData data = getPlayerData(player);
            
            // 위치 기록 (히스토리 용)
            long now = System.currentTimeMillis();
            data.recordLocation(event.getNewPosition(), now);
            
            // 회전 기록
            data.recordRotation(event.getNewPosition().yaw(), event.getNewPosition().pitch(), now);
            
            // onGround 상태 기록
            data.setOnGround(player.isOnGround());
            
            // === 블록 상태 확인 (물/용암/거미줄/등반) ===
            updateBlockState(player, data, to);
            
            // === 예측 엔진 처리 (Grim 스타일) ===
            runPredictionCheck(player, data, from, to);
            
            // === 엔티티 위치 추적 (Reach 지연보상) ===
            compensatedEntityTracker.recordPosition(player, to);
            
            // 이동 체크 (3틱마다 1회 - 바닐라 경험 유지 최적화)
            if (data.incrementMovementCheckTick(3)) {
                runChecks(data, "movement", event);
            }
        });
        
        handler.addListener(PlayerTickEndEvent.class, event -> {
            Player player = event.getPlayer();
            if (!shouldCheck(player)) return;
            
            // Throttle: process every 2 ticks instead of every tick to reduce CPU load
            PlayerData data = getPlayerData(player);
            if (!data.incrementTickEndCounter(2)) {
                return; // Skip this tick
            }

            data.tick();
            
            // === 복잡한 무브먼트 상태 업데이트 ===
            updateMovementState(player, data);
            
            // === Setback 체크 ===
            setbackHandler.checkAndExecuteSetback(player, data);
            
            // === 안전한 위치 기록 ===
            setbackHandler.recordSafePosition(player, data);
        });
        
        handler.addListener(EntityAttackEvent.class, event -> {
            if (!(event.getEntity() instanceof Player attacker)) return;
            if (!shouldCheck(attacker)) return;
            
            PlayerData data = getPlayerData(attacker);
            data.recordAttack(System.currentTimeMillis());
            
            // 전투 체크는 공격 시에만 실행
            runChecks(data, "combat", event);
        });
        
        handler.addListener(PlayerDisconnectEvent.class, event -> {
            Player player = event.getPlayer();
            cleanup(player);
        });
    }
    
    private void runChecks(PlayerData data, String category, Object context) {
        List<Check> categoryChecks = checksByCategory.get(category);
        if (categoryChecks == null) return;
        
        for (Check check : categoryChecks) {
            if (check.isEnabled()) {
                check.handle(data, context);
            }
        }
    }
    
    private void startDecayTask() {
        MinecraftServer.getSchedulerManager().buildTask(violationHandler::decayAll)
                .repeat(java.time.Duration.ofSeconds(60))
                .schedule();
    }
    
    private boolean shouldCheck(Player player) {
        if (!enabled) return false;
        if (player.getGameMode() == GameMode.CREATIVE || player.getGameMode() == GameMode.SPECTATOR) return false;
        if (player.isAllowFlying()) return false;
        if (opManager.isOp(player)) return false;
        return true;
    }
    
    private PlayerData getPlayerData(Player player) {
        return playerDataMap.computeIfAbsent(player.getUuid(), k -> new PlayerData(player));
    }
    
    private void cleanup(Player player) {
        UUID uuid = player.getUuid();
        playerDataMap.remove(uuid);
        violationHandler.cleanup(uuid);
        
        // 새 컴포넌트 정리
        latencyHandler.cleanup(uuid);
        compensatedEntityTracker.removeEntity(uuid);
        offsetHandler.cleanup(uuid);
        setbackHandler.cleanup(uuid);
    }
    
    // === 새 아키텍처 헬퍼 메서드 ===
    
    /**
     * 예측 엔진 실행
     */
    private void runPredictionCheck(Player player, PlayerData data, Pos from, Pos to) {
        // 이전 틱의 실제 속도 (dx, dy, dz)
        double vx = data.getLastVx();
        double vy = data.getLastVy();
        double vz = data.getLastVz();
        
        // 서버에서 부여한 넉백/벨로시티 합산
        double[] pendingVelocity = data.getVelocity();
        long lastVelTime = data.getLastVelocityTime();
        
        // 최근 1초 이내의 벨로시티가 있다면 합산 (정밀도는 추후 Transaction으로 개선 가능)
        if (System.currentTimeMillis() - lastVelTime < 1000) {
            vx += pendingVelocity[0];
            vy += pendingVelocity[1];
            vz += pendingVelocity[2];
            
            // 넉백 적용 후 초기화 (중복 계산 방지)
            data.setVelocity(0, 0, 0);
        }
        
        // 예측 실행 (모든 입력 조합 테스트)
        PredictionEngine.PredictionResult result = PredictionEngine.predict(
            player, from, vx, vy, vz, to
        );
        
        // 오프셋 핸들러에 처리
        offsetHandler.handlePrediction(player, data, result);
    }
    
    /**
     * LatencyHandler 접근자 (체크에서 사용)
     */
    public LatencyHandler getLatencyHandler() {
        return latencyHandler;
    }
    
    /**
     * CompensatedEntityTracker 접근자 (ReachCheck 등에서 사용)
     */
    public CompensatedEntityTracker getCompensatedEntityTracker() {
        return compensatedEntityTracker;
    }
    
    /**
     * 복잡한 무브먼트 상태 업데이트
     */
    private void updateMovementState(Player player, PlayerData data) {
        // 엘리트라 상태
        data.setElytraGliding(player.isFlyingWithElytra());
        
        // 탑승 상태
        data.setVehicle(player.getVehicle());
        
        // 블록 상태는 PlayerMoveEvent에서 instance.getBlock()으로 확인
        // 여기서는 기본 상태만 업데이트
    }
    
    /**
     * 블록 상태 업데이트 (물/용암/거미줄/등반)
     * Optimized: cache block position to avoid duplicate getBlock() calls
     */
    private void updateBlockState(Player player, PlayerData data, Pos pos) {
        net.minestom.server.instance.Instance instance = player.getInstance();
        if (instance == null) return;
        
        // Cache optimization: skip if player hasn't changed blocks
        Pos lastPos = data.getLastBlockPosition();
        Pos blockPos = new Pos(Math.floor(pos.x()), Math.floor(pos.y()), Math.floor(pos.z()));
        
        if (lastPos != null && lastPos.sameBlock(blockPos)) {
            return; // Same block, skip expensive getBlock() calls
        }
        
        data.setLastBlockPosition(blockPos);
        
        net.minestom.server.instance.block.Block blockAt = instance.getBlock(pos);
        net.minestom.server.instance.block.Block blockBelow = instance.getBlock(pos.sub(0, 1, 0));
        
        // 물/용암
        data.setInWater(blockAt == net.minestom.server.instance.block.Block.WATER || 
                        blockAt.name().contains("water"));
        data.setInLava(blockAt == net.minestom.server.instance.block.Block.LAVA);
        
        // 거미줄
        data.setInCobweb(blockAt == net.minestom.server.instance.block.Block.COBWEB);
        
        // 등반 가능 블록 (사다리/덩굴/비계)
        boolean onClimbable = blockAt == net.minestom.server.instance.block.Block.LADDER ||
                             blockAt.name().contains("vine") ||
                             blockAt == net.minestom.server.instance.block.Block.SCAFFOLDING ||
                             blockBelow == net.minestom.server.instance.block.Block.LADDER ||
                             blockBelow.name().contains("vine") ||
                             blockBelow == net.minestom.server.instance.block.Block.SCAFFOLDING;
        data.setOnClimbable(onClimbable);
    }
    
    private int getTotalCheckCount() {
        return checks.values().stream().mapToInt(List::size).sum();
    }
    
    public boolean isEnabled() {
        return enabled;
    }
    
    public OpManager getOpManager() {
        return opManager;
    }
    
    public Config getConfig() {
        return config;
    }
}
