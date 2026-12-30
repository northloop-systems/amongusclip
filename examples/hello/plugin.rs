//! An example of a plugin for AmongUsClip: it adds a line to the version in the
//! corner of the main menu, and F8 says how often that happened.
#![no_std]
use core::{ffi::{c_char, c_void, CStr}, mem::transmute, ptr};

type Handle = *mut c_void;
/// As in clip_plugin.h.
#[repr(C)]
pub struct Clip {
    version: i32,
    number: i32,
    name: *const c_char,
    log: unsafe extern "C" fn(*const Clip, *const c_char),
    symbol: unsafe extern "C" fn(*const c_char, *const c_char) -> Handle,
    find_class: unsafe extern "C" fn(*const c_char, *const c_char, *const c_char) -> Handle,
    method: unsafe extern "C" fn(Handle, *const c_char, i32) -> Handle,
    field: unsafe extern "C" fn(Handle, *const c_char) -> i64,
    call: unsafe extern "C" fn(Handle, Handle, *const Handle, *mut i32) -> Handle,
    object: unsafe extern "C" fn(Handle) -> Handle,
    hook: unsafe extern "C" fn(*const Clip, Handle, Handle, *mut Handle) -> i32,
    unhook: unsafe extern "C" fn(*const Clip, Handle) -> i32,
    hook_code: unsafe extern "C" fn(*const Clip, Handle, Handle, *mut Handle) -> i32,
    unhook_code: unsafe extern "C" fn(*const Clip, Handle) -> i32,
}
static mut CLIP: Option<&Clip> = None;
unsafe fn log(text: &CStr) { if let Some(clip) = CLIP { (clip.log)(clip, text.as_ptr()); } }

/// A method of the game gets its object, its arguments, and then something of il2cpp's own.
type Start = unsafe extern "C" fn(this: Handle, method: Handle);
static mut ORIGINAL: Handle = ptr::null_mut();
static mut SHOWN: u32 = 0;

unsafe extern "C" fn version_start(this: Handle, method: Handle) {
    transmute::<Handle, Start>(ORIGINAL)(this, method);
    let _ = greet(this);
    SHOWN += 1;
}
/// `version.text.text += "\nHello from a plugin"`, in C#.
unsafe fn greet(version: Handle) -> Option<()> {
    let clip = CLIP?;
    let found = |handle: Handle| (!handle.is_null()).then_some(handle);
    let class_of = transmute::<Handle, unsafe extern "C" fn(Handle) -> Handle>(found((clip.symbol)(c"libil2cpp.so".as_ptr(), c"il2cpp_object_get_class".as_ptr()))?);
    let new_text = transmute::<Handle, unsafe extern "C" fn(*const c_char) -> Handle>(found((clip.symbol)(c"libil2cpp.so".as_ptr(), c"il2cpp_string_new".as_ptr()))?);
    let offset = usize::try_from((clip.field)(class_of(version), c"text".as_ptr())).ok()?;
    let label = found(version.cast::<u8>().add(offset).cast::<Handle>().read())?;
    let method = |class: Handle, name: &CStr, count| found((clip.method)(class, name.as_ptr(), count));
    let call = |method: Handle, object: Handle, arguments: &[Handle]| {
        let mut failed = 0;
        let result = (clip.call)(method, object, arguments.as_ptr(), &mut failed);
        (failed == 0).then_some(result)
    };
    let before = call(method(class_of(label), c"get_text", 0)?, label, &[])?;
    let string = found((clip.find_class)(c"mscorlib.dll".as_ptr(), c"System".as_ptr(), c"String".as_ptr()))?;
    // Concat with two arguments exists for objects and for strings. Both do the same with strings.
    let after = call(method(string, c"Concat", 2)?, ptr::null_mut(), &[before, new_text(c"\nHello from a plugin".as_ptr())])?;
    call(method(class_of(label), c"set_text", 1)?, label, &[after])?;
    log(c"said hello in the menu");
    Some(())
}

#[no_mangle]
pub unsafe extern "C" fn clip_plugin_start(clip: &'static Clip) -> i32 {
    CLIP = Some(clip);
    let class = (clip.find_class)(c"Assembly-CSharp.dll".as_ptr(), c"".as_ptr(), c"VersionShower".as_ptr());
    if class.is_null() { log(c"the menu has changed"); return 0; }
    let method = (clip.method)(class, c"Start".as_ptr(), 0);
    if (clip.hook)(clip, method, version_start as Handle, &raw mut ORIGINAL) == 0 { return 0; }
    // The menu may be open already.
    let open = (clip.object)(class);
    if !open.is_null() { let _ = greet(open); }
    1
}

/// Returns 1 if the game should not see the key.
#[no_mangle]
pub unsafe extern "C" fn clip_plugin_key(code: i32, _meta: i32, _typing: i32) -> i32 {
    const F8: i32 = 138;
    if code != F8 { return 0; }
    log(if SHOWN == 0 { c"F8: the menu did not open since this plugin started" } else { c"F8: the menu opened since this plugin started" });
    1
}

#[no_mangle]
pub unsafe extern "C" fn clip_plugin_stop() { log(c"goodbye"); }

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! { loop {} }
