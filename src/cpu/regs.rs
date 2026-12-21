/// Core registers (r0-r12, SP, LR, PC, xPSR) and single-precision floating-point registers.
#[derive(Debug, Clone, Default)]
pub struct Registers {
    pub r: [u32; 13],
    pub sp: u32,
    pub lr: u32,
    /// Address of the next instruction to execute.
    pub pc: u32,
    /// Status register: flags `N Z C V Q` (bits 31 to 27), Thumb bit (24), `IT` block state
    /// (bits 26-25 and 15-10), `GE` flags (bits 19 to 16), exception number (bits 8 to 0).
    pub xpsr: u32,
    /// Floating-point registers s0-s31, stored as raw bits.
    pub s: [u32; 32],
    pub fpscr: u32,
}

const N: u32 = 1 << 31;
const Z: u32 = 1 << 30;
const C: u32 = 1 << 29;
const V: u32 = 1 << 28;
const Q: u32 = 1 << 27;
/// The "Thumb" bit of xPSR: always 1 on a Cortex-M.
pub const XPSR_T: u32 = 1 << 24;

impl Registers {
    pub fn n(&self) -> bool {
        self.xpsr & N != 0
    }

    pub fn z(&self) -> bool {
        self.xpsr & Z != 0
    }

    pub fn c(&self) -> bool {
        self.xpsr & C != 0
    }

    pub fn v(&self) -> bool {
        self.xpsr & V != 0
    }

    pub fn q(&self) -> bool {
        self.xpsr & Q != 0
    }

    fn set(&mut self, mask: u32, on: bool) {
        if on {
            self.xpsr |= mask;
        } else {
            self.xpsr &= !mask;
        }
    }

    pub fn set_n(&mut self, on: bool) {
        self.set(N, on);
    }

    pub fn set_z(&mut self, on: bool) {
        self.set(Z, on);
    }

    pub fn set_c(&mut self, on: bool) {
        self.set(C, on);
    }

    pub fn set_v(&mut self, on: bool) {
        self.set(V, on);
    }

    /// "Sticky" saturation flag: once set, it stays set until the program clears it.
    pub fn set_q(&mut self) {
        self.xpsr |= Q;
    }

    /// Updates N and Z from `result`.
    pub fn set_nz(&mut self, result: u32) {
        self.xpsr = (self.xpsr & !(N | Z)) | (result & N) | (u32::from(result == 0) << 30);
    }

    /// Sets the four flags `N`, `Z`, `C` and `V` at once (result of an arithmetic
    /// operation).
    #[inline]
    pub fn set_nzcv(&mut self, result: u32, carry: bool, overflow: bool) {
        self.xpsr = (self.xpsr & !(N | Z | C | V))
            | (result & N)
            | (u32::from(result == 0) << 30)
            | (u32::from(carry) << 29)
            | (u32::from(overflow) << 28);
    }

    /// True during an `IT` block (bits 26-25 and 15-10 of xPSR not zero).
    #[inline]
    pub fn in_it_block(&self) -> bool {
        self.xpsr & 0x0600_fc00 != 0
    }

    /// The four `GE` flags (one bit per byte of the result of parallel operations).
    pub fn ge(&self) -> u8 {
        ((self.xpsr >> 16) & 0xf) as u8
    }

    pub fn set_ge(&mut self, ge: u8) {
        self.xpsr = (self.xpsr & !(0xf << 16)) | (u32::from(ge & 0xf) << 16);
    }

    /// State of the current `IT` block: 8 bits, `0` outside a block (base condition in the 4 high bits).
    pub fn it_state(&self) -> u8 {
        (((self.xpsr >> 10) & 0x3f) << 2 | ((self.xpsr >> 25) & 3)) as u8
    }

    pub fn set_it_state(&mut self, it: u8) {
        let it = u32::from(it);
        self.xpsr = (self.xpsr & !(0x3f << 10) & !(3 << 25)) | ((it >> 2) << 10) | ((it & 3) << 25);
    }

    /// Advances the `IT` block after an instruction that belonged to it.
    pub fn advance_it(&mut self) {
        let it = self.it_state();
        let next = if it & 7 == 0 {
            0
        } else {
            (it & 0xe0) | ((it << 1) & 0x1f)
        };
        self.set_it_state(next);
    }

    /// Current exception number (0: thread mode).
    pub fn ipsr(&self) -> u32 {
        self.xpsr & 0x1ff
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flags_are_independent_bits_of_xpsr() {
        let mut r = Registers::default();
        r.set_n(true);
        r.set_c(true);
        assert_eq!(r.xpsr, 0xa000_0000);
        r.set_nz(0);
        assert_eq!((r.n(), r.z(), r.c(), r.v()), (false, true, true, false));
        r.set_q();
        assert!(r.q());
    }

    #[test]
    fn it_state_round_trips_through_its_scattered_bits() {
        let mut r = Registers::default();
        for it in 0..=255u8 {
            r.set_it_state(it);
            assert_eq!(r.it_state(), it);
        }
        // The other bits of xPSR do not change.
        r.xpsr = 0xf00f_0000;
        r.set_it_state(0xa5);
        assert_eq!(r.xpsr & 0xf00f_0000, 0xf00f_0000);
        assert_eq!(r.it_state(), 0xa5);
    }

    #[test]
    fn it_block_advances_and_ends() {
        let mut r = Registers::default();
        // `itte eq`: firstcond 0, mask 0b0110 -> state 0b0000_0110.
        r.set_it_state(0b0000_0110);
        r.advance_it();
        assert_eq!(r.it_state(), 0b0000_1100);
        r.advance_it();
        assert_eq!(r.it_state(), 0b0001_1000);
        // When the 3 low bits are zero, the block is finished.
        r.set_it_state(0b0000_1000);
        r.advance_it();
        assert_eq!(r.it_state(), 0);
    }

    #[test]
    fn ge_flags_occupy_bits_19_to_16() {
        let mut r = Registers::default();
        r.set_ge(0b1010);
        assert_eq!(r.xpsr, 0b1010 << 16);
        assert_eq!(r.ge(), 0b1010);
    }
}
