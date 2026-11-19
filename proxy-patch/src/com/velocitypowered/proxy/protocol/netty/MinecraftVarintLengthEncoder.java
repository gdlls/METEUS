/* METEUS: Velocity (GPLv3) class, decompiled from velocity.jar 4.1.1 and changed as marked. */
package com.velocitypowered.proxy.protocol.netty;

import com.velocitypowered.natives.encryption.JavaVelocityCipher;
import com.velocitypowered.natives.util.Natives;
import com.velocitypowered.proxy.protocol.ProtocolUtils;
import io.netty.buffer.ByteBuf;
import io.netty.channel.ChannelHandlerContext;
import io.netty.channel.ChannelHandler.Sharable;
import io.netty.handler.codec.MessageToMessageEncoder;
import java.util.List;

@Sharable
public class MinecraftVarintLengthEncoder extends MessageToMessageEncoder<ByteBuf> {
   public static final MinecraftVarintLengthEncoder INSTANCE = new MinecraftVarintLengthEncoder();
   static final boolean IS_JAVA_CIPHER = Natives.cipher.get() == JavaVelocityCipher.FACTORY;

   private MinecraftVarintLengthEncoder() {
   }

   protected void encode(ChannelHandlerContext ctx, ByteBuf buf, List<Object> list) throws Exception {
      if (buf instanceof MeteusRelayRun) { // METEUS - already VarInt length-prefixed frames back to back
         list.add(buf.retain());
         return;
      }
      if (buf instanceof MeteusFrameBatch batch) { // METEUS - one frame per relayed packet
         for (int i = 0, size = batch.numComponents(); i < size; i++) {
            this.encodeOne(ctx, batch.component(i), list);
         }
         return;
      }
      this.encodeOne(ctx, buf, list);
   }

   private void encodeOne(ChannelHandlerContext ctx, ByteBuf buf, List<Object> list) {
      int length = buf.readableBytes();
      int varintLength = ProtocolUtils.varIntBytes(length);
      ByteBuf lenBuf = IS_JAVA_CIPHER ? ctx.alloc().heapBuffer(varintLength) : ctx.alloc().directBuffer(varintLength);
      ProtocolUtils.writeVarInt(lenBuf, length);
      list.add(lenBuf);
      list.add(buf.retain());
   }
}
