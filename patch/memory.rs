//! What the compiler expects of a C library. The patch links to none, so that
//! it can be built without Android's. `no_builtins` keeps the loops as they are.
use core::ffi::{c_char, c_void};

#[no_mangle]
unsafe extern "C" fn memcpy(to: *mut c_void, from: *const c_void, n: usize) -> *mut c_void { for i in 0..n { *to.cast::<u8>().add(i) = *from.cast::<u8>().add(i); } to }
#[no_mangle]
unsafe extern "C" fn memset(to: *mut c_void, byte: i32, n: usize) -> *mut c_void { for i in 0..n { *to.cast::<u8>().add(i) = byte as u8; } to }
#[no_mangle]
unsafe extern "C" fn memcmp(a: *const c_void, b: *const c_void, n: usize) -> i32 {
    let (a, b) = (a.cast::<u8>(), b.cast::<u8>());
    for i in 0..n { let d = i32::from(*a.add(i)) - i32::from(*b.add(i)); if d != 0 { return d; } }
    0
}
#[no_mangle]
unsafe extern "C" fn bcmp(a: *const c_void, b: *const c_void, n: usize) -> i32 { memcmp(a, b, n) }
#[no_mangle]
unsafe extern "C" fn strlen(text: *const c_char) -> usize { let mut n = 0; while *text.add(n) != 0 { n += 1; } n }
/// Rust's core library refers to this for unwinding, which the patch never does.
#[no_mangle]
extern "C" fn rust_eh_personality() {}
