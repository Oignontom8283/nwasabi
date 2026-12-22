// ldrex on a constant in flash: accepted (flash is not shareable). strex makes no
// sense in flash, we stick to reading.
#include "app.h"
TEST_APP("ExclusiveFlash");

static const uint32_t constant = 0xc0ffee;

int main(void) {
  int failures = 0;
  uint32_t loaded;
  __asm__ volatile("ldrex %0, [%1]\n\tclrex" : "=r"(loaded) : "r"(&constant) : "memory");
  CHECK(loaded == 0xc0ffee);
  return failures;
}
