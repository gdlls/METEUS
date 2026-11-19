import java.lang.reflect.Array;
import java.lang.reflect.Constructor;
import java.lang.reflect.Method;
import java.net.URL;
import java.net.URLClassLoader;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;
import java.util.Random;
import javax.crypto.spec.SecretKeySpec;

/**
 * The patched proxy frames, compresses and encrypts exactly like Velocity 4.1.1.
 *
 * <pre>java proxy-patch/test/ProxyWireCheck.java vendor/proxy/velocity.jar vendor/proxy/velocity-meteus.jar</pre>
 *
 * Each jar is loaded in its own class loader. The same packet payloads go to a player's outbound pipeline (the
 * compression encoder, or the length encoder when compression is off, then the cipher encoder): one write per packet
 * into the original, and into the patched one partly as relay batches (MeteusFrameBatch, what its decoder hands on),
 * flushed at the same points. The bytes on the wire must be identical, including repeated large packets that the
 * patched compressor takes from its cache. Exit code 0 = identical.
 */
public final class ProxyWireCheck {
    private final ClassLoader loader;
    private final boolean patched;

    private ProxyWireCheck(final Path jar, final boolean patched) throws Exception {
        this.loader = new URLClassLoader(new URL[] {jar.toUri().toURL()}, ClassLoader.getPlatformClassLoader());
        this.patched = patched;
    }

    private Class<?> type(final String name) throws ClassNotFoundException {
        return Class.forName(name, true, this.loader);
    }

    private Object nativeFactory(final String field) throws Exception {
        final Object loaderObj = this.type("com.velocitypowered.natives.util.Natives").getField(field).get(null);
        return this.type("java.util.function.Supplier").getMethod("get").invoke(loaderObj);
    }

    private Object buffer(final byte[] bytes, final boolean direct) throws Exception {
        if (!direct) {
            return this.type("io.netty.buffer.Unpooled").getMethod("wrappedBuffer", byte[].class).invoke(null, (Object) bytes.clone());
        }
        final Object buf = this.type("io.netty.buffer.Unpooled").getMethod("directBuffer", int.class).invoke(null, bytes.length);
        buf.getClass().getMethod("writeBytes", byte[].class).invoke(buf, (Object) bytes);
        return buf;
    }

    /** Decrypts ciphertext through Velocity's MinecraftCipherDecoder (exercises forDecryption on both stock and patched). */
    private byte[] decrypt(final byte[] ciphertext, final byte[] key, final int chunkSize) throws Exception {
        final Object cipherFactory = this.nativeFactory("cipher");
        final Object cipher = this.type("com.velocitypowered.natives.encryption.VelocityCipherFactory")
            .getMethod("forDecryption", javax.crypto.SecretKey.class)
            .invoke(cipherFactory, new SecretKeySpec(key, "AES"));
        final Class<?> cipherType = this.type("com.velocitypowered.natives.encryption.VelocityCipher");
        final Object decoder = this.type("com.velocitypowered.proxy.protocol.netty.MinecraftCipherDecoder")
            .getConstructor(cipherType).newInstance(cipher);
        final Class<?> handlerType = this.type("io.netty.channel.ChannelHandler");
        final Object array = Array.newInstance(handlerType, 1);
        Array.set(array, 0, decoder);
        final Class<?> embedded = this.type("io.netty.channel.embedded.EmbeddedChannel");
        final Object channel = embedded.getConstructor(array.getClass()).newInstance(array);
        final Method writeInbound = embedded.getMethod("writeInbound", Object[].class);
        final Method readInbound = embedded.getMethod("readInbound");
        final Method checkException = embedded.getMethod("checkException");
        for (int pos = 0; pos < ciphertext.length; pos += chunkSize) {
            final int len = Math.min(chunkSize, ciphertext.length - pos);
            final byte[] piece = Arrays.copyOfRange(ciphertext, pos, pos + len);
            writeInbound.invoke(channel, (Object) new Object[] {this.buffer(piece, (pos & 1) == 0)});
        }
        checkException.invoke(channel);
        final java.io.ByteArrayOutputStream out = new java.io.ByteArrayOutputStream();
        final Class<?> byteBufType = this.type("io.netty.buffer.ByteBuf");
        final Method readable = byteBufType.getMethod("readableBytes");
        final Method readBytes = byteBufType.getMethod("readBytes", byte[].class);
        final Method release = byteBufType.getMethod("release");
        Object buf;
        while ((buf = readInbound.invoke(channel)) != null) {
            final byte[] bytes = new byte[(int) readable.invoke(buf)];
            readBytes.invoke(buf, (Object) bytes);
            release.invoke(buf);
            out.write(bytes);
        }
        return out.toByteArray();
    }

    /** Builds the player's outbound pipeline and returns the wire bytes of the given writes. */
    private byte[] run(final List<byte[]> payloads, final List<int[]> batches, final boolean[] flushAfter,
                       final int threshold, final byte[] key) throws Exception {
        final List<Object> handlers = new ArrayList<>();
        final Object cipherFactory = this.nativeFactory("cipher");
        final Object cipher = this.type("com.velocitypowered.natives.encryption.VelocityCipherFactory").getMethod("forEncryption", javax.crypto.SecretKey.class)
            .invoke(cipherFactory, new SecretKeySpec(key, "AES"));
        final Class<?> cipherType = this.type("com.velocitypowered.natives.encryption.VelocityCipher");
        handlers.add(this.type("com.velocitypowered.proxy.protocol.netty.MinecraftCipherEncoder").getConstructor(cipherType).newInstance(cipher));
        if (threshold >= 0) {
            final Object compressFactory = this.nativeFactory("compress");
            final Object compressor = this.type("com.velocitypowered.natives.compression.VelocityCompressorFactory").getMethod("create", int.class).invoke(compressFactory, 2);
            final Class<?> compressorType = this.type("com.velocitypowered.natives.compression.VelocityCompressor");
            handlers.add(this.type("com.velocitypowered.proxy.protocol.netty.MinecraftCompressorAndLengthEncoder")
                .getConstructor(int.class, compressorType).newInstance(threshold, compressor));
        } else {
            handlers.add(this.type("com.velocitypowered.proxy.protocol.netty.MinecraftVarintLengthEncoder").getField("INSTANCE").get(null));
        }
        final Class<?> handlerType = this.type("io.netty.channel.ChannelHandler");
        final Object array = Array.newInstance(handlerType, handlers.size());
        for (int i = 0; i < handlers.size(); i++) {
            Array.set(array, i, handlers.get(i));
        }
        final Class<?> embedded = this.type("io.netty.channel.embedded.EmbeddedChannel");
        final Object channel = embedded.getConstructor(array.getClass()).newInstance(array);
        final Method write = embedded.getMethod("write", Object.class);
        final Method flush = embedded.getMethod("flush");
        final Method readOutbound = embedded.getMethod("readOutbound");
        final Method checkException = embedded.getMethod("checkException");

        int next = 0;
        int batchIndex = 0;
        while (next < payloads.size()) {
            final int[] batch = this.patched && batchIndex < batches.size() && batches.get(batchIndex)[0] == next ? batches.get(batchIndex++) : null;
            int last;
            if (batch != null) {
                final Class<?> byteBuf = this.type("io.netty.buffer.ByteBuf");
                if ((batchIndex & 1) == 0) {
                    // Exercise MeteusRelayRun: contiguous [VarInt len][payload] slice (what MinecraftVarintFrameDecoder emits)
                    final java.io.ByteArrayOutputStream runBytes = new java.io.ByteArrayOutputStream();
                    for (int i = batch[0]; i <= batch[1]; i++) {
                        final byte[] payload = payloads.get(i);
                        int len = payload.length;
                        while ((len & -128) != 0) {
                            runBytes.write((len & 127) | 128);
                            len >>>= 7;
                        }
                        runBytes.write(len);
                        runBytes.write(payload);
                    }
                    final Object raw = this.buffer(runBytes.toByteArray(), (batchIndex & 2) == 0);
                    final Constructor<?> runCtor = this.type("com.velocitypowered.proxy.protocol.netty.MeteusRelayRun").getDeclaredConstructor(byteBuf);
                    runCtor.setAccessible(true);
                    write.invoke(channel, runCtor.newInstance(raw));
                } else {
                    final Class<?> allocType = this.type("io.netty.buffer.ByteBufAllocator");
                    final Object alloc = allocType.getField("DEFAULT").get(null);
                    final Object frames = this.type("com.velocitypowered.proxy.protocol.netty.MeteusFrameBatch").getConstructor(allocType).newInstance(alloc);
                    final Method add = frames.getClass().getMethod("addComponent", boolean.class, byteBuf);
                    for (int i = batch[0]; i <= batch[1]; i++) {
                        add.invoke(frames, true, this.buffer(payloads.get(i), (i & 1) == 0));
                    }
                    write.invoke(channel, frames);
                }
                last = batch[1];
            } else {
                if (batchIndex < batches.size() && batches.get(batchIndex)[0] == next) {
                    batchIndex++; // the original writes the batch's packets one by one
                }
                write.invoke(channel, this.buffer(payloads.get(next), (next & 1) == 0));
                last = next;
            }
            boolean flushNow = false;
            for (int i = next; i <= last; i++) {
                flushNow |= flushAfter[i];
            }
            if (flushNow) {
                flush.invoke(channel);
            }
            next = last + 1;
        }
        flush.invoke(channel);
        checkException.invoke(channel);
        final java.io.ByteArrayOutputStream out = new java.io.ByteArrayOutputStream();
        final Class<?> byteBufType = this.type("io.netty.buffer.ByteBuf");
        final Method readable = byteBufType.getMethod("readableBytes");
        final Method readBytes = byteBufType.getMethod("readBytes", byte[].class);
        final Method release = byteBufType.getMethod("release");
        Object buf;
        while ((buf = readOutbound.invoke(channel)) != null) {
            final byte[] bytes = new byte[(int) readable.invoke(buf)];
            readBytes.invoke(buf, (Object) bytes);
            release.invoke(buf);
            out.write(bytes);
        }
        return out.toByteArray();
    }

    public static void main(final String[] args) throws Exception {
        final ProxyWireCheck stock = new ProxyWireCheck(Path.of(args[0]), false);
        final ProxyWireCheck patched = new ProxyWireCheck(Path.of(args[1]), true);
        for (final ProxyWireCheck side : new ProxyWireCheck[] {stock, patched}) {
            final Object cipherLoader = side.type("com.velocitypowered.natives.util.Natives").getField("cipher").get(null);
            System.out.println((side.patched ? "patched" : "stock") + " cipher: " + cipherLoader.getClass().getMethod("getLoadedVariant").invoke(cipherLoader));
        }
        int failures = 0;
        for (int seed = 1; seed <= 12; seed++) {
            final Random random = new Random(seed);
            final List<byte[]> repeated = new ArrayList<>();
            for (int i = 0; i < 4; i++) {
                final byte[] big = new byte[1024 + random.nextInt(20000)];
                for (int j = 0; j < big.length; j++) {
                    big[j] = (byte) (random.nextInt(8) == 0 ? random.nextInt() : j / 37); // compressible
                }
                repeated.add(big);
            }
            final List<byte[]> payloads = new ArrayList<>();
            final int count = 400 + random.nextInt(400);
            for (int i = 0; i < count; i++) {
                final int kind = random.nextInt(10);
                final byte[] payload;
                if (kind < 6) {
                    payload = new byte[1 + random.nextInt(120)];
                } else if (kind < 8) {
                    payload = new byte[200 + random.nextInt(900)];
                } else if (kind < 9) {
                    payload = repeated.get(random.nextInt(repeated.size()));
                    payloads.add(payload);
                    continue;
                } else {
                    payload = new byte[1024 + random.nextInt(8000)];
                }
                random.nextBytes(payload);
                if (kind >= 6) {
                    for (int j = 0; j < payload.length; j += 3) {
                        payload[j] = 0; // partly compressible
                    }
                }
                payloads.add(payload);
            }
            final List<int[]> batches = new ArrayList<>();
            for (int i = 0; i < count; ) {
                final int length = 1 + random.nextInt(40);
                if (random.nextBoolean() && i + length <= count) {
                    batches.add(new int[] {i, i + length - 1});
                }
                i += length;
            }
            final boolean[] flushAfter = new boolean[count];
            for (int i = 0; i < count; i++) {
                flushAfter[i] = random.nextInt(25) == 0;
            }
            final byte[] key = new byte[16];
            random.nextBytes(key);
            for (final int threshold : new int[] {256, -1}) {
                final byte[] expected = stock.run(payloads, batches, flushAfter, threshold, key);
                final byte[] actual = patched.run(payloads, batches, flushAfter, threshold, key);
                final byte[] decExpected = stock.decrypt(expected, key, 173 + seed * 19);
                final byte[] decActual = patched.decrypt(actual, key, 173 + seed * 19);
                final boolean same = Arrays.equals(expected, actual) && Arrays.equals(decExpected, decActual);
                System.out.printf("seed %2d threshold %4d: %d packets, %d batches, %d bytes -> %s%n", seed, threshold, count, batches.size(), expected.length, same ? "same" : "DIFFERENT");
                if (!same) {
                    failures++;
                }
            }
        }
        System.out.println(failures == 0 ? "PASS proxy wire: identical bytes" : "FAIL proxy wire: " + failures + " runs differ");
        System.exit(failures == 0 ? 0 : 1);
    }
}
