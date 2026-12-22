// SPDX-License-Identifier: Apache-2.0
//! AVR8 instruction set (the ATmega328P subset: enhanced core with MUL,
//! MOVW, LPM Z+, JMP/CALL; no ELPM/EIJMP or XMEGA-only instructions).
//!
//! Flash is decoded once into [`Op`]s, so execution is a single `match`.

/// One decoded instruction. Register fields are register numbers (0..=31).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Op {
    Nop,
    Movw(u8, u8),
    Muls(u8, u8),
    Mulsu(u8, u8),
    Fmul(u8, u8),
    Fmuls(u8, u8),
    Fmulsu(u8, u8),
    Cpc(u8, u8),
    Sbc(u8, u8),
    Add(u8, u8),
    Cpse(u8, u8),
    Cp(u8, u8),
    Sub(u8, u8),
    Adc(u8, u8),
    And(u8, u8),
    Eor(u8, u8),
    Or(u8, u8),
    Mov(u8, u8),
    Cpi(u8, u8),
    Sbci(u8, u8),
    Subi(u8, u8),
    Ori(u8, u8),
    Andi(u8, u8),
    /// `LDD Rd, Y/Z+q` (`y` selects Y).
    Ldd(u8, bool, u8),
    Std(u8, bool, u8),
    Lds(u8, u16),
    Sts(u8, u16),
    /// `LD Rd, ptr` with pointer register (26 X, 28 Y, 30 Z) and mode.
    Ld(u8, u8, PtrMode),
    St(u8, u8, PtrMode),
    /// `LPM Rd, Z` / `LPM Rd, Z+`.
    Lpm(u8, bool),
    Pop(u8),
    Push(u8),
    Com(u8),
    Neg(u8),
    Swap(u8),
    Inc(u8),
    Asr(u8),
    Lsr(u8),
    Ror(u8),
    Dec(u8),
    Bset(u8),
    Bclr(u8),
    Ret,
    Reti,
    Sleep,
    Break,
    Wdr,
    Spm,
    Ijmp,
    Icall,
    Jmp(u32),
    Call(u32),
    Adiw(u8, u8),
    Sbiw(u8, u8),
    Cbi(u8, u8),
    Sbic(u8, u8),
    Sbi(u8, u8),
    Sbis(u8, u8),
    Mul(u8, u8),
    In(u8, u8),
    Out(u8, u8),
    Rjmp(i16),
    Rcall(i16),
    Ldi(u8, u8),
    Brbs(u8, i8),
    Brbc(u8, i8),
    Bld(u8, u8),
    Bst(u8, u8),
    Sbrc(u8, u8),
    Sbrs(u8, u8),
    /// The second word of a two-word instruction, or an unknown opcode.
    Invalid(u16),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PtrMode {
    Plain,
    PostInc,
    PreDec,
}

impl Op {
    /// Instruction length in words.
    pub fn words(self) -> u32 {
        match self {
            Op::Lds(..) | Op::Sts(..) | Op::Jmp(_) | Op::Call(_) => 2,
            _ => 1,
        }
    }
}

/// Decode the instruction at `w` (with `next` as its possible second word).
pub fn decode(w: u16, next: u16) -> Op {
    let d5 = ((w >> 4) & 0x1F) as u8;
    let r5 = ((w & 0x0F) | ((w >> 5) & 0x10)) as u8;
    let d4 = (((w >> 4) & 0x0F) + 16) as u8;
    let k8 = (((w >> 4) & 0xF0) | (w & 0x0F)) as u8;
    match w >> 12 {
        0x0 => match (w >> 10) & 3 {
            0 => match (w >> 8) & 3 {
                0 if w == 0 => Op::Nop,
                1 => Op::Movw((((w >> 4) & 0xF) * 2) as u8, ((w & 0xF) * 2) as u8),
                2 => Op::Muls(d4, ((w & 0xF) + 16) as u8),
                3 => {
                    let d = (((w >> 4) & 7) + 16) as u8;
                    let r = ((w & 7) + 16) as u8;
                    match (w >> 3) & 0x11 {
                        0x00 => Op::Mulsu(d, r),
                        0x01 => Op::Fmul(d, r),
                        0x10 => Op::Fmuls(d, r),
                        _ => Op::Fmulsu(d, r),
                    }
                }
                _ => Op::Invalid(w),
            },
            1 => Op::Cpc(d5, r5),
            2 => Op::Sbc(d5, r5),
            _ => Op::Add(d5, r5),
        },
        0x1 => match (w >> 10) & 3 {
            0 => Op::Cpse(d5, r5),
            1 => Op::Cp(d5, r5),
            2 => Op::Sub(d5, r5),
            _ => Op::Adc(d5, r5),
        },
        0x2 => match (w >> 10) & 3 {
            0 => Op::And(d5, r5),
            1 => Op::Eor(d5, r5),
            2 => Op::Or(d5, r5),
            _ => Op::Mov(d5, r5),
        },
        0x3 => Op::Cpi(d4, k8),
        0x4 => Op::Sbci(d4, k8),
        0x5 => Op::Subi(d4, k8),
        0x6 => Op::Ori(d4, k8),
        0x7 => Op::Andi(d4, k8),
        0x8 | 0xA => {
            let q = ((w & 7) | ((w >> 7) & 0x18) | ((w >> 8) & 0x20)) as u8;
            let y = w & 0x8 != 0;
            if w & 0x200 != 0 {
                Op::Std(d5, y, q)
            } else {
                Op::Ldd(d5, y, q)
            }
        }
        0x9 => decode_9(w, next, d5, r5),
        0xB => {
            let a = (((w >> 5) & 0x30) | (w & 0xF)) as u8;
            if w & 0x800 != 0 {
                Op::Out(a, d5)
            } else {
                Op::In(d5, a)
            }
        }
        0xC => Op::Rjmp(sign12(w)),
        0xD => Op::Rcall(sign12(w)),
        0xE => Op::Ldi(d4, k8),
        _ => {
            let b = (w & 7) as u8;
            match (w >> 9) & 7 {
                0 | 1 => Op::Brbs(b, sign7(w)),
                2 | 3 => Op::Brbc(b, sign7(w)),
                4 if w & 8 == 0 => Op::Bld(d5, b),
                5 if w & 8 == 0 => Op::Bst(d5, b),
                6 if w & 8 == 0 => Op::Sbrc(d5, b),
                7 if w & 8 == 0 => Op::Sbrs(d5, b),
                _ => Op::Invalid(w),
            }
        }
    }
}

fn sign12(w: u16) -> i16 {
    (((w & 0x0FFF) << 4) as i16) >> 4
}

fn sign7(w: u16) -> i8 {
    ((((w >> 3) & 0x7F) << 1) as u8 as i8) >> 1
}

fn decode_9(w: u16, next: u16, d5: u8, r5: u8) -> Op {
    match (w >> 9) & 7 {
        0 | 1 => {
            let store = w & 0x200 != 0;
            let (ptr, mode) = match w & 0xF {
                0 => {
                    return if store {
                        Op::Sts(d5, next)
                    } else {
                        Op::Lds(d5, next)
                    };
                }
                1 => (30, PtrMode::PostInc),
                2 => (30, PtrMode::PreDec),
                4 if !store => return Op::Lpm(d5, false),
                5 if !store => return Op::Lpm(d5, true),
                9 => (28, PtrMode::PostInc),
                10 => (28, PtrMode::PreDec),
                12 => (26, PtrMode::Plain),
                13 => (26, PtrMode::PostInc),
                14 => (26, PtrMode::PreDec),
                15 => return if store { Op::Push(d5) } else { Op::Pop(d5) },
                _ => return Op::Invalid(w),
            };
            if store {
                Op::St(d5, ptr, mode)
            } else {
                Op::Ld(d5, ptr, mode)
            }
        }
        2 => {
            if w & 0xF == 0x8 && w & 0x100 == 0 {
                let s = ((w >> 4) & 7) as u8;
                return if w & 0x80 != 0 {
                    Op::Bclr(s)
                } else {
                    Op::Bset(s)
                };
            }
            match w {
                0x9508 => return Op::Ret,
                0x9518 => return Op::Reti,
                0x9588 => return Op::Sleep,
                0x9598 => return Op::Break,
                0x95A8 => return Op::Wdr,
                0x95C8 => return Op::Lpm(0, false),
                0x95E8 => return Op::Spm,
                0x9409 => return Op::Ijmp,
                0x9509 => return Op::Icall,
                _ => {}
            }
            let hi = ((((w >> 4) & 0x1F) as u32) << 1 | (w & 1) as u32) << 16;
            match w & 0xF {
                0 => Op::Com(d5),
                1 => Op::Neg(d5),
                2 => Op::Swap(d5),
                3 => Op::Inc(d5),
                5 => Op::Asr(d5),
                6 => Op::Lsr(d5),
                7 => Op::Ror(d5),
                10 => Op::Dec(d5),
                12 | 13 => Op::Jmp(hi | next as u32),
                14 | 15 => Op::Call(hi | next as u32),
                _ => Op::Invalid(w),
            }
        }
        3 => {
            let d = (24 + ((w >> 4) & 3) * 2) as u8;
            let k = (((w >> 2) & 0x30) | (w & 0xF)) as u8;
            if w & 0x100 != 0 {
                Op::Sbiw(d, k)
            } else {
                Op::Adiw(d, k)
            }
        }
        4 | 5 => {
            let a = ((w >> 3) & 0x1F) as u8;
            let b = (w & 7) as u8;
            match (w >> 8) & 3 {
                0 => Op::Cbi(a, b),
                1 => Op::Sbic(a, b),
                2 => Op::Sbi(a, b),
                _ => Op::Sbis(a, b),
            }
        }
        _ => Op::Mul(d5, r5),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_common_encodings() {
        assert_eq!(decode(0x0000, 0), Op::Nop);
        assert_eq!(decode(0xE0A0, 0), Op::Ldi(26, 0x00));
        assert_eq!(decode(0xEF0F, 0), Op::Ldi(16, 0xFF));
        assert_eq!(decode(0x940C, 0x0034), Op::Jmp(0x34));
        assert_eq!(decode(0x940E, 0x0100), Op::Call(0x100));
        assert_eq!(decode(0x9508, 0), Op::Ret);
        assert_eq!(decode(0x9518, 0), Op::Reti);
        assert_eq!(decode(0x9478, 0), Op::Bset(7)); // sei
        assert_eq!(decode(0x94F8, 0), Op::Bclr(7)); // cli
        assert_eq!(decode(0xCFFF, 0), Op::Rjmp(-1));
        assert_eq!(decode(0x0F00, 0), Op::Add(16, 16));
        assert_eq!(decode(0x01FC, 0), Op::Movw(30, 24));
        assert_eq!(decode(0x9611, 0), Op::Adiw(26, 1));
        assert_eq!(decode(0x9631, 0), Op::Adiw(30, 1));
        assert_eq!(decode(0x9A25, 0), Op::Sbi(4, 5));
        assert_eq!(decode(0x93CF, 0), Op::Push(28));
        assert_eq!(decode(0x91DF, 0), Op::Pop(29));
        assert_eq!(decode(0x9005, 0), Op::Lpm(0, true));
        assert_eq!(decode(0xF409, 0), Op::Brbc(1, 1)); // brne .+2
        assert_eq!(decode(0x8189, 0), Op::Ldd(24, true, 1));
        assert_eq!(decode(0x8389, 0), Op::Std(24, true, 1));
        assert_eq!(decode(0x9180, 0x0100), Op::Lds(24, 0x100));
        assert_eq!(decode(0xB98E, 0), Op::Out(0x0E, 24));
        assert_eq!(decode(0x9F23, 0), Op::Mul(18, 19));
    }
}
