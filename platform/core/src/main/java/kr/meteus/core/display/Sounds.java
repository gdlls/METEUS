package kr.meteus.core.display;

import kr.meteus.common.data.PlayerSettings;
import kr.meteus.core.MeteusCore;
import org.bukkit.Sound;
import org.bukkit.SoundCategory;
import org.bukkit.entity.Player;

/** The PvP server's sound set, used by every server. Players who turned effects off hear none. */
public final class Sounds {
    private Sounds() {
    }

    private static boolean wants(Player player, PlayerSettings.Key key) {
        var core = MeteusCore.get();
        return core.profiles().find(player.getUniqueId()).map(p -> p.settings().flag(key)).orElse(true);
    }

    public static void play(Player player, Sound sound, float volume, float pitch) {
        if (player == null || !player.isOnline() || !wants(player, PlayerSettings.Key.SOUND_EFFECTS)) return;
        player.playSound(player.getLocation(), sound, SoundCategory.MASTER, volume, pitch);
    }

    public static void queueJoin(Player p) { play(p, Sound.BLOCK_NOTE_BLOCK_PLING, 0.8f, 1.2f); }

    public static void queueLeave(Player p) { play(p, Sound.BLOCK_NOTE_BLOCK_PLING, 0.8f, 0.6f); }

    public static void matchFound(Player p) { play(p, Sound.ENTITY_PLAYER_LEVELUP, 0.9f, 1.4f); }

    /** 3, 2, 1 rise in pitch. */
    public static void countdown(Player p, int remaining) { play(p, Sound.BLOCK_NOTE_BLOCK_PLING, 0.9f, remaining >= 3 ? 1.0f : remaining == 2 ? 1.2f : 1.5f); }

    public static void fightStart(Player p) { play(p, Sound.BLOCK_NOTE_BLOCK_PLING, 1.0f, 2.0f); }

    public static void win(Player p) { play(p, Sound.UI_TOAST_CHALLENGE_COMPLETE, 0.9f, 1.0f); }

    public static void defeat(Player p) { play(p, Sound.BLOCK_NOTE_BLOCK_BASS, 0.9f, 0.6f); }

    public static void roundScore(Player p) { play(p, Sound.ENTITY_EXPERIENCE_ORB_PICKUP, 0.9f, 1.5f); }

    public static void inviteSent(Player p) { play(p, Sound.UI_BUTTON_CLICK, 0.8f, 1.2f); }

    public static void inviteReceived(Player p) { play(p, Sound.BLOCK_NOTE_BLOCK_PLING, 0.9f, 1.4f); }

    public static void kill(Player p) { play(p, Sound.ENTITY_PLAYER_LEVELUP, 0.9f, 1.4f); }

    public static void click(Player p) { play(p, Sound.UI_BUTTON_CLICK, 0.7f, 1.0f); }

    public static void deny(Player p) { play(p, Sound.ENTITY_VILLAGER_NO, 0.8f, 1.0f); }

    public static void success(Player p) { play(p, Sound.ENTITY_PLAYER_LEVELUP, 0.9f, 1.5f); }

    /** Bow hit "ding" (its own setting, as on the PvP server). */
    public static void bowHit(Player shooter) {
        if (shooter == null || !wants(shooter, PlayerSettings.Key.BOW_HIT_SOUND) || !wants(shooter, PlayerSettings.Key.SOUND_EFFECTS)) return;
        shooter.playSound(shooter.getLocation(), Sound.ENTITY_EXPERIENCE_ORB_PICKUP, SoundCategory.PLAYERS, 0.85f, 1.2f);
    }
}
