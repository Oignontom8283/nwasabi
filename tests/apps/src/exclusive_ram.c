// ldrex on a stack variable: BusFault on the calculator (shareable SRAM, no global
// exclusive monitor). The application must never reach the "return 0".
#include "app.h"
TEST_APP("ExclusiveRam");

int main(void) {
  volatile uint32_t value = 1;
  uint32_t loaded;
  __asm__ volatile("ldrex %0, [%1]" : "=r"(loaded) : "r"(&value) : "memory");
  return 0;
}
