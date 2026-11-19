/*
 * Copyright (C) 2018-2023 Velocity Contributors
 *
 * This program is free software: you can redistribute it and/or modify
 * it under the terms of the GNU General Public License as published by
 * the Free Software Foundation, either version 3 of the License, or
 * (at your option) any later version.
 *
 * METEUS: same frames as Velocity's MessageToByteEncoder version, written back to back
 * into one buffer per flush instead of one buffer, outbound-buffer entry and downstream pass
 * per packet (see the class comment).
 */

package com.velocitypowered.proxy.protocol.netty;

import com.velocitypowered.natives.compression.VelocityCompressor;
import com.velocitypowered.natives.util.MoreByteBufUtils;
import com.velocitypowered.proxy.protocol.ProtocolUtils;
import io.netty.buffer.ByteBuf;
import io.netty.channel.ChannelFutureListener;
import io.netty.channel.ChannelHandlerContext;
import io.netty.channel.ChannelOutboundHandlerAdapter;
import io.netty.channel.ChannelPromise;
import io.netty.handler.codec.EncoderException;
import io.netty.util.concurrent.PromiseNotifier;
import java.util.zip.DataFormatException;

/**
 * Frames (and compresses, above the threshold) each packet written to a connection.
 *
 * <p>The proxy relays most packets one by one, so a player's connection sees thousands of
 * small writes per second. Velocity's encoder allocated an output buffer for each, and each
 * then went through the rest of the pipeline and took its own outbound-buffer entry. Here the
 * frames of all writes until the next flush are appended to one buffer that is handed on at
 * the flush (or once it is large), with the promises of those writes completed when that
 * buffer is written. Each frame's bytes, and their order, are exactly what the per-packet
 * encoder produced.
 */
public class MinecraftCompressorAndLengthEncoder extends ChannelOutboundHandlerAdapter {

  private static final boolean BATCHED = !"false".equalsIgnoreCase(System.getProperty("meteus.proxy.collect"));
  private static final int HAND_ON_BYTES = 256 * 1024;

  private int threshold;
  private final VelocityCompressor compressor;
  private ByteBuf pending;
  private ChannelPromise pendingPromise; // for writes with a real promise
  private boolean pendingVoid; // writes with the void promise are part of pending

  public MinecraftCompressorAndLengthEncoder(int threshold, VelocityCompressor compressor) {
    this.threshold = threshold;
    this.compressor = compressor;
  }

  @Override
  public void write(ChannelHandlerContext ctx, Object msg, ChannelPromise promise) throws Exception {
    if (!(msg instanceof ByteBuf buf)) {
      this.handOn(ctx);
      ctx.write(msg, promise);
      return;
    }
    if (!BATCHED) {
      ByteBuf out = this.allocate(ctx, buf.readableBytes());
      try {
        this.encodeFrames(ctx, buf, out);
      } catch (Throwable t) {
        out.release();
        buf.release();
        throw t instanceof EncoderException e ? e : new EncoderException(t);
      }
      buf.release();
      ctx.write(out, promise);
      return;
    }
    ByteBuf out = this.pending;
    if (out == null) {
      out = this.pending = this.allocate(ctx, Math.max(8192, buf.readableBytes() + 8));
    }
    int mark = out.writerIndex();
    try {
      this.encodeFrames(ctx, buf, out);
    } catch (Throwable t) {
      out.writerIndex(mark);
      throw t instanceof EncoderException e ? e : new EncoderException(t);
    } finally {
      buf.release();
    }
    if (promise.isVoid()) {
      this.pendingVoid = true;
    } else {
      ChannelPromise combined = this.pendingPromise;
      if (combined == null) {
        combined = this.pendingPromise = ctx.newPromise();
      }
      combined.addListener(new PromiseNotifier<>(promise));
    }
    if (out.readableBytes() >= HAND_ON_BYTES) {
      this.handOn(ctx);
    }
  }

  @Override
  public void flush(ChannelHandlerContext ctx) throws Exception {
    this.handOn(ctx);
    ctx.flush();
  }

  private void handOn(ChannelHandlerContext ctx) {
    ByteBuf out = this.pending;
    if (out == null) {
      return;
    }
    this.pending = null;
    ChannelPromise combined = this.pendingPromise;
    this.pendingPromise = null;
    boolean anyVoid = this.pendingVoid;
    this.pendingVoid = false;
    if (!out.isReadable()) {
      out.release();
      if (combined != null) {
        combined.setSuccess();
      }
      return;
    }
    if (combined == null) {
      ctx.write(out, ctx.voidPromise());
    } else {
      if (anyVoid) {
        // failures of void-promise writes are reported like their own writes would have been
        combined.addListener(ChannelFutureListener.FIRE_EXCEPTION_ON_FAILURE);
      }
      ctx.write(out, combined);
    }
  }

  private ByteBuf allocate(ChannelHandlerContext ctx, int size) {
    return MoreByteBufUtils.preferredBuffer(ctx.alloc(), this.compressor, size);
  }

  // A batch or contiguous run of relayed packets is written as one frame per packet.
  private void encodeFrames(ChannelHandlerContext ctx, ByteBuf msg, ByteBuf out) throws DataFormatException {
    if (msg instanceof MeteusRelayRun run) {
      while (run.isReadable()) {
        int uncompressed = ProtocolUtils.readVarInt(run);
        int payloadStart = run.readerIndex();
        if (uncompressed < this.threshold) {
          out.ensureWritable(uncompressed + 1 + ProtocolUtils.varIntBytes(uncompressed + 1));
          ProtocolUtils.writeVarInt(out, uncompressed + 1);
          out.writeByte(0);
          out.writeBytes(run, payloadStart, uncompressed);
        } else {
          this.encodeFrame(ctx, run.slice(payloadStart, uncompressed), out);
        }
        run.readerIndex(payloadStart + uncompressed);
      }
      return;
    }
    if (msg instanceof MeteusFrameBatch batch) {
      for (int i = 0, size = batch.numComponents(); i < size; i++) {
        this.encodeFrame(ctx, batch.component(i), out);
      }
      return;
    }
    this.encodeFrame(ctx, msg, out);
  }

  // Velocity's frame: VarInt(length + 1), 0, data below the threshold; otherwise a 3-byte
  // (21-bit) length, VarInt(uncompressed length), deflated data.
  private void encodeFrame(ChannelHandlerContext ctx, ByteBuf msg, ByteBuf out) throws DataFormatException {
    int uncompressed = msg.readableBytes();
    if (uncompressed < this.threshold) {
      out.ensureWritable(uncompressed + 1 + ProtocolUtils.varIntBytes(uncompressed + 1));
      ProtocolUtils.writeVarInt(out, uncompressed + 1);
      out.writeByte(0);
      out.writeBytes(msg);
      return;
    }
    int frameStart = out.writerIndex();
    out.writeMedium(0);
    ProtocolUtils.writeVarInt(out, uncompressed);
    // METEUS start - a content compressed for another connection is copied (MeteusZCache)
    MeteusZCache.Key key = MeteusZCache.ENABLED && uncompressed >= MeteusZCache.MIN_BYTES ? MeteusZCache.key(msg) : null;
    byte[] kept = key != null ? MeteusZCache.get(key) : null;
    int startCompressed = out.writerIndex();
    if (kept != null) {
      out.writeBytes(kept);
    } else {
      ByteBuf compatibleIn = MoreByteBufUtils.ensureCompatible(ctx.alloc(), this.compressor, msg);
      try {
        this.compressor.deflate(compatibleIn, out);
      } finally {
        compatibleIn.release();
      }
      if (key != null) {
        MeteusZCache.offer(key, out, startCompressed, out.writerIndex());
      }
    }
    // METEUS end
    int compressedLength = out.writerIndex() - startCompressed;
    if (compressedLength >= 2097152) {
      throw new DataFormatException("The server sent a very large (over 2MiB compressed) packet.");
    }
    int packetLength = out.writerIndex() - frameStart - 3;
    out.setMedium(frameStart, ProtocolUtils.encode21BitVarInt(packetLength));
  }

  @Override
  public void handlerRemoved(ChannelHandlerContext ctx) throws Exception {
    // frames already encoded with this handler's settings still go out, in order
    this.handOn(ctx);
    this.compressor.close();
  }

  public void setThreshold(int threshold) {
    this.threshold = threshold;
  }
}
