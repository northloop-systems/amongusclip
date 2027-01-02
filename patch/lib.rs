//! AmongUsClip's changes to Among Us: PC keyboard controls, chat keys, the
//! interface's size, the buttons in a match, friend requests, the mod stamp, the
//! practice start, plugins and the menu's page for them. DroidBridge loads this into the running game; the
//! game's files stay as Innersloth signed them. The interface is described in
//! DroidBridge's docs/patches.md. All calls come from Unity's main thread,
//! between frames.
#![no_std]
#![no_builtins]
#![allow(clippy::missing_safety_doc)]
mod arm;
mod draw;
mod friends;
mod grid;
mod hook;
mod il2cpp;
mod make;
mod maps;
mod memory;
mod page;
mod plugins;
mod scale;
mod stamp;
mod state;

use core::{ffi::{c_char, c_void, CStr}, ptr};
use il2cpp::{alive, call, call_with, class, class_in, class_of, enabled, export, field, find, invoke, is, keep, kept, position, release, set_static, static_field, string, unbox};

type Handle = *mut c_void;
/// Whose the patch's own hooks are. Plugins count from 1.
const OWNER: usize = 0;
/// The number of pictures so far.
static mut FRAME: usize = 0;

/// What DroidBridge offers.
#[repr(C)]
pub struct Host {
    version: usize,
    find: unsafe extern "C" fn(library: *const c_char, name: *const c_char) -> Handle,
    log: unsafe extern "C" fn(text: *const c_char),
    option: unsafe extern "C" fn(name: *const c_char) -> i32,
}
static mut HOST: Option<&'static Host> = None;
unsafe fn find_symbol(library: &CStr, name: &CStr) -> Handle { HOST.map_or(ptr::null_mut(), |h| (h.find)(library.as_ptr(), name.as_ptr())) }
unsafe fn log(text: &CStr) { if let Some(host) = HOST { (host.log)(text.as_ptr()); } }

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! { loop {} }

static mut PRACTICE: bool = false;
static mut OFFLINE: bool = false;
static mut VOICE: bool = false;

#[no_mangle]
pub unsafe extern "C" fn ddb_patch_start(host: &'static Host) -> i32 {
    if host.version != 1 { return 0; }
    HOST = Some(host);
    PRACTICE = (host.option)(c"practice".as_ptr()) != 0;
    VOICE = (host.option)(c"voice".as_ptr()) != 0;
    OFFLINE = (host.option)(c"offline".as_ptr()) != 0;
    1
}

#[no_mangle]
pub unsafe extern "C" fn ddb_patch_frame() {
    static mut READY: bool = false;
    static mut SELECTED: bool = false;
    static mut STAMPED: bool = false;
    static mut FRIENDS: bool = false;
    static mut GRIDS: bool = false;
    FRAME += 1;
    if !READY { READY = !export(c"il2cpp_init").is_null(); }
    if !READY { return; }
    let _ = store();
    if OFFLINE && offline().is_some() { OFFLINE = false; log(c"playing offline"); }
    if PRACTICE && practice().is_some() { PRACTICE = false; }
    if OPENING > 0 { let _ = focus_chat(); }
    if let Some(size) = WINDOW { if resize(size).is_some() { WINDOW = None; } }
    let _ = leave();
    let _ = wheel();
    scale::tasks();
    let _ = scale::cover();
    plugins::frame(FRAME);
    page::frame(FRAME);
    if FRAME % 10 == 0 { let _ = scale::view(); let _ = scale::apply(false); }
    if FRAME % 30 != 0 { return; }
    if !SELECTED { SELECTED = select().is_some(); }
    if !GRIDS { GRIDS = grid::start().is_some(); }
    if !FRIENDS { FRIENDS = friends::start().is_some(); }
    let _ = listen();
    let _ = scale::menu();
    if !STAMPED { STAMPED = stamp::start().is_some(); }
}

/// Returns 1 if the game should not see the key.
#[no_mangle]
pub unsafe extern "C" fn ddb_patch_key(code: i32, meta: i32, typing: i32) -> i32 {
    const T: i32 = 48;
    const ESCAPE: i32 = 111;
    if page::key(code) || plugins::key(code, meta, typing) || scale::key(code, meta) { return 1; }
    match code {
        // Escape closes the chat at once, even from its text box.
        ESCAPE => return i32::from(close_chat().is_some()),
        _ if typing != 0 => {}
        T => { let _ = open_chat(); }
        _ => { let _ = steer(code); }
    }
    0
}

/// The size of the window, once the user has changed it, until the game has it.
static mut WINDOW: Option<[i32; 2]> = None;
#[no_mangle]
pub unsafe extern "C" fn ddb_patch_resize(width: i32, height: i32) { WINDOW = Some([width, height]); }
/// Draw at the size of the window, as the game does on a PC: it stays sharp,
/// and a wide window shows more to the sides. The game moves its buttons.
unsafe fn resize([mut width, mut height]: [i32; 2]) -> Option<()> {
    let mut full = true;
    let args = [ptr::from_mut(&mut width).cast(), ptr::from_mut(&mut height).cast(), ptr::from_mut(&mut full).cast()];
    call_with(class(c"", c"ResolutionManager")?, ptr::null_mut(), c"SetResolution", &args).map(|_| ())
}

/// With the option `voice`, tell AmongUsClip about the match, five times a second.
#[no_mangle]
pub unsafe extern "C" fn ddb_patch_output(to: *mut u8, room: usize) -> usize {
    static mut FRAME: usize = 0;
    FRAME += 1;
    static mut CHECKED: bool = false;
    if !VOICE || FRAME % 6 != 0 || export(c"il2cpp_init").is_null() { return 0; }
    if !CHECKED {
        let Some(length) = state::check(to, room) else { return 0; };
        CHECKED = true;
        if length > 0 { return length; }
    }
    state::write(to, room).unwrap_or(0)
}

/// Returns 1 if the text box stays open.
#[no_mangle]
pub unsafe extern "C" fn ddb_patch_submit() -> i32 { i32::from(submit() == Some(true)) }

/// In a vent, a direction key takes the arrow that points that way. The game
/// itself only accepts clicks on the arrows. Call between frames.
unsafe fn steer(key: i32) -> Option<()> {
    // Android key codes of W A S D and the arrow keys.
    let direction = match key { 51 | 19 => [0.0, 1.0], 29 | 21 => [-1.0, 0.0], 47 | 20 => [0.0, -1.0], 32 | 22 => [1.0, 0.0], _ => return None };
    let class = class(c"", c"Vent")?;
    let vent = alive(static_field::<usize>(class, c"currentVent")? as Handle)?;
    let from = position(vent)?;
    let buttons = *field(vent, c"Buttons")?.cast::<Handle>();
    if buttons.is_null() { return None; }
    // Buttons are in this order. An il2cpp array is its length, then elements.
    let ways = [(c"Right", c"ClickRight"), (c"Left", c"ClickLeft"), (c"Center", c"ClickCenter")];
    let mut best = None;
    for (i, (neighbour, click)) in ways.into_iter().enumerate().take(*buttons.cast::<usize>().add(3)) {
        if field(vent, neighbour).and_then(|f| alive(*f.cast::<Handle>())).is_none() { continue; }
        // The game disables the arrow to a vent that is being cleaned.
        let Some(button) = alive(*buttons.cast::<Handle>().add(4 + i)).filter(|b| enabled(*b) == Some(true)) else { continue; };
        let Some(to) = position(button) else { continue; };
        let [x, y] = [to[0] - from[0], to[1] - from[1]];
        let along = x * direction[0] + y * direction[1];
        // Compare squared cosines, and ignore arrows more than 75 degrees away.
        let closeness = along * along / (x * x + y * y);
        if along > 0.0 && closeness > 0.067 && best.is_none_or(|(b, _)| closeness > b) { best = Some((closeness, click)); }
    }
    call(class, vent, best?.1).map(|_| ())
}
/// Do what Enter does in a text box on a PC; on a phone the game only listens
/// to the box's own button. Returns true if the box should stay open for more,
/// as the chat does. Call between frames, once the box has the final text.
unsafe fn submit() -> Option<bool> {
    let kind = class(c"", c"TextBoxTMP")?;
    let text_box = find(kind, |b| {
        if *field(b, c"hasFocus")? == 0 { return None; }
        enabled(b)
    })?;
    let event = *field(text_box, c"OnEnter")?.cast::<Handle>();
    if event.is_null() { return None; }
    let chat = find(class(c"", c"FreeChatInputField")?, |f| Some(*field(f, c"textArea")?.cast::<Handle>() == text_box)).is_some();
    call(class_of(event)?, event, c"Invoke")?;
    Some(chat)
}
/// Let one step of the wheel move any list by about one message of the chat. The
/// game's own step is less than a third of one. Finding the lists takes a while,
/// so look for them only when the wheel turns. That includes lists which are not
/// open yet, and those that the game makes copies of.
unsafe fn wheel() -> Option<()> {
    const STEP: f32 = 0.8;
    /// Frames until it is worth looking again.
    static mut REST: u32 = 0;
    REST = REST.saturating_sub(1);
    let input = class_in(c"UnityEngine.InputLegacyModule.dll", c"UnityEngine", c"Input")?;
    // On Android, its `mouseScrollDelta` is always 0.
    let turned = call_with(input, ptr::null_mut(), c"GetAxisRaw", &[string(c"Mouse ScrollWheel")?]).filter(|t| !t.is_null())?;
    if *unbox(turned)?.cast::<f32>() == 0.0 || REST > 0 { return None; }
    REST = 15;
    find(class(c"", c"Scroller")?, |list| {
        let speed = field(list, c"ScrollWheelSpeed")?.cast::<f32>();
        if *speed > 0.0 && *speed < STEP { *speed = STEP; }
        None
    });
    Some(())
}
/// Frames left in which opening chat may still take the text cursor.
static mut OPENING: u32 = 0;
/// Open the chat, if its button could be clicked now. Call between frames.
unsafe fn open_chat() -> Option<()> {
    let kind = class(c"", c"ChatController")?;
    let chat = find(kind, |c| enabled(c))?;
    enabled(alive(*field(chat, c"chatButton")?.cast::<Handle>())?).filter(|on| *on)?;
    is(chat, c"get_IsClosedOrClosing").filter(|closed| *closed)?;
    // Tasks, the lobby's laptop and the settings menu cover the button. The menu
    // for haunting does not, though the game keeps it as a task.
    if scale::tasking() { return None; }
    if find(class(c"", c"OptionsMenuBehaviour")?, |m| enabled(m)).is_some() { return None; }
    call(kind, chat, c"Toggle")?;
    OPENING = 60;
    Some(())
}
/// Close the chat if it is open. Call between frames.
unsafe fn close_chat() -> Option<()> {
    let kind = class(c"", c"ChatController")?;
    let chat = find(kind, |c| enabled(c))?;
    is(chat, c"get_IsOpenOrOpening").filter(|open| *open)?;
    call(kind, chat, c"Toggle")?;
    // The game refuses while another window covers the chat.
    if is(chat, c"get_IsOpenOrOpening")? { return None; }
    OPENING = 0;
    Some(())
}
/// Once the chat is open, put the cursor in its text box, as on a PC.
unsafe fn focus_chat() -> Option<()> {
    OPENING -= 1;
    let chat = find(class(c"", c"ChatController")?, |c| enabled(c))?;
    if is(chat, c"get_IsAnimating")? { return None; }
    OPENING = 0;
    if !is(chat, c"get_IsOpenOrOpening")? { return None; }
    // With quick chat only, there is no text box to use.
    let input = alive(*field(chat, c"freeChatField")?.cast::<Handle>())?;
    if !enabled(input)? || !is(input, c"get_Visible")? { return None; }
    call(class_of(input)?, input, c"Focus").map(|_| ())
}
/// ControlTypes.Keyboard. The values below it are the two touch joysticks.
const KEYBOARD: i32 = 2;
/// The Android build contains the PC keyboard controls, but replaces that input
/// mode with the on-screen joystick when it loads settings on a phone. Select it
/// once after loading; a later choice in the game's own settings menu stands.
unsafe fn select() -> Option<()> {
    let class = class(c"AmongUs.Data", c"DataManager")?;
    let loaded = unbox(invoke(class, c"get_IsSettingsLoaded")?)?;
    if *loaded.cast::<u8>() == 0 { return None; }
    let input = *field(invoke(class, c"get_Settings")?, c"input")?.cast::<Handle>();
    let mode = field(input, c"inputMode")?.cast::<i32>();
    if (0..KEYBOARD).contains(&*mode) { *mode = KEYBOARD; }
    log(c"desktop controls selected");
    Some(())
}
/// ActiveInputManager.InputType, for the keyboard too.
const MOUSE: i32 = 1;
/// Each change between mouse and keyboard makes the game believe for a moment
/// that a gamepad is in use, and its menus ignore the keys of that moment: the
/// first Escape after moving the mouse did nothing. Without that notice the
/// game still finds out by itself what is in use, gamepads too.
unsafe fn listen() -> Option<()> {
    /// The object that gets the notices, once done. The game may replace it.
    static mut DONE: u32 = 0;
    if kept(DONE).is_some() { return None; }
    let kind = class(c"", c"ActiveInputManager")?;
    let input = find(kind, |m| enabled(m))?;
    let menus = alive(static_field::<usize>(class(c"", c"ControllerManager")?, c"Instance")? as Handle)?;
    let devices = *field(*field(menus, c"player")?.cast::<Handle>(), c"controllers")?.cast::<Handle>();
    call(class_of(devices)?, devices, c"ClearLastActiveControllerChangedDelegates")?;
    // It starts out expecting touch.
    set_static(kind, c"currentControlType", MOUSE)?;
    if DONE != 0 { release(DONE); }
    DONE = keep(input)?;
    log(c"listening to the keyboard");
    Some(())
}
/// Notice that the mouse has left a button. The Android build only checks that
/// for a gamepad. The button would stay the chosen one, and nothing further
/// back could be: after a click on a tab of the cosmetics, no item could.
unsafe fn leave() -> Option<()> {
    static mut BUTTONS: scale::Only = scale::Only::new(c"PassiveButtonManager");
    if static_field::<i32>(class(c"", c"ActiveInputManager")?, c"currentControlType")? != MOUSE { return None; }
    let buttons = (*ptr::addr_of_mut!(BUTTONS)).get()?;
    alive(*field(buttons, c"currentOver")?.cast::<Handle>())?;
    call(class_of(buttons)?, buttons, c"HandleMouseOut").map(|_| ())
}
/// Let the menu start without Google Play's shop, which does not exist here. The
/// game would ask for it, fail, and never finish starting the menu: its shop and
/// inventory buttons then ignore clicks. Say that it has asked already, as the
/// game does itself when Google Play refuses. Only buying stars needs the shop.
unsafe fn store() -> Option<()> {
    /// The object that has been told. The game may replace it.
    static mut DONE: u32 = 0;
    if kept(DONE).is_some() { return None; }
    let store = find(class(c"", c"StoreManager")?, |s| enabled(s))?;
    *field(store, c"FinishedInitializationFlow")? = 1;
    if DONE != 0 { release(DONE); }
    DONE = keep(store)?;
    log(c"starting without Google Play's shop");
    Some(())
}
/// Play without an account. Without internet the game would still try to sign in
/// to the save's account, fail, and never let go of its menu. Returns None until
/// the menu can be used.
unsafe fn offline() -> Option<()> {
    // The game signs in once per run, from its first main menu. Tell it that
    // this has happened, as on every later visit to the menu.
    let kind = class(c"", c"EOSManager")?;
    let account = find(kind, |a| enabled(a))?;
    *field(account, c"hasRunLoginFlow")? = 1;
    if *field(account, c"loginFlowFinished")? == 0 {
        // Once the menu has loaded, do what its Play Offline button does.
        if *field(account, c"FinishedAssets")? != 0 { call(kind, account, c"ContinueInOfflineMode")?; }
        return None;
    }
    Some(())
}
/// With the option `practice`, go straight to a practice match on The Skeld,
/// without signing in. Returns None until it has started.
unsafe fn practice() -> Option<()> {
    offline()?;
    let kind = class(c"", c"MainMenuManager")?;
    let menu = find(kind, |m| enabled(m))?;
    // The menu settles for a second first.
    static mut WAIT: u32 = 30;
    if WAIT > 0 { WAIT -= 1; return None; }
    call(kind, menu, c"OpenGameModeMenu")?;
    let kind = class(c"", c"FreeplayPopover")?;
    let maps = find(kind, |m| enabled(m))?;
    call(kind, maps, c"Show")?;
    let mut skeld = 0i32;
    call_with(kind, maps, c"PlayMap", &[ptr::from_mut(&mut skeld).cast()])?;
    log(c"practice: started");
    Some(())
}
