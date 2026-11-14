/* METEUS: added to Velocity (GPLv3). */
package com.velocitypowered.proxy.protocol.netty;

import io.netty.buffer.ByteBufAllocator;
import io.netty.buffer.CompositeByteBuf;

/**
 * Backend packets the proxy relays untouched, received in one read and kept in order: one
 * component per packet (the frame's content, without its length). It travels the relay path as
 * a single message; the frame encoders on the player's connection write one frame per
 * component, the same bytes as when each packet was relayed on its own.
 */
public final class MeteusFrameBatch extends CompositeByteBuf {
  public MeteusFrameBatch(ByteBufAllocator alloc) {
    super(alloc, true, Integer.MAX_VALUE); // never merge components: they are the packet boundaries
  }
}
