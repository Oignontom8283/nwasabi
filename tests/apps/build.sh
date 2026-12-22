#!/bin/sh
# Builds the test applications (tests/apps/src/*.c) into tests/apps/bin/*.nwa.
#
# Required tools (to install yourself, this script is rarely run):
#   - a C compiler for Cortex-M7: arm-none-eabi-gcc (variable CC to change it);
#   - nwlink (npm package): `npx --yes -- nwlink@1.0.0` by default (variable NWLINK to change it).
set -eu
cd "$(dirname "$0")"

CC=${CC:-arm-none-eabi-gcc}
NWLINK=${NWLINK:-npx --yes -- nwlink@1.0.0}
OUT=${OUT:-build}

mkdir -p "$OUT" bin
$NWLINK png-icon-o icon.png "$OUT/icon.o"
# `-fdebug-prefix-map`: the debug paths are relative to this folder, not to the machine that compiles.
CFLAGS="$($NWLINK eadk-cflags-device) -O2 -ffreestanding -fno-math-errno -Wall -Wextra -fdebug-prefix-map=$(pwd)=."
LDFLAGS="$($NWLINK eadk-ldflags-device) -nostdlib"

for source in src/*.c; do
    name=$(basename "$source" .c)
    # nwlink returns its options with quotes (include path): eval reads them again.
    # An application can add its options on its first line: `// CFLAGS: -O0 -g` (the last ones win).
    extra=$(sed -n '1s|^// CFLAGS: ||p' "$source")
    eval "$CC $CFLAGS $extra -c $source -o $OUT/$name.o"
    eval "$CC $CFLAGS $LDFLAGS $OUT/$name.o $OUT/icon.o -o bin/$name.nwa"
    echo "bin/$name.nwa"
done

# ---- files of the other formats --------------------------------------------------------------------------------------
# The tests (tests/fixtures.rs, tests/apps_flash.rs...) read these files as they are in bin/; they are only rebuilt here, with
# nwasabi-cli (variable NWASABI_CLI to use another one). They go with the .nwa files: bin/aux_flash.nfd, bin/keys.nrp...
CLI=${NWASABI_CLI:-"env NWASABI_NO_WEB=1 cargo run --quiet --manifest-path ../../Cargo.toml --features cli --bin nwasabi-cli --"}

# Auxiliary data of aux_flash.nwa: a program (signature "NWAUX", then `movs r0, #42 ; bx lr`) and a table of 16 words
# (word n is 0x1000 + 7n).
printf 'NWAUX\000\000\000\052\040\160\107' > "$OUT/aux_program.bin"
: > "$OUT/aux_table.bin"
i=0
while [ "$i" -lt 16 ]; do
    value=$((0x1000 + 7 * i))
    printf "\\$(printf '%03o' $((value & 255)))\\$(printf '%03o' $(((value >> 8) & 255)))\\000\\000" >> "$OUT/aux_table.bin"
    i=$((i + 1))
done
$CLI flash pack -o bin/aux_flash.nfd --active-slot a "0x90400000=$OUT/aux_program.bin" "0x90260000=$OUT/aux_table.bin"
# A state in the middle of a run: the application and its auxiliary data.
$CLI run bin/aux_flash.nwa --flash bin/aux_flash.nfd --instructions 40 --save-nds bin/aux_flash.nds --json > /dev/null

# Recordings: a run with a key, an application that writes to flash, a debugged application.
$CLI run bin/keys.nwa --press ok --frames 6 --record bin/keys.nrp --json > /dev/null
$CLI run bin/flash_rw.nwa --record bin/flash_rw.nrp --json > /dev/null
$CLI run bin/debugme.nwa --record bin/debugme.nrp --json > /dev/null
# A state of the keys application after a few frames, with the key held down.
$CLI run bin/keys.nwa --press ok --frames 3 --save-nds bin/keys.nds --json > /dev/null

# The calculator files: a Python script and a data file.
rm -f "$OUT/files.img"
$CLI fs --image "$OUT/files.img" write main.py --text 'print("bonjour")' > /dev/null
$CLI fs --image "$OUT/files.img" write scores.py --text 'best = 42' > /dev/null
$CLI fs --image "$OUT/files.img" export bin/files.nfs > /dev/null

# A check: everything in bin/ must be readable.
$CLI check bin/*
