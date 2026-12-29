//! What voice chat needs to know about the match, for src/voice.rs, which reads
//! it in the same order. Numbers are little-endian; a text is its length and
//! then UTF-16.
use crate::{il2cpp::*, Handle};
use core::ffi::CStr;

struct Message { to: *mut u8, room: usize, length: usize }
impl Message {
    unsafe fn put<T>(&mut self, value: T) -> Option<()> {
        let size = size_of::<T>();
        if self.room - self.length < size { return None; }
        self.to.add(self.length).cast::<T>().write_unaligned(value);
        self.length += size;
        Some(())
    }
    unsafe fn text(&mut self, text: Option<Handle>) -> Option<()> {
        let Some(text) = text.filter(|t| !t.is_null()) else { return self.put(0u8); };
        let length = (*text.cast::<u8>().add(16).cast::<i32>()).clamp(0, 255) as usize;
        self.put(length as u8)?;
        for i in 0..length { self.put(*text.cast::<u8>().add(20).cast::<u16>().add(i))?; }
        Some(())
    }
    /// A name for the list of what is missing.
    unsafe fn name(&mut self, parts: &[&CStr]) -> Option<()> {
        if self.length > 4 { self.put(*b", ")?; }
        for part in parts { for byte in part.to_bytes() { self.put(*byte)?; } }
        Some(())
    }
}

/// Everything below that is found by name, so that a game update that changes
/// one of them is noticed. What is missing would otherwise count as zero.
const NEEDED: [(&CStr, &[&CStr]); 18] = [
    (c"AmongUsClient", &[c"Instance", c"GameState", c"GameId", c"HostId", c"ClientId"]),
    (c"MeetingHud", &[c"Instance", c"state"]),
    (c"GameOptionsManager", &[c"<Instance>k__BackingField", c"currentGameOptions"]),
    (c"PlayerControl", &[c"LocalPlayer", c"lightSource", c"inVent", c"isDummy", c"<CurrentOutfitType>k__BackingField", c"get_CurrentOutfit", c"get_transform"]),
    (c"LightSource", &[c"viewDistance"]),
    (c"ShipStatus", &[c"Instance", c"Systems", c"AllDoors"]),
    (c"HudOverrideSystemType", &[c"get_IsActive"]),
    (c"HqHudSystemType", &[c"get_IsActive"]),
    (c"Minigame", &[c"Instance"]),
    (c"SurveillanceMinigame", &[c"FilteredRooms"]),
    (c"PlanetSurveillanceMinigame", &[c"survCameras", c"currentCamera"]),
    (c"DeconSystem", &[c"LowerDoor", c"UpperDoor"]),
    (c"OpenableDoor", &[c"get_IsOpen"]),
    (c"Palette", &[c"PlayerColors", c"ShadowColors"]),
    (c"GameData", &[c"Instance", c"AllPlayers"]),
    (c"NetworkedPlayerInfo", &[c"get_Object", c"get_DefaultOutfit", c"Role", c"PlayerId", c"ClientId", c"Disconnected", c"IsDead", c"FriendCode", c"Puid"]),
    (c"RoleBehaviour", &[c"TeamType"]),
    (OUTFIT, &[c"ColorId", c"PlayerName", c"HatId", c"SkinId", c"VisorId"]),
];
/// Declared inside NetworkedPlayerInfo.
const OUTFIT: &CStr = c"PlayerOutfit";
/// The first bit of a length: what follows is the names of what is missing.
const MISSING: u32 = 1 << 31;

/// Look for all of it. None means that it is too early, or the length of a
/// message about what is missing, or 0.
pub unsafe fn check(to: *mut u8, room: usize) -> Option<usize> {
    if !loaded() { return None; }
    let mut m = Message { to, room: room.min(1000), length: 4 };
    for (name, members) in NEEDED {
        let found = if name == OUTFIT { class(c"", c"NetworkedPlayerInfo").and_then(|c| nested(c, name)) } else { class(c"", name) };
        match found {
            None => { let _ = m.name(&[name]); }
            Some(found) => for member in members { if has(found, member) != Some(true) { let _ = m.name(&[name, c".", member]); } }
        }
    }
    if m.length == 4 { return Some(0); }
    to.cast::<u32>().write_unaligned((m.length as u32 - 4) | MISSING);
    Some(m.length)
}

/// A Unity object that a class keeps in a static field.
unsafe fn only(class_name: &CStr) -> Option<Handle> { alive(static_field::<usize>(class(c"", class_name)?, c"Instance")? as Handle) }
unsafe fn get<T: Copy>(object: Handle, name: &CStr) -> Option<T> { Some(*field(object, name)?.cast::<T>()) }
unsafe fn object(owner: Handle, name: &CStr) -> Option<Handle> { get::<Handle>(owner, name).filter(|o| !o.is_null()) }
/// Length of an il2cpp array, and the address of its elements.
unsafe fn array(array: Handle) -> (usize, *mut u8) { (*array.cast::<usize>().add(3), array.cast::<u8>().add(32)) }
unsafe fn length(owner: Option<Handle>, name: &CStr) -> u8 { owner.and_then(|o| object(o, name)).map_or(0, |a| array(a).0.min(255) as u8) }

/// The ship's system of a kind; the dictionary's entries are hash, next, key, value.
unsafe fn system(ship: Handle, kind: i32) -> Option<Handle> {
    let systems = object(ship, c"Systems")?;
    let count = get::<i32>(systems, c"_count")? as usize;
    let (room, entries) = array(object(systems, c"_entries")?);
    (0..count.min(room)).map(|i| entries.add(i * 24)).find(|e| *e.cast::<i32>() >= 0 && *e.add(8).cast::<i32>() == kind).map(|e| *e.add(16).cast::<Handle>()).filter(|s| !s.is_null())
}
unsafe fn sabotaged(ship: Handle) -> Option<bool> {
    const COMMUNICATIONS: i32 = 14;
    is(system(ship, COMMUNICATIONS)?, c"get_IsActive")
}
unsafe fn open(door: Option<Handle>) -> u8 { u8::from(door.and_then(|d| is(d, c"get_IsOpen")) != Some(false)) }

pub unsafe fn write(to: *mut u8, room: usize) -> Option<usize> {
    let mut m = Message { to, room, length: 4 };
    let client = only(c"AmongUsClient")?;
    m.put(get::<i32>(client, c"GameState")?)?;
    // MeetingStates end with 5; a meeting that is over counts as none.
    m.put(only(c"MeetingHud").and_then(|h| get::<i32>(h, c"state")).unwrap_or(4))?;
    for name in [c"GameId", c"HostId", c"ClientId"] { m.put(get::<i32>(client, name)?)?; }

    let options = static_field::<usize>(class(c"", c"GameOptionsManager")?, c"<Instance>k__BackingField").map(|o| o as Handle).filter(|o| !o.is_null()).and_then(|o| object(o, c"currentGameOptions"));
    for (name, plain) in [(c"<MapId>k__BackingField", c"MapId"), (c"<MaxPlayers>k__BackingField", c"MaxPlayers")] {
        m.put(options.and_then(|o| get::<u8>(o, name).or_else(|| get(o, plain))).unwrap_or(0))?;
    }

    let me = alive(static_field::<usize>(class(c"", c"PlayerControl")?, c"LocalPlayer")? as Handle);
    m.put(me.and_then(|p| get::<f32>(object(p, c"lightSource")?, c"viewDistance")).unwrap_or(1.0))?;
    let ship = only(c"ShipStatus");
    m.put(u8::from(ship.and_then(|s| sabotaged(s)) == Some(true)))?;
    // Watching cameras: The Skeld shows rooms, other maps one camera of several.
    let window = only(c"Minigame");
    m.put(length(window, c"FilteredRooms"))?;
    m.put(length(window, c"survCameras"))?;
    m.put(window.and_then(|w| get::<i32>(w, c"currentCamera")).unwrap_or(-1))?;

    const DECONTAMINATION: i32 = 18;
    let lock = ship.and_then(|s| system(s, DECONTAMINATION));
    for name in [c"LowerDoor", c"UpperDoor"] { m.put(open(lock.and_then(|l| object(l, name))))?; }
    let (doors, first) = ship.and_then(|s| object(s, c"AllDoors")).map_or((0, core::ptr::null_mut()), |a| array(a));
    let doors = doors.min(32);
    m.put(doors as u8)?;
    for i in 0..doors { m.put(open(alive(*first.cast::<Handle>().add(i))))?; }

    let palette = class(c"", c"Palette")?;
    let colors = [c"PlayerColors", c"ShadowColors"].map(|name| static_field::<usize>(palette, name).map(|a| a as Handle).filter(|a| !a.is_null()).map_or((0, core::ptr::null_mut()), |a| array(a)));
    let count = colors[0].0.min(colors[1].0).min(64);
    m.put(count as u8)?;
    for (_, first) in colors { for i in 0..count { m.put(*first.cast::<u32>().add(i))?; } }

    let players = only(c"GameData").and_then(|d| object(d, c"AllPlayers"));
    let (_, first) = players.and_then(|p| object(p, c"_items")).map_or((0, core::ptr::null_mut()), |a| array(a));
    let count = if first.is_null() { 0 } else { players.and_then(|p| get::<i32>(p, c"_size"))?.clamp(0, 40) as usize };
    let place = m.length;
    m.put(0u8)?;
    let mut written = 0u8;
    for i in 0..count {
        let start = m.length;
        // Somebody who is still joining has no body or outfit yet.
        if let Some(info) = alive(*first.cast::<Handle>().add(i)) { if player(&mut m, info).is_some() { written += 1; continue; } }
        m.length = start;
    }
    *to.add(place) = written;
    to.cast::<u32>().write_unaligned(m.length as u32 - 4);
    Some(m.length)
}

unsafe fn player(m: &mut Message, info: Handle) -> Option<()> {
    const IMPOSTOR: i32 = 1; // RoleTeamTypes
    let body = alive(call(class_of(info)?, info, c"get_Object")?)?;
    let outfit = call(class_of(info)?, info, c"get_DefaultOutfit").filter(|o| !o.is_null())?;
    let flag = |object: Handle, name: &CStr| Some(get::<u8>(object, name)? != 0);
    let role = alive(get(info, c"Role")?);
    m.put(get::<u8>(info, c"PlayerId")?)?;
    m.put(get::<i32>(info, c"ClientId")?)?;
    for on in [flag(info, c"Disconnected")?, flag(info, c"IsDead")?, role.and_then(|r| get::<i32>(r, c"TeamType")) == Some(IMPOSTOR), flag(body, c"inVent")?, flag(body, c"isDummy")?] { m.put(u8::from(on))?; }
    m.put(get::<i32>(outfit, c"ColorId")?)?;
    // A shapeshifter wears another outfit.
    let kind = get::<i32>(body, c"<CurrentOutfitType>k__BackingField")?;
    m.put(kind)?;
    m.put(call(class_of(body)?, body, c"get_CurrentOutfit").filter(|o| !o.is_null()).and_then(|o| get::<i32>(o, c"ColorId")).unwrap_or(-1))?;
    m.put(position(body)?)?;
    for (from, name) in [(outfit, c"PlayerName"), (outfit, c"HatId"), (outfit, c"SkinId"), (outfit, c"VisorId"), (info, c"FriendCode"), (info, c"Puid")] { m.text(get(from, name))?; }
    Some(())
}
