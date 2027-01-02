//! New things in the game: copies of its own objects, pictures, and clicks that
//! come here.
use crate::{draw::Color, il2cpp::*, scale::{get, set, unity}, Handle};
use core::{ffi::CStr, mem::transmute, ptr};

/// A copy of an object, below another one.
pub unsafe fn copy(object: Handle, below: Handle) -> Option<Handle> {
    let copy = alive(call_with(unity(c"Object")?, ptr::null_mut(), c"Internal_CloneSingle", &[object])?)?;
    if under(copy, below).is_none() { let _ = destroy(copy); return None; }
    Some(copy)
}
/// Move an object, or that of a component, below another one.
pub unsafe fn under(object: Handle, below: Handle) -> Option<()> {
    let mut stay = false;
    let transform = get(object, c"get_transform")?;
    call_with(class_of(transform)?, transform, c"SetParent", &[get(below, c"get_transform")?, ptr::from_mut(&mut stay).cast()]).map(|_| ())
}
pub unsafe fn destroy(object: Handle) -> Option<()> { call_with(unity(c"Object")?, ptr::null_mut(), c"Destroy", &[object]).map(|_| ()) }
pub unsafe fn show(object: Handle, on: bool) -> Option<()> { if is(object, c"get_activeSelf")? != on { set(object, c"SetActive", on)?; } Some(()) }
pub unsafe fn place(object: Handle, at: [f32; 3], size: [f32; 2]) -> Option<()> {
    let transform = get(object, c"get_transform")?;
    set(transform, c"set_localPosition", at)?;
    set(transform, c"set_localScale", [size[0], size[1], 1.0])
}
/// Something below another object, by its path of names.
pub unsafe fn part(object: Handle, path: &CStr) -> Option<Handle> {
    let transform = get(object, c"get_transform")?;
    get(alive(call_with(class_of(transform)?, transform, c"Find", &[string(path)?])?)?, c"get_gameObject")
}
/// Change a field that holds an object, in the way the garbage collector needs.
unsafe fn put(object: Handle, name: &CStr, value: Handle) -> Option<()> {
    let store = export(c"il2cpp_gc_wbarrier_set_field");
    if store.is_null() { return None; }
    transmute::<Handle, unsafe extern "C" fn(Handle, *mut u8, Handle)>(store)(object, field(object, name)?, value);
    Some(())
}

static mut PRESSED: Option<usize> = None;
/// The button that was clicked since the last time.
pub unsafe fn pressed() -> Option<usize> { let pressed = PRESSED; PRESSED = None; pressed }
/// What a click calls, instead of a C# method. The first argument is what `listen` put there.
unsafe extern "C" fn click(number: usize, _method: Handle) { PRESSED = Some(number); }
/// Let a click on a `PassiveButton` be the one with this number, and nothing else.
pub unsafe fn listen(button: Handle, number: usize) -> Option<()> {
    let event = create(nested(class_in(c"UnityEngine.UI.dll", c"UnityEngine.UI", c"Button")?, c"ButtonClickedEvent")?)?;
    call(class_of(event)?, event, c".ctor")?;
    put(button, c"OnClick", event)?;
    // As il2cpp's own constructor does it, but for a function that is not a C# method.
    let action = create(class_in(c"UnityEngine.CoreModule.dll", c"UnityEngine.Events", c"UnityAction")?)?;
    for (name, value) in [(c"method_ptr", click as Handle as usize), (c"invoke_impl", click as Handle as usize), (c"method_code", number)] { *field(action, name)?.cast::<usize>() = value; }
    call_with(class_of(event)?, event, c"AddListener", &[action]).map(|_| ())
}

/// The text of a `TextMeshPro` label on an object or below it, from UTF-8.
pub unsafe fn write(object: Handle, parts: &[&[u8]]) -> Option<()> {
    let mut text = [0u8; 1024];
    let mut length = 0;
    for byte in parts.iter().flat_map(|part| part.iter()) { if length < text.len() - 1 { text[length] = *byte; length += 1; } }
    // Do not leave half of a letter at the end.
    if let Err(error) = core::str::from_utf8(&text[..length]) { text[error.valid_up_to()] = 0; }
    let label = label(object)?;
    call_with(class_of(label)?, label, c"set_text", &[string(CStr::from_ptr(text.as_ptr().cast()))?]).map(|_| ())
}
pub unsafe fn label(object: Handle) -> Option<Handle> { component(object, class_in(c"Unity.TextMeshPro.dll", c"TMPro", c"TextMeshPro")?) }

/// A new C# array of things without references in them.
unsafe fn array<'a, T>(class: Handle, length: usize) -> Option<(Handle, &'a mut [T])> {
    let new = export(c"il2cpp_array_new");
    if new.is_null() { return None; }
    let array = transmute::<Handle, unsafe extern "C" fn(Handle, usize) -> Handle>(new)(class, length);
    // An array is its length, then its elements.
    (!array.is_null()).then(|| (array, core::slice::from_raw_parts_mut(array.cast::<usize>().add(4).cast::<T>(), length)))
}
unsafe fn texture([width, height]: [usize; 2]) -> Option<Handle> {
    let texture = create(unity(c"Texture2D")?)?;
    let (mut w, mut h) = (width as i32, height as i32);
    call_with(class_of(texture)?, texture, c".ctor", &[ptr::from_mut(&mut w).cast(), ptr::from_mut(&mut h).cast()])?;
    // Its other side must not show at the edges.
    set(texture, c"set_wrapMode", 1i32)?;
    Some(texture)
}
/// All of a texture as a `Sprite` whose longer side has this many units.
unsafe fn whole(texture: Handle, [width, height]: [f32; 2], units: f32) -> Option<Handle> {
    let (mut area, mut middle, mut dense, mut more) = ([0.0, 0.0, width, height], [0.5f32; 2], width.max(height) / units, 0u32);
    alive(call_with(unity(c"Sprite")?, ptr::null_mut(), c"Create", &[texture, ptr::from_mut(&mut area).cast(), ptr::from_mut(&mut middle).cast(), ptr::from_mut(&mut dense).cast(), ptr::from_mut(&mut more).cast()])?)
}
/// A `Sprite` that is `units` wide, from a picture that `draw` makes.
pub unsafe fn sprite(size: [usize; 2], units: f32, draw: impl FnOnce(&mut [Color])) -> Option<Handle> {
    let (dots, to) = array(unity(c"Color32")?, size[0] * size[1])?;
    draw(to);
    let texture = texture(size)?;
    call_with(class_of(texture)?, texture, c"SetPixels32", &[dots])?;
    call(class_of(texture)?, texture, c"Apply")?;
    whole(texture, size.map(|side| side as f32), units)
}
/// The same from a PNG file.
pub unsafe fn png(file: &[u8], units: f32) -> Option<Handle> {
    let (data, to) = array(class_in(c"mscorlib.dll", c"System", c"Byte")?, file.len())?;
    to.copy_from_slice(file);
    // It takes the size of the picture.
    let texture = texture([2, 2])?;
    let read = call_with(class_in(c"UnityEngine.ImageConversionModule.dll", c"UnityEngine", c"ImageConversion")?, ptr::null_mut(), c"LoadImage", &[texture, data]).filter(|done| !done.is_null())?;
    if *unbox(read)?.cast::<u8>() == 0 { let _ = destroy(texture); return None; }
    let side = |name| Some(*unbox(call(class_of(texture)?, texture, name)?)?.cast::<i32>() as f32);
    whole(texture, [side(c"get_width")?, side(c"get_height")?], units)
}
/// Show a sprite on an object that has a picture already.
pub unsafe fn picture(object: Handle, sprite: Handle) -> Option<Handle> {
    let picture = component(object, unity(c"SpriteRenderer")?)?;
    call_with(class_of(picture)?, picture, c"set_sprite", &[sprite])?;
    Some(picture)
}
