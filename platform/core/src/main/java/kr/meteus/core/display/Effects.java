package kr.meteus.core.display;

import java.time.Duration;
import kr.meteus.core.MeteusCore;
import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.minimessage.MiniMessage;
import net.kyori.adventure.title.Title;
import org.bukkit.Bukkit;
import org.bukkit.Color;
import org.bukkit.FireworkEffect;
import org.bukkit.Particle;
import org.bukkit.entity.Firework;
import org.bukkit.entity.Player;

/** Match end effects shared by every game: victory, defeat and draw titles with sound and particles. */
public final class Effects {
    private static final Title.Times TIMES = Title.Times.times(Duration.ofMillis(300), Duration.ofSeconds(3), Duration.ofMillis(700));
    private static final MiniMessage MINI = MiniMessage.miniMessage();

    private Effects() {
    }

    /** "✪ 승리 ✪" with the score line, a challenge sound and a firework burst. */
    public static void victory(Player player, String scoreLine) {
        player.showTitle(Title.title(MINI.deserialize("<gradient:#FFEB84:#FFB908><bold>✪ 승리 ✪</bold></gradient>"),
            scoreLine == null ? Component.empty() : MINI.deserialize("<gray>" + scoreLine), TIMES));
        Sounds.win(player);
        player.getWorld().spawnParticle(Particle.TOTEM_OF_UNDYING, player.getLocation().add(0, 1, 0), 40, 0.6, 0.8, 0.6, 0.3);
        Bukkit.getScheduler().runTaskLater(MeteusCore.get(), () -> {
            if (!player.isOnline()) return;
            player.getWorld().spawn(player.getLocation(), Firework.class, fw -> {
                var meta = fw.getFireworkMeta();
                meta.addEffect(FireworkEffect.builder().with(FireworkEffect.Type.BALL_LARGE).withColor(Color.YELLOW, Color.ORANGE)
                    .withFade(Color.WHITE).flicker(true).build());
                meta.setPower(0);
                fw.setFireworkMeta(meta);
                fw.setSilent(false);
            });
        }, 10L);
    }

    public static void defeat(Player player, String scoreLine) {
        player.showTitle(Title.title(MINI.deserialize("<red><bold>패배</bold>"),
            scoreLine == null ? Component.empty() : MINI.deserialize("<gray>" + scoreLine), TIMES));
        Sounds.defeat(player);
    }

    /** "⚔ 무승부 ⚔" and the next-round notice. */
    public static void draw(Player player, String subtitle) {
        player.showTitle(Title.title(MINI.deserialize("<yellow><bold>⚔ 무승부 ⚔</bold>"),
            MINI.deserialize("<gray>" + (subtitle == null ? "라운드를 다시 시작합니다..." : subtitle)), TIMES));
        Sounds.roundScore(player);
    }
}
