use super::*;

/// Follow pointers from a class's static fields, as BetterCrewLink does.
fn read<T: Copy>(memory: &Memory, class: usize, path: &[usize]) -> Option<T> {
    let (last, path) = path.split_last().unwrap();
    // SAFETY: only addresses that were written by `link`, or none.
    unsafe {
        let mut at = memory.base.add(memory.statics[class]);
        for offset in path { at = at.add(*offset).cast::<*mut u8>().read_volatile(); if at.is_null() { return None; } }
        Some(at.add(*last).cast::<T>().read_unaligned())
    }
}
fn units(text: &str) -> Vec<u16> { text.encode_utf16().collect() }
fn message() -> Vec<u8> {
    let mut m = vec![];
    for n in [2, 1, -77, 5, 6] { m.extend(i32::to_le_bytes(n)); }
    m.extend([4, 15]); m.extend(3.5f32.to_le_bytes()); m.push(1);
    m.extend([0, 6]); m.extend(2i32.to_le_bytes()); m.extend([1, 0]);
    m.extend([2, 1, 0]);
    m.push(2); for color in [RED, 2, 3, 4] { m.extend(color.to_le_bytes()); }
    m.push(1); m.push(9); m.extend(6i32.to_le_bytes()); m.extend([0, 1, 1, 1, 0]);
    for n in [3, 1, 7] { m.extend(i32::to_le_bytes(n)); }
    for x in [0.0f32, -4.5] { m.extend(x.to_le_bytes()); }
    for text in ["Zoë 名", "h", "s", "v", "f#1", "p"] { let text = units(text); m.push(text.len() as u8); for unit in text { m.extend(unit.to_le_bytes()); } }
    m
}

#[test]
fn a_match_looks_like_the_pc_game() {
    let mut m = Memory::new().unwrap();
    for _ in 0..3 {
        m.show(&Match::read(&message()).unwrap()).unwrap();
        assert_eq!((read(&m, 6, &[0, 172]), read(&m, 6, &[0, 72]), read(&m, 6, &[0, 80])), (Some(2), Some(-77), Some(6)));
        assert_eq!((read(&m, 0, &[0, 224]), read(&m, 3, &[0, 256])), (Some(1), Some(2)));
        assert_eq!((read(&m, 5, &[0, 48, 20]), read(&m, 5, &[0, 48, 28])), (Some(15u8), Some(4u8)));
        assert_eq!((read(&m, 4, &[648, 32]), read(&m, 4, &[656, 36])), (Some(RED), Some(4u32)));
        assert_eq!((read(&m, 2, &[0, 224, 32, 40]), read(&m, 2, &[0, 224, 40, 40])), (Some(1), Some(0)));
        assert_eq!(read(&m, 2, &[0, 248, 24, 48, 16]), Some(1));
        let info = [0, 32, 16, 32];
        let of = |rest: &[usize]| [&info, rest].concat();
        assert_eq!((read(&m, 1, &of(&[56])), read(&m, 1, &of(&[120])), read(&m, 1, &of(&[104, 116]))), (Some(9u8), Some(1u8), Some(1)));
        assert_eq!((read(&m, 1, &of(&[88, 24, 48, 16])), read(&m, 1, &of(&[88, 24, 56])), read(&m, 1, &of(&[88, 24, 72, 16]))), (Some(3), Some(1), Some(7)));
        assert_eq!((read(&m, 1, &of(&[128, 224, 64, 16, 176])), read(&m, 1, &of(&[128, 224, 64, 16, 180]))), (Some(0.0001f32), Some(-4.5f32)));
        assert_eq!((read(&m, 1, &of(&[88, 24, 48, 64, 16])), read(&m, 1, &of(&[88, 24, 48, 64, 28]))), (Some(5), Some('名' as u16)));
    }
    m.show(&Match { meeting: 4, ..Match::default() }).unwrap();
    assert_eq!((read::<u64>(&m, 0, &[0]), read::<u64>(&m, 3, &[0])), (Some(0), Some(0)));
}

#[test]
fn damaged_messages_are_refused() {
    let good = message();
    for end in 0..good.len() { assert!(Match::read(&good[..end]).is_none()); }
    assert!(Match::read(&[&good[..], &[0]].concat()).is_none());
    // Far more than any lobby holds still fits, or is refused without harm.
    let mut m = Memory::new().unwrap();
    let player = || Player { texts: std::array::from_fn(|_| vec![65; 255]), ..Player::default() };
    assert!(m.show(&Match { players: (0..40).map(|_| player()).collect(), ..Match::default() }).is_some());
    assert!(m.show(&Match { players: (0..255).map(|_| player()).collect(), ..Match::default() }).is_none());
}
