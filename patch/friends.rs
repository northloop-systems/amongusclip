//! Friend requests that were accepted already. Accepting one makes you friends,
//! but Innersloth's server may go on listing it. The game would announce it
//! again and again, and accepting it only says that you are friends already.
use crate::{hook, il2cpp::*, log, Handle, FRAME, OWNER};
use core::{mem::transmute, ptr};

/// The game's own test for each request it gets: whether to leave it out. By
/// itself it only leaves out those of blocked players.
type LeaveOut = unsafe extern "C" fn(manager: Handle, request: Handle, method: Handle) -> bool;
static mut ORIGINAL: Handle = ptr::null_mut();

/// Put `leave_out` in the place of the game's test. Returns None until the game's
/// code can be searched.
pub unsafe fn start() -> Option<()> {
    if !loaded() { return None; }
    // The compiler made up the end of its name, which changes with the game.
    let test = class(c"", c"FriendsListManager")
        .and_then(|manager| method_taking(manager, b"<PollForRequests>", c"Assets.InnerNet.ResponseReceivedFriendRequest"));
    let done = test.is_some_and(|test| hook::add(OWNER, *test.cast::<Handle>(), leave_out as LeaveOut as Handle, &raw mut ORIGINAL).is_ok());
    log(if done { c"leaving out accepted friend requests" } else { c"accepted friend requests may come back: the game has changed" });
    Some(())
}
unsafe extern "C" fn leave_out(manager: Handle, request: Handle, method: Handle) -> bool {
    transmute::<Handle, LeaveOut>(ORIGINAL)(manager, request, method) || accepted(manager, request) == Some(true)
}
unsafe fn accepted(manager: Handle, request: Handle) -> Option<bool> {
    let sender = *field(request, c"SenderId")?.cast::<Handle>();
    if sender.is_null() { return None; }
    // At the start the friends may come after the first requests. The game asks for
    // those again soon, so leave them out once if there are no friends yet.
    static mut FIRST: usize = 0;
    let friends = *field(manager, c"Friends")?.cast::<Handle>();
    let none = friends.is_null() || *unbox(call(class_of(friends)?, friends, c"get_Count").filter(|count| !count.is_null())?)?.cast::<i32>() == 0;
    if none && FIRST == 0 { FIRST = FRAME; }
    if none && FIRST == FRAME { return Some(true); }
    let friend = call_with(class_of(manager)?, manager, c"IsPlayerFriend", &[sender]).filter(|answer| !answer.is_null())?;
    Some(*unbox(friend)?.cast::<u8>() != 0)
}
