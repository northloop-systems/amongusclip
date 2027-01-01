//! The size of the interface in the lobby and in a match: Ctrl and minus, plus
//! or zero. With Shift too, how much of the map shows.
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

pub unsafe fn unity(name: &CStr) -> Option<Handle> { class_in(c"UnityEngine.CoreModule.dll", c"UnityEngine", name) }
pub unsafe fn get(object: Handle, name: &CStr) -> Option<Handle> { alive(call(class_of(object)?, object, name)?) }
pub unsafe fn read<T: Copy>(object: Handle, name: &CStr) -> Option<T> { Some(*unbox(call(class_of(object)?, object, name).filter(|r| !r.is_null())?)?.cast::<T>()) }
pub unsafe fn set<T>(object: Handle, name: &CStr, mut value: T) -> Option<()> { call_with(class_of(object)?, object, name, &[ptr::from_mut(&mut value).cast()]).map(|_| ()) }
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
pub struct Only { name: &'static CStr, handle: u32 }
impl Only {
    pub const fn new(name: &'static CStr) -> Self { Self { name, handle: 0 } }
    pub unsafe fn get(&mut self) -> Option<Handle> {
        if let Some(object) = kept(self.handle) { return enabled(object)?.then_some(object); }
        if self.handle != 0 { release(self.handle); self.handle = 0; }
        let object = find(class(c"", self.name)?, |o| enabled(o))?;
        self.handle = keep(object)?;
        Some(object)
    }
}
static mut HUD: Only = Only::new(c"HudManager");
/// The interface's camera and size. None in the menus.
pub unsafe fn window() -> Option<(Handle, f32)> {
    let hud = HUD.get()?;
    Some((alive(*field(hud, c"UICamera")?.cast::<Handle>())?, PERCENT as f32 / 100.0))
}
/// How much larger than the game made it a part of the interface is on the map.
/// None for anything else.
pub unsafe fn grown(part: Handle) -> Option<f32> {
    let hud = get(HUD.get()?, c"get_transform")?;
    let place = get(part, c"get_transform")?;
    let inside = call_with(class_of(place)?, place, c"IsChildOf", &[hud]).filter(|answer| !answer.is_null())?;
    if *unbox(inside)?.cast::<u8>() == 0 { return None; }
    Some(read::<[f32; 3]>(hud, c"get_lossyScale")?[0])
}
unsafe fn shown(name: &CStr) -> Option<Handle> { alive(static_field::<usize>(class(c"", name)?, c"Instance")? as Handle) }

/// Whether a task's window is open. The menu for haunting is none.
pub unsafe fn tasking() -> bool {
    shown(c"Minigame").is_some_and(|window| class_of(window) != class(c"", c"HauntMenuMinigame"))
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
pub unsafe fn tasks() {
    static mut OPEN: bool = false;
    if VIEW == 100 || tasking() == OPEN { return; }
    OPEN = !OPEN;
    let _ = view();
}
/// Show the chosen part of the map. Everything on the screen hangs on the main
/// camera, so it grows with what the camera sees, and looks the same.
/// Call between frames.
pub unsafe fn view() -> Option<()> {
    /// What the last change was made to.
    static mut AT: i32 = 100;
    if VIEW == 100 && AT == 100 { return None; }
    let hud = HUD.get()?;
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
    CHANGED = true;
    apply(now != size)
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

/// A camera that never draws. The game puts its buttons at the edges of what a
/// camera sees, so this one stands in where that should be something else.
struct Ruler(u32);
impl Ruler {
    unsafe fn get(&mut self, height: f32, aspect: f32) -> Option<Handle> {
        let camera = if let Some(camera) = kept(self.0) { camera } else {
            let camera = camera()?;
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

/// Keep the black screen behind the intro, the intro itself and the scene where
/// somebody is thrown out as large as the window: else the map would show around
/// them. The game makes them when they start, so look at every picture. Call
/// between frames.
pub unsafe fn cover() -> Option<()> {
    static mut BLACK: [Chosen; 2] = [const { Chosen::new() }; 2];
    if PERCENT == 100 { return None; }
    let hud = HUD.get()?;
    let scale = PERCENT as f32 / 100.0;
    let black = part(hud, c"FullScreen")?;
    let [x, y, z] = read::<[f32; 3]>(black, c"get_localScale")?;
    let to = [BLACK[0].change(x, |x| x / scale), BLACK[1].change(y, |y| y / scale), z];
    if to != [x, y, z] { set(black, c"set_localScale", to)?; }
    if let Some(exile) = shown(c"ExileController").and_then(|scene| get(scene, c"get_transform")) {
        static mut EXILE: [Chosen; 2] = [const { Chosen::new() }; 2];
        let [x, y, z] = read::<[f32; 3]>(exile, c"get_localScale")?;
        let to = [EXILE[0].change(x, |x| x / scale), EXILE[1].change(y, |y| y / scale), z];
        if to != [x, y, z] { set(exile, c"set_localScale", to)?; }
    }
    if *field(hud, c"<IsIntroDisplayed>k__BackingField")? == 0 { return None; }
    let intro = child(hud, c"IntroCutscene(Clone)")?;
    set(intro, c"set_localScale", [1.0 / scale, 1.0 / scale, 1.0])
}
/// The transform of what hangs directly on the interface under this name.
unsafe fn child(hud: Handle, name: &CStr) -> Option<Handle> {
    let place = get(hud, c"get_transform")?;
    alive(call_with(class_of(place)?, place, c"Find", &[string(name)?])?)
}

/// Resize the interface as a whole.
unsafe fn frame(hud: Handle, eye: Handle, [start, meeting]: [Option<Handle>; 2], [height, real, aspect]: [f32; 3], scale: f32) -> Option<()> {
    set(get(hud, c"get_transform")?, c"set_localScale", [scale, scale, 1.0])?;

    // What covers the whole screen does not shrink with the rest, nor does the
    // camera, from which the game measures some places.
    let full = |place: Option<Handle>, [x, y, z]: [f32; 3]| place.and_then(|p| set(p, c"set_localScale", [x / scale, y / scale, z]));
    let one = [1.0; 3];
    full(get(eye, c"get_transform"), [height / real, height / real, 1.0]);
    full(part(hud, c"KillOverlay"), one);
    full(part(hud, c"AlertFlash"), one);
    full(part(hud, c"shhhEmblem").and_then(|e| get(e, c"get_parent")), one);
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

    // The lobby's start button and the line above it hang on the middle.
    if let Some(start) = start {
        static mut START: Chosen = Chosen::new();
        let [x, y, z] = read::<[f32; 3]>(start, c"get_localPosition")?;
        set(start, c"set_localPosition", [x, START.change(y, |y| y - up), z])?;
    }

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

/// The friends button and its windows outlive the interface: the game takes them
/// out before a lobby ends, and puts them into the next one's. They keep how large
/// they look then, so without this they would shrink again in every lobby.
unsafe fn friends() -> Option<()> {
    static mut FRIENDS: Only = Only::new(c"FriendsListManager");
    static mut INSIDE: [Handle; 3] = [ptr::null_mut(); 3];
    let owner = FRIENDS.get()?;
    let parts = [(c"FriendsListButton", c"FriendsListButtonPrefab"), (c"Ui", c"UiPrefab"), (c"ConfirmationScreen", c"ConfirmationScreenPrefab")];
    for (i, (part_name, original)) in parts.into_iter().enumerate() {
        let Some(place) = part(owner, part_name) else { continue };
        let inside = get(place, c"get_parent").unwrap_or(ptr::null_mut());
        if inside == INSIDE[i] { continue; }
        INSIDE[i] = inside;
        set(place, c"set_localScale", read::<[f32; 3]>(part(owner, original)?, c"get_localScale")?)?;
    }
    Some(())
}

/// Bring the whole interface to the chosen size. The game adds parts all the
/// time, so this runs often. Call between frames.
pub unsafe fn apply(mut resized: bool) -> Option<()> {
    if !LOADED { LOADED = true; let _ = store(false); CHANGED = PERCENT != 100; }
    if !CHANGED { return None; }
    let _ = friends();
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
    let start = child(hud, c"GameStartManager");
    let cover = [start, shown(c"MeetingHud")];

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
        let own = within(chat)? || start.is_some_and(|start| within(start) == Some(true));
        measure(button, if own { plain } else { room })
    })?;
    // The windows of tasks, cosmetics and the lobby's settings hang on the real
    // camera, next to the interface, but keep their size.
    let inside = get(hud, c"get_transform")?;
    let camera = get(alive(*field(hud, c"PlayerCam")?.cast::<Handle>())?, c"get_transform")?;
    for mut i in 0..read::<i32>(camera, c"get_childCount")? {
        let window = call_with(class_of(camera)?, camera, c"GetChild", &[ptr::from_mut(&mut i).cast()])?;
        if window != inside { each_in(window, buttons, |button| measure(button, plain)); }
    }
    Some(())
}
