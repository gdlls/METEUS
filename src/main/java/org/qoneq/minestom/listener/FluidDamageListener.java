package org.qoneq.minestom.listener;

import net.minestom.server.entity.Player;
import net.minestom.server.entity.damage.Damage;
import net.minestom.server.entity.damage.DamageType;
import net.minestom.server.event.Event;
import net.minestom.server.event.EventNode;
import net.minestom.server.event.player.PlayerTickEvent;
import net.minestom.server.instance.Instance;
import net.minestom.server.instance.block.Block;
import net.minestom.server.tag.Tag;
import net.minestom.server.coordinate.Point;

/**
 * Handles vanilla lava and fire damage mechanics.
 * 
 * Vanilla behavior:
 * - Lava: 4 damage on initial contact, then 2 damage every 10 ticks while in lava
 * - Fire: 1 damage every 20 ticks (1 second) while on fire
 */
public class FluidDamageListener {
    
    // Tags to track damage timers
    private static final Tag<Integer> LAVA_DAMAGE_TICKS = Tag.Integer("lava_damage_ticks");
    private static final Tag<Integer> FIRE_DAMAGE_TICKS = Tag.Integer("fire_damage_ticks");
    private static final Tag<Boolean> LAVA_CONTACT = Tag.Boolean("lava_contact");
    
    public static void register(EventNode<Event> node) {
        node.addListener(PlayerTickEvent.class, event -> {
            Player player = event.getPlayer();
            Instance instance = player.getInstance();
            if (instance == null) return;
            
            Point feetPos = player.getPosition().add(0, 0, 0);
            Point headPos = player.getPosition().add(0, player.getEyeHeight() - 0.1, 0);
            Block feetBlock = instance.getBlock(feetPos);
            Block headBlock = instance.getBlock(headPos);
            
            boolean inLava = feetBlock.compare(Block.LAVA) || headBlock.compare(Block.LAVA);
            boolean inFire = feetBlock.compare(Block.FIRE) || headBlock.compare(Block.FIRE);
            boolean inMagma = feetBlock.compare(Block.MAGMA_BLOCK) || headBlock.compare(Block.MAGMA_BLOCK);
            
            // Handle lava damage
            handleLavaDamage(player, inLava || inMagma);
            
            // Handle fire ticks (get fire ticks when in fire/lava)
            handleFireTicks(player, inFire || inLava || inMagma);
            
            // Handle fire damage
            handleFireDamage(player);
        });
    }
    
    private static void handleLavaDamage(Player player, boolean inLava) {
        boolean wasInLava = player.getTag(LAVA_CONTACT) != null && player.getTag(LAVA_CONTACT);
        player.setTag(LAVA_CONTACT, inLava);
        
        if (!inLava) {
            player.setTag(LAVA_DAMAGE_TICKS, 0);
            return;
        }
        
        int lavaTicks = player.getTag(LAVA_DAMAGE_TICKS) != null ? player.getTag(LAVA_DAMAGE_TICKS) : 0;
        
        if (!wasInLava) {
            // Initial contact damage - 4 damage
            player.damage(new Damage(DamageType.LAVA, null, null, null, 4.0f));
            player.setTag(LAVA_DAMAGE_TICKS, 1);
        } else {
            // Ongoing damage - 2 damage every 10 ticks
            lavaTicks++;
            if (lavaTicks >= 10) {
                player.damage(new Damage(DamageType.LAVA, null, null, null, 2.0f));
                player.setTag(LAVA_DAMAGE_TICKS, 0);
            } else {
                player.setTag(LAVA_DAMAGE_TICKS, lavaTicks);
            }
        }
    }
    
    private static void handleFireTicks(Player player, boolean inFireSource) {
        if (inFireSource && player.getFireTicks() < 160) {
            // Set fire ticks when in fire/lava (vanilla: ~8 seconds = 160 ticks)
            player.setFireTicks(160);
        }
    }
    
    private static void handleFireDamage(Player player) {
        if (player.getFireTicks() > 0) {
            int fireTicks = player.getTag(FIRE_DAMAGE_TICKS) != null ? player.getTag(FIRE_DAMAGE_TICKS) : 0;
            fireTicks++;
            
            // Fire damage: 1 damage every 20 ticks (1 second)
            if (fireTicks >= 20) {
                player.damage(new Damage(DamageType.ON_FIRE, null, null, null, 1.0f));
                player.setTag(FIRE_DAMAGE_TICKS, 0);
            } else {
                player.setTag(FIRE_DAMAGE_TICKS, fireTicks);
            }
        } else {
            player.setTag(FIRE_DAMAGE_TICKS, 0);
        }
    }
}
