package org.qoneq.minestom.listener;

import net.minestom.server.event.Event;
import net.minestom.server.event.EventNode;
import net.minestom.server.instance.Instance;
import io.github.togar2.pvp.events.ExplosionEvent;

public class ExplosionProtectionListener {
    public static void register(EventNode<Event> node) {
        node.addListener(ExplosionEvent.class, event -> {
            Instance instance = event.getInstance();
            if (instance == null) return;

            // Check if this instance allows building (map damaging kits like UHC/Crystal/MACE)
            Boolean canBuild = instance.getTag(net.minestom.server.tag.Tag.Boolean("can_build"));

            // If can_build is null or false, this is a protected FFA map - cancel explosion block damage
            if (canBuild == null || !canBuild) {
                event.getAffectedBlocks().clear();
            }
            // If can_build is true (UHC/Crystal kit instances), allow explosions to break blocks
        });
    }
}
