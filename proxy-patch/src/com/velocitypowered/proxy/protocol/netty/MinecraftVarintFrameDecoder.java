/* METEUS: Velocity (GPLv3) class, decompiled from velocity.jar 4.1.1 and changed as marked. */
package com.velocitypowered.proxy.protocol.netty;

import com.velocitypowered.api.network.ProtocolVersion;
import com.velocitypowered.proxy.network.limiter.PacketLimiter;
import com.velocitypowered.proxy.protocol.MinecraftPacket;
import com.velocitypowered.proxy.protocol.ProtocolUtils;
import com.velocitypowered.proxy.protocol.StateRegistry;
import com.velocitypowered.proxy.protocol.ProtocolUtils.Direction;
import com.velocitypowered.proxy.protocol.StateRegistry.PacketRegistry.ProtocolRegistry;
import com.velocitypowered.proxy.util.except.QuietDecoderException;
import com.velocitypowered.proxy.util.except.QuietRuntimeException;
import io.netty.buffer.ByteBuf;
import io.netty.channel.ChannelHandlerContext;
import io.netty.handler.codec.ByteToMessageDecoder;
import io.netty.handler.codec.CorruptedFrameException;
import io.netty.util.ByteProcessor;
import java.util.List;
import org.apache.logging.log4j.LogManager;
import org.apache.logging.log4j.Logger;

public class MinecraftVarintFrameDecoder extends ByteToMessageDecoder {
   private static final Logger LOGGER = LogManager.getLogger(MinecraftVarintFrameDecoder.class);
   private static final QuietRuntimeException FRAME_DECODER_FAILED = new QuietRuntimeException(
      "A packet frame decoder failed. For more information, launch Velocity with -Dvelocity.packet-decode-logging=true to see more."
   );
   private static final QuietDecoderException BAD_PACKET_LENGTH = new QuietDecoderException("Bad packet length");
   private static final QuietDecoderException INVALID_PREAMBLE = new QuietDecoderException("Invalid packet preamble");
   private static final QuietDecoderException VARINT_TOO_BIG = new QuietDecoderException("VarInt too big");
   private static final QuietDecoderException UNKNOWN_PACKET = new QuietDecoderException("Unknown packet");
   // METEUS start - zero-slice contiguous relay runs on backend PLAY connections
   private static final boolean METEUS_RELAY_RUN = !"false".equalsIgnoreCase(System.getProperty("meteus.proxy.relay"));
   private static final int METEUS_MAX_RUN_BYTES = 256 * 1024;
   private MinecraftDecoder meteusDecoder;
   // METEUS end
   private final Direction direction;
   private final ProtocolRegistry registry;
   private StateRegistry state;
   private PacketLimiter packetLimiter;

   public MinecraftVarintFrameDecoder(Direction direction) {
      this.direction = direction;
      this.registry = StateRegistry.HANDSHAKE.getProtocolRegistry(direction, ProtocolVersion.MINIMUM_VERSION);
      this.state = StateRegistry.HANDSHAKE;
   }

   // METEUS start - scan consecutive unregistered backend PLAY frames into one MeteusRelayRun slice
   private MinecraftDecoder meteusDecoder(ChannelHandlerContext ctx) {
      MinecraftDecoder dec = this.meteusDecoder;
      if (dec == null) {
         dec = ctx.pipeline().get(MinecraftDecoder.class);
         this.meteusDecoder = dec;
      }
      return dec;
   }

   private boolean meteusDecodeRelayRun(ChannelHandlerContext ctx, ByteBuf in, List<Object> out) throws Exception {
      if (!METEUS_RELAY_RUN || this.direction != Direction.CLIENTBOUND || this.state != StateRegistry.PLAY || this.packetLimiter != null) {
         return false;
      }
      MinecraftDecoder dec = this.meteusDecoder(ctx);
      if (dec == null || !dec.meteusBatchable(ctx)) {
         return false;
      }
      boolean[] registered = dec.meteusRegisteredIds();
      int runStart = -1;
      int runEnd = -1;
      while (in.isReadable()) {
         int packetStart = in.forEachByte(ByteProcessor.FIND_NON_NUL);
         if (packetStart == -1) {
            if (runStart >= 0) {
               out.add(new MeteusRelayRun(in.retainedSlice(runStart, runEnd - runStart)));
            }
            in.clear();
            return true;
         }
         if (runStart >= 0 && packetStart != runEnd) {
            out.add(new MeteusRelayRun(in.retainedSlice(runStart, runEnd - runStart)));
            runStart = -1;
            runEnd = -1;
         }
         in.readerIndex(packetStart);
         int length;
         try {
            length = readRawVarInt21(in);
         } catch (Exception e) {
            if (runStart >= 0) {
               out.add(new MeteusRelayRun(in.retainedSlice(runStart, runEnd - runStart)));
            }
            in.readerIndex(packetStart);
            throw e;
         }
         if (packetStart == in.readerIndex()) {
            break; // incomplete length VarInt
         }
         if (length < 0) {
            if (runStart >= 0) {
               out.add(new MeteusRelayRun(in.retainedSlice(runStart, runEnd - runStart)));
            }
            in.readerIndex(packetStart);
            throw BAD_PACKET_LENGTH;
         }
         if (length == 0) {
            if (runStart >= 0) {
               out.add(new MeteusRelayRun(in.retainedSlice(runStart, runEnd - runStart)));
               runStart = -1;
               runEnd = -1;
            }
            continue;
         }
         if (in.readableBytes() < length) {
            in.readerIndex(packetStart);
            break; // incomplete frame payload
         }
         int payloadStart = in.readerIndex();
         int packetId = peekVarInt(in, payloadStart, payloadStart + length);
         boolean isRegistered = packetId < 0 || packetId >= registered.length || registered[packetId];
         if (isRegistered) {
            if (runStart >= 0) {
               out.add(new MeteusRelayRun(in.retainedSlice(runStart, runEnd - runStart)));
            }
            out.add(in.readRetainedSlice(length));
            // Stop after a registered packet so MinecraftDecoder + SessionHandler process it (and any
            // state / handler transition it causes) before we scan further bytes.
            return true;
         }
         if (runStart < 0) {
            runStart = packetStart;
         }
         runEnd = payloadStart + length;
         in.readerIndex(runEnd);
         if (runEnd - runStart >= METEUS_MAX_RUN_BYTES) {
            out.add(new MeteusRelayRun(in.retainedSlice(runStart, runEnd - runStart)));
            runStart = -1;
            runEnd = -1;
         }
      }
      if (runStart >= 0) {
         out.add(new MeteusRelayRun(in.retainedSlice(runStart, runEnd - runStart)));
      }
      return true;
   }

   private static int peekVarInt(ByteBuf buf, int start, int end) {
      int value = 0;
      int pos = start;
      for (int shift = 0; shift < 35 && pos < end; shift += 7) {
         byte b = buf.getByte(pos++);
         value |= (b & 127) << shift;
         if ((b & 128) == 0) {
            return value;
         }
      }
      return -1;
   }
   // METEUS end

   protected void decode(ChannelHandlerContext ctx, ByteBuf in, List<Object> out) throws Exception {
      if (!ctx.channel().isActive()) {
         in.clear();
      } else {
         if (this.meteusDecodeRelayRun(ctx, in, out)) { // METEUS
            return;
         }
         int wlen = in.readableBytes();
         int packetStart = in.forEachByte(ByteProcessor.FIND_NON_NUL);
         if (packetStart == -1) {
            in.clear();
            if (this.direction == Direction.SERVERBOUND && wlen > 16) {
               throw INVALID_PREAMBLE;
            }
         } else {
            in.readerIndex(packetStart);

            try {
               int length = readRawVarInt21(in);
               if (packetStart != in.readerIndex()) {
                  if (length < 0) {
                     throw BAD_PACKET_LENGTH;
                  }

                  if (length > 0
                     && this.state == StateRegistry.HANDSHAKE
                     && this.direction == Direction.SERVERBOUND
                     && this.validateServerboundHandshakePacket(in, length)) {
                     in.readerIndex(packetStart);
                  } else {
                     if (length > 0) {
                        if (in.readableBytes() < length) {
                           in.readerIndex(packetStart);
                        } else {
                           if (this.packetLimiter != null && !this.packetLimiter.account(length)) {
                              throw new QuietDecoderException("Rate limit exceeded while processing packets for %s".formatted(ctx.channel().remoteAddress()));
                           }

                           out.add(in.readRetainedSlice(length));
                        }
                     }
                  }
               }
            } catch (Exception e) {
               in.readerIndex(packetStart);
               throw e;
            }
         }
      }
   }

   private boolean validateServerboundHandshakePacket(ByteBuf in, int length) throws Exception {
      ProtocolRegistry registry = this.state.getProtocolRegistry(this.direction, ProtocolVersion.MINIMUM_VERSION);
      int index = in.readerIndex();
      int packetId = readRawVarInt21(in);
      if (index == in.readerIndex()) {
         return true;
      }

      int payloadLength = length - ProtocolUtils.varIntBytes(packetId);
      MinecraftPacket packet = registry.createPacket(packetId);
      if (packet == null) {
         throw UNKNOWN_PACKET;
      }

      int expectedMinLen = packet.decodeExpectedMinLength(in, this.direction, registry.version);
      int expectedMaxLen = packet.decodeExpectedMaxLength(in, this.direction, registry.version);
      if (expectedMaxLen != -1 && payloadLength > expectedMaxLen) {
         throw this.handleOverflow(packet, expectedMaxLen, payloadLength);
      }

      if (payloadLength < expectedMinLen) {
         throw this.handleUnderflow(packet, expectedMinLen, payloadLength);
      }

      in.readerIndex(index);
      return false;
   }

   public void exceptionCaught(ChannelHandlerContext ctx, Throwable cause) throws Exception {
      if (MinecraftDecoder.DEBUG) {
         LOGGER.atWarn().withThrowable(cause).log("Exception caught while decoding frame for {}", ctx.channel().remoteAddress());
      }

      super.exceptionCaught(ctx, cause);
   }

   private static int readRawVarInt21(ByteBuf buffer) {
      if (buffer.readableBytes() < 4) {
         return readRawVarintSmallBuf(buffer);
      }

      int wholeOrMore = buffer.getIntLE(buffer.readerIndex());
      int atStop = ~wholeOrMore & 8421504;
      if (atStop == 0) {
         throw VARINT_TOO_BIG;
      }

      int bitsToKeep = Integer.numberOfTrailingZeros(atStop) + 1;
      buffer.skipBytes(bitsToKeep >> 3);
      int preservedBytes = wholeOrMore & (atStop ^ atStop - 1);
      preservedBytes = preservedBytes & 8323199 | (preservedBytes & 32512) >> 1;
      return preservedBytes & 16383 | (preservedBytes & 1073676288) >> 2;
   }

   private static int readRawVarintSmallBuf(ByteBuf buffer) {
      if (!buffer.isReadable()) {
         return 0;
      } else {
         buffer.markReaderIndex();
         byte tmp = buffer.readByte();
         if (tmp >= 0) {
            return tmp;
         } else {
            int result = tmp & 127;
            if (!buffer.isReadable()) {
               buffer.resetReaderIndex();
               return 0;
            } else if ((tmp = buffer.readByte()) >= 0) {
               return result | tmp << 7;
            } else {
               result |= (tmp & 127) << 7;
               if (!buffer.isReadable()) {
                  buffer.resetReaderIndex();
                  return 0;
               } else {
                  return (tmp = buffer.readByte()) >= 0 ? result | tmp << 14 : result | (tmp & 127) << 14;
               }
            }
         }
      }
   }

   private Exception handleOverflow(MinecraftPacket packet, int expected, int actual) {
      return (Exception)(MinecraftDecoder.DEBUG
         ? new CorruptedFrameException("Packet sent for " + packet.getClass() + " was too big (expected " + expected + " bytes, got " + actual + " bytes)")
         : FRAME_DECODER_FAILED);
   }

   private Exception handleUnderflow(MinecraftPacket packet, int expected, int actual) {
      return (Exception)(MinecraftDecoder.DEBUG
         ? new CorruptedFrameException("Packet sent for " + packet.getClass() + " was too small (expected " + expected + " bytes, got " + actual + " bytes)")
         : FRAME_DECODER_FAILED);
   }

   public void setState(StateRegistry stateRegistry) {
      this.state = stateRegistry;
   }

   public void setPacketLimiter(PacketLimiter packetLimiter) {
      this.packetLimiter = packetLimiter;
   }
}
