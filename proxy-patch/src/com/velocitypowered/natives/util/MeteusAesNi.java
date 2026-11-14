/* METEUS: added to Velocity (GPLv3). */
package com.velocitypowered.natives.util;

import com.google.common.base.Preconditions;
import com.velocitypowered.natives.encryption.VelocityCipher;
import com.velocitypowered.natives.encryption.VelocityCipherFactory;
import io.netty.buffer.ByteBuf;
import java.lang.foreign.Arena;
import java.lang.foreign.FunctionDescriptor;
import java.lang.foreign.Linker;
import java.lang.foreign.MemorySegment;
import java.lang.foreign.SymbolLookup;
import java.lang.foreign.ValueLayout;
import java.lang.invoke.MethodHandle;
import java.nio.ByteBuffer;
import java.security.GeneralSecurityException;
import java.util.Arrays;
import java.util.Random;
import javax.crypto.SecretKey;
import javax.crypto.spec.IvParameterSpec;
import javax.crypto.spec.SecretKeySpec;

/**
 * AES-128/CFB8 through AES-NI (proxy-patch/native/meteus_cfb8.c) on Windows x86_64, where Velocity has no native
 * cipher and the JDK's CFB8 is about half as fast. Same cipher as {@code JavaVelocityCipher} ("AES/CFB8/NoPadding",
 * the key as IV). Velocity picks it before the Java cipher when {@link #setup()} succeeds; setup loads the library
 * and compares it with the JDK cipher on random data (whole and in pieces, both directions) and fails - leaving the
 * Java cipher in use - on any difference. -Dmeteus.proxy.nativeCipher=false skips it.
 */
public final class MeteusAesNi {
  static final String RESOURCE = "/windows_x86_64/meteus-cfb8.dll";

  private static MethodHandle init;
  private static MethodHandle encrypt;
  private static MethodHandle decrypt;
  private static long contextSize;

  private MeteusAesNi() {
  }

  static boolean possiblyAvailable() {
    String os = System.getProperty("os.name", "").toLowerCase(java.util.Locale.ROOT);
    String arch = System.getProperty("os.arch", "").toLowerCase(java.util.Locale.ROOT);
    return !"false".equalsIgnoreCase(System.getProperty("meteus.proxy.nativeCipher"))
      && os.startsWith("windows") && (arch.equals("amd64") || arch.equals("x86_64"));
  }

  /** After Natives loaded the library: binds the functions and checks them against the JDK. Throws on failure. */
  static void setup() {
    try {
      Linker linker = Linker.nativeLinker();
      SymbolLookup lookup = SymbolLookup.loaderLookup();
      MethodHandle size = linker.downcallHandle(lookup.find("meteus_cfb8_context_size").orElseThrow(),
          FunctionDescriptor.of(ValueLayout.JAVA_INT));
      contextSize = (int) size.invokeExact();
      init = linker.downcallHandle(lookup.find("meteus_cfb8_init").orElseThrow(),
          FunctionDescriptor.ofVoid(ValueLayout.ADDRESS, ValueLayout.ADDRESS));
      // critical: short calls without a thread state transition; heap segments allowed (heap buffers in place)
      Linker.Option critical = Linker.Option.critical(true);
      encrypt = linker.downcallHandle(lookup.find("meteus_cfb8_encrypt").orElseThrow(),
          FunctionDescriptor.ofVoid(ValueLayout.ADDRESS, ValueLayout.ADDRESS, ValueLayout.JAVA_LONG), critical);
      decrypt = linker.downcallHandle(lookup.find("meteus_cfb8_decrypt").orElseThrow(),
          FunctionDescriptor.ofVoid(ValueLayout.ADDRESS, ValueLayout.ADDRESS, ValueLayout.JAVA_LONG), critical);
      selfTest();
    } catch (RuntimeException | Error e) {
      throw e;
    } catch (Throwable t) {
      throw new IllegalStateException("AES-NI cipher setup failed", t);
    }
  }

  private static void selfTest() throws GeneralSecurityException {
    Random random = new Random(0x4d455445L);
    for (int round = 0; round < 32; round++) {
      byte[] key = new byte[16];
      random.nextBytes(key);
      byte[] plain = new byte[1 + random.nextInt(9000)];
      random.nextBytes(plain);
      javax.crypto.Cipher jdk = javax.crypto.Cipher.getInstance("AES/CFB8/NoPadding");
      jdk.init(javax.crypto.Cipher.ENCRYPT_MODE, new SecretKeySpec(key, "AES"), new IvParameterSpec(key));
      byte[] expected = jdk.doFinal(plain);
      AesNiCipher enc = new AesNiCipher(true, new SecretKeySpec(key, "AES"));
      byte[] actual = plain.clone();
      int done = 0;
      while (done < actual.length) { // in pieces: the register carries over between calls
        int piece = Math.min(actual.length - done, 1 + random.nextInt(700));
        enc.processSegment(MemorySegment.ofArray(actual).asSlice(done, piece));
        done += piece;
      }
      if (!Arrays.equals(expected, actual)) {
        throw new IllegalStateException("AES-NI CFB8 encryption differs from the JDK");
      }
      AesNiCipher dec = new AesNiCipher(false, new SecretKeySpec(key, "AES"));
      dec.processSegment(MemorySegment.ofArray(actual));
      if (!Arrays.equals(plain, actual)) {
        throw new IllegalStateException("AES-NI CFB8 decryption differs from the JDK");
      }
    }
  }

  public static final VelocityCipherFactory FACTORY = new VelocityCipherFactory() {
    @Override
    public VelocityCipher forEncryption(SecretKey key) {
      return new AesNiCipher(true, key);
    }

    @Override
    public VelocityCipher forDecryption(SecretKey key) {
      return new AesNiCipher(false, key);
    }
  };

  static final class AesNiCipher implements VelocityCipher {
    private final MemorySegment context;
    private final MethodHandle process;
    private boolean disposed;

    AesNiCipher(boolean encrypt, SecretKey key) {
      byte[] raw = key.getEncoded();
      Preconditions.checkArgument(raw.length == 16, "AES-128 key expected");
      this.context = Arena.ofAuto().allocate(contextSize, 16);
      try (Arena temp = Arena.ofConfined()) {
        MemorySegment keySegment = temp.allocate(16);
        MemorySegment.copy(raw, 0, keySegment, ValueLayout.JAVA_BYTE, 0, 16);
        init.invokeExact(this.context, keySegment);
      } catch (RuntimeException | Error e) {
        throw e;
      } catch (Throwable t) {
        throw new IllegalStateException(t);
      }
      this.process = encrypt ? MeteusAesNi.encrypt : MeteusAesNi.decrypt;
    }

    @Override
    public void process(ByteBuf source) {
      Preconditions.checkState(!this.disposed, "Object already disposed");
      int length = source.readableBytes();
      if (length == 0) {
        return;
      }
      int index = source.readerIndex();
      if (source.hasMemoryAddress()) {
        this.processSegment(MemorySegment.ofAddress(source.memoryAddress() + index).reinterpret(length));
      } else if (source.hasArray()) {
        this.processSegment(MemorySegment.ofArray(source.array()).asSlice(source.arrayOffset() + index, length));
      } else {
        for (ByteBuffer piece : source.nioBuffers(index, length)) { // in order: the stream continues across pieces
          this.processSegment(MemorySegment.ofBuffer(piece));
        }
      }
    }

    void processSegment(MemorySegment segment) {
      try {
        this.process.invokeExact(this.context, segment, segment.byteSize());
      } catch (RuntimeException | Error e) {
        throw e;
      } catch (Throwable t) {
        throw new IllegalStateException(t);
      }
    }

    @Override
    public void close() {
      this.disposed = true;
    }

    @Override
    public BufferPreference preferredBufferType() {
      return BufferPreference.DIRECT_PREFERRED; // works in place on heap and direct buffers alike
    }
  }
}
