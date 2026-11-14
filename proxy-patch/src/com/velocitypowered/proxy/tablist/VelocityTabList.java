/* METEUS: Velocity (GPLv3) class, decompiled from velocity.jar 4.1.1 and changed as marked. */
package com.velocitypowered.proxy.tablist;

import com.google.common.base.Preconditions;
import com.google.common.collect.Maps;
import com.velocitypowered.api.network.ProtocolVersion;
import com.velocitypowered.api.proxy.Player;
import com.velocitypowered.api.proxy.player.ChatSession;
import com.velocitypowered.api.proxy.player.TabListEntry;
import com.velocitypowered.api.util.GameProfile;
import com.velocitypowered.proxy.connection.MinecraftConnection;
import com.velocitypowered.proxy.connection.client.ConnectedPlayer;
import com.velocitypowered.proxy.console.VelocityConsole;
import com.velocitypowered.proxy.protocol.packet.RemovePlayerInfoPacket;
import com.velocitypowered.proxy.protocol.packet.UpsertPlayerInfoPacket;
import com.velocitypowered.proxy.protocol.packet.UpsertPlayerInfoPacket.Action;
import com.velocitypowered.proxy.protocol.packet.UpsertPlayerInfoPacket.Entry;
import com.velocitypowered.proxy.protocol.packet.chat.ComponentHolder;
import com.velocitypowered.proxy.protocol.packet.chat.RemoteChatSession;
import java.util.ArrayList;
import java.util.Collection;
import java.util.EnumSet;
import java.util.List;
import java.util.Map;
import java.util.Objects;
import java.util.Optional;
import java.util.UUID;
import net.kyori.adventure.text.Component;
import org.apache.logging.log4j.LogManager;
import org.apache.logging.log4j.Logger;

public class VelocityTabList implements InternalTabList {
   private static final Logger logger = LogManager.getLogger(VelocityConsole.class);
   private final ConnectedPlayer player;
   private final MinecraftConnection connection;
   private final Map<UUID, VelocityTabListEntry> entries;

   public VelocityTabList(ConnectedPlayer player) {
      this.player = player;
      this.connection = player.getConnection();
      this.entries = Maps.newConcurrentMap();
   }

   @Override
   public Player getPlayer() {
      return this.player;
   }

   public void setHeaderAndFooter(Component header, Component footer) {
      Preconditions.checkNotNull(header, "header");
      Preconditions.checkNotNull(footer, "footer");
      this.player.sendPlayerListHeaderAndFooter(header, footer);
   }

   public void clearHeaderAndFooter() {
      this.player.clearPlayerListHeaderAndFooter();
   }

   public void addEntry(TabListEntry entry1) {
      final VelocityTabListEntry entry = entry1 instanceof VelocityTabListEntry velocityEntry ? velocityEntry : new VelocityTabListEntry(
            this,
            entry1.getProfile(),
            (Component)entry1.getDisplayNameComponent().orElse(null),
            entry1.getLatency(),
            entry1.getGameMode(),
            entry1.getChatSession(),
            entry1.isListed(),
            entry1.getListOrder(),
            entry1.isShowHat()
         );

      EnumSet<Action> actions = EnumSet.noneOf(Action.class);
      Entry playerInfoEntry = new Entry(entry.getProfile().getId());
      Preconditions.checkNotNull(entry.getProfile(), "Profile cannot be null");
      Preconditions.checkNotNull(entry.getProfile().getId(), "Profile ID cannot be null");
      this.entries
         .compute(
            entry.getProfile().getId(),
            (uuid, previousEntry) -> {
               if (previousEntry != null) {
                  if (previousEntry.equals(entry)) {
                     return (VelocityTabListEntry)previousEntry;
                  }

                  if (!Objects.equals(previousEntry.getDisplayNameComponent().orElse(null), entry.getDisplayNameComponent().orElse(null))) {
                     actions.add(Action.UPDATE_DISPLAY_NAME);
                     playerInfoEntry.setDisplayName(
                        entry.getDisplayNameComponent().isEmpty()
                           ? null
                           : new ComponentHolder(this.player.getProtocolVersion(), entry.getDisplayNameComponent().get())
                     );
                  }

                  if (!Objects.equals(previousEntry.getLatency(), entry.getLatency())) {
                     actions.add(Action.UPDATE_LATENCY);
                     playerInfoEntry.setLatency(entry.getLatency());
                  }

                  if (!Objects.equals(previousEntry.getGameMode(), entry.getGameMode())) {
                     actions.add(Action.UPDATE_GAME_MODE);
                     playerInfoEntry.setGameMode(entry.getGameMode());
                  }

                  if (!Objects.equals(previousEntry.isListed(), entry.isListed())) {
                     actions.add(Action.UPDATE_LISTED);
                     playerInfoEntry.setListed(entry.isListed());
                  }

                  if (!Objects.equals(previousEntry.getListOrder(), entry.getListOrder())
                     && this.player.getProtocolVersion().noLessThan(ProtocolVersion.MINECRAFT_1_21_2)) {
                     actions.add(Action.UPDATE_LIST_ORDER);
                     playerInfoEntry.setListOrder(entry.getListOrder());
                  }

                  if (!Objects.equals(previousEntry.isShowHat(), entry.isShowHat())
                     && this.player.getProtocolVersion().noLessThan(ProtocolVersion.MINECRAFT_1_21_4)) {
                     actions.add(Action.UPDATE_HAT);
                     playerInfoEntry.setShowHat(entry.isShowHat());
                  }

                  if (!Objects.equals(previousEntry.getChatSession(), entry.getChatSession())) {
                     ChatSession from = entry.getChatSession();
                     if (from != null) {
                        actions.add(Action.INITIALIZE_CHAT);
                        playerInfoEntry.setChatSession(new RemoteChatSession(from.getSessionId(), from.getIdentifiedKey()));
                     }
                  }
               } else {
                  actions.addAll(EnumSet.of(Action.ADD_PLAYER, Action.UPDATE_LATENCY, Action.UPDATE_LISTED));
                  playerInfoEntry.setProfile(entry.getProfile());
                  if (entry.getDisplayNameComponent().isPresent()) {
                     actions.add(Action.UPDATE_DISPLAY_NAME);
                     playerInfoEntry.setDisplayName(
                        entry.getDisplayNameComponent().isEmpty()
                           ? null
                           : new ComponentHolder(this.player.getProtocolVersion(), entry.getDisplayNameComponent().get())
                     );
                  }

                  if (entry.getChatSession() != null) {
                     actions.add(Action.INITIALIZE_CHAT);
                     ChatSession from = entry.getChatSession();
                     playerInfoEntry.setChatSession(new RemoteChatSession(from.getSessionId(), from.getIdentifiedKey()));
                  }

                  if (entry.getGameMode() != -1 && entry.getGameMode() != 256) {
                     actions.add(Action.UPDATE_GAME_MODE);
                     playerInfoEntry.setGameMode(entry.getGameMode());
                  }

                  playerInfoEntry.setLatency(entry.getLatency());
                  playerInfoEntry.setListed(entry.isListed());
                  if (entry.getListOrder() != 0 && this.player.getProtocolVersion().noLessThan(ProtocolVersion.MINECRAFT_1_21_2)) {
                     actions.add(Action.UPDATE_LIST_ORDER);
                     playerInfoEntry.setListOrder(entry.getListOrder());
                  }

                  if (!entry.isShowHat() && this.player.getProtocolVersion().noLessThan(ProtocolVersion.MINECRAFT_1_21_4)) {
                     actions.add(Action.UPDATE_HAT);
                     playerInfoEntry.setShowHat(entry.isShowHat());
                  }
               }

               return entry;
            }
         );
      if (!actions.isEmpty()) {
         this.connection.write(new UpsertPlayerInfoPacket(actions, List.of(playerInfoEntry)));
      }
   }

   public Optional<TabListEntry> removeEntry(UUID uuid) {
      this.connection.write(new RemovePlayerInfoPacket(List.of(uuid)));
      return Optional.ofNullable(this.entries.remove(uuid));
   }

   public boolean containsEntry(UUID uuid) {
      return this.entries.containsKey(uuid);
   }

   public Optional<TabListEntry> getEntry(UUID uuid) {
      return Optional.ofNullable(this.entries.get(uuid));
   }

   public Collection<TabListEntry> getEntries() {
      return List.copyOf(this.entries.values());
   }

   public void clearAll() {
      this.connection.delayedWrite(new RemovePlayerInfoPacket(new ArrayList<>(this.entries.keySet())));
      this.clearAllSilent();
   }

   @Override
   public void clearAllSilent() {
      this.entries.clear();
   }

   public TabListEntry buildEntry(
      GameProfile profile,
      Component displayName,
      int latency,
      int gameMode,
      ChatSession chatSession,
      boolean listed,
      int listOrder,
      boolean showHat
   ) {
      return new VelocityTabListEntry(this, profile, displayName, latency, gameMode, chatSession, listed, listOrder, showHat);
   }

   @Override
   public void processUpdate(UpsertPlayerInfoPacket infoPacket) {
      for (Entry entry : infoPacket.getEntries()) {
         this.processUpsert(infoPacket.getActions(), entry);
      }
   }

   protected Entry createRawEntry(VelocityTabListEntry entry) {
      Preconditions.checkNotNull(entry, "entry");
      Preconditions.checkNotNull(entry.getProfile(), "Profile cannot be null");
      Preconditions.checkNotNull(entry.getProfile().getId(), "Profile ID cannot be null");
      return new Entry(entry.getProfile().getId());
   }

   protected void emitActionRaw(Action action, Entry entry) {
      this.connection.write(new UpsertPlayerInfoPacket(EnumSet.of(action), List.of(entry)));
   }

   private void processUpsert(EnumSet<Action> actions, Entry entry) {
      Preconditions.checkNotNull(entry.getProfileId(), "Profile ID cannot be null");
      UUID profileId = entry.getProfileId();
      VelocityTabListEntry currentEntry = this.entries.get(profileId);
      if (actions.contains(Action.ADD_PLAYER)) {
         if (currentEntry == null) {
            this.entries.put(profileId, currentEntry = new VelocityTabListEntry(this, entry.getProfile(), null, 0, -1, null, false, 0, true));
         } else {
            logger.debug("Received an add player packet for an existing entry; this does nothing.");
         }
      } else if (currentEntry == null) {
         logger.debug("Received a partial player before an ADD_PLAYER action; profile could not be built. {}", entry);
         return;
      }

      if (actions.contains(Action.UPDATE_GAME_MODE)) {
         currentEntry.setGameModeWithoutUpdate(entry.getGameMode());
      }

      if (actions.contains(Action.UPDATE_LATENCY)) {
         currentEntry.setLatencyWithoutUpdate(entry.getLatency());
      }

      if (actions.contains(Action.UPDATE_DISPLAY_NAME)) {
         currentEntry.meteusSetDisplayNameHolderWithoutUpdate(entry.getDisplayName()); // METEUS - parsed when read
      }

      if (actions.contains(Action.INITIALIZE_CHAT)) {
         currentEntry.setChatSession(entry.getChatSession());
      }

      if (actions.contains(Action.UPDATE_LISTED)) {
         currentEntry.setListedWithoutUpdate(entry.isListed());
      }

      if (actions.contains(Action.UPDATE_LIST_ORDER)) {
         currentEntry.setListOrderWithoutUpdate(entry.getListOrder());
      }
   }

   @Override
   public void processRemove(RemovePlayerInfoPacket infoPacket) {
      for (UUID uuid : infoPacket.getProfilesToRemove()) {
         this.entries.remove(uuid);
      }
   }
}
