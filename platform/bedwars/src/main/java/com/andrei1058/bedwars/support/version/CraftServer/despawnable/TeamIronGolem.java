package com.andrei1058.bedwars.support.version.CraftServer.despawnable;

import com.andrei1058.bedwars.api.arena.team.ITeam;
import com.andrei1058.bedwars.api.language.Language;
import com.andrei1058.bedwars.api.language.Messages;
import com.andrei1058.bedwars.api.server.VersionSupport;
import java.util.Objects;
import net.minecraft.world.entity.ai.goal.FloatGoal;
import net.minecraft.world.entity.ai.goal.GoalSelector;
import net.minecraft.world.entity.ai.goal.MeleeAttackGoal;
import net.minecraft.world.entity.ai.goal.RandomLookAroundGoal;
import net.minecraft.world.entity.ai.goal.RandomStrollGoal;
import net.minecraft.world.entity.ai.goal.target.HurtByTargetGoal;
import org.bukkit.Location;
import org.bukkit.craftbukkit.entity.CraftEntity;
import org.bukkit.entity.EntityType;
import org.bukkit.entity.IronGolem;
import org.jetbrains.annotations.NotNull;

public class TeamIronGolem extends DespawnableProvider<IronGolem> {
   @Override
   public DespawnableType getType() {
      return DespawnableType.IRON_GOLEM;
   }

   @Override
   String getDisplayName(@NotNull DespawnableAttributes attr, @NotNull ITeam team) {
      Language lang = Language.getDefaultLanguage();
      String health = lang.m(Messages.FORMATTING_DESPAWNABLE_UTILITY_NPC_HEALTH) + " ";
      return lang.m(Messages.SHOP_UTILITY_NPC_IRON_GOLEM_NAME)
         .replace("{despawn}", String.valueOf(attr.despawnSeconds()))
         .replace("{health}", health.repeat(10))
         .replace("{TeamColor}", team.getColor().chat().toString());
   }

   @NotNull
   public IronGolem spawn(@NotNull DespawnableAttributes attr, @NotNull Location location, @NotNull ITeam team, VersionSupport api) {
      IronGolem bukkitEntity = (IronGolem)Objects.requireNonNull(location.getWorld()).spawnEntity(location, EntityType.IRON_GOLEM);
      this.applyDefaultSettings(bukkitEntity, attr, team);
      net.minecraft.world.entity.animal.golem.IronGolem entity = (net.minecraft.world.entity.animal.golem.IronGolem)((CraftEntity)bukkitEntity).getHandle();
      this.clearSelectors(entity);
      GoalSelector goalSelector = this.getGoalSelector(entity);
      GoalSelector targetSelector = this.getTargetSelector(entity);
      goalSelector.addGoal(1, new FloatGoal(entity));
      goalSelector.addGoal(2, new MeleeAttackGoal(entity, 1.5, false));
      goalSelector.addGoal(3, new RandomStrollGoal(entity, 1.0));
      goalSelector.addGoal(4, new RandomLookAroundGoal(entity));
      targetSelector.addGoal(1, new HurtByTargetGoal(entity, new Class[0]));
      targetSelector.addGoal(2, this.getTargetGoal(entity, team, api));
      return bukkitEntity;
   }
}
