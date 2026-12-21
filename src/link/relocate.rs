//! Applying an ARM relocation: computes the final value of a location in the program
//! (address of a function, distance of a branch...) now that all the addresses are
//! known.
//!
//! Relocations in ARM files are of type `REL`: the value already at the location
//! is the *addend* (`A`); the symbol's address (`S`) is added to it and, if the value
//! is relative, the address of the location itself (`P`) is subtracted. `T` is 1 when the symbol is a
//! Thumb function: bit 0 of the address then marks Thumb mode.

use super::thumb::{self, Branch};
use crate::elf::{
    R_ARM_ABS32, R_ARM_NONE, R_ARM_PREL31, R_ARM_REL32, R_ARM_TARGET1, R_ARM_THM_CALL,
    R_ARM_THM_JUMP24, R_ARM_THM_MOVT_ABS, R_ARM_THM_MOVW_ABS_NC,
};

/// What the relocation targets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Target {
    /// `S`: address of the symbol, with bit 0 set for a Thumb function.
    pub address: u32,
    /// `T`: the symbol is a Thumb function.
    pub thumb: bool,
    /// Weak symbol left undefined (`S` is then 0).
    pub weak_undefined: bool,
}

/// Why a relocation could not be applied.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RelocError {
    /// Unsupported relocation type.
    Unsupported(u8),
    /// The location is beyond the section.
    OutOfSection,
    /// The instruction found is not the one expected for this relocation type.
    BadInstruction { kind: u8, hw1: u16, hw2: u16 },
    /// The value does not fit in the field (branch too long...).
    Overflow { kind: u8, value: i64 },
    /// Call to ARM code (`blx`): impossible on Cortex-M, which only runs Thumb.
    Interworking { kind: u8 },
}

fn slice_at(section: &mut [u8], offset: u32, len: usize) -> Result<&mut [u8], RelocError> {
    let start = offset as usize;
    section
        .get_mut(start..start.saturating_add(len))
        .ok_or(RelocError::OutOfSection)
}

fn read_u32(section: &mut [u8], offset: u32) -> Result<u32, RelocError> {
    let b = slice_at(section, offset, 4)?;
    Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

fn write_u32(section: &mut [u8], offset: u32, value: u32) -> Result<(), RelocError> {
    slice_at(section, offset, 4)?.copy_from_slice(&value.to_le_bytes());
    Ok(())
}

fn read_pair(section: &mut [u8], offset: u32) -> Result<(u16, u16), RelocError> {
    let b = slice_at(section, offset, 4)?;
    Ok((
        u16::from_le_bytes([b[0], b[1]]),
        u16::from_le_bytes([b[2], b[3]]),
    ))
}

fn write_pair(section: &mut [u8], offset: u32, (hw1, hw2): (u16, u16)) -> Result<(), RelocError> {
    let b = slice_at(section, offset, 4)?;
    b[..2].copy_from_slice(&hw1.to_le_bytes());
    b[2..].copy_from_slice(&hw2.to_le_bytes());
    Ok(())
}

/// Applies a relocation of type `kind` at location `offset` of `section`.
///
/// `place` is the final address of this location (`P`).
pub fn apply(
    kind: u8,
    section: &mut [u8],
    offset: u32,
    place: u32,
    target: Target,
) -> Result<(), RelocError> {
    let s = target.address;
    let t = u32::from(target.thumb);
    match kind {
        R_ARM_NONE => Ok(()),

        // 32-bit absolute address. TARGET1 is handled as ABS32 (bare-metal convention).
        R_ARM_ABS32 | R_ARM_TARGET1 => {
            let a = read_u32(section, offset)?;
            write_u32(section, offset, s.wrapping_add(a) | t)
        }

        // 32-bit relative distance.
        R_ARM_REL32 => {
            let a = read_u32(section, offset)?;
            write_u32(section, offset, (s.wrapping_add(a) | t).wrapping_sub(place))
        }

        // 31-bit relative distance (exception tables); bit 31 of the location is kept.
        R_ARM_PREL31 => {
            let word = read_u32(section, offset)?;
            let addend = (((word & 0x7fff_ffff) << 1) as i32) >> 1; // 31-bit sign extension
            let value = i64::from((s.wrapping_add(addend as u32) | t).wrapping_sub(place) as i32);
            if !(-(1 << 30)..(1 << 30)).contains(&value) {
                return Err(RelocError::Overflow { kind, value });
            }
            write_u32(
                section,
                offset,
                (word & 0x8000_0000) | (value as u32 & 0x7fff_ffff),
            )
        }

        // Call (`bl`) or long jump (`b.w`): only the 24 offset bits change.
        R_ARM_THM_CALL | R_ARM_THM_JUMP24 => {
            let (hw1, hw2) = read_pair(section, offset)?;
            let branch = thumb::classify_branch(hw1, hw2).ok_or(RelocError::BadInstruction {
                kind,
                hw1,
                hw2,
            })?;
            match (kind, branch) {
                (R_ARM_THM_CALL, Branch::Bl | Branch::BW) | (R_ARM_THM_JUMP24, Branch::BW) => {}
                (_, Branch::Blx) => return Err(RelocError::Interworking { kind }),
                _ => return Err(RelocError::BadInstruction { kind, hw1, hw2 }),
            }
            // Calling a missing weak function does nothing (GNU linker behavior).
            if target.weak_undefined {
                return write_pair(section, offset, thumb::NOP_W);
            }
            let addend = thumb::decode_branch_offset(hw1, hw2);
            let value = i64::from(s & !1) + i64::from(addend) - i64::from(place);
            let encoded = i32::try_from(value)
                .ok()
                .and_then(|v| thumb::encode_branch_offset(hw1, hw2, v))
                .ok_or(RelocError::Overflow { kind, value })?;
            write_pair(section, offset, encoded)
        }

        // `movw`: low 16 bits of (S + A) | T.
        // `movt`: high 16 bits of S + A.
        R_ARM_THM_MOVW_ABS_NC | R_ARM_THM_MOVT_ABS => {
            let (hw1, hw2) = read_pair(section, offset)?;
            let is_movt = thumb::classify_mov16(hw1, hw2).ok_or(RelocError::BadInstruction {
                kind,
                hw1,
                hw2,
            })?;
            if is_movt != (kind == R_ARM_THM_MOVT_ABS) {
                return Err(RelocError::BadInstruction { kind, hw1, hw2 });
            }
            let addend = i32::from(thumb::decode_mov16(hw1, hw2) as i16) as u32;
            let value = s.wrapping_add(addend);
            let imm = if is_movt {
                (value >> 16) as u16
            } else {
                ((value | t) & 0xffff) as u16
            };
            write_pair(section, offset, thumb::encode_mov16(hw1, hw2, imm))
        }

        other => Err(RelocError::Unsupported(other)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn target(address: u32, thumb: bool) -> Target {
        Target {
            address,
            thumb,
            weak_undefined: false,
        }
    }

    fn word(value: u32) -> Vec<u8> {
        value.to_le_bytes().to_vec()
    }

    fn pair(hw1: u16, hw2: u16) -> Vec<u8> {
        [hw1.to_le_bytes(), hw2.to_le_bytes()].concat()
    }

    #[test]
    fn abs32_adds_symbol_and_implicit_addend() {
        let mut data = word(0x10);
        apply(
            R_ARM_ABS32,
            &mut data,
            0,
            0x2000_0000,
            target(0x9020_0100, false),
        )
        .unwrap();
        assert_eq!(data, word(0x9020_0110));
    }

    #[test]
    fn abs32_to_a_thumb_function_keeps_the_thumb_bit() {
        // Function address stored in a table: bit 0 set.
        let mut data = word(0);
        apply(R_ARM_ABS32, &mut data, 0, 0, target(0x9020_0101, true)).unwrap();
        assert_eq!(data, word(0x9020_0101));
        // Section symbol + addend: the Thumb bit comes from T.
        let mut data = word(0x40);
        apply(R_ARM_ABS32, &mut data, 0, 0, target(0x9020_0000, true)).unwrap();
        assert_eq!(data, word(0x9020_0041));
    }

    #[test]
    fn target1_behaves_like_abs32() {
        let mut data = word(4);
        apply(R_ARM_TARGET1, &mut data, 0, 0, target(0x100, false)).unwrap();
        assert_eq!(data, word(0x104));
    }

    #[test]
    fn rel32_subtracts_the_place() {
        let mut data = word(0);
        apply(
            R_ARM_REL32,
            &mut data,
            0,
            0x9020_0010,
            target(0x9020_0100, false),
        )
        .unwrap();
        assert_eq!(data, word(0xf0));
        // Negative distance.
        let mut data = word(0);
        apply(
            R_ARM_REL32,
            &mut data,
            0,
            0x9020_0100,
            target(0x9020_0010, false),
        )
        .unwrap();
        assert_eq!(data, word((-0xf0i32) as u32));
    }

    #[test]
    fn prel31_keeps_bit_31_and_checks_range() {
        let mut data = word(0x8000_0000);
        apply(
            R_ARM_PREL31,
            &mut data,
            0,
            0x9020_0000,
            target(0x9020_0100, false),
        )
        .unwrap();
        assert_eq!(data, word(0x8000_0100));
        // Negative offset encoded on 31 bits.
        let mut data = word(0);
        apply(
            R_ARM_PREL31,
            &mut data,
            0,
            0x9020_0100,
            target(0x9020_0000, false),
        )
        .unwrap();
        assert_eq!(data, word(0x7fff_ff00));
        // Too far for 31 bits.
        let mut data = word(0);
        let err = apply(R_ARM_PREL31, &mut data, 0, 0, target(0x7000_0000, false)).unwrap_err();
        assert!(matches!(
            err,
            RelocError::Overflow {
                kind: R_ARM_PREL31,
                ..
            }
        ));
    }

    #[test]
    fn thm_call_matches_the_gnu_linker() {
        // `bl far_fwd` left at -4 by the assembler (f7ff fffe), placed at 0x1000, target 0x3027 (Thumb).
        let mut data = pair(0xf7ff, 0xfffe);
        apply(R_ARM_THM_CALL, &mut data, 0, 0x1000, target(0x3027, true)).unwrap();
        assert_eq!(data, pair(0xf002, 0xf811));
        // Same thing backwards: 0x101c -> 0x1000.
        let mut data = pair(0xf7ff, 0xfffe);
        apply(R_ARM_THM_CALL, &mut data, 0, 0x101c, target(0x1001, true)).unwrap();
        assert_eq!(data, pair(0xf7ff, 0xfff0));
    }

    #[test]
    fn thm_jump24_matches_the_gnu_linker() {
        // `b.w far_fwd` at 0x1004 (f7ff bffe) -> 0x3026: f002 b80f.
        let mut data = pair(0xf7ff, 0xbffe);
        apply(R_ARM_THM_JUMP24, &mut data, 0, 0x1004, target(0x3027, true)).unwrap();
        assert_eq!(data, pair(0xf002, 0xb80f));
        // A `bl` is not valid for a jump relocation.
        let mut data = pair(0xf7ff, 0xfffe);
        let err = apply(R_ARM_THM_JUMP24, &mut data, 0, 0x1004, target(0x3027, true)).unwrap_err();
        assert!(matches!(err, RelocError::BadInstruction { .. }));
    }

    #[test]
    fn thm_call_to_a_missing_weak_function_becomes_a_nop() {
        let mut data = pair(0xf7ff, 0xfffe);
        let weak = Target {
            address: 0,
            thumb: false,
            weak_undefined: true,
        };
        apply(R_ARM_THM_CALL, &mut data, 0, 0x1000, weak).unwrap();
        assert_eq!(data, pair(0xf3af, 0x8000));
    }

    #[test]
    fn thm_call_refuses_arm_targets_and_long_distances() {
        let mut blx = pair(0xf000, 0xe800);
        assert_eq!(
            apply(R_ARM_THM_CALL, &mut blx, 0, 0, target(0x100, false)),
            Err(RelocError::Interworking {
                kind: R_ARM_THM_CALL
            })
        );
        let mut far = pair(0xf7ff, 0xfffe);
        let err = apply(R_ARM_THM_CALL, &mut far, 0, 0, target(0x3000_0000, true)).unwrap_err();
        assert!(matches!(
            err,
            RelocError::Overflow {
                kind: R_ARM_THM_CALL,
                ..
            }
        ));
        let mut not_a_branch = pair(0x4770, 0x4770);
        let err = apply(R_ARM_THM_CALL, &mut not_a_branch, 0, 0, target(0x100, true)).unwrap_err();
        assert!(matches!(err, RelocError::BadInstruction { .. }));
    }

    #[test]
    fn movw_movt_load_the_two_halves_of_an_address() {
        // movw r3, #0 / movt r3, #0 to address 0x12345679 (Thumb function).
        let mut movw = pair(0xf240, 0x0300);
        apply(
            R_ARM_THM_MOVW_ABS_NC,
            &mut movw,
            0,
            0,
            target(0x1234_5678, true),
        )
        .unwrap();
        assert_eq!(movw, pair(0xf245, 0x6379)); // 0x5679
        let mut movt = pair(0xf2c0, 0x0300);
        apply(
            R_ARM_THM_MOVT_ABS,
            &mut movt,
            0,
            0,
            target(0x1234_5678, true),
        )
        .unwrap();
        assert_eq!(movt, pair(0xf2c1, 0x2334)); // 0x1234 (movt does not get the Thumb bit)
        // Using movw with the movt relocation is an error.
        let mut wrong = pair(0xf240, 0x0300);
        assert!(apply(R_ARM_THM_MOVT_ABS, &mut wrong, 0, 0, target(0, false)).is_err());
    }

    #[test]
    fn none_does_nothing_and_unknown_kinds_are_refused() {
        let mut data = word(0xdead_beef);
        apply(R_ARM_NONE, &mut data, 0, 0, target(1, false)).unwrap();
        assert_eq!(data, word(0xdead_beef));
        assert_eq!(
            apply(200, &mut data, 0, 0, target(1, false)),
            Err(RelocError::Unsupported(200))
        );
    }

    #[test]
    fn out_of_section_offsets_are_refused() {
        let mut data = word(0);
        assert_eq!(
            apply(R_ARM_ABS32, &mut data, 2, 0, target(0, false)),
            Err(RelocError::OutOfSection)
        );
        assert_eq!(
            apply(R_ARM_ABS32, &mut data, u32::MAX, 0, target(0, false)),
            Err(RelocError::OutOfSection)
        );
    }
}
