//! tests/plugins.rs builds and runs this.
use arm::*;

const PC: u64 = 0x7000_1234_5678;
fn all(instruction: u32) -> Option<Vec<u32>> {
    let mut to = [0; MOST];
    moved(instruction, PC, &mut to).map(|length| to[..length].to_vec())
}
fn jump(to: u64) -> Vec<u32> { vec![JUMP[0], JUMP[1], to as u32, (to >> 32) as u32] }

#[test]
fn ordinary_instructions_stay_the_same() {
    // sub sp, sp, #0x40; stp x29, x30, [sp, #-16]!; ret; mov w0, #1
    for instruction in [0xd101_03ff, 0xa9bf_7bfd, 0xd65f_03c0, 0x5280_0020] { assert_eq!(all(instruction), Some(vec![instruction])); }
}

#[test]
fn a_branch_goes_to_the_same_place() {
    assert_eq!(all(0x1400_0004), Some(jump(PC + 16)));
    assert_eq!(all(0x17ff_ffff), Some(jump(PC - 4)));
}

#[test]
fn addresses_next_to_the_code_are_the_same() {
    // adrp x8, two pages on; adrp x8, one page back; adr x3, #5; adr x3, #-1
    let load = |register: u32, address: u64| Some(vec![0x5800_0040 | register, 0x1400_0003, address as u32, (address >> 32) as u32]);
    assert_eq!(all(0xd000_0008), load(8, 0x7000_1234_7000));
    assert_eq!(all(0xf0ff_ffe8), load(8, 0x7000_1234_4000));
    assert_eq!(all(0x3000_0023), load(3, PC + 5));
    assert_eq!(all(0x70ff_ffe3), load(3, PC - 1));
}

#[test]
fn conditions_are_still_asked() {
    // cbz x0, +0x20; cbnz w1, -4; tbz w2, #3, +0x20; b.eq +0x20
    for (instruction, first, to) in [(0xb400_0100, 0xb400_0040, PC + 32), (0x35ff_ffe1, 0x3500_0041, PC - 4), (0x3618_0102, 0x3618_0042, PC + 32), (0x5400_0100, 0x5400_0040, PC + 32)] {
        let mut expected = vec![first, 0x1400_0005];
        expected.extend(jump(to));
        assert_eq!(all(instruction), Some(expected));
    }
}

#[test]
fn what_no_function_starts_with_is_refused() {
    // bl +4; ldr x0, +8; ldr q0, +8
    for instruction in [0x9400_0001, 0x5800_0040, 0x9c00_0040] { assert_eq!(all(instruction), None); }
}

#[test]
fn branches_reach_128_megabytes() {
    const FAR: u64 = 1 << 27;
    assert_eq!(branch(PC, PC + 8), Some(0x1400_0002));
    assert_eq!(branch(PC, PC - 4), Some(0x17ff_ffff));
    assert!(branch(PC, PC + FAR - 4).is_some() && branch(PC, PC - FAR).is_some());
    assert!(branch(PC, PC + FAR).is_none() && branch(PC, PC - FAR - 4).is_none() && branch(PC, PC + 2).is_none());
}
