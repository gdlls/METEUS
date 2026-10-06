package kr.meteus.proxy.net;

import com.velocitypowered.api.permission.Tristate;
import com.velocitypowered.api.proxy.ConsoleCommandSource;
import java.util.List;
import java.util.concurrent.CopyOnWriteArrayList;
import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.serializer.plain.PlainTextComponentSerializer;

/**
 * The console, as seen by a command run through {@code tools/run.py cmd proxy "..."}: it has every
 * permission (an operator with the forwarding secret is the console) and collects what it is told.
 */
final class OperatorSource implements ConsoleCommandSource {
    private final List<String> lines = new CopyOnWriteArrayList<>();

    @Override
    public void sendMessage(Component message) {
        lines.add(PlainTextComponentSerializer.plainText().serialize(message));
    }

    @Override
    public Tristate getPermissionValue(String permission) {
        return Tristate.TRUE;
    }

    List<String> lines() {
        return List.copyOf(lines);
    }
}
