//! The page for mods in the main menu, and its button next to the one for the
//! credits, where the game has one to quit on a PC. Both are copies of the game's
//! own. AmongUsClip's src/mods.rs says what is on the page, and turns mods
//! on and off when this asks for it.
use crate::{draw, il2cpp::*, log, make::*, mods, scale::{get, read, set, unity, Only}, Handle};
use core::{ffi::CStr, ptr};

/// So many mods fit on the list at once.
const ROWS: usize = 5;
/// Numbers of the buttons, after those of the rows. The last ones are for links.
const OPEN: usize = ROWS;
const FOLDER: usize = ROWS + 1;
const SWITCH: usize = ROWS + 2;
const LINK: usize = SWITCH + ROWS;
const LINKS: usize = 8;
const CONFIG: usize = LINK + LINKS;
/// How far apart the rows are, and where the first is.
const STEP: f32 = 0.6;
const FIRST: f32 = 1.5;
/// Where the line below the title is, and the middle of what is at the bottom.
const TOP: f32 = 1.9;
const LOW: f32 = -1.5;
/// All of the page. The list is on its left, with its scroll bar.
const WIDE: f32 = 6.6;
const LIST: f32 = 3.05;
const BAR: f32 = 0.1;
/// The details, which are on the right: how wide they are, and their middle.
const ABOUT_WIDE: f32 = WIDE - LIST - 0.3;
const ABOUT_AT: f32 = (WIDE - ABOUT_WIDE) / 2.0;
const HIGH: f32 = 0.54;
/// How much of a row its switch takes, and the space before it.
const SIDE: f32 = 0.78;
const GAP: f32 = 0.05;
const ROW: f32 = LIST - SIDE - GAP - BAR - 0.08;

static mut MENU: Only = Only::new(c"MainMenuManager");
static mut BUTTON: u32 = 0;
static mut PAGE: u32 = 0;
/// How many mods there are, and the one in the first row.
static mut COUNT: usize = 0;
static mut FROM: usize = 0;
/// Whether the mouse holds the scroll bar.
static mut HELD: bool = false;
/// A row: the button that shows its details, with the text and icon, and the one with the switch.
#[derive(Clone, Copy)]
struct Row { object: u32, text: u32, icon: u32, switch: u32, on: u32, off: u32 }
const NONE: Row = Row { object: 0, text: 0, icon: 0, switch: 0, on: 0, off: 0 };
static mut LINES: [Row; ROWS] = [NONE; ROWS];
static mut LINKED: [u32; LINKS] = [0; LINKS];
static mut SETTINGS: u32 = 0;
/// The mod that shows its settings in place of the page, and the first row until then.
static mut AWAY: Option<(Id, usize)> = None;
static mut NOTE: u32 = 0;
/// The labels and the icon for the details of one mod.
static mut HEAD: u32 = 0;
static mut ABOUT: u32 = 0;
static mut ICON: u32 = 0;
static mut TITLE: u32 = 0;
static mut LINE: u32 = 0;
static mut SHOW: u32 = 0;
/// The scroll bar: its way, and what moves on it.
static mut SCROLL: [u32; 2] = [0; 2];
/// The id of a mod.
type Id = [u8; 72];
/// What was asked for, until it is so: the mod, and whether it should be on.
#[derive(Clone, Copy)]
struct Wish { id: Id, on: bool, left: u32 }
static mut WISH: Option<Wish> = None;
/// The ids of the mods in the rows, and whether they are on.
static mut SHOWN: [(Id, bool); ROWS] = [([0; 72], false); ROWS];
/// The mod whose details show, and its place on the list.
static mut CHOSEN: (Id, usize) = ([0; 72], 0);
/// Its contacts that are links.
static mut TARGETS: [[u8; 24]; LINKS] = [[0; 24]; LINKS];

fn short<const N: usize>(id: &[u8]) -> [u8; N] { let mut to = [0; N]; let length = id.len().min(N - 1); to[..length].copy_from_slice(&id[..length]); to }
fn long(id: &[u8]) -> &[u8] { id.split(|b| *b == 0).next().unwrap_or_default() }

unsafe fn remember(handle: &mut u32, object: Handle) -> Option<()> { if *handle != 0 { release(*handle); } *handle = keep(object)?; Some(()) }
/// Remove a component below an object, if it is there.
unsafe fn without(object: Handle, name: &CStr) -> Option<()> { each_in(get(object, c"get_transform")?, class(c"", name)?, |found| destroy(found)) }
unsafe fn click_on(object: Handle, number: usize) -> Option<Handle> {
    let button = component(get(object, c"get_transform")?, class(c"", c"PassiveButton")?)?;
    listen(button, number)?;
    Some(button)
}
/// A copy of one of the menu's buttons, which does nothing but call this page.
unsafe fn button(model: Handle, below: Handle, number: usize) -> Option<Handle> {
    let object = copy(get(model, c"get_gameObject")?, below)?;
    let finish = || {
        for name in [c"TextTranslatorTMP", c"SceneChanger", c"ConditionalHide"] { without(object, name)?; }
        click_on(object, number)
    };
    if finish().is_none() { let _ = destroy(object); return None; }
    Some(object)
}
unsafe fn menu_part(name: &CStr) -> Option<Handle> { alive(*field(MENU_NOW?, name)?.cast::<Handle>()) }
/// The menu during one call of `frame`.
static mut MENU_NOW: Option<Handle> = None;

/// In each frame.
pub unsafe fn frame(number: usize) {
    MENU_NOW = (*(&raw mut MENU)).get();
    if MENU_NOW.is_none() { return; }
    static mut FAILED: u32 = 0;
    let clicked = pressed();
    if kept(BUTTON).is_none() && FAILED < 20 && number % 30 == 0 && enter().is_none() {
        FAILED += 1;
        if FAILED == 20 { log(c"no page for mods: the menu has changed"); }
    }
    // The game hides its own on a phone. The copy can still do that in its first frame.
    if number % 30 == 1 { if let Some(button) = kept(BUTTON) { let _ = show(button, true); } }
    if clicked == Some(OPEN) { if is_open() { close(); } else if open().is_none() { log(c"the page for mods does not open"); close(); } }
    if let Some((id, from)) = AWAY {
        if is_open() || other() { AWAY = None; } else if mods::config(long(&id), false) != 2 {
            AWAY = None;
            if open().is_some() { CHOSEN.0 = id; FROM = from; let _ = fill(); } else { close(); }
        }
    }
    if !is_open() { return; }
    if other() { close(); return; }
    match clicked {
        Some(FOLDER) => { let _ = mods::want(&[b"show folder"]); }
        Some(row) if row < ROWS => CHOSEN = (SHOWN[row].0, FROM + row),
        Some(CONFIG) => {
            let now = (CHOSEN.0, FROM);
            if mods::config(long(&now.0), true) == 2 { close(); AWAY = Some(now); return; }
        }
        Some(at) if (SWITCH..LINK).contains(&at) => toggle(at - SWITCH),
        Some(at) if (LINK..LINK + LINKS).contains(&at) => {
            let to = long(&*(&raw const TARGETS[at - LINK]));
            if !to.is_empty() { let _ = mods::want(&[b"open ", long(&*(&raw const CHOSEN.0)), b" ", to]); }
        }
        _ => {}
    }
    if let Some(wish) = &mut *(&raw mut WISH) { wish.left -= 1; if wish.left == 0 { WISH = None; } }
    let before = FROM;
    let _ = scroll();
    if clicked.is_some() || FROM != before || number % 10 == 0 { let _ = fill(); }
}
/// Escape closes the page, and the arrows go through the list.
pub unsafe fn key(code: i32) -> bool {
    const ESCAPE: i32 = 111;
    const UP: i32 = 19;
    const DOWN: i32 = 20;
    if MENU_NOW.is_none() || !is_open() { return false; }
    let to = CHOSEN.1;
    match code {
        ESCAPE => { close(); return true; }
        UP => CHOSEN = ([0; 72], to.saturating_sub(1)),
        DOWN => CHOSEN = ([0; 72], (to + 1).min(COUNT.saturating_sub(1))),
        _ => return false,
    }
    FROM = FROM.clamp((CHOSEN.1 + 1).saturating_sub(ROWS), CHOSEN.1);
    let _ = fill();
    true
}
/// Follow the wheel, and the mouse when it holds the scroll bar.
unsafe fn scroll() -> Option<()> {
    let most = COUNT.saturating_sub(ROWS);
    let input = class_in(c"UnityEngine.InputLegacyModule.dll", c"UnityEngine", c"Input")?;
    let turned = *unbox(call_with(input, ptr::null_mut(), c"GetAxisRaw", &[string(c"Mouse ScrollWheel")?]).filter(|turned| !turned.is_null())?)?.cast::<f32>();
    if turned > 0.0 { FROM = FROM.saturating_sub(1); }
    if turned < 0.0 { FROM += 1; }
    FROM = FROM.min(most);
    // Between frames the game does not say that the button just went down.
    static mut DOWN: bool = false;
    let mut left = 0i32;
    let down = *unbox(call_with(input, ptr::null_mut(), c"GetMouseButton", &[ptr::from_mut(&mut left).cast()]).filter(|answer| !answer.is_null())?)?.cast::<u8>() != 0;
    let begins = down && !DOWN;
    DOWN = down;
    if most == 0 || !down { HELD = false; return Some(()); }
    if !HELD && !begins { return Some(()); }
    let camera = main_camera()?;
    let mut mouse = *unbox(call(input, ptr::null_mut(), c"get_mousePosition").filter(|mouse| !mouse.is_null())?)?.cast::<[f32; 3]>();
    let [x, y, _] = *unbox(call_with(class_of(camera)?, camera, c"ScreenToWorldPoint", &[mouse.as_mut_ptr().cast()]).filter(|at| !at.is_null())?)?.cast::<[f32; 3]>();
    // What is half of it above and half below the mouse.
    let [_, _, _, _, half, _] = bounds(kept(SCROLL[1])?)?;
    let [middle, center, _, wide, high, _] = bounds(kept(SCROLL[0])?)?;
    if begins { HELD = (x - middle).abs() < wide + 0.08 && (y - center).abs() < high; }
    if !HELD { return Some(()); }
    let along = ((center + high - half - y) / (2.0 * (high - half)).max(0.01)).clamp(0.0, 1.0);
    FROM = ((along * most as f32 + 0.5) as usize).min(most);
    Some(())
}
unsafe fn main_camera() -> Option<Handle> { alive(call(unity(c"Camera")?, ptr::null_mut(), c"get_main")?) }
/// Where a picture is in the world: its middle, then half of its size.
unsafe fn bounds(object: Handle) -> Option<[f32; 6]> { read(component(object, unity(c"SpriteRenderer")?)?, c"get_bounds") }

/// Put the button into the menu.
unsafe fn enter() -> Option<()> {
    let model = menu_part(c"quitButton")?;
    let object = button(model, get(get(model, c"get_transform")?, c"get_parent")?, OPEN)?;
    let finish = || {
        write(object, &[b"Mods"])?;
        show(object, true)?;
        remember(&mut *(&raw mut BUTTON), object)
    };
    if finish().is_none() { let _ = destroy(object); return None; }
    log(c"page for mods ready");
    Some(())
}
unsafe fn is_open() -> bool { kept(PAGE).is_some_and(|page| is(page, c"get_activeSelf") == Some(true)) }
/// Whether the menu shows a page of its own.
unsafe fn other() -> bool {
    [c"gameModeButtons", c"accountButtons", c"onlineButtons", c"enterCodeButtons", c"creditsScreen"].into_iter()
        .any(|name| menu_part(name).is_some_and(|page| is(page, c"get_activeInHierarchy") == Some(true)))
}
/// The grey behind a page of the menu. The game's own pages turn it on themselves.
unsafe fn tint(on: bool) -> Option<()> { set(menu_part(c"screenTint")?, c"set_enabled", on) }
unsafe fn close() {
    WISH = None;
    HELD = false;
    if let Some(page) = kept(PAGE) { let _ = show(page, false); }
    if !other() { let _ = tint(false); }
}
unsafe fn open() -> Option<()> {
    let menu = MENU_NOW?;
    call(class_of(menu)?, menu, c"ResetScreen")?;
    if kept(PAGE).is_none() { build()?; }
    FROM = 0;
    CHOSEN = ([0; 72], 0);
    show(kept(PAGE)?, true)?;
    tint(true)?;
    fill()
}
/// Make the page from the one for the account.
unsafe fn build() -> Option<()> {
    let model = menu_part(c"accountButtons")?;
    let page = copy(model, get(get(model, c"get_transform")?, c"get_parent")?)?;
    if arrange(page).is_none() { let _ = destroy(page); return None; }
    remember(&mut *(&raw mut PAGE), page)
}
unsafe fn arrange(page: Handle) -> Option<()> {
    show(page, false)?;
    let transform = get(page, c"get_transform")?;
    let count = *unbox(call(class_of(transform)?, transform, c"get_childCount")?)?.cast::<i32>();
    for mut i in 0..count {
        let child = alive(call_with(class_of(transform)?, transform, c"GetChild", &[(&raw mut i).cast()])?)?;
        // Buttons are the only ones that can be clicked. They go.
        if component(child, class(c"", c"PassiveButton")?).is_some() { let child = get(child, c"get_gameObject")?; show(child, false)?; destroy(child)?; }
    }
    let title = part(page, c"Header/Text_TMP")?;
    without(title, c"TextTranslatorTMP")?;
    without(title, c"AspectPosition")?;
    write(title, &[b"Mods"])?;
    remember(&mut *(&raw mut TITLE), title)?;
    let line = part(page, c"Divider")?;
    without(line, c"AspectScaledAsset")?;
    remember(&mut *(&raw mut LINE), line)?;
    // Labels of its own for what the rows do not say.
    for handle in [&raw mut NOTE, &raw mut HEAD, &raw mut ABOUT] { remember(&mut *handle, copy(title, page)?)?; }
    let lamp = [true, false].map(|on| sprite(draw::SWITCH, 0.84, |dots| draw::switch(dots, on)));
    for (i, row) in (*(&raw mut LINES)).iter_mut().enumerate() {
        let object = plain_button(page, i, ROW)?;
        remember(&mut row.object, object)?;
        remember(&mut row.text, get(label(object)?, c"get_gameObject")?)?;
        remember(&mut row.icon, free(object, c"Inactive/Icon")?)?;
        let switch = plain_button(page, SWITCH + i, SIDE)?;
        remember(&mut row.switch, switch)?;
        write(switch, &[b""])?;
        for (handle, from, lamp) in [(&mut row.on, c"Inactive/Icon", lamp[0]), (&mut row.off, c"Highlight/Icon", lamp[1])] {
            let icon = free(switch, from)?;
            picture(icon, lamp?)?;
            remember(handle, icon)?;
        }
    }
    for (i, link) in (*(&raw mut LINKED)).iter_mut().enumerate() { remember(link, plain_button(page, LINK + i, 1.0)?)?; }
    remember(&mut *(&raw mut SETTINGS), plain_button(page, CONFIG, 1.0)?)?;
    // The other icons of the rows are free for the rest.
    remember(&mut *(&raw mut ICON), spare(page, 0)?)?;
    let plain = sprite([4; 2], 1.0, |dots| dots.fill(draw::WHITE))?;
    for (i, color) in [[0.12f32, 0.2, 0.2, 1.0], [0.66, 0.83, 0.8, 1.0]].into_iter().enumerate() {
        let piece = spare(page, i + 1)?;
        set(picture(piece, plain)?, c"set_color", color)?;
        remember(&mut *(&raw mut SCROLL[i]), piece)?;
    }
    remember(&mut *(&raw mut SHOW), plain_button(page, FOLDER, LIST)?)
}
unsafe fn spare(page: Handle, row: usize) -> Option<Handle> {
    let icon = free(kept(LINES[row].object)?, c"Highlight/Icon")?;
    without(icon, c"AspectPosition")?;
    under(icon, page)?;
    Some(icon)
}
/// A button of this width, without an icon that shows.
unsafe fn plain_button(page: Handle, number: usize, wide: f32) -> Option<Handle> {
    let object = button(menu_part(c"myAccountButton")?, page, number)?;
    for name in [c"AspectPosition", c"AspectScaledAsset"] { without(object, name)?; }
    for icon in [c"Inactive/Icon", c"Highlight/Icon"] { show(part(object, icon)?, false)?; }
    stretch(object, wide)?;
    Some(object)
}
/// Take an icon out of what shows only with or without the mouse.
unsafe fn free(object: Handle, icon: &CStr) -> Option<Handle> {
    let icon = part(object, icon)?;
    under(icon, object)?;
    show(icon, true)?;
    Some(icon)
}
/// Give a button and its pictures another width.
unsafe fn stretch(object: Handle, wide: f32) -> Option<()> {
    const SLICED: i32 = 1;
    for name in [c"Inactive", c"Highlight"] {
        let object = part(object, name)?;
        place(object, [0.0, 0.0, 0.0], [1.0, 1.0])?;
        let picture = component(object, unity(c"SpriteRenderer")?)?;
        set(picture, c"set_drawMode", SLICED)?;
        set(picture, c"set_size", [wide, HIGH])?;
    }
    let area = component(object, class_in(c"UnityEngine.Physics2DModule.dll", c"UnityEngine", c"BoxCollider2D")?)?;
    set(area, c"set_offset", [0.0f32; 2])?;
    set(area, c"set_size", [wide, HIGH])
}
/// TextAlignmentOptions.
const LEFT: i32 = 513;
const UPPER_LEFT: i32 = 257;
const CENTER: i32 = 514;
const RIGHT: i32 = 516;
/// Put a label into a box of this size around a place.
unsafe fn lay(object: Handle, at: [f32; 3], size: [f32; 2], font: f32, align: i32) -> Option<()> {
    place(object, at, [1.0, 1.0])?;
    let (place, label) = (get(object, c"get_transform")?, label(object)?);
    set(place, c"set_pivot", [0.5f32; 2])?;
    set(place, c"set_sizeDelta", size)?;
    set(place, c"set_localPosition", at)?;
    set(label, c"set_enableAutoSizing", false)?;
    set(label, c"set_enableWordWrapping", align == UPPER_LEFT)?;
    // What does not fit ends with dots.
    set(label, c"set_overflowMode", 1i32)?;
    set(label, c"set_fontSize", font)?;
    set(label, c"set_margin", [0.0f32; 4])?;
    set(label, c"set_alignment", align)
}
/// Let a long text get smaller than that, down to this size.
unsafe fn shrink(object: Handle, least: f32, most: f32) -> Option<()> {
    let label = label(object)?;
    for (name, size) in [(c"set_fontSizeMin", least), (c"set_fontSizeMax", most)] { set(label, name, size)?; }
    set(label, c"set_enableAutoSizing", true)
}

/// The part of the menu's starry window that is on the screen: its middle as the page counts,
/// and how wide it is. A narrow window of the game cuts off its right side.
unsafe fn room() -> Option<[f32; 2]> {
    let mask = menu_part(c"screenMask")?;
    // A Bounds is its middle, then half of its size.
    let [middle, _, _, half, _, _] = read::<[f32; 6]>(mask, c"get_bounds")?;
    let camera = main_camera()?;
    let screen = read::<f32>(camera, c"get_orthographicSize")? * read::<f32>(camera, c"get_aspect")?;
    let (left, right) = (middle - half, (middle + half).min(screen));
    let page = get(kept(PAGE)?, c"get_transform")?;
    Some([(left + right) / 2.0 - read::<[f32; 3]>(page, c"get_position")?[0], (right - left).max(1.0)])
}

/// Ask for a mod to be turned on or off.
unsafe fn toggle(row: usize) {
    let (id, on) = SHOWN[row];
    // Without a proper id there is nothing to call it.
    if matches!(id[0], 0 | b'?') || WISH.is_some() { return; }
    // It shows at once, and for a while even if nothing happens.
    if mods::want(&[if on { b"off " } else { b"on " }, long(&id)]).is_some() { WISH = Some(Wish { id, on: !on, left: 180 }); }
}
/// A mod, as src/mods.rs describes it in a line.
struct Item<'a> { id: &'a [u8], on: bool, name: &'a [u8], by: &'a [u8], note: &'a [u8], icon: &'a [u8], description: &'a [u8], license: &'a [u8], who: &'a [u8], contacts: [[&'a [u8]; 3]; LINKS], contact_count: usize }
impl<'a> Item<'a> {
    fn new(line: &'a [u8]) -> Self {
        let mut parts = line.split(|b| *b == b'\t');
        let mut part = || parts.next().unwrap_or_default();
        let mut item = Self { id: part(), on: part() == b"on", name: part(), by: part(), note: part(), icon: part(), description: part(), license: part(), who: part(), contacts: [[&[]; 3]; LINKS], contact_count: 0 };
        for to in &mut item.contacts { *to = [part(), part(), part()]; if !to[0].is_empty() { item.contact_count += 1; } }
        item
    }
}
/// Where things are on the page. All of it gets smaller if the window is narrow.
#[derive(Clone, Copy)]
struct Room { middle: f32, size: f32 }
impl Room {
    fn at(self, x: f32, y: f32) -> [f32; 3] { [self.middle + x * self.size, TOP + (y - TOP) * self.size, -3.0] }
    unsafe fn lay(self, object: Handle, at: [f32; 2], size: [f32; 2], font: f32, align: i32) -> Option<()> {
        lay(object, self.at(at[0], at[1]), size, font, align)?;
        set(get(object, c"get_transform")?, c"set_localScale", [self.size, self.size, 1.0])
    }
}

/// Show what src/mods.rs says.
unsafe fn fill() -> Option<()> {
    static mut TEXT: [u8; 1 << 17] = [0; 1 << 17];
    let text = mods::shown(&mut *(&raw mut TEXT)).unwrap_or_default();
    let mut lines = text.split(|b| *b == b'\n').filter(|line| !line.is_empty());
    let folder = lines.next();
    let [middle, wide] = room()?;
    let room = Room { middle, size: (wide / (WIDE + 0.2)).min(1.0) };
    header(middle, wide)?;
    COUNT = lines.clone().count();
    FROM = FROM.min(COUNT.saturating_sub(ROWS));
    // By its id, since others come and go. If it went itself, take the one in its place.
    let at = lines.clone().position(|line| Item::new(line).id == long(&*(&raw const CHOSEN.0))).unwrap_or(CHOSEN.1.min(COUNT.saturating_sub(1)));
    let chosen = lines.clone().nth(at).map(Item::new);
    CHOSEN = (chosen.as_ref().map_or([0; 72], |item| short(item.id)), at);
    for (i, line) in (*(&raw const LINES)).iter().zip(lines.skip(FROM).map(Some).chain(core::iter::repeat(None))).enumerate() { row(i, line.0, line.1.map(Item::new), room)?; }
    bar(room)?;
    for handle in [HEAD, ABOUT, ICON] { show(kept(handle)?, chosen.is_some())?; }
    for link in LINKED.into_iter().chain([SETTINGS]) { show(kept(link)?, false)?; }
    if let Some(item) = chosen { details(&item, room)?; }

    let note = kept(NOTE)?;
    if COUNT == 0 { room.lay(note, [0.0, 0.4], [WIDE, 1.2], 2.9, CENTER)?; } else { room.lay(note, [-1.0, TOP + 0.3], [WIDE - 2.0, 0.55], 1.75, LEFT)?; }
    match folder {
        None => write(note, &[b"AmongUsClip was started without mods this time"])?,
        Some(folder) if COUNT == 0 => write(note, &[b"You have no mods yet.\n<size=65%><color=#A9D3CB>Put them into ", folder, b"</color></size>"])?,
        Some(_) => write(note, &[b"<color=#A9D3CB>Only use mods from people you trust:\nthey can do everything the game can.</color>"])?,
    }
    let object = kept(SHOW)?;
    show(object, folder.is_some())?;
    place(object, if COUNT == 0 { room.at(0.0, -0.5) } else { room.at((LIST - WIDE) / 2.0, LOW) }, [room.size; 2])?;
    caption(object, LIST, 2.4, &[b"Open mods folder"])?;
    paint(object, true)
}
/// The text in the middle of a button.
unsafe fn caption(object: Handle, wide: f32, font: f32, text: &[&[u8]]) -> Option<()> {
    let label = get(label(object)?, c"get_gameObject")?;
    under(label, object)?;
    lay(label, [0.0, 0.0, -3.0], [wide - 0.1, HIGH + 0.1], font, CENTER)?;
    write(label, text)
}
/// One row of the list, which can be empty.
unsafe fn row(i: usize, row: &Row, item: Option<Item>, room: Room) -> Option<()> {
    let object = kept(row.object)?;
    let Some(item) = item else {
        SHOWN[i].0 = [0; 72];
        for part in [row.object, row.switch] { show(kept(part)?, false)?; }
        return Some(());
    };
    let y = FIRST - i as f32 * STEP;
    show(object, true)?;
    place(object, room.at((ROW - WIDE) / 2.0, y), [room.size; 2])?;
    let icon = kept(row.icon)?;
    under(icon, object)?;
    place(icon, [0.3 - ROW / 2.0, 0.0, -3.0], [0.42, 0.42])?;
    picture(icon, icon_of(item.icon)?)?;
    let on = switch(i, &item, room.at((ROW - WIDE) / 2.0 + (ROW + SIDE) / 2.0 + GAP, y), room.size)?;
    let text = kept(row.text)?;
    under(text, object)?;
    // The details say all of it.
    let (below, color): (&[u8], &[u8]) = if item.note.starts_with(b"Not usable") { (b"Not usable", b"#FFC94D") } else if item.note.starts_with(b"Restart") { (b"Restart the game", b"#FFC94D") } else { (item.by, b"#A9D3CB") };
    lay(text, [0.28, if below.is_empty() { 0.0 } else { 0.05 }, -3.0], [ROW - 0.64, HIGH + 0.1], 2.6, LEFT)?;
    shrink(text, 1.4, 2.6)?;
    write(text, &[item.name, if below.is_empty() { b"" } else { b"\n" }, b"<size=60%><color=", color, b">", below, b"</color></size>"])?;
    paint(object, on)?;
    // The chosen one looks as if the mouse was on it. The button of its switch has the usual picture.
    let chosen = CHOSEN.0 == SHOWN[i].0;
    let look = |object, name| component(part(object, name)?, unity(c"SpriteRenderer")?);
    let model = if chosen { look(object, c"Highlight")? } else { look(kept(row.switch)?, c"Inactive")? };
    let now = look(object, c"Inactive")?;
    call_with(class_of(now)?, now, c"set_sprite", &[get(model, c"get_sprite")?])?;
    if chosen { set(now, c"set_color", [0.62f32, 0.7, 0.68, 1.0])?; }
    Some(())
}
/// The scroll bar, if there is something to scroll.
unsafe fn bar(room: Room) -> Option<()> {
    let high = (ROWS - 1) as f32 * STEP + HIGH;
    let part = high * ROWS as f32 / COUNT.max(1) as f32;
    let most = COUNT.saturating_sub(ROWS);
    let along = FROM as f32 / most.max(1) as f32;
    let (x, top) = (LIST - (WIDE + BAR) / 2.0, FIRST + HIGH / 2.0);
    for (handle, y, high, before) in [(SCROLL[0], top - high / 2.0, high, 0.0), (SCROLL[1], top - part / 2.0 - along * (high - part), part, 0.5)] {
        let piece = kept(handle)?;
        show(piece, most > 0)?;
        let [x, y, z] = room.at(x, y);
        place(piece, [x, y, z - before], [BAR * room.size, high * room.size])?;
    }
    Some(())
}
/// The title and the line below it, which the game would place for its own page.
unsafe fn header(middle: f32, wide: f32) -> Option<()> {
    let title = kept(TITLE)?;
    let above = read::<[f32; 3]>(get(title, c"get_transform")?, c"get_localPosition")?[1];
    lay(title, [0.0, above, 0.0], [3.0, 0.8], 5.0, RIGHT)?;
    let header = get(get(title, c"get_transform")?, c"get_parent")?;
    set(header, c"set_localPosition", [middle + wide / 2.0 - 1.75, read::<[f32; 3]>(header, c"get_localPosition")?[1], 0.0])?;
    let line = kept(LINE)?;
    let [_, _, _, half, _, _] = read::<[f32; 6]>(component(line, unity(c"SpriteRenderer")?)?, c"get_bounds")?;
    let transform = get(line, c"get_transform")?;
    let ([_, y, z], [x, tall, _]) = (read::<[f32; 3]>(transform, c"get_localPosition")?, read::<[f32; 3]>(transform, c"get_localScale")?);
    place(line, [middle, y, z], [if half > 0.01 { x * wide / 2.0 / half } else { x }, tall])
}
/// Show a mod's switch, and say whether it is on or about to be.
unsafe fn switch(row: usize, item: &Item, at: [f32; 3], size: f32) -> Option<bool> {
    let (id, mut on) = (short(item.id), item.on);
    SHOWN[row] = (id, on);
    if let Some(wish) = WISH.filter(|wish| wish.id == id) { if wish.on == on { WISH = None; } else { on = wish.on; } }
    let object = kept(LINES[row].switch)?;
    show(object, true)?;
    place(object, at, [size; 2])?;
    for (handle, this) in [(LINES[row].on, true), (LINES[row].off, false)] {
        let icon = kept(handle)?;
        under(icon, object)?;
        show(icon, on == this)?;
        place(icon, [0.0, 0.0, -3.0], [0.75, 0.75])?;
    }
    paint(object, on)?;
    Some(on)
}
/// All about one mod.
unsafe fn details(item: &Item, room: Room) -> Option<()> {
    const ICON_WIDE: f32 = 0.8;
    const UPPER: f32 = TOP - 0.16 - ICON_WIDE / 2.0;
    const LEFT_SIDE: f32 = ABOUT_AT - ABOUT_WIDE / 2.0;
    let icon = kept(ICON)?;
    place(icon, room.at(LEFT_SIDE + ICON_WIDE / 2.0, UPPER), [ICON_WIDE * room.size; 2])?;
    picture(icon, icon_of(item.icon)?)?;
    let head = kept(HEAD)?;
    let space = ICON_WIDE + 0.15;
    room.lay(head, [ABOUT_AT + space / 2.0, UPPER], [ABOUT_WIDE - space, 1.0], 3.4, LEFT)?;
    shrink(head, 1.6, 3.4)?;
    write(head, &[item.name, b"\n<size=55%><color=#A9D3CB>", item.by, if item.license.is_empty() { b"" } else { b"\nLicense: " }, item.license, if item.who.is_empty() { b"" } else { b"\n" }, item.who, b"</color></size>"])?;
    // Links are at the bottom of it.
    // The button for its settings comes before them.
    let settings = usize::from(mods::config(item.id, false) != 0);
    let count = item.contact_count + settings;
    let across = if count <= 6 { 3 } else { 4 };
    let each = (ABOUT_WIDE + GAP) / across as f32;
    let lines = count.div_ceil(across);
    let (high, low) = (UPPER - ICON_WIDE / 2.0 - 0.1, LOW - HIGH / 2.0 + lines as f32 * STEP);
    let about = kept(ABOUT)?;
    room.lay(about, [ABOUT_AT, (high + low) / 2.0], [ABOUT_WIDE, high - low], 2.2, UPPER_LEFT)?;
    shrink(about, 1.3, 2.2)?;
    let note: &[&[u8]] = if item.note.is_empty() { &[] } else { &[b"<color=#FFC94D>", item.note, b"</color>\n"] };
    let description = if item.description.is_empty() && note.is_empty() { b"<color=#A9D3CB>It has no description.</color>" } else { item.description };
    write(about, &[note.first().copied().unwrap_or_default(), note.get(1).copied().unwrap_or_default(), note.get(2).copied().unwrap_or_default(), description])?;
    for i in 0..count {
        let [what, text, link] = if i < settings { [&b"Config"[..], b"", b"link"] } else { item.contacts[i - settings] };
        let object = kept(if i < settings { SETTINGS } else { LINKED[i - settings] })?;
        if i >= settings { TARGETS[i - settings] = if link.is_empty() { [0; 24] } else { short(what) }; }
        show(object, true)?;
        place(object, room.at(LEFT_SIDE + ((i % across) as f32 + 0.5) * each - GAP / 2.0, LOW + (lines - 1 - i / across) as f32 * STEP), [room.size; 2])?;
        stretch(object, each - GAP)?;
        if text.is_empty() { caption(object, each - GAP, 2.4, &[what])?; } else { caption(object, each - GAP, 2.1, &[what, b"\n<size=62%><color=#A9D3CB>", text, b"</color></size>"])?; }
        paint(object, !link.is_empty())?;
    }
    Some(())
}

/// The `Sprite` of an icon. Without one it is a paper clip.
unsafe fn icon_of(file: &[u8]) -> Option<Handle> {
    const MOST: usize = 40;
    const LARGEST: usize = 512 << 10;
    /// The names of the files, and their sprites. Without a sprite it cannot be read.
    static mut KNOWN: [([u8; 128], u32); MOST] = [([0; 128], 0); MOST];
    static mut NEXT: usize = 0;
    static mut CLIP: u32 = 0;
    static mut FILE: [u8; LARGEST] = [0; LARGEST];
    let clip = || {
        if kept(CLIP).is_none() { remember(&mut *(&raw mut CLIP), sprite([draw::SIZE; 2], 1.0, draw::clip)?)?; }
        kept(CLIP)
    };
    if file.is_empty() { return clip(); }
    let known = &mut *(&raw mut KNOWN);
    let name = short::<128>(file);
    let old = known.iter().position(|one| one.0 == name);
    if let Some(at) = old { if known[at].1 == 0 { return clip(); } if let Some(sprite) = kept(known[at].1) { return Some(sprite); } }
    let at = old.unwrap_or_else(|| { NEXT = (NEXT + 1) % MOST; NEXT });
    if let Some(sprite) = kept(known[at].1) { if let Some(texture) = get(sprite, c"get_texture") { let _ = destroy(texture); } let _ = destroy(sprite); }
    if known[at].1 != 0 { release(known[at].1); }
    known[at] = (name, 0);
    let Some(sprite) = mods::file(file, &mut *(&raw mut FILE)).and_then(|file| png(file, 1.0)) else { return clip(); };
    known[at].1 = keep(sprite)?;
    Some(sprite)
}
/// A row of a mod that is off is darker.
unsafe fn paint(object: Handle, on: bool) -> Option<()> {
    let shade = if on { [1.0f32; 4] } else { [0.55, 0.55, 0.55, 1.0] };
    set(component(part(object, c"Inactive")?, unity(c"SpriteRenderer")?)?, c"set_color", shade)?;
    // White text has to stay readable with the mouse on it.
    set(component(part(object, c"Highlight")?, unity(c"SpriteRenderer")?)?, c"set_color", [0.62f32, 0.7, 0.68, 1.0])?;
    let ink = [1.0f32; 4];
    let button = component(object, class(c"", c"PassiveButton")?)?;
    for name in [c"selectedTextColor", c"activeTextColor", c"inactiveTextColor"] { *field(button, name)?.cast::<[f32; 4]>() = ink; }
    set(label(object)?, c"set_color", ink)
}
