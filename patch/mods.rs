//! Loads mods into the running game. src/mods.rs says which, in a list next
//! to them that can change at any time. docs/mods.md describes what mods can
//! do. All of this happens on the main thread, between frames.
use crate::{hook, il2cpp::{self, export}, log, find_symbol, Handle};
use core::{ffi::{c_char, CStr}, mem::transmute, ptr};

/// What a mod gets. New things can only come at the end, with a new version.
#[repr(C)]
pub struct Clip {
    version: i32,
    /// This mod's place, from 1.
    number: i32,
    name: *const c_char,
    log: unsafe extern "C" fn(&Clip, *const c_char),
    symbol: unsafe extern "C" fn(*const c_char, *const c_char) -> Handle,
    class: unsafe extern "C" fn(*const c_char, *const c_char, *const c_char) -> Handle,
    method: unsafe extern "C" fn(Handle, *const c_char, i32) -> Handle,
    field: unsafe extern "C" fn(Handle, *const c_char) -> i64,
    call: unsafe extern "C" fn(Handle, Handle, *const Handle, *mut i32) -> Handle,
    object: unsafe extern "C" fn(Handle) -> Handle,
    hook: unsafe extern "C" fn(&Clip, Handle, Handle, *mut Handle) -> i32,
    unhook: unsafe extern "C" fn(&Clip, Handle) -> i32,
    /// The same for a native function, by its address.
    hook_code: unsafe extern "C" fn(&Clip, Handle, Handle, *mut Handle) -> i32,
    unhook_code: unsafe extern "C" fn(&Clip, Handle) -> i32,
}
const VERSION: i32 = 1;

type Start = unsafe extern "C" fn(*const Clip) -> i32;
type Plain = unsafe extern "C" fn();
type Key = unsafe extern "C" fn(i32, i32, i32) -> i32;
type Config = unsafe extern "C" fn(i32) -> i32;
const LONGEST: usize = 128;
struct Mod { on: bool, file: [u8; LONGEST], name: [u8; LONGEST], clip: Clip, frame: Option<Plain>, key: Option<Key>, config: Option<Config>, stop: Option<Plain> }
const MOST: usize = 32;
static mut MODS: [Option<Mod>; MOST] = [const { None }; MOST];

/// Where DroidBridge shows the game's save folder.
const FOLDERS: [&CStr; 2] = [c"/tmp/.mods/", c"/data/user/.mods/"];
static mut FOLDER: Option<&CStr> = None;

macro_rules! libc { ($name:expr, $type:ty) => {{
    let found = find_symbol(c"libil2cpp.so", $name);
    if found.is_null() { return None; }
    transmute::<Handle, $type>(found)
}}; }

/// A text of limited length that always ends with a zero.
struct Line { text: [u8; 1024], length: usize }
impl Line {
    fn new(parts: &[&[u8]]) -> Self {
        let mut line = Self { text: [0; 1024], length: 0 };
        for byte in parts.iter().flat_map(|part| part.iter()) { if line.length < 1022 { line.text[line.length] = *byte; line.length += 1; } }
        line
    }
    unsafe fn c(&self) -> &CStr { CStr::from_ptr(self.text.as_ptr().cast()) }
}

/// Into the log, and to the terminal in which AmongUsClip was started.
unsafe fn say(parts: &[&[u8]]) {
    let mut line = Line::new(parts);
    log(line.c());
    line.text[line.length] = b'\n';
    let _ = pass_on(&line.text[..line.length + 1]);
}
unsafe fn pass_on(text: &[u8]) -> Option<()> {
    /// A mod may say something in each frame. This is enough for a look.
    static mut LEFT: usize = 1 << 20;
    LEFT = LEFT.checked_sub(text.len())?;
    add(b"said", text)
}
/// Add something to the end of a file for AmongUsClip.
unsafe fn add(name: &[u8], text: &[u8]) -> Option<()> {
    let path = Line::new(&[FOLDER?.to_bytes(), name]);
    // To write, at the end, and make it if needed.
    let file = libc!(c"open", unsafe extern "C" fn(*const c_char, i32, ...) -> i32)(path.c().as_ptr(), 0o2101, 0o600);
    if file < 0 { return None; }
    libc!(c"write", unsafe extern "C" fn(i32, *const u8, usize) -> isize)(file, text.as_ptr(), text.len());
    libc!(c"close", unsafe extern "C" fn(i32) -> i32)(file);
    Some(())
}
/// Ask AmongUsClip for something, such as `off hello`. src/mods.rs says what it does.
pub unsafe fn want(parts: &[&[u8]]) -> Option<()> {
    let mut line = Line::new(parts);
    line.text[line.length] = b'\n';
    add(b"want", &line.text[..line.length + 1])
}
/// What the page for mods shows, if this game can have mods.
pub unsafe fn shown(to: &mut [u8]) -> Option<&[u8]> { read(b"shown", to) }
/// A file that it names.
pub unsafe fn file<'a>(name: &[u8], to: &'a mut [u8]) -> Option<&'a [u8]> { read(name, to).filter(|file| !file.is_empty()) }
/// One of AmongUsClip's files, if it is there.
unsafe fn read<'a>(name: &[u8], to: &'a mut [u8]) -> Option<&'a [u8]> {
    let open = libc!(c"open", unsafe extern "C" fn(*const c_char, i32, ...) -> i32);
    let mut file = -1;
    for folder in FOLDERS {
        if FOLDER.is_some_and(|known| known != folder) { continue; }
        file = open(Line::new(&[folder.to_bytes(), name]).c().as_ptr(), 0);
        if file >= 0 { FOLDER = Some(folder); break; }
    }
    if file < 0 { return None; }
    let read = libc!(c"read", unsafe extern "C" fn(i32, *mut u8, usize) -> isize);
    let mut size = 0;
    while size < to.len() { match read(file, to.as_mut_ptr().add(size), to.len() - size) { n @ 1.. => size += n as usize, _ => break } }
    libc!(c"close", unsafe extern "C" fn(i32) -> i32)(file);
    Some(&to[..size])
}

unsafe extern "C" fn mod_log(clip: &Clip, text: *const c_char) {
    if !text.is_null() { say(&[CStr::from_ptr(clip.name).to_bytes(), b": ", CStr::from_ptr(text).to_bytes()]); }
}
unsafe extern "C" fn symbol(library: *const c_char, name: *const c_char) -> Handle {
    if library.is_null() || name.is_null() { return ptr::null_mut(); }
    find_symbol(CStr::from_ptr(library), CStr::from_ptr(name))
}
unsafe extern "C" fn class(assembly: *const c_char, namespace: *const c_char, name: *const c_char) -> Handle {
    if assembly.is_null() || namespace.is_null() || name.is_null() { return ptr::null_mut(); }
    il2cpp::look_class(CStr::from_ptr(assembly), CStr::from_ptr(namespace), CStr::from_ptr(name)).unwrap_or(ptr::null_mut())
}
unsafe extern "C" fn method(class: Handle, name: *const c_char, count: i32) -> Handle {
    if class.is_null() || name.is_null() { return ptr::null_mut(); }
    il2cpp::look_method(class, CStr::from_ptr(name), count).unwrap_or(ptr::null_mut())
}
unsafe extern "C" fn field(class: Handle, name: *const c_char) -> i64 {
    if class.is_null() || name.is_null() { return -1; }
    il2cpp::look_field(class, CStr::from_ptr(name)).map_or(-1, |offset| offset as i64)
}
unsafe extern "C" fn call(method: Handle, object: Handle, arguments: *const Handle, failed: *mut i32) -> Handle {
    let result = if method.is_null() { None } else { il2cpp::run(method, object, arguments) };
    if !failed.is_null() { *failed = i32::from(result.is_none()); }
    result.unwrap_or(ptr::null_mut())
}
unsafe extern "C" fn object(class: Handle) -> Handle {
    if class.is_null() { return ptr::null_mut(); }
    il2cpp::find(class, |found| il2cpp::enabled(found)).unwrap_or(ptr::null_mut())
}
/// A method starts with the address of its code.
unsafe extern "C" fn add_hook(clip: &Clip, method: Handle, function: Handle, original: *mut Handle) -> i32 {
    add_code_hook(clip, if method.is_null() { method } else { *method.cast::<Handle>() }, function, original)
}
unsafe extern "C" fn remove_hook(clip: &Clip, method: Handle) -> i32 {
    if method.is_null() { 0 } else { remove_code_hook(clip, *method.cast::<Handle>()) }
}
unsafe extern "C" fn add_code_hook(clip: &Clip, code: Handle, function: Handle, original: *mut Handle) -> i32 {
    let done = hook::add(clip.number as usize, code, function, original);
    if let Err(why) = done { say(&[CStr::from_ptr(clip.name).to_bytes(), b": a hook is not possible: ", why]); }
    i32::from(done.is_ok())
}
unsafe extern "C" fn remove_code_hook(clip: &Clip, code: Handle) -> i32 { i32::from(hook::remove(clip.number as usize, Some(code))) }

fn keep(text: &[u8]) -> [u8; LONGEST] {
    let mut to = [0; LONGEST];
    let length = text.len().min(LONGEST - 1);
    to[..length].copy_from_slice(&text[..length]);
    to
}
fn kept(text: &[u8; LONGEST]) -> &[u8] { text.split(|b| *b == 0).next().unwrap_or_default() }

unsafe fn load(place: usize, file: &[u8], name: &[u8]) -> Option<()> {
    let mods = &mut *ptr::addr_of_mut!(MODS);
    // It stays in its place even if it does not start, so that it is not tried again.
    let mod_ = mods.get_mut(place)?.insert(Mod {
        on: false, file: keep(file), name: keep(name), frame: None, key: None, config: None, stop: None,
        clip: Clip { version: VERSION, number: place as i32 + 1, name: ptr::null(), log: mod_log, symbol, class, method, field, call, object, hook: add_hook, unhook: remove_hook, hook_code: add_code_hook, unhook_code: remove_code_hook },
    });
    mod_.clip.name = mod_.name.as_ptr().cast();
    let path = Line::new(&[FOLDER?.to_bytes(), file]);
    let library = libc!(c"dlopen", unsafe extern "C" fn(*const c_char, i32) -> Handle)(path.c().as_ptr(), 2);
    if library.is_null() {
        let why = libc!(c"dlerror", unsafe extern "C" fn() -> *const c_char)();
        say(&[b"mod ", name, b" does not load: ", if why.is_null() { b"" } else { CStr::from_ptr(why).to_bytes() }]);
        return None;
    }
    let symbol = libc!(c"dlsym", unsafe extern "C" fn(Handle, *const c_char) -> Handle);
    // The second name is from when mods were called plugins.
    let find = |new: &CStr, old: &CStr| { let found = symbol(library, new.as_ptr()); if found.is_null() { symbol(library, old.as_ptr()) } else { found } };
    let start = find(c"clip_mod_start", c"clip_plugin_start");
    if start.is_null() {
        say(&[b"mod ", name, b" is none: it has no clip_mod_start"]);
        return None;
    }
    if transmute::<Handle, Start>(start)(&mod_.clip) == 0 {
        hook::remove(place + 1, None);
        say(&[b"mod ", name, b" does not want to start"]);
        return None;
    }
    // Each of these is optional; a null pointer becomes None.
    mod_.frame = transmute::<Handle, Option<Plain>>(find(c"clip_mod_frame", c"clip_plugin_frame"));
    mod_.key = transmute::<Handle, Option<Key>>(find(c"clip_mod_key", c"clip_plugin_key"));
    mod_.config = transmute::<Handle, Option<Config>>(symbol(library, c"clip_mod_config".as_ptr()));
    mod_.stop = transmute::<Handle, Option<Plain>>(find(c"clip_mod_stop", c"clip_plugin_stop"));
    mod_.on = true;
    say(&[b"mod ", name, b" is on"]);
    Some(())
}
/// Its code stays in memory, since one of the game's threads may still be in it.
unsafe fn unload(place: usize) {
    let mods = &mut *ptr::addr_of_mut!(MODS);
    let Some(mod_) = &mods[place] else { return; };
    if mod_.on {
        if let Some(stop) = mod_.stop { stop(); }
        hook::remove(place + 1, None);
        say(&[b"mod ", kept(&mod_.name), b" is off"]);
    }
    mods[place] = None;
}

/// Each line of the list is a mod's file, a tab and its name, or `!` and
/// something to tell the user.
unsafe fn update() -> Option<()> {
    static mut LIST: [u8; 1 << 14] = [0; 1 << 14];
    static mut BEFORE: ([u8; 1 << 14], usize) = ([0; 1 << 14], 0);
    let list = read(b"list", &mut *ptr::addr_of_mut!(LIST))?;
    let (before, length) = &mut *ptr::addr_of_mut!(BEFORE);
    if *list == before[..*length] { return None; }
    let lines = || list.split(|b| *b == b'\n').filter(|line| !line.is_empty());
    let entries = || lines().filter_map(|line| line.iter().position(|b| *b == b'\t').map(|tab| (&line[..tab], &line[tab + 1..])));
    let is = |place: usize, file: &[u8]| (*ptr::addr_of!(MODS))[place].as_ref().is_some_and(|mod_| kept(&mod_.file) == file);
    for line in lines().filter(|line| !before[..*length].split(|b| *b == b'\n').any(|old| old == *line)) { if let Some(text) = line.strip_prefix(b"!") { say(&[text]); } }
    before[..list.len()].copy_from_slice(list);
    *length = list.len();
    // What came last may need the ones before.
    for place in (0..MOST).rev() { if !entries().any(|(file, _)| is(place, file)) { unload(place); } }
    for (file, name) in entries() {
        if (0..MOST).any(|place| is(place, file)) { continue; }
        match (0..MOST).find(|place| (*ptr::addr_of!(MODS))[*place].is_none()) {
            Some(place) => { let _ = load(place, file, name); }
            None => say(&[b"mod ", name, b" is one too many"]),
        }
    }
    Some(())
}

/// After AmongUsClip's own changes, in each frame.
pub unsafe fn frame(number: usize) {
    if export(c"il2cpp_init").is_null() || !il2cpp::loaded() { return; }
    if number % 30 == 0 { let _ = update(); }
    for place in 0..MOST { if let Some(frame) = (*ptr::addr_of!(MODS))[place].as_ref().and_then(|mod_| mod_.frame) { frame(); } }
}
/// What a mod says about its settings, or let it show them: 0 if it has none, 2 while it shows them, and otherwise 1.
pub unsafe fn config(id: &[u8], show: bool) -> i32 {
    // Its file is called after it, with a number that changes.
    let is = |file: &[u8]| file.iter().rposition(|b| *b == b'-').is_some_and(|end| file[..end] == *id);
    (*ptr::addr_of!(MODS)).iter().flatten().find(|mod_| mod_.on && is(kept(&mod_.file))).and_then(|mod_| mod_.config).map_or(0, |config| config(i32::from(show)))
}
/// Returns whether one of them wants the key for itself.
pub unsafe fn key(code: i32, meta: i32, typing: i32) -> bool {
    (0..MOST).any(|place| (*ptr::addr_of!(MODS))[place].as_ref().and_then(|mod_| mod_.key).is_some_and(|key| key(code, meta, typing) != 0))
}
