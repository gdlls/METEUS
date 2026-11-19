/* METEUS: added to Velocity (GPLv3). */
package com.velocitypowered.proxy.protocol.netty;

import io.netty.buffer.ByteBuf;
import io.netty.buffer.WrappedByteBuf;

/**
 * A contiguous slice of raw length-prefixed backend packets that Velocity does not interpret
 * (VarInt length + payload, back to back). Emitted by {@link MinecraftVarintFrameDecoder} on the
 * backend connection during PLAY and passed untouched through {@link MinecraftDecoder} and
 * {@code BackendPlaySessionHandler} straight to the player's outbound framer, avoiding per-packet
 * ByteBuf slices, DirectByteBuffer wrappers, CompositeByteBuf entries, and pipeline calls.
 */
final class MeteusRelayRun extends WrappedByteBuf {
  MeteusRelayRun(ByteBuf slice) {
    super(slice);
  }
}
