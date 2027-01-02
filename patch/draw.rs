//! Small pictures that the game does not have, drawn from thick lines: the
//! paper clip on the mod stamp, and the switches on the page for plugins. Nothing
//! here needs the game.
pub type Color = [u8; 4];
pub const MINT: Color = [44, 235, 202, 255];
pub const WHITE: Color = [255, 255, 255, 255];
pub const DARK: Color = [16, 22, 24, 255];
pub const GREY: Color = [92, 104, 108, 255];
/// The clip's picture is this many dots wide and high, and a switch half as high.
pub const SIZE: usize = 256;
pub const SWITCH: [usize; 2] = [128, 64];

/// A picture, from its lower left dot, as Unity has them. One unit is `scale` dots.
pub struct Picture<'a> { pub dots: &'a mut [Color], pub width: usize, pub middle: [f32; 2], pub scale: f32 }

fn root(x: f32) -> f32 {
    if x <= 0.0 { return 0.0; }
    let mut near = f32::from_bits((x.to_bits() >> 1) + 0x1fbd_1df5);
    for _ in 0..2 { near = 0.5 * (near + x / near); }
    near
}
impl Picture<'_> {
    /// A line with round ends, `thick` from its middle to its edge.
    pub fn line(&mut self, from: [f32; 2], to: [f32; 2], thick: f32, color: Color) {
        let on = |point: [f32; 2]| [point[0] * self.scale + self.middle[0], point[1] * self.scale + self.middle[1]];
        let ([ax, ay], [bx, by], thick) = (on(from), on(to), thick * self.scale);
        let height = self.dots.len() / self.width;
        let range = |a: f32, b: f32, most: usize| (a.min(b) - thick - 1.0).max(0.0) as usize..((a.max(b) + thick + 2.0).max(0.0) as usize).min(most);
        let (dx, dy) = (bx - ax, by - ay);
        let length = (dx * dx + dy * dy).max(1e-6);
        for y in range(ay, by, height) {
            for x in range(ax, bx, self.width) {
                let (px, py) = (x as f32 + 0.5 - ax, y as f32 + 0.5 - ay);
                let along = ((px * dx + py * dy) / length).clamp(0.0, 1.0);
                let (ex, ey) = (px - along * dx, py - along * dy);
                let cover = (thick + 0.5 - root(ex * ex + ey * ey)).clamp(0.0, 1.0) * f32::from(color[3]) / 255.0;
                if cover > 0.0 { blend(&mut self.dots[y * self.width + x], color, cover); }
            }
        }
    }
}
/// Put a color over another one. Both are not multiplied by how solid they are.
fn blend(dot: &mut Color, color: Color, cover: f32) {
    let below = f32::from(dot[3]) / 255.0 * (1.0 - cover);
    let solid = cover + below;
    for (old, new) in dot.iter_mut().zip(color).take(3) { *old = ((f32::from(new) * cover + f32::from(*old) * below) / solid + 0.5) as u8; }
    dot[3] = (solid * 255.0 + 0.5) as u8;
}

/// A half circle from the right over the top to the left, as eight lines.
const HALF: [[f32; 2]; 9] = [[1.0, 0.0], [0.924, 0.383], [0.707, 0.707], [0.383, 0.924], [0.0, 1.0], [-0.383, 0.924], [-0.707, 0.707], [-0.924, 0.383], [-1.0, 0.0]];
/// The bends of a paper clip, two high, in the order of its wire: middle, size, and whether it
/// bends downwards. The wire goes straight from one to the next.
const BENDS: [([f32; 2], f32, bool); 3] = [([0.0, -0.64], 0.36, true), ([-0.09, 0.73], 0.27, false), ([0.0, -0.44], 0.18, true)];
const ENDS: [[f32; 2]; 2] = [[0.36, 0.4], [-0.18, 0.4]];

/// A paper clip, for the edge of the mod stamp.
pub fn clip(dots: &mut [Color]) {
    dots.fill([0; 4]);
    let mut picture = Picture { dots, width: SIZE, middle: [SIZE as f32 / 2.0; 2], scale: SIZE as f32 / UNITS };
    // The outline first, so that it does not cover the wire next to it.
    for (thick, color) in [(0.075, DARK), (0.03, MINT)] {
        // Leaning to the left.
        let place = |[x, y]: [f32; 2]| [(x * 0.94 - y * 0.34) * 0.33, (x * 0.34 + y * 0.94) * 0.33];
        let mut last = ENDS[0];
        let mut wire = |to: [f32; 2]| { picture.line(place(last), place(to), thick, color); last = to; };
        for ([x, y], size, down) in BENDS {
            // The one at the top goes the other way around.
            let way = if down { 1.0 } else { -1.0 };
            for [across, up] in HALF { wire([x + across * size * way, y - up * size * way]); }
        }
        wire(ENDS[1]);
    }
}
/// How wide and high the clip's picture is. The stamp is 1.12 wide.
pub const UNITS: f32 = 0.9;

pub fn switch(dots: &mut [Color], on: bool) {
    dots.fill([0; 4]);
    let mut picture = Picture { dots, width: SWITCH[0], middle: [SWITCH[0] as f32 / 2.0, SWITCH[1] as f32 / 2.0], scale: SWITCH[1] as f32 };
    for (thick, color) in [(0.46, DARK), (0.39, if on { MINT } else { GREY })] { picture.line([-0.5, 0.0], [0.5, 0.0], thick, color); }
    let knob = if on { 0.5 } else { -0.5 };
    picture.line([knob, 0.0], [knob, 0.0], 0.29, WHITE);
}
