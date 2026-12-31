//! Calls into GTK 3 and the libraries on top of it, which are loaded only when
//! a window is needed.
pub type Object = *mut std::ffi::c_void;

/// A function of a loaded library.
macro_rules! call {
    ($library:expr, $name:literal ( $($value:expr => $kind:ty),* ) $(-> $result:ty)?) => {{
        let function = libc::dlsym($library, $name.as_ptr());
        if function.is_null() { eprintln!("missing {:?}", $name); std::process::exit(1); }
        std::mem::transmute::<$crate::gtk::Object, unsafe extern "C" fn($($kind),*) $(-> $result)?>(function)($($value),*)
    }};
}
pub(crate) use call;
