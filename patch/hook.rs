//! Lets plugins put functions of their own in the place of the game's. The first
//! instruction of the game's function becomes a branch to a small slot near it,
//! which jumps on. One instruction is written at once, so other threads can run
//! the function meanwhile. All of this is for the main thread, between frames or
//! in a hook.
use crate::{arm, find_symbol, maps, Handle};
use core::{arch::asm, mem::transmute, ptr};

/// What hooks one function: a jump to the newest hook, then the game's function
/// as it was.
#[repr(C, align(64))]
struct Slot { jump: [u32; 2], to: u64, original: [u32; 12] }
/// Memory for slots: where it starts, how many fit, and how many are used. A slot
/// is never freed, since a thread may be in it.
#[derive(Clone, Copy)]
struct Pool { start: *mut Slot, room: usize, used: usize }
static mut POOLS: [Option<Pool>; 64] = [None; 64];

#[derive(Clone, Copy)]
struct Target { at: *mut u32, first: u32, slot: *mut Slot }
static mut TARGETS: [Option<Target>; 512] = [None; 512];

/// In the order in which they came. The newest one runs first.
#[derive(Clone, Copy)]
struct Hook { owner: usize, target: usize, function: Handle, original: *mut Handle }
static mut HOOKS: [Option<Hook>; 512] = [None; 512];

const FULL: &[u8] = b"there are too many hooks";

macro_rules! libc { ($name:expr, $type:ty) => {{
    let found = find_symbol(c"libil2cpp.so", $name);
    if found.is_null() { return None; }
    transmute::<Handle, $type>(found)
}}; }

/// A free slot that a branch at this address reaches.
unsafe fn slot(near: u64) -> Option<*mut Slot> {
    let known = || (*ptr::addr_of_mut!(POOLS)).iter_mut().flatten().find(|pool| pool.used < pool.room && reaches(near, pool.start as u64, pool.room)).map(|pool| { pool.used += 1; pool.start.add(pool.used - 1) });
    if let Some(slot) = known() { return Some(slot); }
    static mut SEARCHED: bool = false;
    if !SEARCHED { SEARCHED = true; let _ = gaps(); }
    if let Some(slot) = known() { return Some(slot); }
    more(near)?;
    known()
}
fn reaches(near: u64, start: u64, room: usize) -> bool { arm::branch(near, start).is_some() && arm::branch(near, start + (room * size_of::<Slot>()) as u64).is_some() }
unsafe fn add_pool(start: u64, size: usize) -> Option<()> {
    let free = (*ptr::addr_of_mut!(POOLS)).iter_mut().find(|pool| pool.is_none())?;
    *free = Some(Pool { start: start as *mut Slot, room: size / size_of::<Slot>(), used: 0 });
    Some(())
}

/// Use the padding between the parts of the libraries. Android's linker keeps it
/// free, it is within reach of the library's code, and nothing else is there.
unsafe fn gaps() -> Option<()> {
    let open = libc!(c"open", unsafe extern "C" fn(*const u8, i32, ...) -> i32);
    let read = libc!(c"read", unsafe extern "C" fn(i32, *mut u8, usize) -> isize);
    let close = libc!(c"close", unsafe extern "C" fn(i32) -> i32);
    let protect = libc!(c"mprotect", unsafe extern "C" fn(Handle, usize, i32) -> i32);
    let file = open(c"/proc/self/maps".as_ptr().cast(), 0);
    if file < 0 { return None; }
    static mut PIECE: [u8; 4096] = [0; 4096];
    let piece = &mut *ptr::addr_of_mut!(PIECE);
    // Not while reading, as that changes what is read.
    let mut found = [(0, 0); 48];
    let mut count = 0;
    let mut search = maps::Search::new();
    while let n @ 1.. = read(file, piece.as_mut_ptr(), piece.len()) {
        for byte in &piece[..n as usize] {
            if let Some(gap) = search.next(*byte) { if let Some(place) = found.get_mut(count) { *place = gap; count += 1; } }
        }
    }
    close(file);
    for (start, end) in &found[..count] {
        let size = (end - start) as usize;
        if protect(*start as Handle, size, 7) == 0 { add_pool(*start, size)?; }
    }
    Some(())
}

/// Ask for memory near an address. There may be none.
unsafe fn more(near: u64) -> Option<()> {
    const SIZE: usize = 1 << 16;
    let map = libc!(c"mmap", unsafe extern "C" fn(Handle, usize, i32, i32, i32, i64) -> Handle);
    let unmap = libc!(c"munmap", unsafe extern "C" fn(Handle, usize) -> i32);
    for step in 1..127u64 {
        for wanted in [(near & !0xffff) + (step << 20), (near & !0xffff).wrapping_sub(step << 20)] {
            // Private and new. The place is only a wish, but another one may be near enough too.
            let got = map(wanted as Handle, SIZE, 7, 0x22, -1, 0);
            if got as isize == -1 { continue; }
            if reaches(near, got as u64, SIZE / size_of::<Slot>()) { return add_pool(got as u64, SIZE); }
            unmap(got, SIZE);
        }
    }
    None
}

/// Make the processor see new instructions.
unsafe fn renew(at: Handle, size: usize) {
    for line in (at as usize & !15..at as usize + size).step_by(16) { asm!("dc cvau, {0}", "dsb ish", "ic ivau, {0}", in(reg) line); }
    asm!("dsb ish", "isb");
}
/// Change one instruction of the game.
unsafe fn write(at: *mut u32, instruction: u32) -> Option<()> {
    let protect = libc!(c"mprotect", unsafe extern "C" fn(Handle, usize, i32) -> i32);
    let page = (at as usize & !0xfff) as Handle;
    if protect(page, 4096, 7) != 0 { return None; }
    at.write_volatile(instruction);
    renew(at.cast(), 4);
    protect(page, 4096, 5);
    Some(())
}

/// The function's place in the list, as a new one if it is not there.
unsafe fn target(at: *mut u32) -> Result<usize, &'static [u8]> {
    for i in 0..512 {
        if let Some(target) = TARGETS[i] { if target.at == at { return Ok(i); } else { continue; } }
        let first = at.read();
        let mut moved = [0; arm::MOST];
        let length = arm::moved(first, at as u64, &mut moved).ok_or(&b"it starts with something that cannot be moved"[..])?;
        let slot = slot(at as u64).ok_or(&b"there is no free memory near it"[..])?;
        let back = at.add(1) as u64;
        let mut original = [0; 12];
        original[..length].copy_from_slice(&moved[..length]);
        original[length..length + 4].copy_from_slice(&[arm::JUMP[0], arm::JUMP[1], back as u32, (back >> 32) as u32]);
        slot.write(Slot { jump: arm::JUMP, to: 0, original });
        renew(slot.cast(), size_of::<Slot>());
        TARGETS[i] = Some(Target { at, first, slot });
        return Ok(i);
    }
    Err(FULL)
}

/// Connect a function's hooks, each with the one before it, and the game's
/// function with the newest.
unsafe fn connect(which: usize) -> Option<()> {
    let target = TARGETS[which]?;
    let first: Handle = ptr::addr_of_mut!((*target.slot).original).cast();
    let mut next = first;
    for hook in (*ptr::addr_of!(HOOKS)).iter().flatten().filter(|hook| hook.target == which) {
        hook.original.write_volatile(next);
        next = hook.function;
    }
    if next == first { return write(target.at, target.first); }
    ptr::addr_of_mut!((*target.slot).to).write_volatile(next as u64);
    write(target.at, arm::branch(target.at as u64, target.slot as u64)?)
}

/// Run `function` instead of the one at `at`. `original` gets what does what it
/// did before. Otherwise it says why not.
pub unsafe fn add(owner: usize, at: Handle, function: Handle, original: *mut Handle) -> Result<(), &'static [u8]> {
    if at.is_null() || at as usize & 3 != 0 { return Err(b"there is no such code"); }
    if function.is_null() || original.is_null() { return Err(b"the function or the place for the original is null"); }
    let which = target(at.cast())?;
    let hooks = &mut *ptr::addr_of_mut!(HOOKS);
    if hooks.iter().flatten().any(|hook| hook.owner == owner && hook.target == which) { return Err(b"this plugin hooks it already"); }
    // Close the gaps, so that the order stays that of coming.
    let mut count = 0;
    for i in 0..hooks.len() { if hooks[i].is_some() { hooks.swap(i, count); count += 1; } }
    *hooks.get_mut(count).ok_or(FULL)? = Some(Hook { owner, target: which, function, original });
    if connect(which).is_none() { hooks[count] = None; return Err(b"its code cannot be changed"); }
    Ok(())
}
/// Remove an owner's hooks, all or only that of one function. Returns whether
/// there was one.
pub unsafe fn remove(owner: usize, at: Option<Handle>) -> bool {
    let mut any = false;
    for i in 0..512 {
        let Some(hook) = HOOKS[i].filter(|hook| hook.owner == owner) else { continue; };
        let Some(target) = TARGETS[hook.target] else { continue; };
        if at.is_some_and(|at| at != target.at.cast()) { continue; }
        HOOKS[i] = None;
        let _ = connect(hook.target);
        any = true;
    }
    any
}
