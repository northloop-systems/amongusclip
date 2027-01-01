//! The rows of buttons in a match, such as use and report. The game measures the
//! distance between them on the map, so with another size of the interface or more
//! of the map they would overlap or drift apart.
use crate::{hook, il2cpp::*, log, scale::grown, Handle, OWNER};
use core::{mem::transmute, ptr};

/// Puts the buttons of a grid into their places.
type Arrange = unsafe extern "C" fn(grid: Handle, method: Handle);
static mut ORIGINAL: Handle = ptr::null_mut();

/// Returns None until the game's code can be searched.
pub unsafe fn start() -> Option<()> {
    if !loaded() { return None; }
    let arrange = class(c"", c"GridArrange").and_then(|grid| look_method(grid, c"ArrangeChilds", 0));
    let done = arrange.is_some_and(|method| hook::add(OWNER, *method.cast::<Handle>(), resized as Arrange as Handle, &raw mut ORIGINAL).is_ok());
    if !done { log(c"buttons may overlap: the game has changed"); }
    Some(())
}
unsafe extern "C" fn resized(grid: Handle, method: Handle) {
    let arrange = transmute::<Handle, Arrange>(ORIGINAL);
    let cell = field(grid, c"CellSize").map(|cell| cell.cast::<[f32; 2]>());
    let (Some(cell), Some(by)) = (cell, grown(grid)) else { return arrange(grid, method); };
    let [x, y] = *cell;
    *cell = [x * by, y * by];
    arrange(grid, method);
    *cell = [x, y];
}
