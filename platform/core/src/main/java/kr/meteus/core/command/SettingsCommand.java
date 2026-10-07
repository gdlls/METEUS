package kr.meteus.core.command;

import com.mojang.brigadier.Command;
import io.papermc.paper.command.brigadier.CommandSourceStack;
import io.papermc.paper.command.brigadier.Commands;
import io.papermc.paper.dialog.DialogResponseView;
import io.papermc.paper.registry.data.dialog.input.DialogInput;
import io.papermc.paper.registry.data.dialog.input.SingleOptionDialogInput;
import java.util.List;
import java.util.Locale;
import kr.meteus.common.data.PlayerSettings;
import kr.meteus.common.data.PlayerSettings.Audience;
import kr.meteus.common.data.PlayerSettings.Key;
import kr.meteus.core.MeteusCore;
import kr.meteus.core.profile.Profile;
import org.bukkit.entity.Player;

/** /settings (/설정): the settings Dialog (privacy, chat, name tag, gameplay), saved to the network. */
public final class SettingsCommand {
    private static final List<Key> AUDIENCES = List.of(Key.PRIVATE_MESSAGES, Key.FRIEND_REQUESTS, Key.PARTY_INVITES, Key.DUEL_REQUESTS);
    private static final List<Key> FLAGS = List.of(Key.FRIEND_JOIN_NOTICE, Key.MENTION_SOUND, Key.CHAT_SOUND, Key.SHOW_TIER,
        Key.SHOW_GUILD, Key.SOUND_EFFECTS, Key.BOW_HIT_SOUND, Key.PARTICLES, Key.SCOREBOARD, Key.HIDE_PLAYERS, Key.LOBBY_FLY,
        Key.ONLY_SAME_KIT);

    private final MeteusCore core;

    public SettingsCommand(MeteusCore core) {
        this.core = core;
    }

    public void register(Commands commands) {
        commands.register(Commands.literal("settings")
            .requires(source -> source.getExecutor() instanceof Player)
            .executes(ctx -> {
                open((Player) ctx.getSource().getExecutor());
                return Command.SINGLE_SUCCESS;
            }).build(), "설정 메뉴", List.of("설정", "options"));
        commands.register(Commands.literal("cosmetics")
            .requires(source -> source.getExecutor() instanceof Player)
            .executes(ctx -> {
                core.cosmetics().open((Player) ctx.getSource().getExecutor());
                return Command.SINGLE_SUCCESS;
            }).build(), "치장품 메뉴", List.of("치장", "cosmetic"));
        commands.register(Commands.literal("ranking")
            .requires(source -> source.getExecutor() instanceof Player)
            .executes(ctx -> {
                core.leaderboards().open((Player) ctx.getSource().getExecutor(), core.leaderboards().ordered(), 0, null);
                return Command.SINGLE_SUCCESS;
            }).build(), "랭킹 (리더보드)", List.of("랭킹", "leaderboard", "순위"));
    }

    public void open(Player player) {
        Profile profile = core.profiles().get(player);
        PlayerSettings settings = profile.settings();
        var text = core.text();
        var dialog = core.menus().dialog(text.get("settings.title")).text(text.get("settings.body")).columns(2);
        for (Key key : AUDIENCES) {
            Audience current = settings.audience(key);
            List<SingleOptionDialogInput.OptionEntry> options = (key == Key.FRIEND_REQUESTS
                ? List.of(Audience.ALL, Audience.NONE) : List.of(Audience.values())).stream()
                .map(a -> SingleOptionDialogInput.OptionEntry.create(a.name().toLowerCase(Locale.ROOT),
                    text.get("settings.audience." + a.name().toLowerCase(Locale.ROOT)), a == current))
                .toList();
            dialog.input(DialogInput.singleOption(key.json(), text.get("settings." + key.json()), options).width(300).build());
        }
        for (Key key : FLAGS) {
            dialog.input(DialogInput.bool(key.json(), text.get("settings." + key.json()), settings.flag(key), "true", "false"));
        }
        dialog.button(text.get("settings.save"), null, 150, (p, response) -> save(p, response))
            .exit(text.get("settings.cancel"))
            .open(player);
    }

    private void save(Player player, DialogResponseView response) {
        Profile profile = core.profiles().find(player.getUniqueId()).orElse(null);
        if (profile == null) return;
        PlayerSettings settings = profile.settings();
        for (Key key : AUDIENCES) {
            String value = response.getText(key.json());
            if (value != null) settings = settings.with(key, Audience.valueOf(value.toUpperCase(Locale.ROOT)));
        }
        for (Key key : FLAGS) {
            Boolean value = response.getBoolean(key.json());
            if (value != null) settings = settings.with(key, value);
        }
        PlayerSettings saved = settings;
        profile.settings(saved); // this server reacts at once; the rest learn through the proxy
        core.players().saveSettings(player.getUniqueId(), saved).thenRun(() -> {
            core.link().invalidate("settings", player.getUniqueId());
            player.sendMessage(core.text().get("settings.saved"));
        }).exceptionally(error -> {
            core.getLogger().warning("settings save failed for " + player.getName() + ": " + error);
            player.sendMessage(core.text().get("common.storage-unavailable"));
            return null;
        });
    }
}
