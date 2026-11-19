/* METEUS: Velocity (GPLv3) class, decompiled from velocity.jar 4.1.1 and changed as marked. */
package com.velocitypowered.proxy.protocol.netty;

import com.google.common.base.Preconditions;
import com.velocitypowered.api.network.ProtocolVersion;
import com.velocitypowered.proxy.protocol.MinecraftPacket;
import com.velocitypowered.proxy.protocol.ProtocolUtils;
import com.velocitypowered.proxy.protocol.StateRegistry;
import com.velocitypowered.proxy.protocol.ProtocolUtils.Direction;
import com.velocitypowered.proxy.util.except.QuietRuntimeException;
import io.netty.buffer.ByteBuf;
import io.netty.channel.ChannelHandlerContext;
import io.netty.channel.ChannelInboundHandlerAdapter;
import io.netty.handler.codec.CorruptedFrameException;

public class MinecraftDecoder extends ChannelInboundHandlerAdapter {
   public static final boolean DEBUG = Boolean.getBoolean("velocity.packet-decode-logging");
   private static final QuietRuntimeException DECODE_FAILED = new QuietRuntimeException(
      "A packet did not decode successfully (invalid data). For more information, launch Velocity with -Dvelocity.packet-decode-logging=true to see more."
   );
   private final Direction direction;
   private StateRegistry state;
   private StateRegistry.PacketRegistry.ProtocolRegistry registry;

   public MinecraftDecoder(Direction direction) {
      this.direction = (Direction)Preconditions.checkNotNull(direction, "direction");
      this.registry = StateRegistry.HANDSHAKE.getProtocolRegistry(direction, ProtocolVersion.MINIMUM_VERSION);
      this.state = StateRegistry.HANDSHAKE;
   }

   // METEUS start - relayed backend packets batched per read
   // While a player plays on this backend, packets the proxy does not handle are only passed on
   // to the player. Each went through the rest of this pipeline, the session handler and the
   // player's pipeline on its own; they now go as one MeteusFrameBatch per read (or until a packet
   // the proxy handles, which goes after them), in the same order.
   private static final boolean METEUS_BATCH = !"false".equalsIgnoreCase(System.getProperty("meteus.proxy.relay"));
   private static final int METEUS_BATCH_FRAMES = 1024;
   private static final java.util.concurrent.ConcurrentHashMap<StateRegistry.PacketRegistry.ProtocolRegistry, boolean[]> METEUS_REGISTERED_CACHE =
      new java.util.concurrent.ConcurrentHashMap<>();
   private MeteusFrameBatch meteusBatch;
   private com.velocitypowered.proxy.connection.MinecraftConnection meteusConnection;
   private boolean[] meteusRegistered;

   boolean[] meteusRegisteredIds() {
      boolean[] table = this.meteusRegistered;
      if (table == null) {
         StateRegistry.PacketRegistry.ProtocolRegistry reg = this.registry;
         table = METEUS_REGISTERED_CACHE.computeIfAbsent(reg, r -> {
            boolean[] bits = new boolean[256];
            for (int id = 0; id < bits.length; id++) {
               bits[id] = r.createPacket(id) != null;
            }
            return bits;
         });
         this.meteusRegistered = table;
      }
      return table;
   }

   boolean meteusBatchable(ChannelHandlerContext ctx) {
      if (!METEUS_BATCH || this.direction != Direction.CLIENTBOUND || this.state != StateRegistry.PLAY) {
         return false;
      }
      com.velocitypowered.proxy.connection.MinecraftConnection connection = this.meteusConnection;
      if (connection == null) {
         if (!(ctx.pipeline().get(com.velocitypowered.proxy.network.Connections.HANDLER)
               instanceof com.velocitypowered.proxy.connection.MinecraftConnection found)) {
            return false;
         }
         connection = this.meteusConnection = found;
      }
      return connection.getActiveSessionHandler() instanceof com.velocitypowered.proxy.connection.backend.BackendPlaySessionHandler;
   }

   private void meteusEmit(ChannelHandlerContext ctx) {
      MeteusFrameBatch batch = this.meteusBatch;
      if (batch != null) {
         this.meteusBatch = null;
         ctx.fireChannelRead(batch);
      }
   }

   @Override
   public void channelReadComplete(ChannelHandlerContext ctx) throws Exception {
      this.meteusEmit(ctx);
      super.channelReadComplete(ctx);
   }

   @Override
   public void channelInactive(ChannelHandlerContext ctx) throws Exception {
      this.meteusRelease();
      super.channelInactive(ctx);
   }

   @Override
   public void handlerRemoved(ChannelHandlerContext ctx) throws Exception {
      this.meteusRelease();
      super.handlerRemoved(ctx);
   }

   private void meteusRelease() {
      MeteusFrameBatch batch = this.meteusBatch;
      if (batch != null) {
         this.meteusBatch = null;
         batch.release();
      }
   }
   // METEUS end

   public void channelRead(ChannelHandlerContext ctx, Object msg) throws Exception {
      if (msg instanceof MeteusRelayRun) {
         this.meteusEmit(ctx); // METEUS - keep stream order before forwarding the contiguous run
         ctx.fireChannelRead(msg);
         return;
      }
      if (!(msg instanceof ByteBuf)) {
         this.meteusEmit(ctx); // METEUS - keep the order
      }
      if (msg instanceof ByteBuf buf) {
         try {
            this.tryDecode(ctx, buf);
         } finally {
            buf.release();
         }
      } else {
         ctx.fireChannelRead(msg);
      }
   }

   private void tryDecode(ChannelHandlerContext ctx, ByteBuf buf) throws Exception {
      if (ctx.channel().isActive() && buf.isReadable()) {
         int originalReaderIndex = buf.readerIndex();
         int packetId = ProtocolUtils.readVarInt(buf);
         MinecraftPacket packet = this.registry.createPacket(packetId);
         if (packet == null) {
            buf.readerIndex(originalReaderIndex);
            if (this.direction == Direction.SERVERBOUND && this.state != StateRegistry.PLAY) {
               throw this.handleInvalidPacketId(packetId);
            }

            // METEUS start
            if (this.meteusBatchable(ctx)) {
               MeteusFrameBatch batch = this.meteusBatch;
               if (batch == null) {
                  batch = this.meteusBatch = new MeteusFrameBatch(ctx.alloc());
               }
               batch.addComponent(true, buf.retain());
               if (batch.numComponents() >= METEUS_BATCH_FRAMES) {
                  this.meteusEmit(ctx);
               }
               return;
            }
            this.meteusEmit(ctx);
            // METEUS end
            ctx.fireChannelRead(buf.retain());
         } else {
            if (!(packet instanceof com.velocitypowered.proxy.protocol.packet.UpsertPlayerInfoPacket
                  || packet instanceof com.velocitypowered.proxy.protocol.packet.RemovePlayerInfoPacket)) {
               this.meteusEmit(ctx); // METEUS - relayed packets before it go first
            }
            this.doLengthSanityChecks(buf, packet);

            try {
               packet.decode(buf, this.direction, this.registry.version);
            } catch (Exception e) {
               throw this.handleDecodeFailure(e, packet, packetId);
            }

            if (buf.isReadable()) {
               throw this.handleOverflow(packet, buf.readerIndex(), buf.writerIndex());
            }

            // METEUS start - player-list packets: the proxy records them in the player's tab
            // list and then passes them on unchanged (re-encoding them, profile properties and
            // display names included). Record them here, in stream order, and relay the bytes as
            // received (the proxy does not translate versions: backend and player speak the same).
            if ((packet instanceof com.velocitypowered.proxy.protocol.packet.UpsertPlayerInfoPacket
                  || packet instanceof com.velocitypowered.proxy.protocol.packet.RemovePlayerInfoPacket)
                  && this.meteusBatchable(ctx)) {
               com.velocitypowered.proxy.connection.MinecraftSessionHandler handler = this.meteusConnection.getActiveSessionHandler();
               if (!handler.beforeHandle() && !this.meteusConnection.isClosed() && !packet.handle(handler)) {
                  buf.readerIndex(originalReaderIndex);
                  MeteusFrameBatch batch = this.meteusBatch;
                  if (batch == null) {
                     batch = this.meteusBatch = new MeteusFrameBatch(ctx.alloc());
                  }
                  batch.addComponent(true, buf.retain());
                  if (batch.numComponents() >= METEUS_BATCH_FRAMES) {
                     this.meteusEmit(ctx);
                  }
               }
               return;
            }
            this.meteusEmit(ctx); // METEUS end - anything batched goes first
            ctx.fireChannelRead(packet);
         }
      }
   }

   private void doLengthSanityChecks(ByteBuf buf, MinecraftPacket packet) throws Exception {
      int expectedMinLen = packet.decodeExpectedMinLength(buf, this.direction, this.registry.version);
      int expectedMaxLen = packet.decodeExpectedMaxLength(buf, this.direction, this.registry.version);
      if (expectedMaxLen != -1 && buf.readableBytes() > expectedMaxLen) {
         throw this.handleOverflow(packet, expectedMaxLen, buf.readableBytes());
      }

      if (buf.readableBytes() < expectedMinLen) {
         throw this.handleUnderflow(packet, expectedMinLen, buf.readableBytes());
      }
   }

   private Exception handleOverflow(MinecraftPacket packet, int expected, int actual) {
      return (Exception)(DEBUG
         ? new CorruptedFrameException("Packet sent for " + packet.getClass() + " was too big (expected " + expected + " bytes, got " + actual + " bytes)")
         : DECODE_FAILED);
   }

   private Exception handleUnderflow(MinecraftPacket packet, int expected, int actual) {
      return (Exception)(DEBUG
         ? new CorruptedFrameException("Packet sent for " + packet.getClass() + " was too small (expected " + expected + " bytes, got " + actual + " bytes)")
         : DECODE_FAILED);
   }

   private Exception handleDecodeFailure(Exception cause, MinecraftPacket packet, int packetId) {
      return (Exception)(DEBUG
         ? new CorruptedFrameException("Error decoding " + packet.getClass() + " " + this.getExtraConnectionDetail(packetId), cause)
         : DECODE_FAILED);
   }

   private Exception handleInvalidPacketId(int packetId) {
      return (Exception)(DEBUG ? new CorruptedFrameException("Invalid packet " + this.getExtraConnectionDetail(packetId)) : DECODE_FAILED);
   }

   private String getExtraConnectionDetail(int packetId) {
      return "Direction " + this.direction + " Protocol " + this.registry.version + " State " + this.state + " ID 0x" + Integer.toHexString(packetId);
   }

   public void setProtocolVersion(ProtocolVersion protocolVersion) {
      this.registry = this.state.getProtocolRegistry(this.direction, protocolVersion);
      this.meteusRegistered = null; // METEUS
   }

   public void setState(StateRegistry state) {
      this.state = state;
      this.setProtocolVersion(this.registry.version);
   }

   public Direction getDirection() {
      return this.direction;
   }
}
