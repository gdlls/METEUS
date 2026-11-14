/* METEUS: Velocity (GPLv3) class, decompiled from velocity.jar 4.1.1 and changed as marked. */
package com.velocitypowered.proxy.tablist;

import com.velocitypowered.api.network.ProtocolVersion;
import com.velocitypowered.api.proxy.player.ChatSession;
import com.velocitypowered.api.proxy.player.TabList;
import com.velocitypowered.api.proxy.player.TabListEntry;
import com.velocitypowered.api.util.GameProfile;
import com.velocitypowered.proxy.protocol.packet.UpsertPlayerInfoPacket.Action;
import com.velocitypowered.proxy.protocol.packet.UpsertPlayerInfoPacket.Entry;
import com.velocitypowered.proxy.protocol.packet.chat.ComponentHolder;
import java.util.Optional;
import net.kyori.adventure.text.Component;

public class VelocityTabListEntry implements TabListEntry {
   private final VelocityTabList tabList;
   private final GameProfile profile;
   private Component displayName;
   // METEUS - the backend's display name as received, turned into a Component only when asked
   // for: every display-name update from the servers was parsed here although nothing read it.
   private ComponentHolder meteusDisplayNameHolder;
   private int latency;
   private int gameMode;
   private boolean listed;
   private int listOrder;
   private boolean showHat;
   private ChatSession session;

   public VelocityTabListEntry(
      VelocityTabList tabList,
      GameProfile profile,
      Component displayName,
      int latency,
      int gameMode,
      ChatSession session,
      boolean listed,
      int listOrder,
      boolean showHat
   ) {
      this.tabList = tabList;
      this.profile = profile;
      this.displayName = displayName;
      this.latency = latency;
      this.gameMode = gameMode;
      this.session = session;
      this.listed = listed;
      this.listOrder = listOrder;
      this.showHat = showHat;
   }

   public ChatSession getChatSession() {
      return this.session;
   }

   public TabList getTabList() {
      return this.tabList;
   }

   public GameProfile getProfile() {
      return this.profile;
   }

   public Optional<Component> getDisplayNameComponent() {
      ComponentHolder holder = this.meteusDisplayNameHolder;
      if (holder != null) {
         this.displayName = holder.getComponent();
         this.meteusDisplayNameHolder = null;
      }
      return Optional.ofNullable(this.displayName);
   }

   public TabListEntry setDisplayName(Component displayName) {
      this.displayName = displayName;
      this.meteusDisplayNameHolder = null;
      Entry upsertEntry = this.tabList.createRawEntry(this);
      upsertEntry.setDisplayName(displayName == null ? null : new ComponentHolder(this.tabList.getPlayer().getProtocolVersion(), displayName));
      this.tabList.emitActionRaw(Action.UPDATE_DISPLAY_NAME, upsertEntry);
      return this;
   }

   void setDisplayNameWithoutUpdate(Component displayName) {
      this.displayName = displayName;
      this.meteusDisplayNameHolder = null;
   }

   void meteusSetDisplayNameHolderWithoutUpdate(ComponentHolder holder) {
      this.displayName = null;
      this.meteusDisplayNameHolder = holder;
   }

   public int getLatency() {
      return this.latency;
   }

   public TabListEntry setLatency(int latency) {
      this.latency = latency;
      Entry upsertEntry = this.tabList.createRawEntry(this);
      upsertEntry.setLatency(latency);
      this.tabList.emitActionRaw(Action.UPDATE_LATENCY, upsertEntry);
      return this;
   }

   void setLatencyWithoutUpdate(int latency) {
      this.latency = latency;
   }

   public int getGameMode() {
      return this.gameMode;
   }

   public TabListEntry setGameMode(int gameMode) {
      this.gameMode = gameMode;
      Entry upsertEntry = this.tabList.createRawEntry(this);
      upsertEntry.setGameMode(gameMode);
      this.tabList.emitActionRaw(Action.UPDATE_GAME_MODE, upsertEntry);
      return this;
   }

   void setGameModeWithoutUpdate(int gameMode) {
      this.gameMode = gameMode;
   }

   protected void setChatSession(ChatSession session) {
      this.session = session;
   }

   public boolean isListed() {
      return this.listed;
   }

   public VelocityTabListEntry setListed(boolean listed) {
      this.listed = listed;
      Entry upsertEntry = this.tabList.createRawEntry(this);
      upsertEntry.setListed(listed);
      this.tabList.emitActionRaw(Action.UPDATE_LISTED, upsertEntry);
      return this;
   }

   void setListedWithoutUpdate(boolean listed) {
      this.listed = listed;
   }

   public int getListOrder() {
      return this.listOrder;
   }

   public VelocityTabListEntry setListOrder(int listOrder) {
      this.listOrder = listOrder;
      if (this.tabList.getPlayer().getProtocolVersion().noLessThan(ProtocolVersion.MINECRAFT_1_21_2)) {
         Entry upsertEntry = this.tabList.createRawEntry(this);
         upsertEntry.setListOrder(listOrder);
         this.tabList.emitActionRaw(Action.UPDATE_LIST_ORDER, upsertEntry);
      }

      return this;
   }

   void setListOrderWithoutUpdate(int listOrder) {
      this.listOrder = listOrder;
   }

   public boolean isShowHat() {
      return this.showHat;
   }

   public VelocityTabListEntry setShowHat(boolean showHat) {
      this.showHat = showHat;
      if (this.tabList.getPlayer().getProtocolVersion().noLessThan(ProtocolVersion.MINECRAFT_1_21_4)) {
         Entry upsertEntry = this.tabList.createRawEntry(this);
         upsertEntry.setShowHat(showHat);
         this.tabList.emitActionRaw(Action.UPDATE_HAT, upsertEntry);
      }

      return this;
   }

   void setShowHatWithoutUpdate(boolean showHat) {
      this.showHat = showHat;
   }
}
