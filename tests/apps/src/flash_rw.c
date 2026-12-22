// Writing to flash as KhiCAS does to keep its scripts: erase a sector, program bytes in it (bits only go
// to 0), read back. The kernel refuses to touch the firmware and the installed applications.
#include "app.h"
#include "svc.h"
TEST_APP("FlashRW");

// Sector 120 is 64 KiB, at 0x90700000: far from the firmware and the applications, in the free area.
#define SECTOR 120
#define AREA ((volatile uint32_t *)0x90700000)

int main(void) {
  int failures = 0;
  CHECK(svc_flash_erase(SECTOR) == 1);
  CHECK(AREA[0] == 0xffffffffu && AREA[1000] == 0xffffffffu);

  uint32_t first[2] = {0x12345678u, 0x0f0f0f0fu};
  CHECK(svc_flash_write((void *)AREA, first, sizeof first) == 1);
  CHECK(AREA[0] == 0x12345678u && AREA[1] == 0x0f0f0f0fu);

  // Rewrite without erasing: only the bits at 0 count.
  uint32_t again = 0xff00ff00u;
  CHECK(svc_flash_write((void *)AREA, &again, sizeof again) == 1);
  CHECK(AREA[0] == (0x12345678u & 0xff00ff00u));

  // Erasing again sets everything back to 1.
  CHECK(svc_flash_erase(SECTOR) == 1);
  CHECK(AREA[0] == 0xffffffffu);
  uint32_t last = 0xcafef00du;
  CHECK(svc_flash_write((void *)AREA, &last, sizeof last) == 1);

  // The firmware and the applications are protected: the kernel refuses, nothing changes.
  CHECK(svc_flash_erase(9) == 0);                                   // 0x90010000
  CHECK(svc_flash_write((void *)0x90010000, &last, sizeof last) == 0);
  CHECK(svc_flash_erase(500) == 0);                                 // a sector that does not exist
  return failures;
}
