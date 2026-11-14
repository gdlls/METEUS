/* METEUS: added to Velocity (GPLv3). */
package com.velocitypowered.proxy.protocol.netty;

import io.netty.buffer.ByteBuf;
import io.netty.util.concurrent.FastThreadLocal;
import java.nio.ByteBuffer;
import java.security.MessageDigest;
import java.security.NoSuchAlgorithmException;
import java.util.LinkedHashMap;
import java.util.Map;

/**
 * Compressed frames by content.
 *
 * <p>Large packets the proxy relays are often the same bytes for many players: chunks of a lobby nobody builds in,
 * the same scoreboard or tab list for everyone on a server. Each player's connection compressed them again. Here a
 * packet of at least {@link #MIN_BYTES} is identified by the SHA-256 of its bytes; from the second time a content is
 * seen its compressed form is kept, and later connections copy it instead of compressing. Deflate is deterministic
 * for the same input and level, so the bytes are what compressing would give; the content is the key, so nothing can
 * go stale. Bounded LRU in 16 stripes. -Dmeteus.proxy.zcache=false switches it off, -Dmeteus.proxy.zcache.mb sizes it.</p>
 */
final class MeteusZCache {
  static final boolean ENABLED = !"false".equalsIgnoreCase(System.getProperty("meteus.proxy.zcache"));
  static final int MIN_BYTES = 1024;
  private static final long BUDGET = Long.getLong("meteus.proxy.zcache.mb", 128L) * 1024L * 1024L;
  private static final int STRIPES = 16;
  private static final int SEEN_PER_STRIPE = 4096;
  private static final Stripe[] TABLE = new Stripe[STRIPES];

  static {
    for (int i = 0; i < STRIPES; i++) {
      TABLE[i] = new Stripe(BUDGET / STRIPES);
    }
  }

  private static final FastThreadLocal<MessageDigest> SHA256 = new FastThreadLocal<>() {
    @Override
    protected MessageDigest initialValue() throws NoSuchAlgorithmException {
      return MessageDigest.getInstance("SHA-256");
    }
  };

  record Key(long a, long b, long c, long d, int length) {
  }

  private MeteusZCache() {
  }

  static Key key(ByteBuf msg) {
    MessageDigest digest = SHA256.get();
    int length = msg.readableBytes();
    if (msg.hasArray()) {
      digest.update(msg.array(), msg.arrayOffset() + msg.readerIndex(), length);
    } else {
      digest.update(msg.nioBuffer(msg.readerIndex(), length));
    }
    ByteBuffer hash = ByteBuffer.wrap(digest.digest());
    return new Key(hash.getLong(), hash.getLong(), hash.getLong(), hash.getLong(), length);
  }

  /** The kept compressed bytes for this content, or null. */
  static byte[] get(Key key) {
    Stripe stripe = TABLE[(int) (key.a & (STRIPES - 1))];
    synchronized (stripe) {
      return stripe.kept.get(key);
    }
  }

  /** Called with what compressing this content gave: kept from the second time the content is seen. */
  static void offer(Key key, ByteBuf compressed, int from, int to) {
    Stripe stripe = TABLE[(int) (key.a & (STRIPES - 1))];
    synchronized (stripe) {
      if (stripe.seen.remove(key) == null) {
        stripe.seen.put(key, Boolean.TRUE);
        return;
      }
      if (stripe.kept.containsKey(key)) {
        return;
      }
      byte[] bytes = new byte[to - from];
      compressed.getBytes(from, bytes);
      stripe.kept.put(key, bytes);
      stripe.bytes += bytes.length;
      while (stripe.bytes > stripe.budget && !stripe.kept.isEmpty()) {
        Map.Entry<Key, byte[]> eldest = stripe.kept.entrySet().iterator().next();
        stripe.bytes -= eldest.getValue().length;
        stripe.kept.remove(eldest.getKey());
      }
    }
  }

  private static final class Stripe {
    final long budget;
    long bytes;
    final LinkedHashMap<Key, byte[]> kept = new LinkedHashMap<>(256, 0.75f, true);
    final LinkedHashMap<Key, Boolean> seen = new LinkedHashMap<>(256, 0.75f, false) {
      @Override
      protected boolean removeEldestEntry(Map.Entry<Key, Boolean> eldest) {
        return this.size() > SEEN_PER_STRIPE;
      }
    };

    Stripe(long budget) {
      this.budget = budget;
    }
  }
}
