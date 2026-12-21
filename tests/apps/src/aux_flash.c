// An application that reads auxiliary data in flash, like the KhiCAS launcher: a program at 0x90400000 and a table at
// 0x90260000. The tests (tests/aux_flash.rs) place them with a .nfd file. Without them, the application returns the number of the
// first failed check.
#include "app.h"
TEST_APP("AuxFlash");

#define PROGRAM ((const volatile uint8_t *)0x90400000)
#define TABLE ((const volatile uint32_t *)0x90260000)

int main(void) {
  int failures = 0;
  // Program header: the "NWAUX" signature, then Thumb code at offset +8: movs r0, #42 ; bx lr.
  CHECK(PROGRAM[0] == 'N' && PROGRAM[1] == 'W' && PROGRAM[2] == 'A' && PROGRAM[3] == 'U' && PROGRAM[4] == 'X');
  // The table: 16 words, word n is 0x1000 + 7n; we add them up.
  uint32_t sum = 0;
  for (int i = 0; i < 16; i++) {
    sum += TABLE[i];
  }
  CHECK(sum == 16 * 0x1000 + 7 * (15 * 16 / 2));
  // The code placed in flash runs: we call it (bit 0 of the address means "Thumb").
  int (*routine)(void) = (int (*)(void))(0x90400008 | 1);
  CHECK(routine() == 42);
  return failures;
}
