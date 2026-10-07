package kr.meteus.core.display;

import java.time.Duration;
import java.util.Collection;
import java.util.List;
import java.util.Set;
import java.util.UUID;
import java.util.concurrent.ConcurrentHashMap;
import kr.meteus.core.MeteusCore;
import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.NamedTextColor;
import net.kyori.adventure.text.format.TextDecoration;
import net.kyori.adventure.title.Title;
import org.bukkit.Bukkit;
import org.bukkit.Color;
import org.bukkit.Location;
import org.bukkit.Particle;
import org.bukkit.entity.Player;
import org.bukkit.scheduler.BukkitTask;
import org.bukkit.util.Vector;

/**
 * Round start: 3-2-1 drawn in the air with particles in front of each player (only they see it),
 * the number as a title and a rising note, then "FIGHT!". If a player leaves, the countdown stops
 * and the abort action runs. Players in a countdown cannot attack ({@link #active(Player)}).
 */
public final class Countdown {
    /** 3x5 pixel digits, rows top to bottom. */
    private static final String[][] DIGITS = {
        {"###", "#.#", "#.#", "#.#", "###"}, {".#.", "##.", ".#.", ".#.", "###"}, {"###", "..#", "###", "#..", "###"},
        {"###", "..#", "###", "..#", "###"}, {"#.#", "#.#", "###", "..#", "..#"}, {"###", "#..", "###", "..#", "###"},
        {"###", "#..", "###", "#.#", "###"}, {"###", "..#", "..#", "..#", "..#"}, {"###", "#.#", "###", "#.#", "###"},
        {"###", "#.#", "###", "..#", "###"}};
    private static final Particle.DustOptions RED = new Particle.DustOptions(Color.fromRGB(255, 70, 70), 1.3f);
    private static final Set<UUID> ACTIVE = ConcurrentHashMap.newKeySet();

    private Countdown() {
    }

    public static boolean active(Player player) {
        return player != null && ACTIVE.contains(player.getUniqueId());
    }

    public static void start(Collection<Player> players, int seconds, Runnable onFinish, Runnable onAbort) {
        List<Player> list = List.copyOf(players);
        list.forEach(p -> ACTIVE.add(p.getUniqueId()));
        int[] remaining = {seconds};
        int[] frame = {0};
        BukkitTask[] task = new BukkitTask[1];
        task[0] = Bukkit.getScheduler().runTaskTimer(MeteusCore.get(), () -> {
            for (Player p : list) {
                if (!p.isOnline()) {
                    task[0].cancel();
                    list.forEach(q -> ACTIVE.remove(q.getUniqueId()));
                    if (onAbort != null) onAbort.run();
                    return;
                }
            }
            if (frame[0] % 20 == 0) {
                if (remaining[0] > 0) {
                    Title title = Title.title(Component.text(remaining[0], NamedTextColor.RED, TextDecoration.BOLD), Component.empty(),
                        Title.Times.times(Duration.ZERO, Duration.ofMillis(900), Duration.ofMillis(100)));
                    for (Player p : list) {
                        p.showTitle(title);
                        Sounds.countdown(p, remaining[0]);
                    }
                } else {
                    task[0].cancel();
                    list.forEach(q -> ACTIVE.remove(q.getUniqueId()));
                    Title fight = Title.title(Component.text("FIGHT!", NamedTextColor.RED, TextDecoration.BOLD), Component.empty(),
                        Title.Times.times(Duration.ZERO, Duration.ofMillis(1000), Duration.ofMillis(500)));
                    for (Player p : list) {
                        p.showTitle(fight);
                        Sounds.fightStart(p);
                    }
                    if (onFinish != null) onFinish.run();
                    return;
                }
            }
            if (remaining[0] > 0 && frame[0] % 4 == 0) {
                for (Player p : list) drawDigit(p, remaining[0] % 10);
            }
            frame[0]++;
            if (frame[0] % 20 == 0) remaining[0]--;
        }, 0L, 1L);
    }

    /** Draws a digit two blocks in front of the player's eyes, facing them. */
    private static void drawDigit(Player player, int digit) {
        Location eye = player.getEyeLocation();
        Vector forward = eye.getDirection().setY(0);
        if (forward.lengthSquared() < 1.0e-4) forward = new Vector(0, 0, 1);
        forward.normalize();
        Vector right = new Vector(-forward.getZ(), 0, forward.getX());
        Location origin = eye.clone().add(forward.multiply(2.5)).add(0, 0.6, 0);
        double pixel = 0.18;
        String[] rows = DIGITS[digit];
        for (int row = 0; row < 5; row++) {
            for (int col = 0; col < 3; col++) {
                if (rows[row].charAt(col) != '#') continue;
                Location at = origin.clone().add(right.clone().multiply((col - 1) * pixel)).add(0, -row * pixel, 0);
                player.spawnParticle(Particle.DUST, at, 1, 0, 0, 0, 0, RED);
            }
        }
    }
}
