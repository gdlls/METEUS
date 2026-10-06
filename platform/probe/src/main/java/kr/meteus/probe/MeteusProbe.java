package kr.meteus.probe;

import com.destroystokyo.paper.profile.ProfileProperty;
import com.infernalsuite.asp.api.AdvancedSlimePaperAPI;
import com.infernalsuite.asp.api.world.SlimeWorld;
import com.infernalsuite.asp.api.world.properties.SlimeProperties;
import com.infernalsuite.asp.api.world.properties.SlimePropertyMap;
import com.infernalsuite.asp.loaders.file.FileLoader;
import com.mojang.brigadier.arguments.IntegerArgumentType;
import com.mojang.brigadier.arguments.StringArgumentType;
import com.mojang.brigadier.context.CommandContext;
import io.papermc.paper.command.brigadier.CommandSourceStack;
import io.papermc.paper.command.brigadier.Commands;
import io.papermc.paper.datacomponent.item.ResolvableProfile;
import io.papermc.paper.dialog.Dialog;
import io.papermc.paper.event.player.PlayerCustomClickEvent;
import io.papermc.paper.plugin.lifecycle.event.types.LifecycleEvents;
import io.papermc.paper.registry.data.dialog.ActionButton;
import io.papermc.paper.registry.data.dialog.DialogBase;
import io.papermc.paper.registry.data.dialog.action.DialogAction;
import io.papermc.paper.registry.data.dialog.input.DialogInput;
import io.papermc.paper.registry.data.dialog.type.DialogType;
import java.io.File;
import java.lang.ref.WeakReference;
import java.nio.file.Files;
import java.nio.file.Path;
import java.time.Duration;
import java.util.ArrayList;
import java.util.List;
import java.util.UUID;
import net.kyori.adventure.key.Key;
import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.event.ClickCallback;
import org.bukkit.Bukkit;
import org.bukkit.Location;
import org.bukkit.World;
import org.bukkit.entity.Mannequin;
import org.bukkit.entity.Player;
import org.bukkit.event.EventHandler;
import org.bukkit.event.Listener;
import org.bukkit.plugin.java.JavaPlugin;

/**
 * P1 feature experiments. Every result line starts with "PROBE " in the log and in the player's chat,
 * so the bot scenario (tests/bots/probe.js) and a human can both read it.
 */
public final class MeteusProbe extends JavaPlugin implements Listener {

    private static final Key KEYED_ACTION = Key.key("meteus", "probe/keyed");

    @Override
    public void onEnable() {
        getServer().getPluginManager().registerEvents(this, this);
        getLifecycleManager().registerEventHandler(LifecycleEvents.COMMANDS, event -> event.registrar().register(
            Commands.literal("probe")
                .then(Commands.literal("dialog").executes(this::dialog))
                .then(Commands.literal("mannequin").executes(this::mannequin))
                .then(Commands.literal("arena")
                    .then(Commands.argument("map", StringArgumentType.word())
                        .then(Commands.argument("count", IntegerArgumentType.integer(1, 200))
                            .executes(ctx -> arena(ctx, true))
                            .then(Commands.literal("noscan").executes(ctx -> arena(ctx, false))))))
                .build(),
            "METEUS P1 experiments"));
    }

    private void report(CommandSourceStack source, String line) {
        getLogger().info("PROBE " + line);
        source.getSender().sendMessage(Component.text("PROBE " + line));
    }

    private void report(Player player, String line) {
        getLogger().info("PROBE " + line);
        player.sendMessage(Component.text("PROBE " + line));
    }

    // ② Dialog with a text input; one callback button and one keyed button (PlayerCustomClickEvent path).
    private int dialog(CommandContext<CommandSourceStack> ctx) {
        if (!(ctx.getSource().getExecutor() instanceof Player player)) {
            report(ctx.getSource(), "dialog needs a player");
            return 0;
        }
        ClickCallback.Options once = ClickCallback.Options.builder().uses(1).lifetime(Duration.ofMinutes(2)).build();
        ActionButton ok = ActionButton.create(Component.text("확인"), Component.text("콜백 버튼"), 100,
            DialogAction.customClick((response, audience) -> {
                String line = "dialog-callback audience=" + audience.getClass().getSimpleName() + " name=" + response.getText("name");
                getLogger().info("PROBE " + line);
                audience.sendMessage(Component.text("PROBE " + line));
            }, once));
        ActionButton keyed = ActionButton.create(Component.text("키 버튼"), null, 100,
            DialogAction.customClick(KEYED_ACTION, null));
        Dialog dialog = Dialog.create(b -> b.empty()
            .base(DialogBase.builder(Component.text("METEUS 실험"))
                .inputs(List.of(DialogInput.text("name", Component.text("이름")).initial("기본값").build()))
                .build())
            .type(DialogType.multiAction(List.of(ok, keyed)).columns(2).build()));
        player.showDialog(dialog);
        report(player, "dialog-shown");
        return 1;
    }

    @EventHandler
    public void onCustomClick(PlayerCustomClickEvent event) {
        if (!event.getIdentifier().equals(KEYED_ACTION)) {
            return;
        }
        String name = event.getDialogResponseView() == null ? null : event.getDialogResponseView().getText("name");
        if (event.getCommonConnection() instanceof io.papermc.paper.connection.PlayerGameConnection game) {
            report(game.getPlayer(), "dialog-keyed name=" + name);
        }
    }

    // ⑤ Mannequin with a stored signed skin (no Mojang lookup) next to the player.
    private int mannequin(CommandContext<CommandSourceStack> ctx) {
        if (!(ctx.getSource().getExecutor() instanceof Player player)) {
            report(ctx.getSource(), "mannequin needs a player");
            return 0;
        }
        Path skin = Path.of(System.getProperty("user.home"), "meteus-runtime", "probe-skin.txt");
        List<String> lines;
        try {
            lines = Files.readAllLines(skin);
        } catch (Exception e) {
            report(player, "mannequin skin file missing: " + skin);
            return 0;
        }
        ResolvableProfile profile = ResolvableProfile.resolvableProfile()
            .name("MeteusNpc")
            .uuid(UUID.nameUUIDFromBytes("meteus-npc-probe".getBytes()))
            .addProperty(new ProfileProperty("textures", lines.get(0).trim(), lines.get(1).trim()))
            .build();
        Location at = player.getLocation().add(2, 0, 0);
        Mannequin npc = player.getWorld().spawn(at, Mannequin.class, m -> {
            m.setProfile(profile);
            m.setImmovable(true);
            m.setDescription(Component.text("<< 클릭하여 입장 >>"));
            m.setPersistent(false);
        });
        boolean hasTextures = npc.getProfile().properties().stream().anyMatch(p -> p.getName().equals("textures") && p.isSigned());
        report(player, "mannequin-spawned id=" + npc.getEntityId() + " signedTextures=" + hasTextures);
        return 1;
    }

    // ④ clone -> load -> (visit) -> unload, then check that every unloaded world can be collected.
    private int arena(CommandContext<CommandSourceStack> ctx, boolean scan) {
        String map = StringArgumentType.getString(ctx, "map");
        int count = IntegerArgumentType.getInteger(ctx, "count");
        CommandSourceStack source = ctx.getSource();
        Player visitor = source.getExecutor() instanceof Player p ? p : null;
        File mapsDir = new File(System.getProperty("meteus.content", "content"), "maps");
        AdvancedSlimePaperAPI asp = AdvancedSlimePaperAPI.instance();
        SlimeWorld template;
        try {
            SlimePropertyMap props = new SlimePropertyMap();
            props.setValue(SlimeProperties.ALLOW_MONSTERS, false);
            props.setValue(SlimeProperties.ALLOW_ANIMALS, false);
            template = asp.readWorld(new FileLoader(mapsDir), map, true, props);
        } catch (Exception e) {
            report(source, "arena read failed: " + e);
            return 0;
        }
        int worldsBefore = Bukkit.getWorlds().size();
        int loadedBefore = asp.getLoadedWorlds().size();
        Location home = visitor == null ? null : visitor.getLocation();
        List<WeakReference<World>> refs = new ArrayList<>();
        // One lease per tick so a visiting player really enters and leaves each clone.
        Bukkit.getScheduler().runTaskTimer(this, task -> {
            int i = refs.size();
            if (i == count) {
                task.cancel();
                finishArena(source, map, count, worldsBefore, loadedBefore, refs);
                return;
            }
            String name = "probe_" + map.toLowerCase() + "_" + i;
            World world = asp.loadWorld(template.clone(name), false).getBukkitWorld();
            refs.add(new WeakReference<>(world));
            if (i == 0 && scan) {
                report(source, "arena first lease spawn=" + world.getSpawnLocation().toVector() + " blocksNearSpawn=" + countBlocks(world, 4));
            }
            if (visitor != null) {
                visitor.teleport(world.getSpawnLocation());
                visitor.teleport(home);
            }
            if (!Bukkit.unloadWorld(world, false)) {
                report(source, "arena unload refused for " + name);
            }
        }, 1L, 1L);
        return 1;
    }

    /**
     * The servers run with -XX:+DisableExplicitGC, which turns System.gc() into a no-op; the GC.run
     * diagnostic command is not affected by that flag, so a leak check can still ask for a full collection.
     */
    private static void fullGc() {
        try {
            java.lang.management.ManagementFactory.getPlatformMBeanServer().invoke(
                new javax.management.ObjectName("com.sun.management:type=DiagnosticCommand"), "gcRun", null, null);
        } catch (Exception e) {
            throw new IllegalStateException("GC.run diagnostic command failed", e);
        }
    }

    private static long countBlocks(World world, int radius) {
        org.bukkit.Chunk center = world.getSpawnLocation().getChunk();
        long count = 0;
        for (int cx = center.getX() - radius; cx <= center.getX() + radius; cx++) {
            for (int cz = center.getZ() - radius; cz <= center.getZ() + radius; cz++) {
                org.bukkit.ChunkSnapshot snapshot = world.getChunkAt(cx, cz).getChunkSnapshot(false, false, false);
                for (int y = world.getMinHeight(); y < world.getMaxHeight(); y++) {
                    for (int x = 0; x < 16; x++) {
                        for (int z = 0; z < 16; z++) {
                            if (!snapshot.getBlockType(x, y, z).isAir()) count++;
                        }
                    }
                }
            }
        }
        return count;
    }

    private void finishArena(CommandSourceStack source, String map, int count, int worldsBefore, int loadedBefore,
                             List<WeakReference<World>> refs) {
        int worldsAfter = Bukkit.getWorlds().size();
        int loadedAfter = AdvancedSlimePaperAPI.instance().getLoadedWorlds().size();
        // Unloaded worlds must become collectable; poll once a second for up to meteus.probe.gcWaitSeconds (default 30).
        int[] seconds = {0};
        Bukkit.getScheduler().runTaskTimer(this, task -> {
            fullGc();
            long alive = refs.stream().filter(r -> r.get() != null).count();
            if (alive == 0 || ++seconds[0] >= Integer.getInteger("meteus.probe.gcWaitSeconds", 30)) {
                task.cancel();
                report(source, "arena map=" + map + " leases=" + count + " worlds=" + worldsBefore + "->" + worldsAfter
                    + " aspLoaded=" + loadedBefore + "->" + loadedAfter + " uncollected=" + alive + " afterSeconds=" + seconds[0]);
            }
        }, 20L, 20L);
    }
}
