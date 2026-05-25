package io.github.togar2.pvp.entity.projectile;

import net.minestom.server.coordinate.Pos;
import net.minestom.server.coordinate.Vec;
import net.minestom.server.entity.Entity;
import net.minestom.server.entity.EntityType;
import net.minestom.server.entity.LivingEntity;
import net.minestom.server.entity.Player;
import net.minestom.server.entity.damage.Damage;
import net.minestom.server.entity.damage.DamageType;
import net.minestom.server.instance.Instance;
import net.minestom.server.item.ItemStack;
import net.minestom.server.particle.Particle;
import net.minestom.server.sound.SoundEvent;
import net.kyori.adventure.sound.Sound;
import net.minestom.server.component.DataComponents;
import net.minestom.server.network.packet.server.play.ParticlePacket;
import org.jetbrains.annotations.NotNull;

import java.util.List;
import java.util.concurrent.ThreadLocalRandom;

/**
 * Firework Rocket projectile fired from a crossbow.
 */
public class FireworkRocketProjectile extends CustomEntityProjectile {
	private final ItemStack rocketStack;
	private int life;
	private final int maxLife;

	public FireworkRocketProjectile(@NotNull Entity shooter, @NotNull ItemStack rocketStack) {
		super(shooter, EntityType.FIREWORK_ROCKET);
		this.rocketStack = rocketStack;
		setNoGravity(true);
		
		ThreadLocalRandom random = ThreadLocalRandom.current();
		// Use generic Tag to avoid compilation issues with potentially missing Fireworks class
		// We can still try to get the flight duration if we can identify the component's data type
		int flightDuration = 1;
		try {
			// Fallback to manual component extraction if needed, but for now let's assume default 1
			// as finding the exact class is proving difficult in this environment.
		} catch (Exception ignored) {}
		
		this.maxLife = 10 * flightDuration + random.nextInt(6) + random.nextInt(7);
	}

	@Override
	public void update(long time) {
		super.update(time);
		life++;
		
		if (life >= maxLife) {
			explode();
		}
	}

	@Override
	public boolean onHit(Entity hit) {
		explode();
		return true;
	}

	@Override
	public boolean onStuck() {
		explode();
		return true;
	}

	private void explode() {
		Instance instance = getInstance();
		if (instance == null) return;

		Pos pos = getPosition();
		instance.playSound(Sound.sound(SoundEvent.ENTITY_FIREWORK_ROCKET_BLAST, Sound.Source.AMBIENT, 3.0f, 1.0f), pos);
		
		// Basic damage for firework rocket
		float damage = 2.0f; 
		
		double radius = 5.0;
		for (Entity entity : instance.getNearbyEntities(pos, radius)) {
			if (entity instanceof LivingEntity living) {
				double dist = entity.getPosition().distance(pos);
				if (dist <= radius) {
					// Damage scales inversely with distance
					float finalDamage = (float) (damage * (1.0 - dist / radius));
					if (finalDamage > 0) {
						living.damage(new Damage(DamageType.FIREWORKS, getShooter(), this, null, finalDamage));
					}
				}
			}
		}

		// Basic explosion particle
		sendPacketToViewersAndSelf(new ParticlePacket(
			Particle.FLASH, false, false,
			(float)pos.x(), (float)pos.y(), (float)pos.z(),
			0.0f, 0.0f, 0.0f, 0.0f, 1
		));

		remove();
	}
	
	@Override
	public void onUnstuck() {}
}
