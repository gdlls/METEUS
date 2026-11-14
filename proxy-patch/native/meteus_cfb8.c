/*
 * METEUS: AES-128/CFB8 with AES-NI for the proxy's player connections on Windows (Velocity ships no native cipher
 * for Windows; the JDK's CFB8 runs one Java loop iteration per byte). Same cipher as the JDK's "AES/CFB8/NoPadding"
 * with the key as IV, which is what Minecraft uses. No C runtime: the caller allocates the context.
 *
 * Build: gcc -O2 -maes -msse4.1 -shared -nostdlib -Wl,--entry,DllMainEntry -o meteus-cfb8.dll meteus_cfb8.c -lkernel32
 */
#include <stdint.h>
#include <wmmintrin.h>
#include <smmintrin.h>

/* context: 11 round keys + the shift register, 16-byte aligned, 192 bytes */
typedef struct {
    __m128i rk[11];
    __m128i reg;
} meteus_cfb8;

static __m128i expand_step(__m128i k, __m128i g) {
    g = _mm_shuffle_epi32(g, 0xff);
    k = _mm_xor_si128(k, _mm_slli_si128(k, 4));
    k = _mm_xor_si128(k, _mm_slli_si128(k, 4));
    k = _mm_xor_si128(k, _mm_slli_si128(k, 4));
    return _mm_xor_si128(k, g);
}

__declspec(dllexport) int32_t meteus_cfb8_context_size(void) {
    return (int32_t) sizeof(meteus_cfb8);
}

__declspec(dllexport) void meteus_cfb8_init(meteus_cfb8 *ctx, const uint8_t *key) {
    __m128i *rk = ctx->rk;
    rk[0] = _mm_loadu_si128((const __m128i *) key);
    rk[1] = expand_step(rk[0], _mm_aeskeygenassist_si128(rk[0], 0x01));
    rk[2] = expand_step(rk[1], _mm_aeskeygenassist_si128(rk[1], 0x02));
    rk[3] = expand_step(rk[2], _mm_aeskeygenassist_si128(rk[2], 0x04));
    rk[4] = expand_step(rk[3], _mm_aeskeygenassist_si128(rk[3], 0x08));
    rk[5] = expand_step(rk[4], _mm_aeskeygenassist_si128(rk[4], 0x10));
    rk[6] = expand_step(rk[5], _mm_aeskeygenassist_si128(rk[5], 0x20));
    rk[7] = expand_step(rk[6], _mm_aeskeygenassist_si128(rk[6], 0x40));
    rk[8] = expand_step(rk[7], _mm_aeskeygenassist_si128(rk[7], 0x80));
    rk[9] = expand_step(rk[8], _mm_aeskeygenassist_si128(rk[8], 0x1b));
    rk[10] = expand_step(rk[9], _mm_aeskeygenassist_si128(rk[9], 0x36));
    ctx->reg = rk[0]; /* IV = key */
}

static inline uint8_t keystream(const __m128i *rk, __m128i r) {
    __m128i e = _mm_xor_si128(r, rk[0]);
    e = _mm_aesenc_si128(e, rk[1]);
    e = _mm_aesenc_si128(e, rk[2]);
    e = _mm_aesenc_si128(e, rk[3]);
    e = _mm_aesenc_si128(e, rk[4]);
    e = _mm_aesenc_si128(e, rk[5]);
    e = _mm_aesenc_si128(e, rk[6]);
    e = _mm_aesenc_si128(e, rk[7]);
    e = _mm_aesenc_si128(e, rk[8]);
    e = _mm_aesenc_si128(e, rk[9]);
    e = _mm_aesenclast_si128(e, rk[10]);
    return (uint8_t) _mm_cvtsi128_si32(e);
}

/* in place: c = p ^ E(reg)[0], reg = reg << 8 | c */
__declspec(dllexport) void meteus_cfb8_encrypt(meteus_cfb8 *ctx, uint8_t *buf, int64_t len) {
    const __m128i *rk = ctx->rk;
    __m128i r = ctx->reg;
    for (int64_t i = 0; i < len; i++) {
        const uint8_t c = (uint8_t) (buf[i] ^ keystream(rk, r));
        buf[i] = c;
        r = _mm_insert_epi8(_mm_srli_si128(r, 1), c, 15);
    }
    ctx->reg = r;
}

/* in place: p = c ^ E(reg)[0], reg = reg << 8 | c */
__declspec(dllexport) void meteus_cfb8_decrypt(meteus_cfb8 *ctx, uint8_t *buf, int64_t len) {
    const __m128i *rk = ctx->rk;
    __m128i r = ctx->reg;
    for (int64_t i = 0; i < len; i++) {
        const uint8_t c = buf[i];
        buf[i] = (uint8_t) (c ^ keystream(rk, r));
        r = _mm_insert_epi8(_mm_srli_si128(r, 1), c, 15);
    }
    ctx->reg = r;
}

/* DLL entry without the C runtime */
int __stdcall DllMainEntry(void *instance, uint32_t reason, void *reserved) {
    (void) instance;
    (void) reason;
    (void) reserved;
    return 1;
}
