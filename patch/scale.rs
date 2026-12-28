//! The size of the interface in the lobby and in a match: Ctrl and minus, plus
//! or zero. With Shift too, how much of the map shows, but only where that is
//! no advantage over other players: in practice, and once dead.
use crate::{il2cpp::*, Handle};
use core::{arch::asm, ffi::CStr, ptr};

/// Percent of the game's own size, at which meetings just fit the window.
static mut PERCENT: i32 = 100;
const SMALLEST: i32 = 40;
static mut LOADED: bool = false;
/// Whether the interface may differ from how the game made it.
static mut CHANGED: bool = false;

/// How much of the map shows, in percent of what the game shows.
static mut VIEW: i32 = 100;
const WIDEST: i32 = 300;

/// Take Ctrl with minus, plus or zero. Call between frames.
pub unsafe fn key(code: i32, meta: i32) -> bool {
    const CTRL: i32 = 0x1000;
    const SHIFT: i32 = 1;
    if meta & CTRL == 0 { return false; }
    let step = match code { 69 | 156 => -1, 70 | 81 | 157 => 1, 7 | 144 => 0, _ => return false };
    if meta & SHIFT != 0 {
        VIEW = if step == 0 { 100 } else { (VIEW - 25 * step).clamp(100, WIDEST) };
        let _ = view();
        return true;
    }
    let to = if step == 0 { 100 } else { (PERCENT + 10 * step).clamp(SMALLEST, 100) };
    if to != PERCENT {
        PERCENT = to;
        CHANGED = true;
        let _ = store(true);
        let _ = apply(true);
    }
    true
}

unsafe fn unity(name: &CStr) -> Option<Handle> { class_in(c"UnityEngine.CoreModule.dll", c"UnityEngine", name) }
unsafe fn get(object: Handle, name: &CStr) -> Option<Handle> { alive(call(class_of(object)?, object, name)?) }
unsafe fn read<T: Copy>(object: Handle, name: &CStr) -> Option<T> { Some(*unbox(call(class_of(object)?, object, name).filter(|r| !r.is_null())?)?.cast::<T>()) }
unsafe fn set<T>(object: Handle, name: &CStr, mut value: T) -> Option<()> { call_with(class_of(object)?, object, name, &[ptr::from_mut(&mut value).cast()]).map(|_| ()) }
/// The transform of the component or object in a field.
unsafe fn part(owner: Handle, name: &CStr) -> Option<Handle> { get(alive(*field(owner, name)?.cast::<Handle>())?, c"get_transform") }

/// Keep the size in the save, or read it from there.
unsafe fn store(write: bool) -> Option<()> {
    let text = invoke(unity(c"Application")?, c"get_persistentDataPath")?;
    // A C# string is its length, then UTF-16.
    let length = *text.cast::<u8>().add(16).cast::<i32>() as usize;
    let name = b"/amongusclip-interface-size\0";
    let mut path = [0u8; 256];
    if length + name.len() > path.len() { return None; }
    for (i, byte) in path.iter_mut().enumerate().take(length) { *byte = u8::try_from(*text.cast::<u8>().add(20).cast::<u16>().add(i)).ok()?; }
    for (i, byte) in name.iter().enumerate() { path[length + i] = *byte; }
    // Linux's numbers for ARM64, and for the flags.
    const OPEN: usize = 56;
    const CLOSE: usize = 57;
    const READ: usize = 63;
    const WRITE: usize = 64;
    const CREATE: usize = 0o1101; // to write, from empty
    let file = system(OPEN, [-100isize as usize, path.as_ptr() as usize, if write { CREATE } else { 0 }, 0o600]);
    let file = usize::try_from(file).ok()?;
    let mut saved = PERCENT as u8;
    let moved = system(if write { WRITE } else { READ }, [file, ptr::from_mut(&mut saved) as usize, 1, 0]);
    system(CLOSE, [file, 0, 0, 0]);
    if !write && moved == 1 && (SMALLEST..=100).contains(&i32::from(saved)) { PERCENT = saved.into(); }
    Some(())
}
/// Ask Linux directly; a patch has no C library.
unsafe fn system(call: usize, [a, b, c, d]: [usize; 4]) -> isize {
    let result;
    asm!("svc 0", in("x8") call, inlateout("x0") a => result, in("x1") b, in("x2") c, in("x3") d, options(nostack));
    result
}

/// The live object of a class of which the game has one. Searching for it takes
/// milliseconds, so it is kept.
struct Only { name: &'static CStr, handle: u32 }
impl Only {
    const fn new(name: &'static CStr) -> Self { Self { name, handle: 0 } }
    unsafe fn get(&mut self) -> Option<Handle> {
        if let Some(object) = kept(self.handle) { return enabled(object)?.then_some(object); }
        if self.handle != 0 { release(self.handle); self.handle = 0; }
        let object = find(class(c"", self.name)?, |o| enabled(o))?;
        self.handle = keep(object)?;
        Some(object)
    }
}
static mut HUD: Only = Only::new(c"HudManager");
static mut STAMPER: Only = Only::new(c"ModManager");
unsafe fn shown(name: &CStr) -> Option<Handle> { alive(static_field::<usize>(class(c"", name)?, c"Instance")? as Handle) }

/// Whether seeing more of the map takes nothing from other players.
unsafe fn may_look() -> Option<bool> {
    const PRACTICE: i32 = 2; // NetworkModes.FreePlay
    static mut CLIENT: Only = Only::new(c"AmongUsClient");
    shown(c"ShipStatus")?;
    if *field(CLIENT.get()?, c"NetworkMode")?.cast::<i32>() == PRACTICE { return Some(true); }
    let me = alive(static_field::<usize>(class(c"", c"PlayerControl")?, c"LocalPlayer")? as Handle)?;
    let data = alive(call(class_of(me)?, me, c"get_Data")?)?;
    Some(*field(data, c"<IsDead>k__BackingField").or(field(data, c"IsDead"))? != 0)
}
/// Show the chosen part of the map. Everything on the screen hangs on the main
/// camera, so it grows with what the camera sees, and looks the same.
/// Call between frames.
pub unsafe fn view() -> Option<()> {
    /// What the last change was made to.
    static mut AT: i32 = 100;
    let to = if VIEW != 100 && may_look() == Some(true) { VIEW } else { 100 };
    if to == 100 && AT == 100 { return None; }
    let hud = HUD.get()?;
    let follower = alive(*field(hud, c"PlayerCam")?.cast::<Handle>())?;
    let place = get(follower, c"get_transform")?;
    let size = to as f32 / 100.0;
    let [now, ..] = read::<[f32; 3]>(place, c"get_localScale")?;
    if now != size {
        set(place, c"set_localScale", [size, size, 1.0])?;
        each_in(follower, unity(c"Camera")?, |camera| set(camera, c"set_orthographicSize", read::<f32>(camera, c"get_orthographicSize")? * size / now))?;
    }
    AT = to;
    CHANGED = true;
    apply(now != size)
}

/// A camera that never draws. The game puts its buttons at the edges of what a
/// camera sees, so this one stands in where that should be something else.
struct Ruler(u32);
impl Ruler {
    unsafe fn get(&mut self, height: f32, aspect: f32) -> Option<Handle> {
        let camera = if let Some(camera) = kept(self.0) { camera } else {
            let kind = unity(c"GameObject")?;
            let object = create(kind)?;
            call(kind, object, c".ctor")?;
            let camera = alive(call_with(kind, object, c"AddComponent", &[type_of(unity(c"Camera")?)?])?)?;
            set(camera, c"set_enabled", false)?;
            set(camera, c"set_orthographic", true)?;
            self.0 = keep(camera)?;
            camera
        };
        set(camera, c"set_orthographicSize", height)?;
        // It does not follow the window by itself.
        set(camera, c"set_aspect", aspect)?;
        Some(camera)
    }
}

/// A number the game chose, which this patch replaces with its own.
struct Chosen { game: f32, ours: f32 }
impl Chosen {
    const fn new() -> Self { Self { game: 0.0, ours: f32::NAN } }
    /// Replace it, given what is there now. Returns the value to put there.
    fn change(&mut self, now: f32, to: impl Fn(f32) -> f32) -> f32 {
        if now != self.ours { self.game = now; }
        self.ours = to(self.game);
        self.ours
    }
}

/// Resize the interface as a whole.
unsafe fn frame(hud: Handle, eye: Handle, [intro, meeting]: [Option<Handle>; 2], [height, real, aspect]: [f32; 3], scale: f32) -> Option<()> {
    set(get(hud, c"get_transform")?, c"set_localScale", [scale, scale, 1.0])?;

    // What covers the whole screen does not shrink with the rest, nor does the
    // camera, from which the game measures some places.
    let full = |place: Option<Handle>, [x, y, z]: [f32; 3]| place.and_then(|p| set(p, c"set_localScale", [x / scale, y / scale, z]));
    let one = [1.0; 3];
    full(get(eye, c"get_transform"), [height / real, height / real, 1.0]);
    full(part(hud, c"KillOverlay"), one);
    full(part(hud, c"AlertFlash"), one);
    full(part(hud, c"shhhEmblem").and_then(|e| get(e, c"get_parent")), one);
    full(part(hud, c"FullScreen"), [15.0, 10.0, 1.0]);
    full(intro.and_then(|i| get(i, c"get_transform")), one);
    if let Some(wall) = meeting.and_then(|m| part(m, c"BlackBackground")) {
        static mut WALL: [Chosen; 2] = [const { Chosen::new() }; 2];
        let [x, y, z] = read::<[f32; 3]>(wall, c"get_localScale")?;
        set(wall, c"set_localScale", [WALL[0].change(x, |x| x / scale), WALL[1].change(y, |y| y / scale), z])?;
    }

    // The task list and the chat know only the game's own size, so the corner
    // they belong to moves instead. The task list asks the real camera for it.
    let tasks = part(hud, c"TaskStuff")?;
    let chat = part(hud, c"Chat")?;
    let up = height / scale - height;
    let list = height / scale - real;
    set(tasks, c"set_localPosition", [-list * aspect, list, read::<[f32; 3]>(tasks, c"get_localPosition")?[2]])?;
    set(chat, c"set_localPosition", [up * aspect, up, read::<[f32; 3]>(chat, c"get_localPosition")?[2]])?;

    if let Some(tracker) = alive(*field(hud, c"roomTracker")?.cast::<Handle>()) {
        // The room's name slides between two heights.
        static mut HEIGHTS: [Chosen; 2] = [const { Chosen::new() }; 2];
        let place = get(tracker, c"get_transform")?;
        let [x, y, z] = read::<[f32; 3]>(place, c"get_localPosition")?;
        for (i, name) in [c"SourceY", c"TargetY"].into_iter().enumerate() {
            let value = field(tracker, name)?.cast::<f32>();
            let old = *value;
            *value = HEIGHTS[i].change(old, |y| y - up);
            if y == old && *value != old { set(place, c"set_localPosition", [x, *value, z])?; }
        }
    }
    if let Some(stamp) = STAMPER.get().and_then(|m| part(m, c"ModStamp")) {
        static mut STAMP: Chosen = Chosen::new();
        let size = STAMP.change(read::<[f32; 3]>(stamp, c"get_localScale")?[0], |s| s * scale * real / height);
        set(stamp, c"set_localScale", [size, size, 1.0])?;
    }
    Some(())
}

/// In a window narrower than any phone, the black screen in the main menu
/// sticks out from behind its frame. Move it back. Call between frames.
pub unsafe fn menu() -> Option<()> {
    static mut MENU: Only = Only::new(c"MainMenuManager");
    static mut PLACE: Chosen = Chosen::new();
    static mut MOVED: bool = false;
    /// How far the visible frame reaches into its picture.
    const BORDER: f32 = 0.2;
    let screen = unity(c"Screen")?;
    let side = |name: &CStr| Some(*unbox(invoke(screen, name)?)?.cast::<i32>());
    let narrow = side(c"get_width")? * 4 < side(c"get_height")? * 5;
    if !narrow && !MOVED || HUD.get().is_some() { return None; }
    let menu = get(MENU.get()?, c"get_transform")?;
    let part = |path: &CStr| alive(call_with(class_of(menu)?, menu, c"Find", &[string(path)?])?);
    let frame = part(c"MainUI/AspectScaler/RightPanel")?;
    let black = part(c"MainUI/AspectScaler/RightPanel/MaskedBlackScreen")?;
    let [now, y, z] = read::<[f32; 3]>(black, c"get_localPosition")?;
    let unit = read::<[f32; 3]>(frame, c"get_lossyScale")?[0];
    // Bounds are the centre, then half the size.
    let left = |place: Handle| { let [x, _, _, half, ..] = read::<[f32; 6]>(component(place, unity(c"SpriteRenderer")?)?, c"get_bounds")?; Some(x - half) };
    let over = left(frame)? + BORDER - left(black)?;
    let x = PLACE.change(now, |game| if narrow { game.max(now + over / unit) } else { game });
    MOVED = narrow;
    if x != now { set(black, c"set_localPosition", [x, y, z])?; }
    Some(())
}

/// Bring the whole interface to the chosen size. The game adds parts all the
/// time, so this runs often. Call between frames.
pub unsafe fn apply(mut resized: bool) -> Option<()> {
    if !LOADED { LOADED = true; let _ = store(false); CHANGED = PERCENT != 100; }
    if !CHANGED { return None; }
    let hud = HUD.get()?;
    let eye = alive(*field(hud, c"UICamera")?.cast::<Handle>())?;
    let real = read::<f32>(eye, c"get_orthographicSize")?;
    let height = real / read::<[f32; 3]>(get(alive(*field(hud, c"PlayerCam")?.cast::<Handle>())?, c"get_transform")?, c"get_localScale")?[0];
    let scale = PERCENT as f32 / 100.0;
    // What the resized interface has room for, and what the game itself shows.
    static mut ROOM: Ruler = Ruler(0);
    static mut PLAIN: Ruler = Ruler(0);
    let aspect = read::<f32>(eye, c"get_aspect")?;
    let room = ROOM.get(height / scale, aspect)?;
    let plain = PLAIN.get(height, aspect)?;
    let tasks = part(hud, c"TaskStuff")?;
    let chat = part(hud, c"Chat")?;
    let cover = [shown(c"IntroCutscene"), shown(c"MeetingHud")];

    // Most of it stays once done, until the game puts up something new.
    static mut DONE: (Handle, [Option<Handle>; 2], f32) = (ptr::null_mut(), [None; 2], 0.0);
    if DONE.0 != hud || DONE.2 != aspect { resized = true; }
    if resized || DONE.1 != cover {
        DONE = (hud, cover, aspect);
        frame(hud, eye, cover, [height, real, aspect], scale)?;
    }

    let buttons = class(c"", c"AspectPosition")?;
    // There are many, and finding a field by its name takes a while.
    static mut CAMERA: usize = 0;
    let camera_of = |button: Handle| {
        if CAMERA == 0 { CAMERA = field(button, c"parentCam")? as usize - button as usize; }
        Some(button.cast::<u8>().add(CAMERA).cast::<Handle>())
    };
    let measure = |button: Handle, by: Handle| {
        let camera = camera_of(button)?;
        if *camera == by && !resized { return None; }
        *camera = by;
        call(class_of(button)?, button, c"AdjustPosition").map(|_| ())
    };
    each_in(hud, buttons, |button| {
        let camera = *camera_of(button)?;
        if !resized && (camera == room || camera == plain) { return None; }
        let place = get(button, c"get_transform")?;
        let within = |corner: Handle| Some(*unbox(call_with(class_of(place)?, place, c"IsChildOf", &[corner])?)?.cast::<u8>() != 0);
        if within(tasks)? { return if resized { measure(button, camera) } else { None }; }
        measure(button, if within(chat)? { plain } else { room })
    })?;
    // A task's window hangs on the real camera, but keeps its size.
    if let Some(task) = shown(c"Minigame") { each_in(task, buttons, |button| measure(button, plain))?; }
    Some(())
}
