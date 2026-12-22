// Common header of the test applications: name and API level required by the .nwa format.
#include <eadk.h>

#define TEST_APP(name)                                                     \
  const char eadk_app_name[] __attribute__((section(".rodata.eadk_app_name"))) = name; \
  const uint32_t eadk_api_level __attribute__((section(".rodata.eadk_api_level"))) = 0

// These applications return 0 if everything is correct, otherwise the line number of the first failed check.
#define CHECK(cond) do { if (!(cond) && failures == 0) failures = __LINE__; } while (0)
