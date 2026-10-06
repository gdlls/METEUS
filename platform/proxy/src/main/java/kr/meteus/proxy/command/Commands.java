package kr.meteus.proxy.command;

import com.velocitypowered.api.command.CommandSource;
import com.velocitypowered.api.proxy.ConsoleCommandSource;
import com.velocitypowered.api.proxy.Player;
import com.velocitypowered.api.proxy.ProxyServer;
import java.util.List;
import java.util.Locale;
import kr.meteus.common.rank.Rank;
import kr.meteus.proxy.MeteusProxy;

/** Small helpers shared by the proxy commands. */
final class Commands {
    private Commands() {
    }

    static boolean isConsole(CommandSource source) {
        return source instanceof ConsoleCommandSource;
    }

    /** Console, or a player whose rank is MODERATOR or higher. */
    static boolean isStaff(MeteusProxy plugin, CommandSource source) {
        if (isConsole(source)) return true;
        return source instanceof Player p && plugin.profiles().rank(p.getUniqueId()).isStaff();
    }

    static Rank rank(MeteusProxy plugin, CommandSource source) {
        if (isConsole(source)) return Rank.OWNER;
        return source instanceof Player p ? plugin.profiles().rank(p.getUniqueId()) : Rank.DEFAULT;
    }

    static List<String> onlineNames(ProxyServer proxy, String prefix) {
        String lower = prefix.toLowerCase(Locale.ROOT);
        return proxy.getAllPlayers().stream().map(Player::getUsername)
            .filter(n -> n.toLowerCase(Locale.ROOT).startsWith(lower)).sorted().limit(50).toList();
    }

    static String join(String[] args, int from) {
        return String.join(" ", java.util.Arrays.copyOfRange(args, from, args.length)).strip();
    }
}
