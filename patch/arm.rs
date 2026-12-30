//! ARM64 instructions, as far as hooks need them. This is only arithmetic, so
//! its tests, in tests/arm.rs, run on the computer that builds.

/// Jump to the address in the eight bytes after these two instructions. The
/// register is one that a function may change before its first instruction.
pub const JUMP: [u32; 2] = [0x5800_0050, 0xd61f_0200];
/// The most that `moved` writes.
pub const MOST: usize = 6;

fn halves(address: u64) -> [u32; 2] { [address as u32, (address >> 32) as u32] }
/// The number in `bits` bits of the instruction from bit `from` on, with its sign.
fn signed(instruction: u32, from: u32, bits: u32) -> i64 { i64::from(((instruction << (32 - from - bits)) as i32) >> (32 - bits)) }

/// A branch from one address to another, if it reaches that far.
pub fn branch(from: u64, to: u64) -> Option<u32> {
    let steps = (to.wrapping_sub(from) as i64) >> 2;
    let fits = (-(1 << 25)..1 << 25).contains(&steps) && (to ^ from) & 3 == 0;
    fits.then_some(0x1400_0000 | steps as u32 & 0x03ff_ffff)
}

/// Write what does the same as the instruction at `pc`, but anywhere else, and
/// goes on behind itself. Returns its length, or None for a kind that no
/// function starts with.
pub fn moved(instruction: u32, pc: u64, to: &mut [u32; MOST]) -> Option<usize> {
    let kind = |mask: u32, value: u32| instruction & mask == value;
    let at = |steps: i64| pc.wrapping_add_signed(steps * 4);
    // BL, and LDR from a place next to the code.
    if kind(0xfc00_0000, 0x9400_0000) || kind(0x3b00_0000, 0x1800_0000) { return None; }
    if kind(0xfc00_0000, 0x1400_0000) {
        let [low, high] = halves(at(signed(instruction, 0, 26)));
        to[..4].copy_from_slice(&[JUMP[0], JUMP[1], low, high]);
        return Some(4);
    }
    // ADR and ADRP: load the address that they would make, and step over it.
    if kind(0x1f00_0000, 0x1000_0000) {
        let number = signed(instruction, 5, 19) << 2 | i64::from(instruction >> 29 & 3);
        let address = if instruction >> 31 == 0 { pc.wrapping_add_signed(number) } else { (pc & !0xfff).wrapping_add_signed(number << 12) };
        let [low, high] = halves(address);
        to[..4].copy_from_slice(&[0x5800_0040 | instruction & 31, 0x1400_0003, low, high]);
        return Some(4);
    }
    // Branches with a condition: B.cond, CBZ and CBNZ, then TBZ and TBNZ.
    let bits = if kind(0xff00_0000, 0x5400_0000) || kind(0x7e00_0000, 0x3400_0000) { 19 } else if kind(0x7e00_0000, 0x3600_0000) { 14 } else {
        to[0] = instruction;
        return Some(1);
    };
    let [low, high] = halves(at(signed(instruction, 5, bits)));
    let two_ahead = instruction & !(((1 << bits) - 1) << 5) | 2 << 5;
    *to = [two_ahead, 0x1400_0005, JUMP[0], JUMP[1], low, high];
    Some(6)
}
