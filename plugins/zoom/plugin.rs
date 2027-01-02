//! Shows more of the map: Ctrl and Shift with minus, plus or zero. Built into
//! AmongUsClip, but a plugin like any other, so it can be turned off. It does nothing
//! to what others see, and the light still hides what this player cannot see.
#![no_std]
#![no_builtins]
#[allow(dead_code)]
#[path = "../../patch/il2cpp.rs"]
mod il2cpp;
#[path = "../../patch/memory.rs"]
mod memory;
use core::{ffi::{c_char, c_void, CStr}, ptr};
use il2cpp::*;

type Handle = *mut c_void;
/// The start of what is in examples/clip_plugin.h.
#[repr(C)]
pub struct Clip { version: i32, number: i32, name: *const c_char, log: unsafe extern "C" fn(*const Clip, *const c_char), symbol: unsafe extern "C" fn(*const c_char, *const c_char) -> Handle }
static mut CLIP: Option<&Clip> = None;
unsafe fn find_symbol(library: &CStr, name: &CStr) -> Handle { CLIP.map_or(ptr::null_mut(), |clip| (clip.symbol)(library.as_ptr(), name.as_ptr())) }
#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! { loop {} }

/// How much of the map shows, in percent of what the game shows.
static mut VIEW: i32 = 100;
const WIDEST: i32 = 300;

#[no_mangle]
pub unsafe extern "C" fn clip_plugin_start(clip: &'static Clip) -> i32 { CLIP = Some(clip); 1 }
#[no_mangle]
pub unsafe extern "C" fn clip_plugin_frame() {
    static mut FRAME: u32 = 0;
    FRAME = FRAME.wrapping_add(1);
    tasks();
    if FRAME % 10 == 0 { let _ = view(); }
}
#[no_mangle]
pub unsafe extern "C" fn clip_plugin_key(code: i32, meta: i32, _typing: i32) -> i32 {
    const CTRL: i32 = 0x1000;
    const SHIFT: i32 = 1;
    if meta & CTRL == 0 || meta & SHIFT == 0 { return 0; }
    let step = match code { 69 | 156 => -1, 70 | 81 | 157 => 1, 7 | 144 => 0, _ => return 0 };
    VIEW = if step == 0 { 100 } else { (VIEW - 25 * step).clamp(100, WIDEST) };
    let _ = view();
    1
}
/// As the game made it.
#[no_mangle]
pub unsafe extern "C" fn clip_plugin_stop() { VIEW = 100; let _ = view(); }

unsafe fn unity(name: &CStr) -> Option<Handle> { class_in(c"UnityEngine.CoreModule.dll", c"UnityEngine", name) }
unsafe fn get(object: Handle, name: &CStr) -> Option<Handle> { alive(call(class_of(object)?, object, name)?) }
unsafe fn read<T: Copy>(object: Handle, name: &CStr) -> Option<T> { Some(*unbox(call(class_of(object)?, object, name).filter(|r| !r.is_null())?)?.cast::<T>()) }
unsafe fn set<T>(object: Handle, name: &CStr, mut value: T) -> Option<()> { call_with(class_of(object)?, object, name, &[ptr::from_mut(&mut value).cast()]).map(|_| ()) }
/// The transform of the component or object in a field.
unsafe fn part(owner: Handle, name: &CStr) -> Option<Handle> { get(alive(*field(owner, name)?.cast::<Handle>())?, c"get_transform") }
unsafe fn shown(name: &CStr) -> Option<Handle> { alive(static_field::<usize>(class(c"", name)?, c"Instance")? as Handle) }
/// Whether a task's window is open. The menu for haunting is none.
unsafe fn tasking() -> bool { shown(c"Minigame").is_some_and(|window| class_of(window) != class(c"", c"HauntMenuMinigame")) }
/// The interface. Searching for it takes milliseconds, so it is kept.
unsafe fn hud() -> Option<Handle> {
    static mut HUD: u32 = 0;
    if let Some(hud) = kept(HUD) { return enabled(hud)?.then_some(hud); }
    if HUD != 0 { release(HUD); HUD = 0; }
    let hud = find(class(c"", c"HudManager")?, |hud| enabled(hud))?;
    HUD = keep(hud)?;
    Some(hud)
}
/// Show more of the map behind a task's window, which itself needs the game's own
/// size: tasks measure in distances on the map, so wires would be drawn too long.
/// They also ask the main camera where the mouse is. So another camera draws the
/// map in its place, `by` times as much of it; 1 undoes that.
unsafe fn split(hud: Handle, follower: Handle, by: f32) -> Option<()> {
    static mut MAP: u32 = 0;
    static mut NOW: f32 = 1.0;
    static mut MASK: i32 = 0;
    // A new match has a new main camera, and the other one went with the old.
    let mut map = kept(MAP);
    if map.is_none() { NOW = 1.0; }
    if by == NOW { return None; }
    let kind = unity(c"Camera")?;
    let main = component(follower, kind)?;
    if map.is_none() {
        if MAP != 0 { release(MAP); MAP = 0; }
        let camera = camera()?;
        call_with(kind, camera, c"CopyFrom", &[main])?;
        let place = get(camera, c"get_transform")?;
        let mut stay = false;
        call_with(class_of(place)?, place, c"SetParent", &[get(main, c"get_transform")?, ptr::from_mut(&mut stay).cast()])?;
        set(place, c"set_localPosition", [0.0f32; 3])?;
        set(place, c"set_localScale", [1.0f32; 3])?;
        set(camera, c"set_depth", read::<f32>(main, c"get_depth")? + 0.5)?;
        MAP = keep(camera)?;
        map = Some(camera);
    }
    let map = map?;
    if NOW == 1.0 {
        MASK = read(main, c"get_cullingMask")?;
        set(map, c"set_cullingMask", MASK)?;
        set(main, c"set_cullingMask", 0i32)?;
    }
    if by == 1.0 { set(main, c"set_cullingMask", MASK)?; }
    set(map, c"set_orthographicSize", read::<f32>(main, c"get_orthographicSize")? * by)?;
    set(map, c"set_enabled", by != 1.0)?;
    // What is dark comes from a camera of its own, on a sheet over the map.
    let more = by / NOW;
    NOW = by;
    if let Some(shadows) = component(follower, class(c"", c"ShadowCamera")?).and_then(|s| component(s, kind)) {
        set(shadows, c"set_orthographicSize", read::<f32>(shadows, c"get_orthographicSize")? * more)?;
    }
    let sheet = part(hud, c"ShadowQuad")?;
    let [x, y, z] = read::<[f32; 3]>(sheet, c"get_localScale")?;
    set(sheet, c"set_localScale", [x * more, y * more, z])
}
/// Follow a task's window at once, before it is drawn wrong.
unsafe fn tasks() {
    static mut OPEN: bool = false;
    if VIEW == 100 || tasking() == OPEN { return; }
    OPEN = !OPEN;
    let _ = view();
}
/// Show the chosen part of the map. Everything on the screen hangs on the main
/// camera, so it grows with what the camera sees, and looks the same.
/// Call between frames.
unsafe fn view() -> Option<()> {
    /// What the last change was made to.
    static mut AT: i32 = 100;
    if VIEW == 100 && AT == 100 { return None; }
    let hud = hud()?;
    let follower = alive(*field(hud, c"PlayerCam")?.cast::<Handle>())?;
    let place = get(follower, c"get_transform")?;
    let whole = VIEW as f32 / 100.0;
    let (size, map) = if tasking() { (1.0, whole) } else { (whole, 1.0) };
    let [now, ..] = read::<[f32; 3]>(place, c"get_localScale")?;
    if now != size {
        let _ = split(hud, follower, 1.0);
        // The security cameras hang here too, while somebody watches them. They
        // must stay where they are, and see as much as before.
        static mut WATCHED: [(Handle, [f32; 3]); 16] = [(ptr::null_mut(), [0.0; 3]); 16];
        static mut COUNT: usize = 0;
        COUNT = 0;
        let shadows = component(follower, class(c"", c"ShadowCamera")?).and_then(|s| component(s, unity(c"Camera")?));
        each_in(follower, unity(c"Camera")?, |camera| {
            if Some(camera) != shadows && get(camera, c"get_targetTexture").is_some() {
                let place = get(camera, c"get_transform")?;
                *WATCHED.get_mut(COUNT)? = (place, read(place, c"get_position")?);
                COUNT += 1;
                return None;
            }
            set(camera, c"set_orthographicSize", read::<f32>(camera, c"get_orthographicSize")? * size / now)
        })?;
        set(place, c"set_localScale", [size, size, 1.0])?;
        // Binoculars remember their place in the window instead.
        if shown(c"Minigame").is_some_and(|window| class_of(window) == class(c"", c"FungleSurveillanceMinigame")) { COUNT = 0; }
        for (place, at) in &WATCHED[..COUNT] { let _ = set(*place, c"set_position", *at); }
    }
    let _ = split(hud, follower, map);
    AT = VIEW;
    Some(())
}

/// A new camera, which does not draw yet.
unsafe fn camera() -> Option<Handle> {
    let kind = unity(c"GameObject")?;
    let object = create(kind)?;
    call(kind, object, c".ctor")?;
    let camera = alive(call_with(kind, object, c"AddComponent", &[type_of(unity(c"Camera")?)?])?)?;
    set(camera, c"set_enabled", false)?;
    Some(camera)
}
