/*
 * METEUS: PacketEvents (GPLv3) class as shipped inside Grim 2.3.73 (PacketEvents 2.11.2+675bc5c, decompiled from the
 * built jar and un-relocated), changed as marked. tools/vendor.py copies it into the Grim source tree before the
 * build; the shaded jar takes it instead of the library's (duplicatesStrategy EXCLUDE, project classes first).
 */
package io.github.retrooper.packetevents.injector.handlers;

import ac.grim.grimac.utils.meteus.MeteusSendRouting;
import com.github.retrooper.packetevents.PacketEvents;
import com.github.retrooper.packetevents.event.PacketSendEvent;
import com.github.retrooper.packetevents.exception.InvalidDisconnectPacketSend;
import com.github.retrooper.packetevents.exception.PacketProcessException;
import com.github.retrooper.packetevents.protocol.ConnectionState;
import com.github.retrooper.packetevents.protocol.player.ClientVersion;
import com.github.retrooper.packetevents.protocol.player.User;
import com.github.retrooper.packetevents.util.EventCreationUtil;
import com.github.retrooper.packetevents.util.ExceptionUtil;
import com.github.retrooper.packetevents.util.PacketEventsImplHelper;
import com.github.retrooper.packetevents.wrapper.play.server.WrapperPlayServerDisconnect;
import io.github.retrooper.packetevents.injector.connection.ServerConnectionInitializer;
import io.github.retrooper.packetevents.util.SpigotReflectionUtil;
import io.github.retrooper.packetevents.util.folia.FoliaScheduler;
import io.github.retrooper.packetevents.util.viaversion.CustomPipelineUtil;
import io.github.retrooper.packetevents.util.viaversion.ViaVersionUtil;
import io.netty.buffer.ByteBuf;
import io.netty.channel.Channel;
import io.netty.channel.ChannelHandler;
import io.netty.channel.ChannelHandlerContext;
import io.netty.channel.ChannelOutboundHandlerAdapter;
import io.netty.channel.ChannelPromise;
import io.netty.util.ReferenceCountUtil;
import java.lang.reflect.InvocationTargetException;
import java.util.ArrayDeque;
import java.util.List;
import java.util.Queue;
import java.util.function.Consumer;
import java.util.function.IntPredicate;
import java.util.function.ToIntBiFunction;
import net.kyori.adventure.text.Component;
import org.bukkit.entity.Player;
import org.bukkit.plugin.Plugin;
import org.jspecify.annotations.Nullable;

/**
 * METEUS: besides being the pipeline handler, this encoder is the "tap" of the server's batch fast path
 * ({@code kr.meteus.engine.net.MeteusWire}): {@link #test} tells whether a packet id needs a send event at all, and
 * {@link #applyAsInt} handles a packet the server encoded itself, exactly as {@link #write} handles one in the
 * pipeline (same event, same listeners, same rewrite or cancel, tasks after send run once it is written). Packets
 * whose type no listener names (docs/GRIM-FASTPATH.md) skip the event on both ways. The promise is only turned into
 * a real one when a send event has tasks to run after the write.
 */
public class PacketEventsEncoder extends ChannelOutboundHandlerAdapter implements ToIntBiFunction<ByteBuf, Consumer<Runnable>>, IntPredicate {
   public static final Object COMPRESSION_ENABLED_EVENT = paperCompressionEnabledEvent();
   private static final boolean NETTY_4_1_0;
   public User user;
   public Player player;
   private boolean handledCompression = COMPRESSION_ENABLED_EVENT != null;
   private final Queue<PacketEventsEncoder.QueuedMessage> queuedMessages = new ArrayDeque<>();
   private boolean hold = false;
   private boolean preVia;
   private ChannelHandlerContext meteusContext; // METEUS - the tap needs the channel

   public PacketEventsEncoder(User user, boolean preVia) {
      this.user = user;
      this.preVia = preVia;
   }

   public PacketEventsEncoder(ChannelHandler encoder) {
      this.user = ((PacketEventsEncoder)encoder).user;
      this.player = ((PacketEventsEncoder)encoder).player;
      this.handledCompression = ((PacketEventsEncoder)encoder).handledCompression;
      this.preVia = ((PacketEventsEncoder)encoder).preVia;
   }

   @Override
   public void handlerAdded(ChannelHandlerContext ctx) {
      this.meteusContext = ctx; // METEUS
   }

   public void setHold(Channel ch, boolean hold) throws Exception {
      if (this.hold != hold) {
         this.hold = hold;
         if (!hold && !this.queuedMessages.isEmpty()) {
            ChannelHandlerContext ctx = ch.pipeline().context(this);

            PacketEventsEncoder.QueuedMessage queued;
            while ((queued = this.queuedMessages.poll()) != null) {
               this.write(ctx, queued.message, queued.promise);
            }
         }
      }
   }

   // METEUS start - the batch fast path's tap
   /** Whether a play packet with this id needs a send event (false: no listener names its type). */
   @Override
   public boolean test(int packetId) {
      return !MeteusSendRouting.skipsPlayPacket(this.user, packetId);
   }

   /**
    * The fast path hands over a packet the server encoded (id + data, readable bytes). Returns 1 when the packet must
    * take the pipeline instead (writes are held, or the call is the hold query with a null buffer); otherwise
    * handles it like {@link #write} and returns 0, the buffer now holding the bytes to send (none: cancelled).
    */
   @Override
   public int applyAsInt(ByteBuf buf, Consumer<Runnable> afterWrite) {
      if (buf == null || this.hold) {
         return this.hold ? 1 : 0;
      }
      ChannelHandlerContext ctx = this.meteusContext;
      if (ctx == null) {
         return 1;
      }
      int before = buf.readerIndex();
      PacketSendEvent first;
      try {
         first = EventCreationUtil.createSendEvent(ctx.channel(), this.user, this.player, buf, !this.preVia);
      } catch (Exception e) {
         buf.readerIndex(before);
         return 1; // the pipeline creates it again and reports the error as before
      }
      PacketSendEvent event = handleCreated(first, buf, before, !this.preVia);
      PacketSendEvent second = null;
      if (!this.preVia && PacketEvents.getAPI().getSettings().isPreViaInjection() && !ViaVersionUtil.isAvailable()) {
         try {
            second = PacketEventsImplHelper.handleClientBoundPacket(ctx.channel(), this.user, this.player, buf, this.preVia);
         } catch (Exception e) {
            ctx.fireExceptionCaught(e);
         }
      }
      boolean cancelled = !buf.isReadable();
      if (event != null && event.hasTasksAfterSend()) {
         scheduleAfterSend(event, cancelled, afterWrite);
      }
      if (second != null && second.hasTasksAfterSend()) {
         scheduleAfterSend(second, cancelled, afterWrite);
      }
      return 0;
   }

   private static void scheduleAfterSend(PacketSendEvent done, boolean cancelled, Consumer<Runnable> afterWrite) {
      List<Runnable> tasks = done.getTasksAfterSend();
      if (cancelled) {
         for (int i = 0, n = tasks.size(); i < n; i++) {
            tasks.get(i).run();
         }
         return;
      }
      afterWrite.accept(() -> {
         for (int i = 0, n = tasks.size(); i < n; i++) {
            tasks.get(i).run();
         }
      });
   }

   /** What PacketEventsImplHelper.handleClientBoundPacket does after creating the event. */
   private static PacketSendEvent handleCreated(PacketSendEvent packetSendEvent, ByteBuf buffer, int preProcessIndex, boolean autoProtocolTranslation) {
      int processIndex = buffer.readerIndex();
      PacketEvents.getAPI().getEventManager().callSendEvent(packetSendEvent, buffer, processIndex, !autoProtocolTranslation);
      if (!packetSendEvent.isCancelled()) {
         if (packetSendEvent.getLastUsedWrapper() != null) {
            buffer.clear();
            packetSendEvent.getLastUsedWrapper().writeVarInt(packetSendEvent.getPacketId());
            packetSendEvent.getLastUsedWrapper().write();
         } else {
            buffer.readerIndex(preProcessIndex);
         }
      } else {
         buffer.clear();
      }

      if (packetSendEvent.hasPostTasks()) {
         for (Runnable task : packetSendEvent.getPostTasks()) {
            task.run();
         }
      }

      return packetSendEvent;
   }
   // METEUS end

   public void write(ChannelHandlerContext ctx, Object msg, ChannelPromise promise) throws Exception {
      if (this.hold && msg instanceof ByteBuf) {
         this.queuedMessages.add(new PacketEventsEncoder.QueuedMessage(msg, promise));
      } else {
         if (msg instanceof ByteBuf buf) {
            // METEUS start - no event for a type no listener names; a real promise only for tasks after send
            if (!buf.isReadable() || this.test(peekVarInt(buf))) {
               boolean needsRecompression = !this.handledCompression && this.handleCompression(ctx, buf);
               PacketSendEvent first = PacketEventsImplHelper.handleClientBoundPacket(ctx.channel(), this.user, this.player, buf, !this.preVia);
               PacketSendEvent second = null;
               if (!this.preVia && PacketEvents.getAPI().getSettings().isPreViaInjection() && !ViaVersionUtil.isAvailable()) {
                  second = PacketEventsImplHelper.handleClientBoundPacket(ctx.channel(), this.user, this.player, buf, this.preVia);
               }

               promise = attachTasks(promise, first);
               promise = attachTasks(promise, second);
               if (!buf.isReadable()) {
                  ReferenceCountUtil.release(msg);
                  promise.trySuccess();
                  return;
               }

               if (needsRecompression) {
                  this.compress(ctx, buf);
               }
            }
            // METEUS end
         }

         ctx.write(msg, promise);
      }
   }

   // METEUS start
   private static ChannelPromise attachTasks(ChannelPromise promise, @Nullable PacketSendEvent event) {
      if (event == null || !event.hasTasksAfterSend()) {
         return promise;
      }
      if (NETTY_4_1_0) {
         promise = promise.unvoid();
      }
      promise.addListener(p -> {
         for (Runnable task : event.getTasksAfterSend()) {
            task.run();
         }
      });
      return promise;
   }

   private static int peekVarInt(ByteBuf buf) {
      int value = 0;
      int index = buf.readerIndex();
      int end = buf.writerIndex();
      for (int shift = 0; shift < 35 && index < end; shift += 7) {
         byte b = buf.getByte(index++);
         value |= (b & 127) << shift;
         if ((b & 128) == 0) {
            return value;
         }
      }
      return -1;
   }
   // METEUS end

   public void handlerRemoved(ChannelHandlerContext ctx) {
      PacketEventsEncoder.QueuedMessage entry;
      while ((entry = this.queuedMessages.poll()) != null) {
         ReferenceCountUtil.release(entry.message);
         if (NETTY_4_1_0 && entry.promise != null && !entry.promise.isVoid()) {
            entry.promise.setFailure(new IllegalStateException(this + " got dropped from pipeline " + ctx.channel()));
         }
      }
   }

   public void exceptionCaught(ChannelHandlerContext ctx, Throwable cause) throws Exception {
      if (!ExceptionUtil.isException(cause, InvalidDisconnectPacketSend.class)) {
         boolean didWeCauseThis = ExceptionUtil.isException(cause, PacketProcessException.class);
         if (didWeCauseThis && (this.user == null || this.user.getEncoderState() != ConnectionState.HANDSHAKING)) {
            if (!SpigotReflectionUtil.isMinecraftServerInstanceDebugging()) {
               if (PacketEvents.getAPI().getSettings().isFullStackTraceEnabled()) {
                  cause.printStackTrace();
               } else {
                  PacketEvents.getAPI().getLogManager().warn(cause.getMessage());
               }
            }

            if (PacketEvents.getAPI().getSettings().isKickOnPacketExceptionEnabled()) {
               try {
                  if (this.user != null) {
                     this.user.sendPacket(new WrapperPlayServerDisconnect(Component.text("Invalid packet")));
                  }
               } catch (Exception var5) {
               }

               ctx.channel().close();
               if (this.player != null) {
                  FoliaScheduler.getEntityScheduler()
                     .runDelayed(this.player, (Plugin)PacketEvents.getAPI().getPlugin(), o -> this.player.kickPlayer("Invalid packet"), null, 1L);
               }

               if (this.user != null && this.user.getProfile().getName() != null) {
                  PacketEvents.getAPI().getLogManager().warn("Disconnected " + this.user.getProfile().getName() + " due to an invalid packet!");
               }
            }
         }

         super.exceptionCaught(ctx, cause);
      }
   }

   private static Object paperCompressionEnabledEvent() {
      try {
         Class<?> eventClass = Class.forName("io.papermc.paper.network.ConnectionEvent");
         return eventClass.getDeclaredField("COMPRESSION_THRESHOLD_SET").get(null);
      } catch (ReflectiveOperationException e) {
         return null;
      }
   }

   private void compress(ChannelHandlerContext ctx, ByteBuf input) throws InvocationTargetException {
      ChannelHandler compressor = ctx.pipeline().get("compress");
      ByteBuf temp = ctx.alloc().buffer();

      try {
         if (compressor != null) {
            CustomPipelineUtil.callEncode(compressor, ctx, input, temp);
         }
      } finally {
         input.clear().writeBytes(temp);
         temp.release();
      }
   }

   private void decompress(ChannelHandlerContext ctx, ByteBuf input, ByteBuf output) throws InvocationTargetException {
      ChannelHandler decompressor = ctx.pipeline().get("decompress");
      if (decompressor != null) {
         ByteBuf temp = (ByteBuf)CustomPipelineUtil.callDecode(decompressor, ctx, input).get(0);

         try {
            output.clear().writeBytes(temp);
         } finally {
            temp.release();
         }
      }
   }

   private boolean handleCompression(ChannelHandlerContext ctx, ByteBuf buffer) throws InvocationTargetException {
      if (this.handledCompression) {
         return false;
      }

      int compressIndex = ctx.pipeline().names().indexOf("compress");
      if (compressIndex == -1) {
         return false;
      }

      this.handledCompression = true;
      int peEncoderIndex = ctx.pipeline().names().indexOf((this.preVia ? "pre-" : "") + PacketEvents.ENCODER_NAME);
      if (peEncoderIndex == -1) {
         return false;
      }

      if (compressIndex <= peEncoderIndex) {
         return false;
      }

      boolean decompress = false;
      if (!this.preVia || !this.user.getClientVersion().isOlderThanOrEquals(ClientVersion.V_1_7_10)) {
         this.decompress(ctx, buffer, buffer);
         decompress = true;
      }

      ServerConnectionInitializer.relocateHandlers(ctx.channel(), this.user, this.preVia, false);
      return decompress;
   }

   static {
      boolean netty410 = false;

      try {
         ChannelPromise.class.getDeclaredMethod("unvoid");
         netty410 = true;
      } catch (NoSuchMethodException var2) {
      }

      NETTY_4_1_0 = netty410;
   }

   private static final class QueuedMessage {
      private final Object message;
      private final ChannelPromise promise;

      public QueuedMessage(Object message, ChannelPromise promise) {
         this.message = message;
         this.promise = promise;
      }
   }
}
