package com.andrei1058.bedwars.support.version.CraftServer.despawnable;

import com.andrei1058.bedwars.api.arena.team.ITeam;
import com.andrei1058.bedwars.api.entity.Despawnable;
import com.andrei1058.bedwars.api.server.VersionSupport;
import java.util.Objects;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.LivingEntity;
import net.minecraft.world.entity.Mob;
import net.minecraft.world.entity.PathfinderMob;
import net.minecraft.world.entity.ai.attributes.Attributes;
import net.minecraft.world.entity.ai.goal.Goal;
import net.minecraft.world.entity.ai.goal.GoalSelector;
import net.minecraft.world.entity.ai.goal.target.NearestAttackableTargetGoal;
import net.minecraft.world.entity.player.Player;
import org.bukkit.Location;
import org.bukkit.craftbukkit.entity.CraftEntity;
import org.jetbrains.annotations.NotNull;

public abstract class DespawnableProvider<T> {
   abstract DespawnableType getType();

   abstract String getDisplayName(DespawnableAttributes var1, ITeam var2);

   abstract T spawn(@NotNull DespawnableAttributes var1, @NotNull Location var2, @NotNull ITeam var3, VersionSupport var4);

   protected boolean notSameTeam(@NotNull Entity entity, ITeam team, @NotNull VersionSupport api) {
      Despawnable despawnable = (Despawnable)api.getDespawnablesList().getOrDefault(entity.getBukkitEntity().getUniqueId(), null);
      return null == despawnable || despawnable.getTeam() != team;
   }

   protected GoalSelector getTargetSelector(@NotNull PathfinderMob entityLiving) {
      return entityLiving.targetSelector;
   }

   protected GoalSelector getGoalSelector(@NotNull PathfinderMob entityLiving) {
      return entityLiving.goalSelector;
   }

   protected void clearSelectors(@NotNull PathfinderMob entityLiving) {
      entityLiving.goalSelector.removeAllGoals(goal -> true);
      entityLiving.targetSelector.removeAllGoals(goal -> true);
   }

   protected Goal getTargetGoal(Mob entity, ITeam team, VersionSupport api) {
      return new NearestAttackableTargetGoal(
         entity,
         LivingEntity.class,
         20,
         true,
         false,
         (entityLiving, serverLevel) -> !(entityLiving instanceof Player)
            ? this.notSameTeam(entityLiving, team, api)
            : !((Player)entityLiving).getBukkitEntity().isDead()
               && !team.wasMember(((Player)entityLiving).getBukkitEntity().getUniqueId())
               && !team.getArena().isReSpawning(((Player)entityLiving).getBukkitEntity().getUniqueId())
               && !team.getArena().isSpectator(((Player)entityLiving).getBukkitEntity().getUniqueId())
      );
   }

   protected void applyDefaultSettings(@NotNull org.bukkit.entity.LivingEntity bukkitEntity, DespawnableAttributes attr, ITeam team) {
      bukkitEntity.setRemoveWhenFarAway(false);
      bukkitEntity.setPersistent(true);
      bukkitEntity.setCustomNameVisible(true);
      bukkitEntity.setCustomName(this.getDisplayName(attr, team));
      Mob entity = (Mob)((CraftEntity)bukkitEntity).getHandle();
      Objects.requireNonNull(entity.getAttribute(Attributes.MAX_HEALTH)).setBaseValue(attr.health());
      Objects.requireNonNull(entity.getAttribute(Attributes.MOVEMENT_SPEED)).setBaseValue(attr.speed());
      Objects.requireNonNull(entity.getAttribute(Attributes.ATTACK_DAMAGE)).setBaseValue(attr.damage());
   }
}
