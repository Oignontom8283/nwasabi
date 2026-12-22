// The Epsilon kernel system calls that the KhiCAS launcher uses and that the EADK does not expose: written by hand with `svc`.
// They serve the test applications; a real calculator offers them to any application linked to the extended EADK.
#include <stdint.h>

// Shift and alpha state: 0 nothing, 1 shift, 2 alpha, 4 alpha locked (3 and 5: shift with alpha).
static inline uint32_t svc_shift_alpha(void) {
  register uint32_t r0 __asm__("r0");
  __asm__ volatile("svc #28" : "=r"(r0) : : "memory");
  return r0;
}

static inline void svc_set_shift_alpha(uint32_t status) {
  register uint32_t r0 __asm__("r0") = status;
  __asm__ volatile("svc #26" : "+r"(r0) : : "memory");
}

// Erases a sector of the external flash; returns 1 if done, 0 if the kernel refuses (firmware, installed applications).
static inline uint32_t svc_flash_erase(uint32_t sector) {
  register uint32_t r0 __asm__("r0") = sector;
  register uint32_t r1 __asm__("r1") = 1;
  __asm__ volatile("svc #30" : "+r"(r0) : "r"(r1) : "memory");
  return r0 & 0xff;
}

// Programs the external flash (bits only go to 0); returns 1 if done, 0 if the kernel refuses.
static inline uint32_t svc_flash_write(void *destination, const void *source, uint32_t length) {
  register uint32_t r0 __asm__("r0") = (uint32_t)destination;
  register uint32_t r1 __asm__("r1") = (uint32_t)source;
  register uint32_t r2 __asm__("r2") = length;
  register uint32_t r3 __asm__("r3") = 1;
  __asm__ volatile("svc #32" : "+r"(r0) : "r"(r1), "r"(r2), "r"(r3) : "memory");
  return r0 & 0xff;
}
