package kr.meteus.buildbattle;

import com.destroystokyo.paper.profile.ProfileProperty;
import java.util.Locale;
import java.util.UUID;
import kr.meteus.common.rank.Rank;
import kr.meteus.common.text.Messages;
import kr.meteus.core.MeteusCore;
import kr.meteus.core.display.Sounds;
import org.bukkit.Bukkit;
import org.bukkit.Color;
import org.bukkit.Material;
import org.bukkit.NamespacedKey;
import org.bukkit.Particle;
import org.bukkit.Registry;
import org.bukkit.WeatherType;
import org.bukkit.block.Biome;
import org.bukkit.entity.Player;
import org.bukkit.inventory.ItemStack;
import org.bukkit.inventory.meta.SkullMeta;

/**
 * Build Battle's screens as Dialogs: the theme vote, the Guess The Build theme choice and the plot
 * options (floor from the held block, time, weather; biomes, particles and heads for VIP and up as
 * the pack's permissions had it; plot reset).
 */
final class Menus {
    private final MeteusBuildBattle plugin;

    Menus(MeteusBuildBattle plugin) {
        this.plugin = plugin;
    }

    private static boolean vip(Player p) {
        return MeteusCore.get().profiles().find(p.getUniqueId()).map(pr -> pr.rank().isAtLeast(Rank.VIP)).orElse(false);
    }

    void themeVote(Player p, Game g) {
        if (g.state != Game.State.THEME_VOTE) return;
        var dialog = MeteusCore.get().menus().dialog(plugin.msg("menu.theme.title")).text(plugin.msg("menu.theme.body", Messages.arg("seconds", g.timer)))
            .columns(1);
        for (var e : g.themeVotes.entrySet()) {
            Content.Theme t = e.getKey();
            boolean mine = t.equals(g.themeVoteOf.get(p.getUniqueId()));
            dialog.button(plugin.msg(mine ? "menu.theme.mine" : "menu.theme.entry", Messages.arg("theme", t.ko()), Messages.arg("votes", e.getValue())),
                null, 200, (pl, r) -> {
                    g.voteTheme(pl, t);
                    themeVote(pl, g);
                });
        }
        dialog.exit(plugin.msg("menu.close")).open(p);
    }

    void gtbThemes(Player p, Game g) {
        var dialog = MeteusCore.get().menus().dialog(plugin.msg("menu.gtb.title")).text(plugin.msg("menu.gtb.body", Messages.arg("seconds", g.timer)))
            .columns(1);
        String[] keys = {"easy", "medium", "hard"};
        for (int d = 1; d <= 3 && d <= g.offered.size(); d++) {
            final int difficulty = d;
            dialog.button(plugin.msg("menu.gtb." + keys[d - 1], Messages.arg("theme", g.offered.get(d - 1).ko()), Messages.arg("points", d)), null, 250,
                (pl, r) -> g.chooseTheme(difficulty, pl));
        }
        dialog.open(p);
    }

    // ---- plot options -------------------------------------------------------------------------------

    private Plot ownPlot(Player p, Game g) {
        if (g == null || !g.building()) return null;
        if (g.arena.gtb() && !p.getUniqueId().equals(g.builder)) return null;
        return g.plotOf.get(p.getUniqueId());
    }

    void options(Player p, Game g) {
        if (ownPlot(p, g) == null) {
            p.sendMessage(plugin.msg("options.not-now"));
            return;
        }
        var dialog = MeteusCore.get().menus().dialog(plugin.msg("options.title")).columns(2);
        dialog.button(plugin.msg("options.floor"), plugin.msg("options.floor.tip"), 150, (pl, r) -> floorFromHand(pl, g));
        dialog.button(plugin.msg("options.time"), null, 150, (pl, r) -> times(pl, g));
        dialog.button(plugin.msg("options.weather"), null, 150, (pl, r) -> weather(pl, g));
        dialog.button(plugin.msg("options.biomes"), plugin.msg("options.vip-tip"), 150, (pl, r) -> biomes(pl, g));
        dialog.button(plugin.msg("options.particles"), plugin.msg("options.vip-tip"), 150, (pl, r) -> particles(pl, g));
        dialog.button(plugin.msg("options.heads"), plugin.msg("options.vip-tip"), 150, (pl, r) -> heads(pl, g));
        dialog.button(plugin.msg("options.reset"), plugin.msg("options.reset.tip"), 150, (pl, r) -> confirmReset(pl, g));
        dialog.exit(plugin.msg("menu.close")).open(p);
    }

    /** BuildBattle's floor change: the block in hand becomes the plot's floor (not the blacklisted ones). */
    void floorFromHand(Player p, Game g) {
        Plot plot = ownPlot(p, g);
        if (plot == null) {
            p.sendMessage(plugin.msg("options.not-now"));
            return;
        }
        Material m = p.getInventory().getItemInMainHand().getType();
        if (m == Material.WATER_BUCKET || m == Material.MILK_BUCKET) m = Material.WATER;
        if (m == Material.LAVA_BUCKET) m = Material.LAVA;
        if (!m.isBlock() || m.isAir() || plugin.content().settings.blacklistedFloors().contains(m.name())) {
            p.sendMessage(plugin.msg("options.floor.bad"));
            Sounds.deny(p);
            return;
        }
        plot.floor(g.world, m);
        p.sendMessage(plugin.msg("options.floor.done"));
        Sounds.success(p);
    }

    private void times(Player p, Game g) {
        var dialog = MeteusCore.get().menus().dialog(plugin.msg("options.time")).columns(2);
        for (Plot.Time t : Plot.Time.values()) {
            dialog.button(plugin.msg("options.time." + t.name().toLowerCase(Locale.ROOT)), null, 150, (pl, r) -> {
                Plot plot = ownPlot(pl, g);
                if (plot == null) return;
                plot.time = t;
                showToPlot(g, plot);
                Sounds.click(pl);
            });
        }
        dialog.exit(plugin.msg("menu.back"), (pl, r) -> options(pl, g)).open(p);
    }

    private void weather(Player p, Game g) {
        var dialog = MeteusCore.get().menus().dialog(plugin.msg("options.weather")).columns(2);
        for (WeatherType w : WeatherType.values()) {
            dialog.button(plugin.msg("options.weather." + w.name().toLowerCase(Locale.ROOT)), null, 150, (pl, r) -> {
                Plot plot = ownPlot(pl, g);
                if (plot == null) return;
                plot.weather = w;
                showToPlot(g, plot);
                Sounds.click(pl);
            });
        }
        dialog.exit(plugin.msg("menu.back"), (pl, r) -> options(pl, g)).open(p);
    }

    private void showToPlot(Game g, Plot plot) {
        for (Player viewer : g.online()) if (plot.containsWithMargin(viewer.getLocation(), 5)) plot.show(viewer);
    }

    private boolean vipOnly(Player p) {
        if (vip(p)) return false;
        p.sendMessage(plugin.msg("options.vip-only"));
        Sounds.deny(p);
        return true;
    }

    private void biomes(Player p, Game g) {
        if (vipOnly(p)) return;
        var dialog = MeteusCore.get().menus().dialog(plugin.msg("options.biomes")).columns(3);
        for (Content.BiomeOption b : plugin.content().options.biomes()) {
            dialog.button(plugin.msg("options.entry", Messages.arg("name", b.name())), null, 100, (pl, r) -> {
                Plot plot = ownPlot(pl, g);
                Biome biome = Registry.BIOME.get(NamespacedKey.minecraft(b.biome().toLowerCase(Locale.ROOT)));
                if (plot == null || biome == null) return;
                plot.biome(g.world, biome);
                pl.sendMessage(plugin.msg("options.biome.done", Messages.arg("name", b.name())));
                Sounds.success(pl);
            });
        }
        dialog.exit(plugin.msg("menu.back"), (pl, r) -> options(pl, g)).open(p);
    }

    private void particles(Player p, Game g) {
        if (vipOnly(p)) return;
        Plot mine = ownPlot(p, g);
        var dialog = MeteusCore.get().menus().dialog(plugin.msg("options.particles"))
            .text(plugin.msg("options.particles.body", Messages.arg("count", mine == null ? 0 : mine.particles.size()),
                Messages.arg("max", plugin.content().settings.maxParticles()))).columns(3);
        dialog.button(plugin.msg("options.particles.clear"), null, 100, (pl, r) -> {
            Plot plot = ownPlot(pl, g);
            if (plot == null) return;
            plot.particles.clear();
            pl.sendMessage(plugin.msg("options.particles.cleared"));
        });
        for (Content.ParticleOption o : plugin.content().options.particles()) {
            Particle particle;
            try {
                particle = Particle.valueOf(o.particle());
            } catch (IllegalArgumentException e) {
                continue;
            }
            dialog.button(plugin.msg("options.entry", Messages.arg("name", o.name())), null, 100, (pl, r) -> {
                Plot plot = ownPlot(pl, g);
                if (plot == null) return;
                if (!plot.contains(pl.getLocation())) {
                    pl.sendMessage(plugin.msg("options.particles.outside"));
                    return;
                }
                if (plot.particles.size() >= plugin.content().settings.maxParticles()) {
                    pl.sendMessage(plugin.msg("options.particles.max", Messages.arg("max", plugin.content().settings.maxParticles())));
                    Sounds.deny(pl);
                    return;
                }
                plot.particles.add(new Plot.PlacedParticle(particle, pl.getLocation().add(0, 1, 0)));
                pl.sendMessage(plugin.msg("options.particles.added", Messages.arg("name", o.name())));
                Sounds.click(pl);
            });
        }
        dialog.exit(plugin.msg("menu.back"), (pl, r) -> options(pl, g)).open(p);
    }

    private void heads(Player p, Game g) {
        if (vipOnly(p)) return;
        var dialog = MeteusCore.get().menus().dialog(plugin.msg("options.heads")).columns(1);
        for (Content.HeadMenu menu : plugin.content().options.heads()) {
            dialog.button(plugin.msg("options.entry", Messages.arg("name", menu.name())), null, 200, (pl, r) -> headMenu(pl, g, menu));
        }
        dialog.exit(plugin.msg("menu.back"), (pl, r) -> options(pl, g)).open(p);
    }

    private void headMenu(Player p, Game g, Content.HeadMenu menu) {
        var dialog = MeteusCore.get().menus().dialog(plugin.msg("options.entry", Messages.arg("name", menu.name()))).columns(3);
        for (Content.Head h : menu.heads()) {
            dialog.button(plugin.msg("options.entry", Messages.arg("name", h.name())), null, 100, (pl, r) -> {
                if (ownPlot(pl, g) == null) return;
                ItemStack head = new ItemStack(Material.PLAYER_HEAD);
                head.editMeta(SkullMeta.class, m -> {
                    var profile = Bukkit.createProfile(UUID.nameUUIDFromBytes(h.texture().getBytes(java.nio.charset.StandardCharsets.UTF_8)), null);
                    profile.setProperty(new ProfileProperty("textures", h.texture()));
                    m.setPlayerProfile(profile);
                    m.itemName(net.kyori.adventure.text.Component.text(h.name()));
                });
                pl.getInventory().addItem(head);
                Sounds.click(pl);
            });
        }
        dialog.exit(plugin.msg("menu.back"), (pl, r) -> heads(pl, g)).open(p);
    }

    private void confirmReset(Player p, Game g) {
        var dialog = MeteusCore.get().menus().dialog(plugin.msg("options.reset")).text(plugin.msg("options.reset.confirm")).columns(2);
        dialog.button(plugin.msg("options.reset.yes"), null, 100, (pl, r) -> {
            Plot plot = ownPlot(pl, g);
            if (plot == null) return;
            plot.reset(g.world, g.floorMaterial());
            showToPlot(g, plot);
            pl.sendMessage(plugin.msg("options.reset.done"));
        });
        dialog.exit(plugin.msg("options.reset.no")).open(p);
    }

    /** Data for particles that need some (BuildBattle placed them without). */
    static Object data(Particle particle) {
        Class<?> type = particle.getDataType();
        if (type == Void.class) return null;
        if (type == Particle.DustOptions.class) return new Particle.DustOptions(Color.RED, 1.2f);
        if (type == Float.class) return 1.0f;
        if (type == Integer.class) return 0;
        if (type == Color.class) return Color.WHITE;
        if (type == Particle.Spell.class) return new Particle.Spell(Color.WHITE, 1.0f);
        if (type == Particle.DustTransition.class) return new Particle.DustTransition(Color.RED, Color.WHITE, 1.2f);
        if (type == org.bukkit.block.data.BlockData.class) return (particle == Particle.BLOCK_MARKER ? Material.BARRIER : Material.SAND).createBlockData();
        if (type == ItemStack.class) return new ItemStack(Material.SLIME_BALL);
        throw new IllegalArgumentException("particle " + particle + " needs " + type.getSimpleName());
    }
}
