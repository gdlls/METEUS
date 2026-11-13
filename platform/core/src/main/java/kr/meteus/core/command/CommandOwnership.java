package kr.meteus.core.command;

import java.util.List;
import java.util.Map;
import kr.meteus.common.ProxyCommands;
import kr.meteus.core.MeteusCore;
import org.bukkit.Bukkit;
import org.bukkit.command.Command;
import org.bukkit.event.EventHandler;
import org.bukkit.event.Listener;
import org.bukkit.event.server.ServerLoadEvent;

/**
 * One command, one owner: once every command is registered, the server drops its own commands whose
 * names the proxy owns (vanilla /tell, /kick, /ban ... and their minecraft: forms).
 */
public final class CommandOwnership implements Listener {
    private final MeteusCore core;

    public CommandOwnership(MeteusCore core) {
        this.core = core;
    }

    @EventHandler
    public void onLoad(ServerLoadEvent event) {
        Map<String, Command> known = Bukkit.getCommandMap().getKnownCommands();
        List<String> removed = known.keySet().stream()
            .filter(name -> ProxyCommands.NAMES.contains(name.substring(name.indexOf(':') + 1)))
            .sorted().toList();
        removed.forEach(known::remove);
        if (!removed.isEmpty()) core.getLogger().info("Commands owned by the proxy, removed here: " + removed);
    }

    /** Server internals players never see (DeluxeHub command_block of the original pack). */
    private static final java.util.Set<String> HIDDEN = java.util.Set.of("pl", "plugins", "?", "ver", "version", "about",
        "icanhasbukkit", "help-bukkit", "paper", "spark", "timings", "viaversion", "viaver", "vvbukkit", "viabackwards", "grim", "grimac");

    private static boolean hidden(String label, org.bukkit.entity.Player player) {
        if (player.isOp()) return false;
        String name = label.toLowerCase(java.util.Locale.ROOT);
        return HIDDEN.contains(name.substring(name.indexOf(':') + 1));
    }

    @EventHandler
    public void onCommand(org.bukkit.event.player.PlayerCommandPreprocessEvent event) {
        String label = event.getMessage().substring(1).split(" ", 2)[0];
        if (!hidden(label, event.getPlayer())) return;
        event.setCancelled(true);
        event.getPlayer().sendMessage(net.kyori.adventure.text.Component.translatable("command.unknown.command",
            net.kyori.adventure.text.format.NamedTextColor.RED));
    }

    @EventHandler
    public void onSendCommands(org.bukkit.event.player.PlayerCommandSendEvent event) {
        event.getCommands().removeIf(name -> hidden(name, event.getPlayer()));
    }

    /** Console only: {@code meteuscore commands} prints this server's root commands. */
    public void register(io.papermc.paper.command.brigadier.Commands commands) {
        commands.register(io.papermc.paper.command.brigadier.Commands.literal("meteuscore")
            .requires(source -> source.getSender() instanceof org.bukkit.command.ConsoleCommandSender
                || source.getSender() instanceof org.bukkit.command.RemoteConsoleCommandSender)
            .then(io.papermc.paper.command.brigadier.Commands.literal("commands").executes(ctx -> {
                ctx.getSource().getSender().sendMessage(String.join(" ", roots()));
                return com.mojang.brigadier.Command.SINGLE_SUCCESS;
            }))
            .then(io.papermc.paper.command.brigadier.Commands.literal("worlds").executes(ctx -> {
                var report = core.worlds().leakReport();
                ctx.getSource().getSender().sendMessage("loaded=" + org.bukkit.Bukkit.getWorlds().size() + " leased=" + report.leased()
                    + " released=" + report.released() + " uncollected=" + report.uncollected());
                return com.mojang.brigadier.Command.SINGLE_SUCCESS;
            }))
            // S21: lease and release a map's copy <count> times (one per tick), then "worlds" must
            // report uncollected=0 (no world kept alive after release).
            .then(io.papermc.paper.command.brigadier.Commands.literal("leasetest")
                .then(io.papermc.paper.command.brigadier.Commands.argument("map", com.mojang.brigadier.arguments.StringArgumentType.word())
                    .then(io.papermc.paper.command.brigadier.Commands.argument("count", com.mojang.brigadier.arguments.IntegerArgumentType.integer(1, 500))
                        .executes(ctx -> {
                            String map = core.worlds().findMap(com.mojang.brigadier.arguments.StringArgumentType.getString(ctx, "map"));
                            int count = com.mojang.brigadier.arguments.IntegerArgumentType.getInteger(ctx, "count");
                            if (map == null) {
                                ctx.getSource().getSender().sendMessage("no such map");
                                return 0;
                            }
                            int[] done = {0};
                            org.bukkit.Bukkit.getScheduler().runTaskTimer(core, task -> {
                                if (done[0] >= count) {
                                    task.cancel();
                                    core.getLogger().info("leasetest: " + count + " leases of " + map + " released");
                                    return;
                                }
                                org.bukkit.World world = core.worlds().lease(map, "lt_" + done[0] + "_" + map.toLowerCase(java.util.Locale.ROOT));
                                world.getChunkAt(0, 0).load();
                                core.worlds().release(world);
                                done[0]++;
                            }, 1L, 1L);
                            ctx.getSource().getSender().sendMessage("leasing " + count + " copies of " + map);
                            return com.mojang.brigadier.Command.SINGLE_SUCCESS;
                        }))))
            .then(io.papermc.paper.command.brigadier.Commands.literal("drain").executes(ctx -> {
                org.bukkit.Bukkit.getScheduler().runTaskAsynchronously(core, () -> core.matches().drain());
                ctx.getSource().getSender().sendMessage("draining");
                return com.mojang.brigadier.Command.SINGLE_SUCCESS;
            }))
            // Tick cost of this instance, in the format tools/perf.py parses.
            .then(io.papermc.paper.command.brigadier.Commands.literal("mspt").executes(ctx -> {
                var server = net.minecraft.server.MinecraftServer.getServer();
                long tickInterval = server.tickRateManager().nanosecondsPerTick();
                double avg5 = server.tickTimes5s.getMSPTData(null, tickInterval).avg();
                double avg10 = server.tickTimes10s.getMSPTData(null, tickInterval).avg();
                double[] tps = org.bukkit.Bukkit.getTPS();
                ctx.getSource().getSender().sendMessage(String.format(java.util.Locale.ROOT,
                    "mspt avg5s=%.3f avg10s=%.3f tps1m=%.2f tps5m=%.2f players=%d chunks=%d entities=%d",
                    avg5, avg10, tps[0], tps[1], org.bukkit.Bukkit.getOnlinePlayers().size(),
                    org.bukkit.Bukkit.getWorlds().stream().mapToInt(w -> w.getLoadedChunks().length).sum(),
                    org.bukkit.Bukkit.getWorlds().stream().mapToInt(w -> w.getEntities().size()).sum()));
                return com.mojang.brigadier.Command.SINGLE_SUCCESS;
            }))
            // Arena engine: snapshot / reset / benchmark of the in-place dirty-section reset.
            //   meteuscore engine bench <world> <radiusChunks> <changedBlocks>
            .then(io.papermc.paper.command.brigadier.Commands.literal("engine")
                .then(io.papermc.paper.command.brigadier.Commands.literal("bench")
                    .then(io.papermc.paper.command.brigadier.Commands.argument("world", com.mojang.brigadier.arguments.StringArgumentType.word())
                        .then(io.papermc.paper.command.brigadier.Commands.argument("radius", com.mojang.brigadier.arguments.IntegerArgumentType.integer(1, 32))
                            .then(io.papermc.paper.command.brigadier.Commands.argument("blocks", com.mojang.brigadier.arguments.IntegerArgumentType.integer(1, 200000))
                                .executes(ctx -> {
                                    var world = org.bukkit.Bukkit.getWorld(com.mojang.brigadier.arguments.StringArgumentType.getString(ctx, "world"));
                                    if (world == null) {
                                        ctx.getSource().getSender().sendMessage("no such world");
                                        return 0;
                                    }
                                    int radius = com.mojang.brigadier.arguments.IntegerArgumentType.getInteger(ctx, "radius");
                                    int blocks = com.mojang.brigadier.arguments.IntegerArgumentType.getInteger(ctx, "blocks");
                                    var center = world.getSpawnLocation();
                                    int cx = center.getBlockX() >> 4;
                                    int cz = center.getBlockZ() >> 4;
                                    long snapshotStart = System.nanoTime();
                                    int chunks = kr.meteus.engine.MeteusEngineBukkit.snapshotArena(world, cx - radius, cz - radius, cx + radius, cz + radius);
                                    long snapshotNanos = System.nanoTime() - snapshotStart;
                                    // Change the blocks a match would change (the normal block API, the
                                    // path a player's block break takes), then reset, three times: the
                                    // first pass warms the JIT, the later ones are the in-game cost.
                                    int minX = (cx - radius) * 16;
                                    int minZ = (cz - radius) * 16;
                                    int span = (radius * 2 + 1) * 16;
                                    for (int pass = 1; pass <= 3; pass++) {
                                        int changed = 0;
                                        for (int y = center.getBlockY() + 8; y > center.getBlockY() - 12 && changed < blocks; y--) {
                                            for (int x = minX; x < minX + span && changed < blocks; x++) {
                                                for (int z = minZ; z < minZ + span && changed < blocks; z++) {
                                                    var block = world.getBlockAt(x, y, z);
                                                    if (block.getType().isAir()) continue;
                                                    block.setType(org.bukkit.Material.AIR, false);
                                                    changed++;
                                                }
                                            }
                                        }
                                        long resetNanos = kr.meteus.engine.MeteusEngineBukkit.resetArena(world, cx - radius, cz - radius, cx + radius, cz + radius);
                                        ctx.getSource().getSender().sendMessage(String.format(java.util.Locale.ROOT,
                                            "engine pass=%d chunks=%d snapshot=%.3fms changed=%d reset=%.3fms",
                                            pass, chunks, snapshotNanos / 1e6, changed, resetNanos / 1e6));
                                    }
                                    return com.mojang.brigadier.Command.SINGLE_SUCCESS;
                                }))))))
            // Who is exempt from which anticheat checks right now, and the combat attributes games change.
            .then(io.papermc.paper.command.brigadier.Commands.literal("anticheat")
                .then(io.papermc.paper.command.brigadier.Commands.argument("player", com.mojang.brigadier.arguments.StringArgumentType.word()).executes(ctx -> {
                    var p = org.bukkit.Bukkit.getPlayerExact(com.mojang.brigadier.arguments.StringArgumentType.getString(ctx, "player"));
                    if (p == null) {
                        ctx.getSource().getSender().sendMessage("offline");
                        return com.mojang.brigadier.Command.SINGLE_SUCCESS;
                    }
                    var speed = p.getAttribute(org.bukkit.attribute.Attribute.ATTACK_SPEED);
                    ctx.getSource().getSender().sendMessage("exempt=" + core.anticheat().exempted(p)
                        + " simulation=" + p.hasPermission("grim.exempt.simulation") + " reach=" + p.hasPermission("grim.exempt.reach")
                        + " attackSpeed=" + (speed == null ? "-" : speed.getBaseValue()) + " noDamageTicks=" + p.getMaximumNoDamageTicks());
                    return com.mojang.brigadier.Command.SINGLE_SUCCESS;
                }))).build(), "METEUS core diagnostics");
    }

    /** Root command names without a namespace (for tests/check_commands.py). */
    public static List<String> roots() {
        return Bukkit.getCommandMap().getKnownCommands().keySet().stream().filter(n -> !n.contains(":")).sorted().toList();
    }
}
