//! The game's own notice that it is modified, which Innersloth asks for. The game
//! puts it into the upper right corner, on top of its buttons there. With the
//! interface on the screen it goes to the lower left one, which is free. It stays
//! as Innersloth made it, as their policy for mods asks, with a paper clip on its edge.
use crate::{draw, hook, il2cpp::*, log, make, scale::{get, read, set, window}, Handle};
use core::{mem::transmute, ptr};

/// What the game does after each picture: put the stamp into its corner.
type Place = unsafe extern "C" fn(manager: Handle, method: Handle);
static mut ORIGINAL: Handle = ptr::null_mut();

/// Returns None until the game can show it.
pub unsafe fn start() -> Option<()> {
    let kind = class(c"", c"ModManager")?;
    let manager = find(kind, |m| enabled(m))?;
    call(kind, manager, c"ShowModStamp")?;
    log(if theme(manager).is_some() { c"mod stamp shown" } else { c"mod stamp shown without the paper clip" });
    let place = look_method(kind, c"LateUpdate", 0)?;
    // Without this it stays where the game puts it.
    if hook::add(crate::OWNER, *place.cast::<Handle>(), later as Place as Handle, &raw mut ORIGINAL).is_err() { log(c"the mod stamp stays in its corner"); }
    Some(())
}
/// Put AmongUsClip's paper clip on the left edge of the stamp, where it leaves the visor and the word free.
unsafe fn theme(manager: Handle) -> Option<()> {
    let stamp = get(alive(*field(manager, c"ModStamp")?.cast::<Handle>())?, c"get_gameObject")?;
    let sprite = make::sprite([draw::SIZE; 2], draw::UNITS, draw::clip)?;
    let clip = make::copy(stamp, stamp)?;
    let finish = || {
        make::place(clip, [-0.6, 0.12, 0.0], [1.0, 1.0])?;
        let picture = make::picture(clip, sprite)?;
        // The stamp is half transparent.
        set(picture, c"set_color", [1.0f32; 4])?;
        set(picture, c"set_sortingOrder", 1i32)
    };
    if finish().is_none() { let _ = make::destroy(clip); return None; }
    Some(())
}
unsafe extern "C" fn later(manager: Handle, method: Handle) {
    transmute::<Handle, Place>(ORIGINAL)(manager, method);
    let _ = place(manager);
}
unsafe fn place(manager: Handle) -> Option<()> {
    /// The game's size of it, and how much its cameras see up from their middle.
    static mut SIZE: f32 = 0.0;
    const SEEN: f32 = 3.0;
    /// From its middle to the edges of the window.
    const EDGE: [f32; 2] = [0.5, 0.35];
    let stamp = get(alive(*field(manager, c"ModStamp")?.cast::<Handle>())?, c"get_transform")?;
    if SIZE == 0.0 { SIZE = read::<[f32; 3]>(stamp, c"get_localScale")?[0]; }
    let [x, y, z] = read::<[f32; 3]>(stamp, c"get_position")?;
    let (size, to) = if let Some((camera, scale)) = window() {
        let up = read::<f32>(camera, c"get_orthographicSize")?;
        let [left, middle, _] = read::<[f32; 3]>(get(camera, c"get_transform")?, c"get_position")?;
        let size = scale * up / SEEN;
        (size, [left - up * read::<f32>(camera, c"get_aspect")? + EDGE[0] * size, middle - up + EDGE[1] * size, z])
    } else {
        // Clear of the help button in the menu for local games.
        (1.0, [x, y + 0.3, z])
    };
    set(stamp, c"set_localScale", [SIZE * size, SIZE * size, 1.0])?;
    set(stamp, c"set_position", to)
}
