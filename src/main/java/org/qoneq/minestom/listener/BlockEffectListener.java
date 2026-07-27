package org.qoneq.minestom.listener;

import net.minestom.server.coordinate.Point;
import net.minestom.server.coordinate.Vec;
import net.minestom.server.entity.Player;
import net.minestom.server.event.Event;
import net.minestom.server.event.EventNode;
import net.minestom.server.event.player.PlayerBlockBreakEvent;
import net.minestom.server.event.player.PlayerBlockPlaceEvent;
import net.minestom.server.instance.block.Block;
import net.minestom.server.instance.block.BlockSoundType;
import net.minestom.server.network.packet.server.play.SoundEffectPacket;
import net.minestom.server.network.packet.server.play.WorldEventPacket;
import net.minestom.server.sound.SoundEvent;
import net.minestom.server.worldevent.WorldEvent;
import net.kyori.adventure.sound.Sound;

import java.util.concurrent.ThreadLocalRandom;

/**
 * Third-person block effects that vanilla broadcasts but Minestom does not:
 * <ul>
 *   <li>break: {@code ServerLevel.levelEvent(2001)} — block particles + break sound for every
 *       player EXCEPT the breaker (their client already predicted it locally)</li>
 *   <li>place: {@code BlockItem.place()} — the block's place sound at {@code (volume+1)/2},
 *       {@code pitch*0.8} for everyone except the placer</li>
 * </ul>
 * Without these, other players see opponents' towers/tunnels appear and vanish silently.
 */
public final class BlockEffectListener {

    private BlockEffectListener() {
    }

    public static void register(EventNode<Event> node) {
        node.addListener(PlayerBlockBreakEvent.class, event -> {
            if (event.isCancelled()) return;
            // vanilla levelEvent(2001, pos, stateId): destroy particles + break sound, breaker excluded
            Player breaker = event.getPlayer();
            Point pos = event.getBlockPosition();
            breaker.sendPacketToViewers(new WorldEventPacket(
                    WorldEvent.PARTICLES_DESTROY_BLOCK.id(),
                    new Vec(pos.blockX(), pos.blockY(), pos.blockZ()),
                    event.getBlock().stateId(),
                    false
            ));
        });

        node.addListener(PlayerBlockPlaceEvent.class, event -> {
            if (event.isCancelled()) return;
            Player placer = event.getPlayer();
            Point pos = event.getBlockPosition();
            SoundEffectPacket packet = createPlaceSoundPacket(event.getBlock(), pos);
            if (packet != null) placer.sendPacketToViewers(packet);
        });
    }

    /** vanilla BlockItem.place(): sound type's place sound, volume (v+1)/2, pitch p*0.8. */
    static SoundEffectPacket createPlaceSoundPacket(Block block, Point pos) {
        BlockSoundType soundType = block.registry().getBlockSoundType();
        if (soundType == null) return null;
        SoundEvent placeSound = soundType.placeSound();
        if (placeSound == null) return null;
        return new SoundEffectPacket(
                placeSound, Sound.Source.BLOCK,
                new Vec(pos.blockX() + 0.5, pos.blockY() + 0.5, pos.blockZ() + 0.5),
                placeVolume(soundType.volume()), placePitch(soundType.pitch()),
                ThreadLocalRandom.current().nextLong()
        );
    }

    static float placeVolume(float typeVolume) {
        return (typeVolume + 1.0F) / 2.0F;
    }

    static float placePitch(float typePitch) {
        return typePitch * 0.8F;
    }
}
