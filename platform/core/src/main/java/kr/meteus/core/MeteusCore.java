package kr.meteus.core;

import kr.meteus.common.Meteus;
import org.bukkit.plugin.java.JavaPlugin;

/** Entry point of the shared systems every Meteus server runs. */
public final class MeteusCore extends JavaPlugin {
    @Override
    public void onEnable() {
        this.getLogger().info("MeteusCore enabled for role " + Meteus.role() + " (" + Meteus.instance() + ")");
    }
}
