//! The window that asks which profile should play.
use crate::{google, gtk::{call, Object}, profile, progress, Result};
use std::{env, ffi::{c_char, c_int, c_uint, CStr, CString}, path::Path, process::{Command, Stdio}, ptr};

/// The argument that makes this program the window.
pub const WINDOW: &str = "__profiles";

/// What the window prints: the name, and what to remember.
fn answer(text: &str) -> Option<(&str, &str)> { text.split_once('\n').filter(|(name, _)| profile::plain(name)) }

/// Ask, and remember the answer if the user wants that. None if they closed it.
pub fn choose(data: &Path) -> Result<Option<String>> {
    if !progress::display() { return Err("Choosing a profile needs a display. Use --profile NAME.".into()); }
    // A program of its own, so that nothing of GTK stays in this one.
    let window = Command::new(env::current_exe()?).arg(WINDOW).stdin(Stdio::null()).output()?;
    if !window.status.success() { return Err(format!("The profiles could not be shown: {}", String::from_utf8_lossy(&window.stderr).lines().last().unwrap_or("")).into()); }
    let text = String::from_utf8(window.stdout)?;
    let Some((name, remember)) = answer(&text) else { return Ok(None) };
    match remember { "always" => profile::always(data, Some(name))?, "ask" => profile::always(data, None)?, _ => () }
    Ok(Some(name.into()))
}

/// What the window says about a profile.
fn label(name: &str, playing: bool, account: bool, always: bool) -> String {
    let mut about = vec![if playing { "playing now" } else if account { "signed in" } else { "no account yet" }];
    if always { about.push("always used"); }
    format!("{name}  ({})", about.join(", "))
}
/// The name that someone typed, if it can be one.
fn typed(text: &str) -> Option<String> { Some(text.split_whitespace().collect::<Vec<_>>().join("-")).filter(|name| profile::plain(name)) }

pub fn window(data: &Path) -> Result<()> {
    unsafe extern "C" fn select(_: Object, radio: Object) {
        let l = libc::dlopen(c"libgtk-3.so.0".as_ptr(), libc::RTLD_NOW);
        call!(l, c"gtk_toggle_button_set_active"(radio => Object, 1 => c_int));
    }
    const PLAY: c_int = 1;
    let (all, always) = (profile::all(data), profile::usual(data));
    // SAFETY: the signatures are those of GTK 3, and everything runs on this
    // thread. GTK copies the texts. The dialog lives until the process ends.
    unsafe {
        let l = libc::dlopen(c"libgtk-3.so.0".as_ptr(), libc::RTLD_NOW | libc::RTLD_GLOBAL);
        if l.is_null() { return Err("GTK 3 is missing".into()); }
        if call!(l, c"gtk_init_check"(ptr::null_mut() => Object, ptr::null_mut() => Object) -> c_int) == 0 { return Err("no display".into()); }
        let dialog = call!(l, c"gtk_dialog_new"() -> Object);
        call!(l, c"gtk_window_set_title"(dialog => Object, c"Among Us".as_ptr() => *const c_char));
        call!(l, c"gtk_window_set_default_size"(dialog => Object, 380 => c_int, -1 => c_int));
        call!(l, c"gtk_window_set_position"(dialog => Object, 1 => c_int)); // Center
        for (text, response) in [(c"Cancel", 0), (c"Play", PLAY)] { call!(l, c"gtk_dialog_add_button"(dialog => Object, text.as_ptr() => *const c_char, response => c_int) -> Object); }
        call!(l, c"gtk_dialog_set_default_response"(dialog => Object, PLAY => c_int));
        let rows = call!(l, c"gtk_dialog_get_content_area"(dialog => Object) -> Object);
        call!(l, c"gtk_container_set_border_width"(rows => Object, 12 => c_uint));
        let add = |child: Object, space: c_uint| { call!(l, c"gtk_box_pack_start"(rows => Object, child => Object, 0 => c_int, 0 => c_int, space => c_uint)); };
        let active = |button: Object| call!(l, c"gtk_toggle_button_get_active"(button => Object) -> c_int) != 0;
        let check = |text: &CStr| call!(l, c"gtk_check_button_new_with_label"(text.as_ptr() => *const c_char) -> Object);

        let title = call!(l, c"gtk_label_new"(c"Who is playing?".as_ptr() => *const c_char) -> Object);
        add(title, 6);
        let mut group: Object = ptr::null_mut();
        let mut radio = |text: &CStr| { group = call!(l, c"gtk_radio_button_new_with_label_from_widget"(group => Object, text.as_ptr() => *const c_char) -> Object); add(group, 3); group };
        let mut radios = Vec::new();
        for (name, playing) in &all {
            let account = google::store(profile::special(name)).exists();
            let button = radio(&CString::new(label(name, *playing, account, always.as_ref() == Some(name)))?);
            if *playing { call!(l, c"gtk_widget_set_sensitive"(button => Object, 0 => c_int)); }
            radios.push(button);
        }
        let new = radio(c"New profile:");
        let entry = call!(l, c"gtk_entry_new"() -> Object);
        call!(l, c"gtk_entry_set_placeholder_text"(entry => Object, c"Name".as_ptr() => *const c_char));
        call!(l, c"gtk_entry_set_max_length"(entry => Object, 40 => c_int));
        call!(l, c"gtk_entry_set_activates_default"(entry => Object, 1 => c_int));
        call!(l, c"g_signal_connect_data"(entry => Object, c"changed".as_ptr() => *const c_char, select as *const () as Object => Object, new => Object, ptr::null_mut() => Object, 0 => c_int) -> usize);
        add(entry, 3);
        // The usual one first, or else the first that is free.
        let first = all.iter().position(|(name, playing)| !playing && always.as_ref() == Some(name)).or_else(|| all.iter().position(|(_, playing)| !playing));
        let first = first.map_or(new, |at| radios[at]);
        call!(l, c"gtk_toggle_button_set_active"(first => Object, 1 => c_int));
        let keep = check(c"Always use this one, without asking");
        add(keep, 9);
        let ask = always.is_some().then(|| { let ask = check(c"Ask every time again"); add(ask, 3); ask });
        call!(l, c"gtk_widget_show_all"(dialog => Object));
        call!(l, c"gtk_widget_grab_focus"(if first == new { entry } else { first } => Object));

        while call!(l, c"gtk_dialog_run"(dialog => Object) -> c_int) == PLAY {
            let name = match radios.iter().position(|radio| active(*radio)) {
                Some(at) => Some(all[at].0.clone()),
                None => typed(&CStr::from_ptr(call!(l, c"gtk_entry_get_text"(entry => Object) -> *const c_char)).to_string_lossy()),
            };
            let Some(name) = name else {
                call!(l, c"gtk_label_set_text"(title => Object, c"A name can have letters, digits, dots and dashes.".as_ptr() => *const c_char));
                call!(l, c"gtk_widget_grab_focus"(entry => Object));
                continue;
            };
            print!("{name}\n{}", if active(keep) { "always" } else if ask.is_some_and(active) { "ask" } else { "" });
            break;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
