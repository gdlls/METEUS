package org.qoneq.minestom;

import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.NamedTextColor;
import net.minestom.server.MinecraftServer;
import net.minestom.server.Auth;
import net.minestom.server.coordinate.Pos;
import net.minestom.server.entity.Player;
import net.minestom.server.event.GlobalEventHandler;
import net.minestom.server.event.player.AsyncPlayerConfigurationEvent;
import net.minestom.server.event.player.PlayerSpawnEvent;
import net.minestom.server.event.player.PlayerChatEvent;
import net.minestom.server.event.player.PlayerMoveEvent;
import net.minestom.server.event.player.PlayerDeathEvent;
import net.minestom.server.event.player.AsyncPlayerPreLoginEvent;
import java.util.concurrent.TimeUnit;
import net.minestom.server.event.server.ServerListPingEvent;
import net.minestom.server.instance.InstanceContainer;
import net.minestom.server.instance.InstanceManager;
import net.minestom.server.instance.block.Block;
import net.minestom.server.timer.TaskSchedule;
import net.minestom.server.command.builder.Command;
import io.github.togar2.pvp.MinestomPvP;
import io.github.togar2.pvp.feature.CombatFeatures;
import java.util.UUID;
import java.util.concurrent.atomic.AtomicInteger;
import org.qoneq.minestom.database.DatabaseManager;
import org.qoneq.minestom.listener.CombatListener;
import org.qoneq.minestom.manager.DuelManager;
import org.qoneq.minestom.manager.EconomyManager;
import org.qoneq.minestom.manager.PlayerDataManager;
import org.qoneq.minestom.gui.RankShopGUI;
import org.qoneq.minestom.command.*;
import org.qoneq.minestom.gui.KitSelectorGUI;
import org.qoneq.minestom.manager.*;
import org.qoneq.minestom.guild.GuildManager;
import org.qoneq.minestom.game.GameManager;
import org.qoneq.minestom.listener.*;
import org.qoneq.minestom.party.PartyManager;
import org.qoneq.minestom.manager.PartyBattleManager;
import org.qoneq.minestom.manager.RankingManager;
import org.qoneq.minestom.manager.ScoreboardManager;
import org.qoneq.minestom.manager.NameTagManager;
import org.qoneq.minestom.model.PlayerStats;
import org.qoneq.minestom.proxy.ProxyAuthFactory;
import org.qoneq.minestom.proxy.ProxySettings;

import org.qoneq.minestom.gui.*;

/** GUI singletons that commands open. */
public record ServerGuis(
        RankShopGUI rankShopGUI,
        QuestGUI questGUI,
        RankingGUI rankingGUI,
        GuildGUI guildGUI,
        FriendGUI friendGUI,
        KillMessageGUI killMessageGUI,
        PartyGUI partyGUI,
        KitSelectorGUI kitSelectorGUI,
        ShopGUI shopGUI,
        MainMenuGUI mainMenuGUI,
        StatsGUI statsGUI,
        MatchResultGUI matchResultGUI,
        ReportsGUI reportsGUI,
        CosmeticMenuGUI cosmeticMenuGUI
) {
}
