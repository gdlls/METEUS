package com.andrei1058.bedwars.support.version.CraftServer;

import com.andrei1058.bedwars.api.arena.IArena;
import com.andrei1058.bedwars.api.arena.shop.ShopHolo;
import com.andrei1058.bedwars.api.arena.team.ITeam;
import com.andrei1058.bedwars.api.arena.team.TeamColor;
import com.andrei1058.bedwars.api.entity.Despawnable;
import com.andrei1058.bedwars.api.events.player.PlayerKillEvent.PlayerKillCause;
import com.andrei1058.bedwars.api.language.Language;
import com.andrei1058.bedwars.api.language.Messages;
import com.andrei1058.bedwars.api.server.VersionSupport;
import com.andrei1058.bedwars.support.version.CraftServer.despawnable.DespawnableAttributes;
import com.andrei1058.bedwars.support.version.CraftServer.despawnable.DespawnableFactory;
import com.andrei1058.bedwars.support.version.CraftServer.despawnable.DespawnableType;
import com.andrei1058.bedwars.support.version.common.VersionCommon;
import com.mojang.datafixers.util.Pair;
import java.lang.reflect.Field;
import java.util.ArrayList;
import java.util.List;
import java.util.Locale;
import java.util.logging.Level;
import net.md_5.bungee.api.ChatMessageType;
import net.md_5.bungee.api.chat.TextComponent;
import net.minecraft.core.particles.DustParticleOptions;
import net.minecraft.network.protocol.Packet;
import net.minecraft.network.protocol.game.ClientboundLevelParticlesPacket;
import net.minecraft.network.protocol.game.ClientboundRemoveEntitiesPacket;
import net.minecraft.network.protocol.game.ClientboundSetEquipmentPacket;
import net.minecraft.server.MinecraftServer;
import net.minecraft.server.level.ServerPlayer;
import net.minecraft.server.network.ServerGamePacketListenerImpl;
import net.minecraft.world.entity.EntityReference;
import net.minecraft.world.entity.EquipmentSlot;
import net.minecraft.world.entity.item.PrimedTnt;
import net.minecraft.world.entity.projectile.hurtingprojectile.AbstractHurtingProjectile;
import net.minecraft.world.item.Item;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.item.ProjectileItem;
import net.minecraft.world.level.block.Block;
import net.minecraft.world.level.block.Blocks;
import net.minecraft.world.level.block.state.BlockBehaviour;
import net.minecraft.world.phys.Vec3;
import org.bukkit.ChatColor;
import org.bukkit.Color;
import org.bukkit.Location;
import org.bukkit.Material;
import org.bukkit.NamespacedKey;
import org.bukkit.Particle;
import org.bukkit.attribute.Attribute;
import org.bukkit.attribute.AttributeModifier;
import org.bukkit.attribute.AttributeModifier.Operation;
import org.bukkit.block.Bed;
import org.bukkit.block.BlockFace;
import org.bukkit.block.BlockState;
import org.bukkit.block.data.type.Ladder;
import org.bukkit.block.data.type.WallSign;
import org.bukkit.command.Command;
import org.bukkit.craftbukkit.entity.CraftFireball;
import org.bukkit.craftbukkit.entity.CraftLivingEntity;
import org.bukkit.craftbukkit.entity.CraftPlayer;
import org.bukkit.craftbukkit.entity.CraftTNTPrimed;
import org.bukkit.craftbukkit.inventory.CraftItemStack;
import org.bukkit.entity.ArmorStand;
import org.bukkit.entity.EnderDragon;
import org.bukkit.entity.Entity;
import org.bukkit.entity.EntityType;
import org.bukkit.entity.Fireball;
import org.bukkit.entity.LivingEntity;
import org.bukkit.entity.Player;
import org.bukkit.entity.TNTPrimed;
import org.bukkit.entity.Villager;
import org.bukkit.entity.EnderDragon.Phase;
import org.bukkit.event.inventory.InventoryEvent;
import org.bukkit.inventory.meta.ItemMeta;
import org.bukkit.inventory.meta.PotionMeta;
import org.bukkit.inventory.meta.SkullMeta;
import org.bukkit.persistence.PersistentDataType;
import org.bukkit.plugin.Plugin;
import org.bukkit.potion.PotionEffectType;
import org.bukkit.util.Vector;
import org.jetbrains.annotations.NotNull;
import org.jetbrains.annotations.Nullable;

public class CraftServer extends VersionSupport {
   private final DespawnableFactory despawnableFactory = new DespawnableFactory(this);

   public CraftServer(Plugin plugin, String versionName) {
      super(plugin, versionName);
   }

   public void registerCommand(String name, Command clasa) {
      ((org.bukkit.craftbukkit.CraftServer)this.getPlugin().getServer()).getCommandMap().register(name, clasa);
   }

   public void sendTitle(@NotNull Player p, String title, String subtitle, int fadeIn, int stay, int fadeOut) {
      p.sendTitle(title == null ? " " : title, subtitle == null ? " " : subtitle, fadeIn, stay, fadeOut);
   }

   public void spawnSilverfish(Location loc, ITeam bedWarsTeam, double speed, double health, int despawn, double damage) {
      DespawnableAttributes attr = new DespawnableAttributes(DespawnableType.SILVERFISH, speed, health, damage, despawn);
      LivingEntity entity = this.despawnableFactory.spawn(attr, loc, bedWarsTeam);
      new Despawnable(
         entity, bedWarsTeam, despawn, Messages.SHOP_UTILITY_NPC_SILVERFISH_NAME, PlayerKillCause.SILVERFISH_FINAL_KILL, PlayerKillCause.SILVERFISH
      );
   }

   public void spawnIronGolem(Location loc, ITeam bedWarsTeam, double speed, double health, int despawn) {
      DespawnableAttributes attr = new DespawnableAttributes(DespawnableType.IRON_GOLEM, speed, health, 4.0, despawn);
      LivingEntity entity = this.despawnableFactory.spawn(attr, loc, bedWarsTeam);
      new Despawnable(
         entity, bedWarsTeam, despawn, Messages.SHOP_UTILITY_NPC_IRON_GOLEM_NAME, PlayerKillCause.IRON_GOLEM_FINAL_KILL, PlayerKillCause.IRON_GOLEM
      );
   }

   public void playAction(@NotNull Player p, String text) {
      p.spigot().sendMessage(ChatMessageType.ACTION_BAR, new TextComponent(ChatColor.translateAlternateColorCodes('&', text)));
   }

   public boolean isBukkitCommandRegistered(String name) {
      return ((org.bukkit.craftbukkit.CraftServer)this.getPlugin().getServer()).getCommandMap().getCommand(name) != null;
   }

   public org.bukkit.inventory.ItemStack getItemInHand(@NotNull Player p) {
      return p.getInventory().getItemInMainHand();
   }

   public void hideEntity(@NotNull Entity e, Player p) {
      ClientboundRemoveEntitiesPacket packet = new ClientboundRemoveEntitiesPacket(new int[]{e.getEntityId()});
      this.sendPacket(p, packet);
   }

   public void minusAmount(Player p, @NotNull org.bukkit.inventory.ItemStack i, int amount) {
      if (i.getAmount() - amount <= 0) {
         if (p.getInventory().getItemInOffHand().equals(i)) {
            p.getInventory().setItemInOffHand(null);
         } else {
            p.getInventory().removeItem(new org.bukkit.inventory.ItemStack[]{i});
         }
      } else {
         i.setAmount(i.getAmount() - amount);
         p.updateInventory();
      }
   }

   public void setSource(TNTPrimed tnt, Player owner) {
      net.minecraft.world.entity.LivingEntity nmsEntityLiving = ((CraftLivingEntity)owner).getHandle();
      PrimedTnt nmsTNT = ((CraftTNTPrimed)tnt).getHandle();

      try {
         nmsTNT.owner = EntityReference.of(nmsEntityLiving);
      } catch (Exception ex) {
         ex.printStackTrace();
      }
   }

   public boolean isArmor(org.bukkit.inventory.ItemStack itemStack) {
      if (itemStack == null) {
         return false;
      }

      String type = itemStack.getType().name();
      return type.endsWith("_HELMET") || type.endsWith("_CHESTPLATE") || type.endsWith("_LEGGINGS") || type.endsWith("_BOOTS") || type.equals("ELYTRA");
   }

   public boolean isTool(org.bukkit.inventory.ItemStack itemStack) {
      if (itemStack == null) {
         return false;
      }

      String type = itemStack.getType().name();
      return type.endsWith("_PICKAXE") || type.endsWith("_SHOVEL") || type.endsWith("_AXE") || type.endsWith("_HOE");
   }

   public boolean isSword(org.bukkit.inventory.ItemStack itemStack) {
      if (itemStack == null) {
         return false;
      }

      String type = itemStack.getType().name();
      return type.endsWith("_SWORD") || type.endsWith("_SPEAR");
   }

   public boolean isAxe(org.bukkit.inventory.ItemStack itemStack) {
      return itemStack == null ? false : itemStack.getType().name().endsWith("_AXE");
   }

   public boolean isBow(org.bukkit.inventory.ItemStack itemStack) {
      if (itemStack == null) {
         return false;
      }

      String type = itemStack.getType().name();
      return type.equals("BOW") || type.equals("CROSSBOW");
   }

   public boolean isProjectile(org.bukkit.inventory.ItemStack itemStack) {
      Item item = this.getItem(itemStack);
      return null == item ? false : item instanceof ProjectileItem;
   }

   public boolean isInvisibilityPotion(@NotNull org.bukkit.inventory.ItemStack itemStack) {
      if (!itemStack.getType().equals(Material.POTION)) {
         return false;
      }

      PotionMeta pm = (PotionMeta)itemStack.getItemMeta();
      return pm != null && pm.hasCustomEffects() && pm.hasCustomEffect(PotionEffectType.INVISIBILITY);
   }

   public void registerEntities() {
   }

   public void spawnShop(@NotNull Location loc, String name1, List<Player> players, IArena arena) {
      Location l = loc.clone();
      if (l.getWorld() != null) {
         Villager vlg = (Villager)l.getWorld().spawnEntity(loc, EntityType.VILLAGER);
         vlg.setAI(false);
         vlg.setRemoveWhenFarAway(false);
         vlg.setCollidable(false);
         vlg.setInvulnerable(true);
         vlg.setSilent(true);

         for (Player p : players) {
            String[] name = Language.getMsg(p, name1).split(",");
            if (name.length == 1) {
               ArmorStand a = createArmorStand(name[0], l.clone().add(0.0, 1.85, 0.0));
               new ShopHolo(Language.getPlayerLanguage(p).getIso(), a, null, l, arena);
            } else {
               ArmorStand a = createArmorStand(name[0], l.clone().add(0.0, 2.1, 0.0));
               ArmorStand b = createArmorStand(name[1], l.clone().add(0.0, 1.85, 0.0));
               new ShopHolo(Language.getPlayerLanguage(p).getIso(), a, b, l, arena);
            }
         }

         for (ShopHolo sh : ShopHolo.getShopHolo()) {
            if (sh.getA() == arena) {
               sh.update();
            }
         }
      }
   }

   public double getDamage(org.bukkit.inventory.ItemStack i) {
      double damage = 1.0;
      if (i != null && i.getType() != Material.AIR) {
         for (AttributeModifier modifier : i.getType().getDefaultAttributeModifiers(org.bukkit.inventory.EquipmentSlot.HAND).get(Attribute.ATTACK_DAMAGE)) {
            if (modifier.getOperation() == Operation.ADD_NUMBER) {
               damage += modifier.getAmount();
            }
         }
      }

      return damage;
   }

   private static ArmorStand createArmorStand(String name, Location loc) {
      if (loc == null) {
         return null;
      }

      if (loc.getWorld() == null) {
         return null;
      }

      ArmorStand a = (ArmorStand)loc.getWorld().spawn(loc, ArmorStand.class);
      a.setGravity(false);
      a.setVisible(false);
      a.setCustomNameVisible(true);
      a.setCustomName(name);
      return a;
   }

   public void voidKill(Player p) {
      ServerPlayer player = this.getPlayer(p);
      player.hurtServer(player.level(), player.damageSources().genericKill(), 1000.0F);
   }

   public void hideArmor(@NotNull Player victim, Player receiver) {
      List<Pair<EquipmentSlot, ItemStack>> items = new ArrayList<>();
      items.add(new Pair(EquipmentSlot.HEAD, ItemStack.EMPTY));
      items.add(new Pair(EquipmentSlot.CHEST, ItemStack.EMPTY));
      items.add(new Pair(EquipmentSlot.LEGS, ItemStack.EMPTY));
      items.add(new Pair(EquipmentSlot.FEET, ItemStack.EMPTY));
      ClientboundSetEquipmentPacket packet1 = new ClientboundSetEquipmentPacket(victim.getEntityId(), items);
      this.sendPacket(receiver, packet1);
   }

   public void showArmor(@NotNull Player victim, Player receiver) {
      List<Pair<EquipmentSlot, ItemStack>> items = new ArrayList<>();
      items.add(new Pair(EquipmentSlot.HEAD, CraftItemStack.asNMSCopy(victim.getInventory().getHelmet())));
      items.add(new Pair(EquipmentSlot.CHEST, CraftItemStack.asNMSCopy(victim.getInventory().getChestplate())));
      items.add(new Pair(EquipmentSlot.LEGS, CraftItemStack.asNMSCopy(victim.getInventory().getLeggings())));
      items.add(new Pair(EquipmentSlot.FEET, CraftItemStack.asNMSCopy(victim.getInventory().getBoots())));
      ClientboundSetEquipmentPacket packet1 = new ClientboundSetEquipmentPacket(victim.getEntityId(), items);
      this.sendPacket(receiver, packet1);
   }

   public void spawnDragon(Location l, ITeam bwt) {
      if (l != null && l.getWorld() != null) {
         EnderDragon ed = (EnderDragon)l.getWorld().spawnEntity(l, EntityType.ENDER_DRAGON);
         ed.setPhase(Phase.CIRCLING);
      } else {
         this.getPlugin().getLogger().log(Level.WARNING, "Could not spawn Dragon. Location is null");
      }
   }

   public void colorBed(ITeam bwt) {
      for (int x = -1; x <= 1; x++) {
         for (int z = -1; z <= 1; z++) {
            BlockState bed = bwt.getBed().clone().add(x, 0.0, z).getBlock().getState();
            if (bed instanceof Bed) {
               bed.setType(bwt.getColor().bedMaterial());
               bed.update();
            }
         }
      }
   }

   public void registerTntWhitelist(float endStoneBlast, float glassBlast) {
      try {
         Field blastField = BlockBehaviour.class.getDeclaredField("explosionResistance");
         blastField.setAccessible(true);
         setBlastResistance(Blocks.END_STONE, endStoneBlast, blastField);
         setBlastResistance(Blocks.GLASS, glassBlast, blastField);
         Block[] coloredGlass = new Block[]{
            Blocks.WHITE_STAINED_GLASS,
            Blocks.ORANGE_STAINED_GLASS,
            Blocks.MAGENTA_STAINED_GLASS,
            Blocks.LIGHT_BLUE_STAINED_GLASS,
            Blocks.YELLOW_STAINED_GLASS,
            Blocks.LIME_STAINED_GLASS,
            Blocks.PINK_STAINED_GLASS,
            Blocks.GRAY_STAINED_GLASS,
            Blocks.LIGHT_GRAY_STAINED_GLASS,
            Blocks.CYAN_STAINED_GLASS,
            Blocks.PURPLE_STAINED_GLASS,
            Blocks.BLUE_STAINED_GLASS,
            Blocks.BROWN_STAINED_GLASS,
            Blocks.GREEN_STAINED_GLASS,
            Blocks.RED_STAINED_GLASS,
            Blocks.BLACK_STAINED_GLASS,
            Blocks.TINTED_GLASS
         };

         for (Block glass : coloredGlass) {
            setBlastResistance(glass, glassBlast, blastField);
         }
      } catch (NoSuchFieldException | IllegalAccessException e) {
         e.printStackTrace();
      }
   }

   private static void setBlastResistance(Block block, float value, Field blastField) throws IllegalAccessException {
      block.properties().explosionResistance(value);
      blastField.setFloat(block, value);
   }

   public void setBlockTeamColor(@NotNull org.bukkit.block.Block block, TeamColor teamColor) {
      if (block.getType().toString().contains("STAINED_GLASS") || block.getType().toString().equals("GLASS")) {
         block.setType(teamColor.glassMaterial());
      } else if (block.getType().toString().contains("_TERRACOTTA")) {
         block.setType(teamColor.glazedTerracottaMaterial());
      } else if (block.getType().toString().contains("_WOOL")) {
         block.setType(teamColor.woolMaterial());
      }
   }

   public void setCollide(@NotNull Player p, IArena a, boolean value) {
      p.setCollidable(value);
      if (a != null) {
         a.updateSpectatorCollideRule(p, value);
      }
   }

   public org.bukkit.inventory.ItemStack addCustomData(org.bukkit.inventory.ItemStack i, String data) {
      return this.pdcSet(i, VersionSupport.PLUGIN_TAG_GENERIC_KEY, data);
   }

   public org.bukkit.inventory.ItemStack setTag(org.bukkit.inventory.ItemStack itemStack, String key, String value) {
      return this.pdcSet(itemStack, key, value);
   }

   public String getTag(org.bukkit.inventory.ItemStack itemStack, String key) {
      return this.pdcGet(itemStack, key);
   }

   public boolean isCustomBedWarsItem(org.bukkit.inventory.ItemStack i) {
      return this.pdcHas(i, VersionSupport.PLUGIN_TAG_GENERIC_KEY);
   }

   public String getCustomData(org.bukkit.inventory.ItemStack i) {
      return this.pdcGet(i, VersionSupport.PLUGIN_TAG_GENERIC_KEY);
   }

   public org.bukkit.inventory.ItemStack colourItem(org.bukkit.inventory.ItemStack itemStack, ITeam bedWarsTeam) {
      if (itemStack == null) {
         return null;
      } else {
         String type = itemStack.getType().toString();
         if (this.isBed(itemStack.getType())) {
            return new org.bukkit.inventory.ItemStack(bedWarsTeam.getColor().bedMaterial(), itemStack.getAmount());
         } else if (type.contains("_STAINED_GLASS_PANE")) {
            return new org.bukkit.inventory.ItemStack(bedWarsTeam.getColor().glassPaneMaterial(), itemStack.getAmount());
         } else if (type.contains("STAINED_GLASS") || type.equals("GLASS")) {
            return new org.bukkit.inventory.ItemStack(bedWarsTeam.getColor().glassMaterial(), itemStack.getAmount());
         } else if (type.contains("_TERRACOTTA")) {
            return new org.bukkit.inventory.ItemStack(bedWarsTeam.getColor().glazedTerracottaMaterial(), itemStack.getAmount());
         } else {
            return type.contains("_WOOL") ? new org.bukkit.inventory.ItemStack(bedWarsTeam.getColor().woolMaterial(), itemStack.getAmount()) : itemStack;
         }
      }
   }

   public org.bukkit.inventory.ItemStack createItemStack(String material, int amount, short data) {
      org.bukkit.inventory.ItemStack i;
      try {
         i = new org.bukkit.inventory.ItemStack(Material.valueOf(material), amount);
      } catch (Exception ex) {
         this.getPlugin().getLogger().log(Level.WARNING, material + " is not a valid " + getName() + " material!");
         i = new org.bukkit.inventory.ItemStack(Material.BEDROCK);
      }

      return i;
   }

   public Material materialFireball() {
      return Material.FIRE_CHARGE;
   }

   public Material materialPlayerHead() {
      return Material.PLAYER_HEAD;
   }

   public Material materialSnowball() {
      return Material.SNOWBALL;
   }

   public Material materialGoldenHelmet() {
      return Material.GOLDEN_HELMET;
   }

   public Material materialGoldenChestPlate() {
      return Material.GOLDEN_CHESTPLATE;
   }

   public Material materialGoldenLeggings() {
      return Material.GOLDEN_LEGGINGS;
   }

   public Material materialNetheriteHelmet() {
      return Material.NETHERITE_HELMET;
   }

   public Material materialNetheriteChestPlate() {
      return Material.NETHERITE_CHESTPLATE;
   }

   public Material materialNetheriteLeggings() {
      return Material.NETHERITE_LEGGINGS;
   }

   public Material materialElytra() {
      return Material.ELYTRA;
   }

   public Material materialCake() {
      return Material.CAKE;
   }

   public Material materialCraftingTable() {
      return Material.CRAFTING_TABLE;
   }

   public Material materialEnchantingTable() {
      return Material.ENCHANTING_TABLE;
   }

   public Material woolMaterial() {
      return Material.WHITE_WOOL;
   }

   public String getShopUpgradeIdentifier(org.bukkit.inventory.ItemStack itemStack) {
      String value = this.pdcGet(itemStack, VersionSupport.PLUGIN_TAG_TIER_KEY);
      return value == null ? "null" : value;
   }

   public org.bukkit.inventory.ItemStack setShopUpgradeIdentifier(org.bukkit.inventory.ItemStack itemStack, String identifier) {
      return this.pdcSet(itemStack, VersionSupport.PLUGIN_TAG_TIER_KEY, identifier);
   }

   public org.bukkit.inventory.ItemStack getPlayerHead(Player player, org.bukkit.inventory.ItemStack copyTagFrom) {
      org.bukkit.inventory.ItemStack head = new org.bukkit.inventory.ItemStack(this.materialPlayerHead());
      if (copyTagFrom != null && copyTagFrom.hasItemMeta()) {
         ItemMeta meta = copyTagFrom.getItemMeta();
         if (meta != null) {
            ItemMeta headMeta = head.getItemMeta();
            if (headMeta != null) {
               for (NamespacedKey key : meta.getPersistentDataContainer().getKeys()) {
                  String tag = (String)meta.getPersistentDataContainer().get(key, PersistentDataType.STRING);
                  if (tag != null) {
                     headMeta.getPersistentDataContainer().set(key, PersistentDataType.STRING, tag);
                  }
               }

               head.setItemMeta(headMeta);
            }
         }
      }

      ItemMeta meta = head.getItemMeta();
      if (meta instanceof SkullMeta) {
         ((SkullMeta)meta).setOwnerProfile(player.getPlayerProfile());
      }

      head.setItemMeta(meta);
      return head;
   }

   public void sendPlayerSpawnPackets(Player respawned, IArena arena) {
      if (respawned != null) {
         if (arena != null) {
            if (arena.isPlayer(respawned)) {
               if (!arena.getRespawnSessions().containsKey(respawned)) {
                  for (Player p : arena.getPlayers()) {
                     if (p != null
                        && !p.equals(respawned)
                        && !arena.getRespawnSessions().containsKey(p)
                        && p.getWorld().equals(respawned.getWorld())
                        && respawned.getLocation().distance(p.getLocation()) <= arena.getRenderDistance()) {
                        if (p.hasPotionEffect(PotionEffectType.INVISIBILITY)) {
                           this.hideArmor(p, respawned);
                        } else {
                           this.showArmor(p, respawned);
                        }
                     }
                  }

                  for (Player spectator : arena.getSpectators()) {
                     if (spectator != null && !spectator.equals(respawned)) {
                        respawned.hidePlayer(this.getPlugin(), spectator);
                     }
                  }
               }
            }
         }
      }
   }

   public String getInventoryName(@NotNull InventoryEvent e) {
      return e.getView().getTitle();
   }

   public void setUnbreakable(@NotNull ItemMeta itemMeta) {
      itemMeta.setUnbreakable(true);
   }

   public String getMainLevel() {
      return MinecraftServer.getServer().getWorldData().getLevelName();
   }

   public int getVersion() {
      return 10;
   }

   public void setJoinSignBackground(@NotNull BlockState b, Material material) {
      if (b.getBlockData() instanceof WallSign) {
         b.getBlock().getRelative(((WallSign)b.getBlockData()).getFacing().getOppositeFace()).setType(material);
      }
   }

   public void spigotShowPlayer(Player victim, @NotNull Player receiver) {
      receiver.showPlayer(this.getPlugin(), victim);
   }

   public void spigotHidePlayer(Player victim, @NotNull Player receiver) {
      receiver.hidePlayer(this.getPlugin(), victim);
   }

   public Fireball setFireballDirection(Fireball fireball, @NotNull Vector vector) {
      AbstractHurtingProjectile fb = ((CraftFireball)fireball).getHandle();
      fb.setDeltaMovement(new Vec3(vector.getX() * 0.1, vector.getY() * 0.1, vector.getZ() * 0.1));
      return fireball;
   }

   public void playRedStoneDot(@NotNull Player player) {
      Color color = Color.RED;
      ClientboundLevelParticlesPacket particlePacket = new ClientboundLevelParticlesPacket(
         new DustParticleOptions(color.asRGB(), 1.0F),
         true,
         true,
         player.getLocation().getX(),
         player.getLocation().getY() + 2.6,
         player.getLocation().getZ(),
         0.0F,
         0.0F,
         0.0F,
         0.0F,
         0
      );

      for (Player inWorld : player.getWorld().getPlayers()) {
         if (!inWorld.equals(player)) {
            this.sendPacket(inWorld, particlePacket);
         }
      }
   }

   public void clearArrowsFromPlayerBody(Player player) {
   }

   @Nullable
   private Item getItem(org.bukkit.inventory.ItemStack itemStack) {
      ItemStack i = CraftItemStack.asNMSCopy(itemStack);
      return null == i ? null : i.getItem();
   }

   private org.bukkit.inventory.ItemStack pdcSet(org.bukkit.inventory.ItemStack itemStack, String key, String value) {
      if (itemStack == null) {
         return null;
      }

      org.bukkit.inventory.ItemStack copy = itemStack.clone();
      ItemMeta meta = copy.getItemMeta();
      if (meta == null) {
         return itemStack;
      }

      meta.getPersistentDataContainer().set(this.key(key), PersistentDataType.STRING, value);
      copy.setItemMeta(meta);
      return copy;
   }

   private String pdcGet(org.bukkit.inventory.ItemStack itemStack, String key) {
      if (itemStack != null && itemStack.hasItemMeta()) {
         ItemMeta meta = itemStack.getItemMeta();
         return meta == null ? null : (String)meta.getPersistentDataContainer().get(this.key(key), PersistentDataType.STRING);
      } else {
         return null;
      }
   }

   private boolean pdcHas(org.bukkit.inventory.ItemStack itemStack, String key) {
      if (itemStack != null && itemStack.hasItemMeta()) {
         ItemMeta meta = itemStack.getItemMeta();
         return meta == null ? false : meta.getPersistentDataContainer().has(this.key(key), PersistentDataType.STRING);
      } else {
         return false;
      }
   }

   private NamespacedKey key(String key) {
      return new NamespacedKey(this.getPlugin(), this.sanitize(key));
   }

   private String sanitize(String key) {
      String out = key.toLowerCase(Locale.ROOT).replaceAll("[^a-z0-9/._-]", "_");
      return out.isEmpty() ? "data" : out;
   }

   public ServerPlayer getPlayer(Player player) {
      return ((CraftPlayer)player).getHandle();
   }

   public List<Pair<EquipmentSlot, ItemStack>> getPlayerEquipment(@NotNull Player player) {
      return this.getPlayerEquipment(this.getPlayer(player));
   }

   public List<Pair<EquipmentSlot, ItemStack>> getPlayerEquipment(@NotNull ServerPlayer entityPlayer) {
      List<Pair<EquipmentSlot, ItemStack>> list = new ArrayList<>();
      list.add(new Pair(EquipmentSlot.MAINHAND, entityPlayer.getItemBySlot(EquipmentSlot.MAINHAND)));
      list.add(new Pair(EquipmentSlot.OFFHAND, entityPlayer.getItemBySlot(EquipmentSlot.OFFHAND)));
      list.add(new Pair(EquipmentSlot.HEAD, entityPlayer.getItemBySlot(EquipmentSlot.HEAD)));
      list.add(new Pair(EquipmentSlot.CHEST, entityPlayer.getItemBySlot(EquipmentSlot.CHEST)));
      list.add(new Pair(EquipmentSlot.LEGS, entityPlayer.getItemBySlot(EquipmentSlot.LEGS)));
      list.add(new Pair(EquipmentSlot.FEET, entityPlayer.getItemBySlot(EquipmentSlot.FEET)));
      return list;
   }

   public void placeTowerBlocks(@NotNull org.bukkit.block.Block b, @NotNull IArena a, @NotNull TeamColor color, int x, int y, int z) {
      b.getRelative(x, y, z).setType(color.woolMaterial());
      a.addPlacedBlock(b.getRelative(x, y, z));
   }

   public void placeLadder(@NotNull org.bukkit.block.Block b, int x, int y, int z, @NotNull IArena a, int ladderData) {
      org.bukkit.block.Block block = b.getRelative(x, y, z);
      block.setType(Material.LADDER);
      Ladder ladder = (Ladder)block.getBlockData();
      a.addPlacedBlock(block);
      switch (ladderData) {
         case 2:
            ladder.setFacing(BlockFace.NORTH);
            block.setBlockData(ladder);
            break;
         case 3:
            ladder.setFacing(BlockFace.SOUTH);
            block.setBlockData(ladder);
            break;
         case 4:
            ladder.setFacing(BlockFace.WEST);
            block.setBlockData(ladder);
            break;
         case 5:
            ladder.setFacing(BlockFace.EAST);
            block.setBlockData(ladder);
      }
   }

   public void playVillagerEffect(@NotNull Player player, Location location) {
      player.spawnParticle(Particle.HAPPY_VILLAGER, location, 1);
   }

   private void sendPacket(Player player, Packet<?> packet) {
      ((CraftPlayer)player).getHandle().connection.send(packet);
   }

   private void sendPackets(Player player, Packet<?> @NotNull ... packets) {
      ServerGamePacketListenerImpl connection = ((CraftPlayer)player).getHandle().connection;

      for (Packet<?> p : packets) {
         connection.send(p);
      }
   }

   public void registerVersionListeners() {
      new VersionCommon(this);
   }
}
