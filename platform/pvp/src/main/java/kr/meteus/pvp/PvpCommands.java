package kr.meteus.pvp;

import com.mojang.brigadier.Command;
import com.mojang.brigadier.arguments.IntegerArgumentType;
import com.mojang.brigadier.arguments.StringArgumentType;
import com.mojang.brigadier.context.CommandContext;
import com.mojang.brigadier.suggestion.SuggestionsBuilder;
import io.papermc.paper.command.brigadier.CommandSourceStack;
import io.papermc.paper.command.brigadier.Commands;
import io.papermc.paper.command.brigadier.argument.ArgumentTypes;
import io.papermc.paper.command.brigadier.argument.resolvers.selector.PlayerSelectorArgumentResolver;
import java.util.List;
import java.util.concurrent.CompletableFuture;
import org.bukkit.entity.Player;

/** /ffa, /queue, /duel, /spectate, /leave, /stats, /partyfight (/ranking is core's). */
final class PvpCommands {
    private final MeteusPvp pvp;

    PvpCommands(MeteusPvp pvp) {
        this.pvp = pvp;
    }

    private static Player self(CommandContext<CommandSourceStack> ctx) {
        return (Player) ctx.getSource().getExecutor();
    }

    private static Player target(CommandContext<CommandSourceStack> ctx) throws com.mojang.brigadier.exceptions.CommandSyntaxException {
        return ctx.getArgument("player", PlayerSelectorArgumentResolver.class).resolve(ctx.getSource()).getFirst();
    }

    private static CompletableFuture<com.mojang.brigadier.suggestion.Suggestions> kits(CommandContext<CommandSourceStack> ctx, SuggestionsBuilder b) {
        for (Kit kit : Kit.values()) if (kit.id().startsWith(b.getRemainingLowerCase())) b.suggest(kit.id());
        return b.buildFuture();
    }

    private Kit kit(CommandContext<CommandSourceStack> ctx) {
        return Kit.byId(StringArgumentType.getString(ctx, "kit")).orElse(null);
    }

    void register(Commands commands) {
        var isPlayer = (java.util.function.Predicate<CommandSourceStack>) s -> s.getExecutor() instanceof Player;

        commands.register(Commands.literal("ffa").requires(isPlayer)
            .executes(ctx -> { pvp.menus().ffaKits(self(ctx)); return Command.SINGLE_SUCCESS; })
            .then(Commands.argument("kit", StringArgumentType.word()).suggests(PvpCommands::kits).executes(ctx -> {
                Kit kit = kit(ctx);
                if (kit == null) self(ctx).sendMessage(pvp.msg("kit.unknown"));
                else pvp.ffa().select(self(ctx), kit);
                return Command.SINGLE_SUCCESS;
            })).build(), "FFA 킷 선택");

        commands.register(Commands.literal("queue").requires(isPlayer)
            .executes(ctx -> { pvp.menus().queue(self(ctx)); return Command.SINGLE_SUCCESS; })
            .then(Commands.literal("leave").executes(ctx -> { pvp.duels().leaveQueue(self(ctx), false); return Command.SINGLE_SUCCESS; }))
            .then(Commands.argument("kit", StringArgumentType.word()).suggests(PvpCommands::kits).executes(ctx -> {
                Kit kit = kit(ctx);
                if (kit == null) self(ctx).sendMessage(pvp.msg("kit.unknown"));
                else pvp.duels().toggleQueue(self(ctx), kit);
                return Command.SINGLE_SUCCESS;
            })).build(), "랭크 듀얼 대기열", List.of("대기열"));

        commands.register(Commands.literal("duel").requires(isPlayer)
            .then(Commands.literal("accept").then(Commands.argument("player", ArgumentTypes.player()).executes(ctx -> {
                pvp.duels().accept(self(ctx), target(ctx));
                return Command.SINGLE_SUCCESS;
            })))
            .then(Commands.literal("deny").then(Commands.argument("player", ArgumentTypes.player()).executes(ctx -> {
                pvp.duels().deny(self(ctx), target(ctx));
                return Command.SINGLE_SUCCESS;
            })))
            .then(Commands.argument("player", ArgumentTypes.player())
                .executes(ctx -> { pvp.menus().invite(self(ctx), target(ctx)); return Command.SINGLE_SUCCESS; })
                .then(Commands.argument("kit", StringArgumentType.word()).suggests(PvpCommands::kits)
                    .executes(ctx -> invite(ctx, 1))
                    .then(Commands.argument("rounds", IntegerArgumentType.integer(1, 10))
                        .executes(ctx -> invite(ctx, IntegerArgumentType.getInteger(ctx, "rounds"))))))
            .build(), "친선 듀얼 신청", List.of("듀얼"));

        commands.register(Commands.literal("spectate").requires(isPlayer)
            .then(Commands.argument("player", ArgumentTypes.player()).executes(ctx -> {
                pvp.duels().spectate(self(ctx), target(ctx));
                return Command.SINGLE_SUCCESS;
            })).build(), "듀얼 관전", List.of("관전"));

        commands.register(Commands.literal("leave").requires(isPlayer).executes(ctx -> {
            Player p = self(ctx);
            if (pvp.duels().watched(p) != null) {
                pvp.duels().stopSpectating(p);
            } else {
                pvp.ffa().left(p);
                pvp.duels().left(p);
                pvp.partyFights().left(p);
                pvp.hub().send(p);
            }
            p.sendMessage(pvp.msg("leave.done"));
            return Command.SINGLE_SUCCESS;
        }).build(), "게임에서 나가 허브로", List.of("나가기"));

        commands.register(Commands.literal("partyfight").requires(isPlayer)
            .executes(ctx -> { pvp.menus().party(self(ctx)); return Command.SINGLE_SUCCESS; })
            .then(Commands.literal("challenge").then(Commands.argument("player", ArgumentTypes.player())
                .executes(ctx -> { pvp.partyFights().challenge(self(ctx), target(ctx), Kit.SWORD); return Command.SINGLE_SUCCESS; })
                .then(Commands.argument("kit", StringArgumentType.word()).suggests(PvpCommands::kits).executes(ctx -> {
                    Kit kit = kit(ctx);
                    if (kit == null || kit == Kit.VANILLA) self(ctx).sendMessage(pvp.msg("kit.unknown"));
                    else pvp.partyFights().challenge(self(ctx), target(ctx), kit);
                    return Command.SINGLE_SUCCESS;
                }))))
            .then(Commands.literal("accept").then(Commands.argument("player", ArgumentTypes.player()).executes(ctx -> {
                pvp.partyFights().accept(self(ctx), target(ctx));
                return Command.SINGLE_SUCCESS;
            })))
            .then(Commands.literal("deny").then(Commands.argument("player", ArgumentTypes.player()).executes(ctx -> {
                pvp.partyFights().deny(self(ctx), target(ctx));
                return Command.SINGLE_SUCCESS;
            })))
            .then(Commands.argument("mode", StringArgumentType.word())
                .suggests((ctx, b) -> { for (var m : PartyFights.Mode.values()) b.suggest(m.name().toLowerCase()); return b.buildFuture(); })
                .then(Commands.argument("kit", StringArgumentType.word()).suggests(PvpCommands::kits).executes(ctx -> {
                    Kit kit = kit(ctx);
                    PartyFights.Mode mode = java.util.Arrays.stream(PartyFights.Mode.values())
                        .filter(m -> m.name().equalsIgnoreCase(StringArgumentType.getString(ctx, "mode"))).findFirst().orElse(null);
                    if (kit == null || kit == Kit.VANILLA || mode == null) self(ctx).sendMessage(pvp.msg("kit.unknown"));
                    else pvp.partyFights().start(self(ctx), mode, kit);
                    return Command.SINGLE_SUCCESS;
                })))
            .build(), "파티 대결 (팀전·개인전·토너먼트)", List.of("파티전"));

        commands.register(Commands.literal("stats").requires(isPlayer)
            .executes(ctx -> { Player p = self(ctx); pvp.menus().stats(p, p.getName(), pvp.players().get(p)); return Command.SINGLE_SUCCESS; })
            .then(Commands.argument("player", ArgumentTypes.player()).executes(ctx -> {
                Player t = target(ctx);
                pvp.menus().stats(self(ctx), t.getName(), pvp.players().get(t));
                return Command.SINGLE_SUCCESS;
            })).build(), "전적", List.of("전적"));

        commands.register(Commands.literal("kit").requires(isPlayer)
            .executes(ctx -> { pvp.kitEditor().choose(self(ctx)); return Command.SINGLE_SUCCESS; })
            .then(Commands.argument("kit", StringArgumentType.word()).suggests(PvpCommands::kits).executes(ctx -> {
                Kit kit = kit(ctx);
                if (kit == null) self(ctx).sendMessage(pvp.msg("kit.unknown"));
                else pvp.kitEditor().open(self(ctx), kit);
                return Command.SINGLE_SUCCESS;
            })).build(), "킷 배치 편집", List.of("킷"));

        commands.register(Commands.literal("kitedit").requires(isPlayer)
            .executes(ctx -> { pvp.vanillaEditor().list(self(ctx)); return Command.SINGLE_SUCCESS; })
            .build(), "바닐라 킷 편집기", List.of("바닐라킷"));

        // Console only (S21): lease and release n arenas, one per tick, alternating duel and sumo.
        commands.register(Commands.literal("pvparenas")
            .requires(s -> s.getSender() instanceof org.bukkit.command.ConsoleCommandSender
                || s.getSender() instanceof org.bukkit.command.RemoteConsoleCommandSender)
            .then(Commands.argument("count", IntegerArgumentType.integer(1, 500)).executes(ctx -> {
                int count = IntegerArgumentType.getInteger(ctx, "count");
                int[] done = {0};
                org.bukkit.Bukkit.getScheduler().runTaskTimer(pvp, task -> {
                    if (done[0] >= count) {
                        task.cancel();
                        pvp.getLogger().info("pvparenas: " + count + " leases released");
                        return;
                    }
                    Arenas.Arena arena = pvp.arenas().lease(done[0] % 2 == 0 ? Kit.SWORD : Kit.SUMO);
                    arena.world().getChunkAt(0, 0).load();
                    pvp.arenas().release(arena);
                    done[0]++;
                }, 1L, 1L);
                ctx.getSource().getSender().sendMessage("leasing " + count + " arenas");
                return Command.SINGLE_SUCCESS;
            })).build(), "S21 arena lease check");

    }

    private int invite(CommandContext<CommandSourceStack> ctx, int rounds) throws com.mojang.brigadier.exceptions.CommandSyntaxException {
        Kit kit = kit(ctx);
        if (kit == null) {
            self(ctx).sendMessage(pvp.msg("kit.unknown"));
            return 0;
        }
        pvp.duels().invite(self(ctx), target(ctx), kit, rounds);
        return Command.SINGLE_SUCCESS;
    }
}
