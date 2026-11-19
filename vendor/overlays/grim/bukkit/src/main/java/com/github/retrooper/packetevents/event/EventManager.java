/*
 * METEUS: PacketEvents (GPLv3) class as shipped inside Grim 2.3.73 (PacketEvents 2.11.2+675bc5c, decompiled from the
 * built jar and un-relocated), changed as marked: an outbound play event only reaches the listeners whose class can
 * react to its type (ac.grim.grimac.utils.meteus.MeteusSendRouting, docs/GRIM-FASTPATH.md).
 */
package com.github.retrooper.packetevents.event;

import ac.grim.grimac.utils.meteus.MeteusSendRouting;
import com.github.retrooper.packetevents.PacketEvents;
import com.github.retrooper.packetevents.exception.InvalidHandshakeException;
import com.github.retrooper.packetevents.protocol.packettype.PacketType;
import io.netty.buffer.ByteBuf;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.concurrent.ConcurrentHashMap;
import java.util.concurrent.CopyOnWriteArraySet;
import java.util.logging.Level;
import org.jspecify.annotations.Nullable;

public class EventManager {
   private final Map<PacketListenerPriority, Set<PacketListenerCommon>> listenersMap = new ConcurrentHashMap<>();
   private volatile PacketListenerCommon[] listeners = new PacketListenerCommon[0];
   private volatile MeteusSendRouting.ListenerRoutes meteusRoutes; // METEUS - per type, for the current listeners

   public void callEvent(PacketEvent event) {
      this.callEvent(event, null);
   }

   public void callEvent(PacketEvent event, @Nullable Runnable postCallListenerAction, boolean preVia) {
      PacketListenerCommon[] listeners = this.listeners;
      // METEUS start - only the listeners that can react to this outbound play packet's type (enum-ordinal lookup)
      PacketType.Play.Server routed = event instanceof PacketSendEvent send ? MeteusSendRouting.routedServerType(send) : null;
      String routedType = null;
      if (routed != null) {
         if (!MeteusSendRouting.VERIFY) {
            MeteusSendRouting.ListenerRoutes routes = this.meteusRoutes;
            if (routes == null || !routes.isFor(listeners)) {
               routes = this.meteusRoutes = new MeteusSendRouting.ListenerRoutes(listeners);
            }
            listeners = routes.forType(routed);
         } else {
            routedType = routed.name();
         }
      }
      // METEUS end
      for (PacketListenerCommon listener : listeners) {
         try {
            if (listener.isPreVia() == preVia) {
               // METEUS start - verify: a listener the route leaves out must not touch the event
               if (routedType != null && !MeteusSendRouting.mayReact(listener.getClass(), routedType)) {
                  MeteusSendRouting.Snapshot before = MeteusSendRouting.Snapshot.of((PacketSendEvent) event);
                  event.call(listener);
                  before.compare((PacketSendEvent) event, listener.getClass(), routedType);
               } else
               // METEUS end
               event.call(listener);
            }
         } catch (Exception t) {
            if (t.getClass() != InvalidHandshakeException.class && (t.getCause() == null || t.getCause().getClass() != InvalidHandshakeException.class)) {
               PacketEvents.getAPI().getLogger().log(Level.WARNING, "PacketEvents caught an unhandled exception while calling your listener.", t);
            }
         }

         if (postCallListenerAction != null) {
            postCallListenerAction.run();
         }
      }

      if (event instanceof ProtocolPacketEvent && !((ProtocolPacketEvent)event).needsReEncode()) {
         ((ProtocolPacketEvent)event).setLastUsedWrapper(null);
      }
   }

   // METEUS start - same as callEvent for outbound send events, resetting buffer.readerIndex without allocating a lambda
   public void callSendEvent(PacketSendEvent event, ByteBuf buffer, int processIndex, boolean preVia) {
      PacketListenerCommon[] listeners = this.listeners;
      PacketType.Play.Server routed = MeteusSendRouting.routedServerType(event);
      String routedType = null;
      if (routed != null) {
         if (!MeteusSendRouting.VERIFY) {
            MeteusSendRouting.ListenerRoutes routes = this.meteusRoutes;
            if (routes == null || !routes.isFor(listeners)) {
               routes = this.meteusRoutes = new MeteusSendRouting.ListenerRoutes(listeners);
            }
            listeners = routes.forType(routed);
         } else {
            routedType = routed.name();
         }
      }
      for (int i = 0, n = listeners.length; i < n; i++) {
         PacketListenerCommon listener = listeners[i];
         try {
            if (listener.isPreVia() == preVia) {
               if (routedType != null && !MeteusSendRouting.mayReact(listener.getClass(), routedType)) {
                  MeteusSendRouting.Snapshot before = MeteusSendRouting.Snapshot.of(event);
                  event.call(listener);
                  before.compare(event, listener.getClass(), routedType);
               } else {
                  event.call(listener);
               }
            }
         } catch (Exception t) {
            if (t.getClass() != InvalidHandshakeException.class && (t.getCause() == null || t.getCause().getClass() != InvalidHandshakeException.class)) {
               PacketEvents.getAPI().getLogger().log(Level.WARNING, "PacketEvents caught an unhandled exception while calling your listener.", t);
            }
         }
         buffer.readerIndex(processIndex);
      }
      if (!event.needsReEncode()) {
         event.setLastUsedWrapper(null);
      }
   }
   // METEUS end

   public void callEvent(PacketEvent event, @Nullable Runnable postCallListenerAction) {
      this.callEvent(event, postCallListenerAction, false);
   }

   public PacketListenerCommon registerListener(PacketListener listener, PacketListenerPriority priority) {
      PacketListenerCommon packetListenerAbstract = listener.asAbstract(priority);
      return this.registerListener(packetListenerAbstract);
   }

   public PacketListenerCommon registerListener(PacketListenerCommon listener) {
      this.registerListenerNoRecalculation(listener);
      this.recalculateListeners();
      return listener;
   }

   public PacketListenerCommon[] registerListeners(PacketListenerCommon... listeners) {
      for (PacketListenerCommon listener : listeners) {
         this.registerListenerNoRecalculation(listener);
      }

      this.recalculateListeners();
      return listeners;
   }

   public void unregisterListener(PacketListenerCommon listener) {
      if (this.unregisterListenerNoRecalculation(listener)) {
         this.recalculateListeners();
      }
   }

   public void unregisterListeners(PacketListenerCommon... listeners) {
      boolean modified = false;

      for (PacketListenerCommon listener : listeners) {
         modified |= this.unregisterListenerNoRecalculation(listener);
      }

      if (modified) {
         this.recalculateListeners();
      }
   }

   public void unregisterAllListeners() {
      this.listenersMap.clear();
      synchronized (this) {
         this.listeners = new PacketListenerCommon[0];
      }
   }

   private void recalculateListeners() {
      synchronized (this) {
         List<PacketListenerCommon> list = new ArrayList<>();

         for (PacketListenerPriority priority : PacketListenerPriority.values()) {
            Set<PacketListenerCommon> set = this.listenersMap.get(priority);
            if (set != null) {
               list.addAll(set);
            }
         }

         this.listeners = list.toArray(new PacketListenerCommon[0]);
      }
   }

   private void registerListenerNoRecalculation(PacketListenerCommon listener) {
      Set<PacketListenerCommon> listenerSet = this.listenersMap.computeIfAbsent(listener.getPriority(), p -> new CopyOnWriteArraySet<>());
      listenerSet.add(listener);
   }

   private boolean unregisterListenerNoRecalculation(PacketListenerCommon listener) {
      Set<PacketListenerCommon> listenerSet = this.listenersMap.get(listener.getPriority());
      return listenerSet != null && listenerSet.remove(listener);
   }
}
