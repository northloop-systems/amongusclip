//! tests/plugins.rs builds and runs this.
use maps::*;

fn gaps(list: &str) -> Vec<(u64, u64)> {
    let mut search = Search::new();
    list.bytes().filter_map(|byte| search.next(byte)).collect()
}

#[test]
fn padding_inside_a_library_is_found() {
    assert_eq!(gaps("\
1000-2000 rw-p 00000000 00:00 0
2000-5000 r--p 00000000 103:06 12                   /fixture/liba.so
5000-8000 ---p 00000000 00:00 0
8000-9000 r-xp 00003000 103:06 12                   /fixture/liba.so
9000-c000 ---p 00000000 00:00 0
c000-d000 rw-p 00004000 103:06 12                   /fixture/liba.so
"), [(0x5000, 0x8000), (0x9000, 0xc000)]);
}

#[test]
fn other_memory_is_left_alone() {
    for list in [
        // Between two libraries, between parts of a file that is none, and memory that is in use.
        "1000-2000 r-xp 0 0:0 1 /a.so\n2000-3000 ---p 0 00:00 0\n3000-4000 r--p 0 0:0 2 /b.so\n",
        "1000-2000 r--p 0 0:0 1 /a.dat\n2000-3000 ---p 0 00:00 0\n3000-4000 r--p 0 0:0 1 /a.dat\n",
        "1000-2000 r-xp 0 0:0 1 /a.so\n2000-3000 rw-p 0 00:00 0\n3000-4000 r--p 0 0:0 1 /a.so\n",
        // Nothing may be known about what is not in the list.
        "1000-2000 r-xp 0 0:0 1 /a.so\n2800-3000 ---p 0 00:00 0\n3000-4000 r--p 0 0:0 1 /a.so\n",
        "1000-2000 r-xp 0 0:0 1 /a.so\n2000-3000 ---p 0 00:00 0\n3800-4000 r--p 0 0:0 1 /a.so\n",
        "1000-2000 r-xp 0 0:0 1 /a.so\n2000-2800 ---p 0 00:00 0\n2800-3000 ---p 0 00:00 0\n3000-4000 r--p 0 0:0 1 /a.so\n",
        "", "\n\n", "nonsense\n- \n",
    ] { assert_eq!(gaps(list), [], "{list}"); }
}

#[test]
fn long_lines_do_no_harm() {
    let long = format!("1000-2000 r-xp 0 0:0 1 /{}.so\n", "x".repeat(400));
    assert_eq!(gaps(&format!("{long}2000-3000 ---p 0 00:00 0\n{}", long.replace("1000-2000", "3000-4000"))), []);
    assert_eq!(gaps(&format!("{long}1000-2000 r-xp 0 0:0 1 /a.so\n2000-3000 ---p 0 00:00 0\n3000-4000 rw-p 0 0:0 1 /a.so\n")), [(0x2000, 0x3000)]);
}
