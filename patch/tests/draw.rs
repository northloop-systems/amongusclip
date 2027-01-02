//! tests/plugins.rs builds and runs this.
use draw::*;

fn count(dots: &[Color], color: Color) -> usize { dots.iter().filter(|dot| **dot == color).count() }

#[test]
fn the_paper_clip_is_within_its_picture() {
    let mut dots = vec![[9; 4]; SIZE * SIZE];
    clip(&mut dots);
    assert!(count(&dots, MINT) > 1000);
    for i in 0..SIZE { for at in [i, SIZE * (SIZE - 1) + i, i * SIZE, i * SIZE + SIZE - 1] { assert_eq!(dots[at][3], 0, "cut off"); } }
}

#[test]
fn a_switch_shows_its_side() {
    let [width, height] = SWITCH;
    for on in [false, true] {
        let mut dots = vec![[9; 4]; width * height];
        switch(&mut dots, on);
        assert_eq!(count(&dots, MINT) > 0, on);
        let side = |from: usize| dots.chunks(width).map(|line| count(&line[from..from + width / 2], WHITE)).sum::<usize>();
        assert_eq!((side(0) > 0, side(width / 2) > 0), (!on, on));
    }
}
