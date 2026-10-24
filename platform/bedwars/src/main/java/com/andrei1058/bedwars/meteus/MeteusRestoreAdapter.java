package com.andrei1058.bedwars.meteus;

import com.andrei1058.bedwars.api.arena.IArena;
import com.andrei1058.bedwars.api.server.ISetupSession;
import com.andrei1058.bedwars.api.server.RestoreAdapter;
import java.io.File;
import java.util.ArrayList;
import java.util.List;
import kr.meteus.core.MeteusCore;
import org.bukkit.Bukkit;
import org.bukkit.Location;
import org.bukkit.World;
import org.bukkit.plugin.Plugin;

/**
 * METEUS: arenas are fresh copies of the map templates in content/maps (core worlds). A match plays in
 * its own clone; at restart the clone is unloaded without saving and a new one is leased, so nothing a
 * match changed survives and no block is ever rolled back by hand. The clone carries the arena's
 * world name, which is what BedWars looks worlds up by. Arenas are set up on the build server, not
 * here, so setup sessions are refused.
 */
public final class MeteusRestoreAdapter extends RestoreAdapter {
    /** The team selector whose assigner every arena uses (set by BedWars on enable). */
    public static MeteusTeamSelector TEAMS;

    public MeteusRestoreAdapter(Plugin owner) {
        super(owner);
    }

    @Override
    public void onEnable(IArena a) {
        Bukkit.getScheduler().runTask(getOwner(), () -> {
            World existing = Bukkit.getWorld(a.getWorldName());
            if (existing != null) {
                a.init(existing);
                if (TEAMS != null) a.setTeamAssigner(TEAMS.assigner());
                return;
            }
            String map = MeteusCore.get().worlds().findMap(a.getArenaName());
            if (map == null) {
                getOwner().getLogger().severe("No map in content/maps for arena " + a.getArenaName() + "; arena not enabled.");
                com.andrei1058.bedwars.BedWars.getAPI().getArenaUtil().removeFromEnableQueue(a);
                return;
            }
            // ASP does not fire WorldLoadEvent for slime worlds: start the arena here.
            World world = MeteusCore.get().worlds().lease(map, a.getWorldName());
            a.init(world);
            if (TEAMS != null) a.setTeamAssigner(TEAMS.assigner());
        });
    }

    @Override
    public void onRestart(IArena a) {
        Bukkit.getScheduler().runTask(getOwner(), () -> {
            release(a.getWorldName());
            Bukkit.getScheduler().runTaskLater(getOwner(),
                () -> com.andrei1058.bedwars.BedWars.getAPI().getArenaUtil().loadArena(a.getArenaName(), null), 40L);
        });
    }

    @Override
    public void onDisable(IArena a) {
        if (com.andrei1058.bedwars.BedWars.getAPI().isShuttingDown()) {
            Bukkit.unloadWorld(a.getWorldName(), false);
            return;
        }
        Bukkit.getScheduler().runTask(getOwner(), () -> release(a.getWorldName()));
    }

    private void release(String name) {
        World world = Bukkit.getWorld(name);
        if (world == null) return;
        // Anyone left behind (spectators, late respawns) goes to the BedWars lobby first.
        World lobby = Bukkit.getWorld(com.andrei1058.bedwars.BedWars.getLobbyWorld());
        Location spawn = lobby != null ? lobby.getSpawnLocation() : Bukkit.getWorlds().getFirst().getSpawnLocation();
        world.getPlayers().forEach(p -> {
            if (p.isDead()) p.spigot().respawn();
            p.teleport(spawn);
        });
        MeteusCore.get().worlds().releaseQuietly(world);
    }

    @Override
    public void onSetupSessionStart(ISetupSession s) {
        s.getPlayer().sendMessage("§c아레나 설정은 build 서버에서 합니다.");
        s.close();
    }

    @Override
    public void onSetupSessionClose(ISetupSession s) {
    }

    @Override
    public boolean isWorld(String name) {
        return MeteusCore.get().worlds().findMap(name) != null;
    }

    @Override
    public void deleteWorld(String name) {
        getOwner().getLogger().warning("Maps are content (content/maps); not deleting " + name + " from a game server.");
    }

    @Override
    public void cloneArena(String name1, String name2) {
        getOwner().getLogger().warning("Maps are content (content/maps); cloning " + name1 + " is done offline.");
    }

    @Override
    public List<String> getWorldsList() {
        List<String> list = new ArrayList<>();
        String[] files = new File(System.getProperty("meteus.content", "content"), "maps").list((dir, f) -> f.endsWith(".slime"));
        if (files != null) for (String f : files) list.add(f.substring(0, f.length() - ".slime".length()));
        return list;
    }

    @Override
    public void convertWorlds() {
    }

    @Override
    public String getDisplayName() {
        return "METEUS map templates (slime clones)";
    }
}
