package org.qoneq.minestom.util;

import java.time.Duration;
import java.util.function.Supplier;
import java.util.function.BooleanSupplier;

import net.kyori.adventure.sound.Sound;
import net.kyori.adventure.text.Component;
import net.kyori.adventure.title.Title;
import net.minestom.server.MinecraftServer;
import net.minestom.server.entity.Player;
import net.minestom.server.sound.SoundEvent;
import net.minestom.server.timer.TaskSchedule;

import org.qoneq.minestom.manager.CountdownManager;

/**
 * Shared 3-2-1-FIGHT! countdown used by duels and FFA fights.
 *
 * <p>Registers both players with {@link CountdownManager} for the duration and
 * shows the count titles with note-block pling sounds. Callers supply what
 * happens when a player goes offline mid-count ({@code onAbort}) and what
 * happens when the fight starts ({@code onFight}).
 */
public final class MatchCountdown {
    private MatchCountdown() {
    }

    /**
     * @param countPitch pitch of the 3-2-1 pling (duels use 1.0, FFA uses 2.0);
     *                   the FIGHT! pling is always pitch 2.0
     * @param freeze     when true the players are registered with {@link CountdownManager} so movement,
     *                   attacks and building are blocked for the count (duels). When false only the
     *                   3-2-1-FIGHT! visuals/sound play and players fight in place immediately (kit FFA).
     */
    public static void start(Player p1, Player p2, float countPitch, boolean freeze,
            BooleanSupplier stillActive, Runnable onAbort, Runnable onFight) {
        if (freeze) {
            CountdownManager.startCountdown(p1.getUuid());
            CountdownManager.startCountdown(p2.getUuid());
        }

        MinecraftServer.getSchedulerManager().submitTask(new Supplier<TaskSchedule>() {
            int count = 3;

            @Override
            public TaskSchedule get() {
                if (stillActive != null && !stillActive.getAsBoolean()) {
                    if (freeze) {
                        CountdownManager.endCountdown(p1.getUuid());
                        CountdownManager.endCountdown(p2.getUuid());
                    }
                    return TaskSchedule.stop();
                }
                if (!p1.isOnline() || !p2.isOnline()) {
                    if (freeze) {
                        CountdownManager.endCountdown(p1.getUuid());
                        CountdownManager.endCountdown(p2.getUuid());
                    }
                    if (onAbort != null) onAbort.run();
                    return TaskSchedule.stop();
                }

                if (count > 0) {
                    Title.Times times = Title.Times.times(
                            Duration.ZERO, Duration.ofMillis(900), Duration.ofMillis(100));
                    Component countTitle = net.kyori.adventure.text.serializer.legacy.LegacyComponentSerializer.legacyAmpersand().deserialize("§e§l" + count);
                    // 부제는 수신자 언어로 각각 표시
                    showEach(p1, Title.title(countTitle,
                            org.qoneq.minestom.i18n.Messages.msg(p1, "countdown.freeze"), times), countPitch);
                    showEach(p2, Title.title(countTitle,
                            org.qoneq.minestom.i18n.Messages.msg(p2, "countdown.freeze"), times), countPitch);
                    count--;
                    return TaskSchedule.seconds(1);
                }

                Title.Times times = Title.Times.times(
                        Duration.ZERO, Duration.ofMillis(1000), Duration.ofMillis(500));
                Title fightTitle = Title.title(net.kyori.adventure.text.serializer.legacy.LegacyComponentSerializer.legacyAmpersand().deserialize("§e§lFIGHT!"), Component.empty(), times);
                showBoth(p1, p2, fightTitle, 2.0f);

                if (freeze) {
                    CountdownManager.endCountdown(p1.getUuid());
                    CountdownManager.endCountdown(p2.getUuid());
                }
                if (onFight != null) onFight.run();
                return TaskSchedule.stop();
            }
        });
    }

    private static void showBoth(Player p1, Player p2, Title title, float pitch) {
        showEach(p1, title, pitch);
        showEach(p2, title, pitch);
    }

    private static void showEach(Player player, Title title, float pitch) {
        player.showTitle(title);
        player.playSound(Sound.sound(SoundEvent.BLOCK_NOTE_BLOCK_PLING, Sound.Source.MASTER, 1.0f, pitch));
    }
}
