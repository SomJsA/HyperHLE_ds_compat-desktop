// SPDX-License-Identifier: MPL-2.0
// Synchronous, little-endian. Rust validates the spans, active indices and
// input classes. The result is staged separately and never aliases input.
#include <cstdint>
#include <cstddef>
#include <cstring>
#if defined(__aarch64__)
#include <arm_neon.h>
#elif defined(__x86_64__)
#include <xmmintrin.h>
#endif
extern "C" uint32_t touchHLE_ds_skin_vectors_le(uint8_t *dst,
    const uint8_t *pos, uint32_t pos_stride, const uint8_t *wgt,
    uint32_t wgt_stride, const int8_t *idx, uint32_t idx_stride,
    const uint8_t *mat, uint32_t count, uint32_t normal) {
  // FPSCR cumulative exception bits. Preserve the common inexact result
  // (IXC, bit 4) and let the original handle IOC/DZC/OFC/UFC/IDC.
  constexpr uint32_t exceptional = 0x8f;
#if defined(__aarch64__)
  uint64_t fpcr, fpsr;
  asm volatile("mrs %0, fpcr" : "=r"(fpcr));
  asm volatile("mrs %0, fpsr" : "=r"(fpsr));
  uint64_t clear = 0;
  asm volatile("msr fpsr, %0" ::"r"(clear) : "memory");
  uint64_t standard = (fpcr & ~((3ULL << 22) | 0x9f00ULL)) | (3ULL << 24);
  asm volatile("msr fpcr, %0" ::"r"(standard) : "memory");
  for (unsigned i = 0; i < count; ++i) {
    float p[3];
    std::memcpy(p, pos + std::size_t(i)*pos_stride, sizeof(p));
    float32x4_t result = vdupq_n_f32(0);
    for (unsigned b = 0; b < 4; ++b) {
      float w;
      std::memcpy(&w, wgt + std::size_t(i)*wgt_stride + b*4, 4);
      uint32_t bits;
      std::memcpy(&bits, &w, 4);
      if (b && !(bits & 0x70000000))
        break;
      const uint8_t *m = mat + unsigned(idx[std::size_t(i)*idx_stride + b])*64;
      auto v = vmulq_n_f32(vreinterpretq_f32_u8(vld1q_u8(m + 0)), p[0]);
      v = vaddq_f32(v, vmulq_n_f32(vreinterpretq_f32_u8(vld1q_u8(m + 16)), p[1]));
      v = vaddq_f32(v, vmulq_n_f32(vreinterpretq_f32_u8(vld1q_u8(m + 32)), p[2]));
      if (!normal)
        v = vaddq_f32(v, vreinterpretq_f32_u8(vld1q_u8(m + 48)));
      auto weighted = vmulq_n_f32(v, w);
      result = b ? vaddq_f32(result, weighted) : weighted;
    }
    float out[4];
    vst1q_f32(out, result);
    std::memcpy(dst + 12 * i, out, 12);
  }
  uint64_t flags;
  asm volatile("mrs %0, fpsr" : "=r"(flags) :: "memory");
  asm volatile("msr fpcr, %0" ::"r"(fpcr));
  asm volatile("msr fpsr, %0" ::"r"(fpsr));
  return (uint32_t(flags) & 0x9f) | ((flags & exceptional) ? 0x80000000u : 0);
#elif defined(__x86_64__)
  const uint32_t saved = _mm_getcsr();
  _mm_setcsr(0x9fc0);
  for (uint32_t i = 0; i < count; ++i) {
    float p[3];
    std::memcpy(p, pos + std::size_t(i)*pos_stride, sizeof(p));
    const __m128 px = _mm_set1_ps(p[0]);
    const __m128 py = _mm_set1_ps(p[1]);
    const __m128 pz = _mm_set1_ps(p[2]);
    __m128 result = _mm_setzero_ps();
    for (unsigned b = 0; b < 4; ++b) {
      float w;
      std::memcpy(&w, wgt + std::size_t(i)*wgt_stride + b*4, 4);
      uint32_t bits;
      std::memcpy(&bits, &w, 4);
      if (b && !(bits & 0x70000000)) break;
      const uint8_t *m = mat + unsigned(idx[std::size_t(i)*idx_stride+b])*64;
      __m128 m0, m1, m2, m3;
      // Byte input alignment need not satisfy float/SIMD alignment.
      std::memcpy(&m0, m, 16); std::memcpy(&m1, m+16, 16);
      std::memcpy(&m2, m+32, 16);
      __m128 v = _mm_mul_ps(m0, px);
      v = _mm_add_ps(v, _mm_mul_ps(m1, py));
      v = _mm_add_ps(v, _mm_mul_ps(m2, pz));
      // The normal kernel omits the translation column entirely. Even
      // adding a zero vector would not preserve negative zero.
      if (!normal) {
        std::memcpy(&m3, m+48, 16);
        v = _mm_add_ps(v, m3);
      }
      const __m128 weighted = _mm_mul_ps(v, _mm_set1_ps(w));
      result = b ? _mm_add_ps(result, weighted) : weighted;
    }
    float four[4];
    _mm_storeu_ps(four, result);
    // x86-64 and the guest share little-endian IEEE 754 binary32.
    // The byte scratch buffer needs no alignment and never aliases inputs.
    std::memcpy(dst+12*i, four, 12);
  }
  const uint32_t status = _mm_getcsr() & 0x3f;
  _mm_setcsr(saved);
  const uint32_t arm = ((status & 1) ? 1 : 0) | ((status & 2) ? 0x80 : 0)
      | ((status & 4) ? 2 : 0) | ((status & 8) ? 4 : 0)
      | ((status & 16) ? 8 : 0) | ((status & 32) ? 16 : 0);
  return arm | ((arm & exceptional) ? 0x80000000u : 0);
#else
  return 0x80000000u;
#endif
}
