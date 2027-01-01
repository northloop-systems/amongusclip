//! The game's C# side, through il2cpp's own exports: classes, fields and
//! methods are found by name. Everything returns None if the game has changed.
use crate::{find_symbol, Handle};
use core::{ffi::{c_char, CStr}, mem::transmute, ptr};

type Get = unsafe extern "C" fn(Handle) -> Handle;
type Member = unsafe extern "C" fn(Handle, *const c_char) -> Handle;
type Invoke = unsafe extern "C" fn(Handle, Handle, *const Handle, *mut Handle) -> Handle;
pub unsafe fn export(name: &CStr) -> Handle { find_symbol(c"libil2cpp.so", name) }
macro_rules! api { ($name:expr, $type:ty) => {{
    static mut FOUND: Handle = ptr::null_mut();
    if FOUND.is_null() { FOUND = export($name); }
    if FOUND.is_null() { return None; }
    transmute::<Handle, $type>(FOUND)
}}; }

/// What was found by name before, since searching is slow and nothing moves.
/// Every name is a literal, so its address stands for its text.
unsafe fn remember(inside: Handle, name: &CStr, kind: usize, search: impl FnOnce() -> Option<usize>) -> Option<usize> {
    const SIZE: usize = 1024;
    static mut KNOWN: [([usize; 3], usize); SIZE] = [([0; 3], 0); SIZE];
    let key = [inside as usize, name.as_ptr() as usize, kind];
    let place = &mut KNOWN[((key[0] >> 4) ^ key[1].wrapping_mul(31) ^ kind) % SIZE];
    if place.0 != key { *place = (key, search()?); }
    Some(place.1)
}
/// The kinds besides methods, which use their number of arguments.
const FIELD: usize = 100;
const CLASS: usize = 101;

/// Address of a named instance field.
pub unsafe fn field(object: Handle, name: &CStr) -> Option<*mut u8> {
    if object.is_null() { return None; }
    let class = api!(c"il2cpp_object_get_class", Get)(object);
    let offset = remember(class, name, FIELD, || look_field(class, name))?;
    Some(object.cast::<u8>().add(offset))
}
/// The three below search each time, for names that are no literals.
pub unsafe fn look_field(class: Handle, name: &CStr) -> Option<usize> {
    let field = api!(c"il2cpp_class_get_field_from_name", Member)(class, name.as_ptr());
    if field.is_null() { return None; }
    Some(api!(c"il2cpp_field_get_offset", unsafe extern "C" fn(Handle) -> usize)(field))
}
pub unsafe fn look_class(assembly: &CStr, namespace: &CStr, name: &CStr) -> Option<Handle> {
    let class = api!(c"il2cpp_class_from_name", unsafe extern "C" fn(Handle, *const c_char, *const c_char) -> Handle)(
        image(assembly)?, namespace.as_ptr(), name.as_ptr());
    (!class.is_null()).then_some(class)
}
pub unsafe fn look_method(class: Handle, name: &CStr, count: i32) -> Option<Handle> {
    let method = api!(c"il2cpp_class_get_method_from_name", unsafe extern "C" fn(Handle, *const c_char, i32) -> Handle)(class, name.as_ptr(), count);
    (!method.is_null()).then_some(method)
}
/// A method with one argument, of this type, whose name starts like this.
pub unsafe fn method_taking(class: Handle, start: &[u8], argument: &CStr) -> Option<Handle> {
    let next = api!(c"il2cpp_class_get_methods", unsafe extern "C" fn(Handle, *mut Handle) -> Handle);
    let named = api!(c"il2cpp_method_get_name", unsafe extern "C" fn(Handle) -> *const c_char);
    let count = api!(c"il2cpp_method_get_param_count", unsafe extern "C" fn(Handle) -> u32);
    let taken = api!(c"il2cpp_method_get_param", unsafe extern "C" fn(Handle, u32) -> Handle);
    let type_named = api!(c"il2cpp_type_get_name", unsafe extern "C" fn(Handle) -> *mut c_char);
    let free = api!(c"il2cpp_free", unsafe extern "C" fn(Handle));
    let mut at = ptr::null_mut();
    loop {
        let method = next(class, &mut at);
        if method.is_null() { return None; }
        if count(method) != 1 || !CStr::from_ptr(named(method)).to_bytes().starts_with(start) { continue; }
        let kind = type_named(taken(method, 0));
        let same = CStr::from_ptr(kind) == argument;
        free(kind.cast());
        if same { return Some(method); }
    }
}
/// A class of the game's own code.
pub unsafe fn class(namespace: &CStr, name: &CStr) -> Option<Handle> { class_in(c"Assembly-CSharp.dll", namespace, name) }
pub unsafe fn class_in(assembly: &CStr, namespace: &CStr, name: &CStr) -> Option<Handle> {
    remember(namespace.as_ptr() as Handle, name, CLASS, || Some(look_class(assembly, namespace, name)? as usize)).map(|class| class as Handle)
}
/// Whether the game's own code can be searched yet.
pub unsafe fn loaded() -> bool { image(c"Assembly-CSharp.dll").is_some() }
/// Whether a class still has a field, or a method without arguments.
pub unsafe fn has(class: Handle, name: &CStr) -> Option<bool> {
    let field = api!(c"il2cpp_class_get_field_from_name", Member)(class, name.as_ptr());
    let method = api!(c"il2cpp_class_get_method_from_name", unsafe extern "C" fn(Handle, *const c_char, i32) -> Handle)(class, name.as_ptr(), 0);
    Some(!field.is_null() || !method.is_null())
}
/// A class that is declared inside another one.
pub unsafe fn nested(class: Handle, name: &CStr) -> Option<Handle> {
    let next = api!(c"il2cpp_class_get_nested_types", unsafe extern "C" fn(Handle, *mut Handle) -> Handle);
    let named = api!(c"il2cpp_class_get_name", unsafe extern "C" fn(Handle) -> *const c_char);
    let mut at = ptr::null_mut();
    loop {
        let found = next(class, &mut at);
        if found.is_null() { return None; }
        if CStr::from_ptr(named(found)) == name { return Some(found); }
    }
}
/// An assembly's classes. Going through all assemblies is slow, so the two that
/// the patch needs are remembered; il2cpp never unloads them.
unsafe fn image(assembly: &CStr) -> Option<Handle> {
    static mut KNOWN: [Handle; 2] = [ptr::null_mut(); 2];
    let named = |image: Handle| Some(CStr::from_ptr(api!(c"il2cpp_image_get_name", unsafe extern "C" fn(Handle) -> *const c_char)(image)) == assembly);
    for image in KNOWN { if !image.is_null() && named(image)? { return Some(image); } }
    let mut count = 0usize;
    let assemblies = api!(c"il2cpp_domain_get_assemblies", unsafe extern "C" fn(Handle, *mut usize) -> *const Handle)(
        api!(c"il2cpp_domain_get", unsafe extern "C" fn() -> Handle)(), &mut count);
    for i in 0..count {
        let image = api!(c"il2cpp_assembly_get_image", Get)(*assemblies.add(i));
        if named(image)? { KNOWN = [image, KNOWN[0]]; return Some(image); }
    }
    None
}
/// Call a method with reference arguments; `object` is null for a static one.
/// Returns its result, or None if it is missing or threw.
pub unsafe fn call_with(class: Handle, object: Handle, name: &CStr, args: &[Handle]) -> Option<Handle> {
    let method = remember(class, name, args.len(), || Some(look_method(class, name, args.len() as i32)? as usize))? as Handle;
    run(method, object, args.as_ptr())
}
/// Call a method that is known already.
pub unsafe fn run(method: Handle, object: Handle, args: *const Handle) -> Option<Handle> {
    let mut error = ptr::null_mut();
    let result = api!(c"il2cpp_runtime_invoke", Invoke)(method, object, args, &mut error);
    error.is_null().then_some(result)
}
pub unsafe fn call(class: Handle, object: Handle, name: &CStr) -> Option<Handle> { call_with(class, object, name, &[]) }
pub unsafe fn invoke(class: Handle, name: &CStr) -> Option<Handle> { call(class, ptr::null_mut(), name).filter(|r| !r.is_null()) }
/// A static field that holds a reference or a number.
pub unsafe fn static_field<T: Default>(class: Handle, name: &CStr) -> Option<T> {
    let field = api!(c"il2cpp_class_get_field_from_name", Member)(class, name.as_ptr());
    if field.is_null() { return None; }
    let mut value = T::default();
    api!(c"il2cpp_field_static_get_value", unsafe extern "C" fn(Handle, Handle))(field, ptr::from_mut(&mut value).cast());
    Some(value)
}
/// Change a static field that holds a number.
pub unsafe fn set_static<T>(class: Handle, name: &CStr, mut value: T) -> Option<()> {
    let field = api!(c"il2cpp_class_get_field_from_name", Member)(class, name.as_ptr());
    if field.is_null() { return None; }
    api!(c"il2cpp_field_static_set_value", unsafe extern "C" fn(Handle, Handle))(field, ptr::from_mut(&mut value).cast());
    Some(())
}
/// A Unity object behind a reference. Destroyed or unset ones keep a managed
/// shell whose native pointer, right after the object header, is null.
pub unsafe fn alive(object: Handle) -> Option<Handle> {
    (!object.is_null() && !(*object.cast::<Handle>().add(2)).is_null()).then_some(object)
}
pub unsafe fn position(component: Handle) -> Option<[f32; 2]> {
    let class = api!(c"il2cpp_object_get_class", Get);
    let transform = alive(call(class(component), component, c"get_transform")?)?;
    let boxed = call(class(transform), transform, c"get_position")?;
    if boxed.is_null() { return None; }
    Some(*api!(c"il2cpp_object_unbox", Get)(boxed).cast::<[f32; 2]>())
}
/// Ask an object a yes or no question.
pub unsafe fn is(object: Handle, name: &CStr) -> Option<bool> {
    let class = api!(c"il2cpp_object_get_class", Get)(object);
    let boxed = call(class, object, name).filter(|r| !r.is_null())?;
    Some(*api!(c"il2cpp_object_unbox", Get)(boxed).cast::<u8>() != 0)
}
/// Whether Unity runs a component; a disabled button ignores clicks.
pub unsafe fn enabled(component: Handle) -> Option<bool> { is(component, c"get_isActiveAndEnabled") }
/// The first live Unity object of a class that passes the test.
pub unsafe fn find(class: Handle, test: impl Fn(Handle) -> Option<bool>) -> Option<Handle> {
    let kind = type_of(class)?;
    let resources = class_in(c"UnityEngine.CoreModule.dll", c"UnityEngine", c"Resources")?;
    let all = call_with(resources, ptr::null_mut(), c"FindObjectsOfTypeAll", &[kind])?;
    if all.is_null() { return None; }
    (0..*all.cast::<usize>().add(3)).find_map(|i| alive(*all.cast::<Handle>().add(4 + i)).filter(|o| test(*o) == Some(true)))
}
pub unsafe fn class_of(object: Handle) -> Option<Handle> { Some(api!(c"il2cpp_object_get_class", Get)(object)) }
pub unsafe fn unbox(object: Handle) -> Option<Handle> { Some(api!(c"il2cpp_object_unbox", Get)(object)) }
/// The C# `Type` of a class.
pub unsafe fn type_of(class: Handle) -> Option<Handle> { Some(api!(c"il2cpp_type_get_object", Get)(api!(c"il2cpp_class_get_type", Get)(class))) }
/// A new object, whose constructor has not run yet.
pub unsafe fn create(class: Handle) -> Option<Handle> { Some(api!(c"il2cpp_object_new", Get)(class)) }
/// Keep an object from being collected; `kept` gives it back.
pub unsafe fn keep(object: Handle) -> Option<u32> { Some(api!(c"il2cpp_gchandle_new", unsafe extern "C" fn(Handle, bool) -> u32)(object, false)) }
pub unsafe fn release(handle: u32) -> Option<()> { api!(c"il2cpp_gchandle_free", unsafe extern "C" fn(u32))(handle); Some(()) }
pub unsafe fn kept(handle: u32) -> Option<Handle> {
    if handle == 0 { return None; }
    alive(api!(c"il2cpp_gchandle_get_target", unsafe extern "C" fn(u32) -> Handle)(handle))
}
/// A new C# string.
pub unsafe fn string(text: &CStr) -> Option<Handle> { Some(api!(c"il2cpp_string_new", unsafe extern "C" fn(*const c_char) -> Handle)(text.as_ptr())) }
/// The first component of a class on the object of another one, or below it.
pub unsafe fn component(on: Handle, class: Handle) -> Option<Handle> {
    let first = core::cell::Cell::new(None);
    each_in(on, class, |found| { if first.get().is_none() { first.set(Some(found)); } Some(()) })?;
    first.get()
}
/// Do something with every component of a class below another one, hidden ones too.
pub unsafe fn each_in(component: Handle, class: Handle, go: impl Fn(Handle) -> Option<()>) -> Option<()> {
    // Methods are found by name and argument count. A component has another one
    // with this name and count, its object does not come to that one first.
    let object = call(class_of(component)?, component, c"get_gameObject")?;
    let mut hidden = true;
    let all = call_with(class_of(object)?, object, c"GetComponentsInChildren", &[type_of(class)?, ptr::from_mut(&mut hidden).cast()])?;
    for i in 0..*all.cast::<usize>().add(3) { if let Some(found) = alive(*all.cast::<Handle>().add(4 + i)) { let _ = go(found); } }
    Some(())
}
