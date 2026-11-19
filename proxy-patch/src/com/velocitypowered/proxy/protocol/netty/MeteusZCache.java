/* METEUS: added to Velocity (GPLv3). */
package com.velocitypowered.proxy.protocol.netty;

import io.netty.buffer.ByteBuf;
import io.netty.util.concurrent.FastThreadLocal;
import java.security.DigestException;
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

  // Reusable per-event-loop scratch buffers: calling MessageDigest#update(ByteBuffer) on a direct Netty
  // ByteBuf allocates a DirectByteBuffer slice plus a temporary 4 KB array inside MessageDigestSpi.
  private static final FastThreadLocal<byte[]> SCRATCH = new FastThreadLocal<>() {
    @Override
    protected byte[] initialValue() {
      return new byte[8192];
    }
  };

  private static final FastThreadLocal<byte[]> HASH_OUT = new FastThreadLocal<>() {
    @Override
    protected byte[] initialValue() {
      return new byte[32];
    }
  };

  record Key(long a, long b, long c, long d, int length) {
  }

  private MeteusZCache() {
  }

  static Key key(ByteBuf msg) {
    MessageDigest digest = SHA256.get();
    digest.reset();
    int length = msg.readableBytes();
    int pos = msg.readerIndex();
    if (msg.hasArray()) {
      digest.update(msg.array(), msg.arrayOffset() + pos, length);
    } else {
      byte[] tmp = SCRATCH.get();
      int remaining = length;
      while (remaining > 0) {
        int chunk = Math.min(remaining, tmp.length);
        msg.getBytes(pos, tmp, 0, chunk);
        digest.update(tmp, 0, chunk);
        pos += chunk;
        remaining -= chunk;
      }
    }
    byte[] h = HASH_OUT.get();
    try {
      digest.digest(h, 0, 32);
    } catch (DigestException e) {
      h = digest.digest();
    }
    return new Key(readLongBE(h, 0), readLongBE(h, 8), readLongBE(h, 16), readLongBE(h, 24), length);
  }

  private static long readLongBE(byte[] b, int off) {
    return ((long) (b[off] & 0xFF) << 56)
        | ((long) (b[off + 1] & 0xFF) << 48)
        | ((long) (b[off + 2] & 0xFF) << 40)
        | ((long) (b[off + 3] & 0xFF) << 32)
        | ((long) (b[off + 4] & 0xFF) << 24)
        | ((long) (b[off + 5] & 0xFF) << 16)
        | ((long) (b[off + 6] & 0xFF) << 8)
        | ((long) (b[off + 7] & 0xFF));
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
