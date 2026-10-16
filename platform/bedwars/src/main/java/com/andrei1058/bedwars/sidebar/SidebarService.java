package com.andrei1058.bedwars.sidebar;

import com.andrei1058.bedwars.api.arena.IArena;
import com.andrei1058.bedwars.api.arena.team.ITeam;
import com.andrei1058.bedwars.api.sidebar.ISidebar;
import com.andrei1058.bedwars.api.sidebar.ISidebarService;
import com.andrei1058.bedwars.arena.Arena;
import kr.meteus.core.MeteusCore;
import kr.meteus.core.display.NameTags;
import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.NamedTextColor;
import org.bukkit.entity.Player;
import org.bukkit.plugin.Plugin;
import org.jetbrains.annotations.NotNull;
import org.jetbrains.annotations.Nullable;

/**
 * METEUS: BedWars' sidebar service on the network's shared displays. The sidebar itself is drawn by
 * core from {@link BedWarsBoard} (PvP style, refreshed four times a second), so this only keeps the
 * name tags in team colours while a player is in a match. Same entry points as the original service.
 */
public final class SidebarService implements ISidebarService {
    private static SidebarService instance;

    private final MeteusCore core;

    private SidebarService(MeteusCore core) {
        this.core = core;
    }

    public static boolean init(Plugin plugin) {
        instance = new SidebarService(MeteusCore.get());
        MeteusCore.get().sidebars().provider(new BedWarsBoard());
        return true;
    }

    public static SidebarService getInstance() {
        return instance;
    }

    @Override
    public void giveSidebar(@NotNull Player player, @Nullable IArena arena, boolean delay) {
        if (arena == null) {
            core.nameTags().clearGameTag(player);
            return;
        }
        ITeam team = arena.getTeam(player);
        if (team == null) {
            core.nameTags().clearGameTag(player);
            return;
        }
        NamedTextColor color = NamedTextColor.NAMES.valueOr(team.getColor().chat().name().toLowerCase(java.util.Locale.ROOT), NamedTextColor.WHITE);
        String initial = team.getName().isEmpty() ? "" : team.getName().substring(0, 1).toUpperCase(java.util.Locale.ROOT);
        core.nameTags().gameTag(player, new NameTags.Tag(Component.text(initial + " ", color), color, Component.empty()));
    }

    @Override
    public void remove(@NotNull Player player) {
        core.nameTags().clearGameTag(player);
    }

    /** Vanilla already hides an invisible player's name tag from other teams. */
    public void handleInvisibility(ITeam team, Player player, boolean invisible) {
    }

    @Override
    public void refreshTitles() {
    }

    @Override
    public void refreshPlaceholders() {
    }

    @Override
    public void refreshPlaceholders(IArena arena) {
    }

    @Override
    public void refreshTabList() {
    }

    @Override
    public void refreshHealth() {
    }

    @Override
    public @Nullable ISidebar getSidebar(@NotNull Player player) {
        IArena arena = Arena.getArenaByPlayer(player);
        return new ISidebar() {
            @Override
            public Player getPlayer() {
                return player;
            }

            @Override
            public @Nullable IArena getArena() {
                return arena;
            }
        };
    }
}
