package kr.meteus.common;

import java.util.Set;

/**
 * Commands the proxy owns (one command, one owner). Servers remove their own commands with these
 * names (vanilla tell, kick, ban, ...) so nothing is shadowed or completed twice; the check in
 * tests/check_commands.py compares this list with the running proxy and servers.
 */
public final class ProxyCommands {
    public static final Set<String> NAMES = Set.of(
        // MeteusProxy
        "lobby", "hub", "l", "로비",
        "msg", "w", "tell", "whisper", "m", "귓", "r", "reply", "답장",
        "friend", "f", "친구", "block", "차단", "unblock", "차단해제",
        "ban", "unban", "pardon", "mute", "unmute", "kick", "rank", "meteus",
        "party", "p", "파티", "pc", "파티채팅", "rejoin", "리조인", "report", "신고", "reports",
        // Velocity built-ins for players (shutdown/end/stop are console-only and never shadow anything)
        "server", "glist", "send", "velocity", "callback");

    private ProxyCommands() {
    }
}
