//! Voice chat with BetterCrewLink, an independent program that is used as it is.
//! It knows only the PC game: it looks for a process called "Among Us.exe" and
//! reads the match from its memory. So this program runs a second copy of itself
//! under that name, which holds what patch/state.rs tells about the match, laid
//! out like in the PC game. Nothing is written back.
use crate::{hex, net, progress::{self, Progress}, Result};
use sha2::Digest;
use std::{env, ffi::c_void, fs, io::{self, Read}, os::{fd::AsRawFd, unix::process::CommandExt}, path::{Path, PathBuf}, process::{Child, ChildStdin, Command, Stdio}, ptr, sync::atomic::{fence, Ordering}};

/// Newer versions do not work on Linux.
const VERSION: &str = "3.2.2";
const URL: &str = "https://github.com/OhMyGuus/BetterCrewLink/releases/download/v3.2.2/Better-CrewLink-3.2.2.AppImage";
const SHA256: &str = "403866d66bfb3b6b00707f17e069c47a4ec5c73fd45f9f46ce1ee2f185687000";
const SIZE: u64 = 137_954_414;
/// The argument that makes this program the stand-in.
pub const STAND_IN: &str = "__voice";

/// The BetterCrewLink to start, downloaded if it is not there yet.
pub fn ensure(data: &Path, progress: &mut Progress) -> Result<PathBuf> {
    let folder = data.join("voice");
    let ready = folder.join(VERSION);
    if ready.join("AppRun").exists() { return Ok(ready); }
    // What is left of an interrupted attempt, except for the download.
    let (package, unpacked) = (folder.join("download.part"), folder.join("squashfs-root"));
    crate::private_dir(&folder)?;
    if unpacked.exists() { fs::remove_dir_all(&unpacked)?; }
    progress.say("Downloading BetterCrewLink for voice chat");
    net::download(URL, &package, SIZE, progress)?;
    if hex(&sha2::Sha256::digest(fs::read(&package)?)) != SHA256 {
        fs::remove_file(&package)?;
        return Err("the download is damaged".into());
    }
    progress.say("Unpacking BetterCrewLink");
    fs::set_permissions(&package, std::os::unix::fs::PermissionsExt::from_mode(0o700))?;
    // Unpacked it needs no FUSE, and stays at this version.
    let done = Command::new(&package).arg("--appimage-extract").current_dir(&folder).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status()?;
    if !done.success() || !unpacked.join("AppRun").exists() { return Err("it could not be unpacked".into()); }
    fs::rename(unpacked, &ready)?;
    fs::remove_file(package)?;
    Ok(ready)
}

/// BetterCrewLink and what it reads from. Ends with the game.
pub struct Voice { stand_in: Child, app: Option<Child> }

/// Start both. What the game tells about the match goes into the returned pipe.
pub fn start(app: Option<&Path>) -> Result<(Voice, ChildStdin)> {
    let mut stand_in = until_this_ends(Command::new(env::current_exe()?).arg(STAND_IN).stdin(Stdio::piped()).stdout(Stdio::null())).spawn()?;
    let pipe = stand_in.stdin.take().ok_or("no input")?;
    let mut voice = Voice { stand_in, app: None };
    if let Some(folder) = app {
        voice.app = Some(until_this_ends(Command::new(folder.join("AppRun")).env_remove("APPIMAGE").env_remove("APPDIR")
            .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null())).spawn()?);
    }
    Ok((voice, pipe))
}
fn until_this_ends(command: &mut Command) -> &mut Command {
    // SAFETY: prctl is safe between fork and exec.
    unsafe { command.pre_exec(|| { libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM); Ok(()) }) }
}
impl Drop for Voice {
    fn drop(&mut self) {
        for child in [Some(&mut self.stand_in), self.app.as_mut()].into_iter().flatten() {
            // Ask, so that BetterCrewLink leaves the voice room and closes its own processes.
            // SAFETY: the child was not waited for, so the number is still its own.
            if matches!(child.try_wait(), Ok(None)) { unsafe { libc::kill(child.id() as i32, libc::SIGTERM); } }
            for _ in 0..30 {
                if !matches!(child.try_wait(), Ok(None)) { break; }
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

/// The first bit of a length in patch/state.rs: the names of what is missing follow.
const MISSING: u32 = 1 << 31;
/// How long the game may take until it says something, in seconds.
const PATIENCE: i32 = 120;

/// Say that voice chat will not work, without keeping the game waiting.
fn complain(details: String) {
    std::thread::spawn(move || progress::fail(&format!("Voice chat may not work with this version of Among Us until AmongUsClip is updated. \
        You can keep playing without it.\n\nFor a bug report: {details}")));
}

/// Be the stand-in, until the input ends.
pub fn stand_in() -> Result<()> {
    env::set_current_dir("/")?;
    let mut input = io::stdin().lock();
    let mut memory = Memory::new()?;
    let mut message = vec![];
    let mut seen = false;
    let mut wait = libc::pollfd { fd: input.as_raw_fd(), events: libc::POLLIN, revents: 0 };
    // SAFETY: one valid entry. Nothing was read yet, so nothing is in the buffer.
    if unsafe { libc::poll(&mut wait, 1, PATIENCE * 1000) } == 0 { complain("the game says nothing about the match".into()); }
    loop {
        let mut length = [0; 4];
        if let Err(error) = input.read_exact(&mut length) { return if error.kind() == io::ErrorKind::UnexpectedEof { Ok(()) } else { Err(error.into()) }; }
        let length = u32::from_le_bytes(length);
        let (length, missing) = ((length & !MISSING) as usize, length & MISSING != 0);
        if length > 1 << 16 { return Err("the game sent something else than a match".into()); }
        message.resize(length, 0);
        input.read_exact(&mut message)?;
        if missing { complain(format!("missing {}", String::from_utf8_lossy(&message))); continue; }
        if Match::read(&message).and_then(|game| memory.show(&game)).is_none() || seen { continue; }
        seen = true;
        // SAFETY: both only change how this process looks to others. BetterCrewLink
        // is no parent of this process, so Linux wants permission for reading.
        unsafe {
            libc::prctl(libc::PR_SET_PTRACER, libc::PR_SET_PTRACER_ANY, 0, 0, 0);
            libc::prctl(libc::PR_SET_NAME, c"Among Us.exe".as_ptr());
        }
    }
}

/// One message of patch/state.rs.
#[derive(Default)]
struct Match {
    state: i32, meeting: i32, code: i32, host: i32, me: i32, map: u8, most: u8, light: f32, sabotaged: bool,
    rooms: u8, cameras: u8, camera: i32, lower: bool, upper: bool, doors: Vec<bool>, colors: [Vec<u32>; 2], players: Vec<Player>,
}
#[derive(Default)]
struct Player { id: u8, client: i32, gone: bool, dead: bool, impostor: bool, vent: bool, dummy: bool, color: i32, outfit: i32, worn: i32, place: [f32; 2], /** Name, hat, skin, visor, friend code, account. */ texts: [Vec<u16>; 6] }

struct Bytes<'a>(&'a [u8]);
impl Bytes<'_> {
    fn take<const N: usize>(&mut self) -> Option<[u8; N]> { let (now, rest) = self.0.split_first_chunk()?; self.0 = rest; Some(*now) }
    fn byte(&mut self) -> Option<u8> { Some(self.take::<1>()?[0]) }
    fn flag(&mut self) -> Option<bool> { Some(self.byte()? != 0) }
    fn whole(&mut self) -> Option<i32> { self.take().map(i32::from_le_bytes) }
    fn real(&mut self) -> Option<f32> { self.take().map(f32::from_le_bytes) }
    fn text(&mut self) -> Option<Vec<u16>> { (0..self.byte()?).map(|_| self.take().map(u16::from_le_bytes)).collect() }
}
impl Match {
    fn read(message: &[u8]) -> Option<Self> {
        let mut b = Bytes(message);
        let mut game = Self {
            state: b.whole()?, meeting: b.whole()?, code: b.whole()?, host: b.whole()?, me: b.whole()?, map: b.byte()?, most: b.byte()?, light: b.real()?, sabotaged: b.flag()?,
            rooms: b.byte()?, cameras: b.byte()?, camera: b.whole()?, lower: b.flag()?, upper: b.flag()?, ..Self::default()
        };
        game.doors = (0..b.byte()?).map(|_| b.flag()).collect::<Option<_>>()?;
        let count = b.byte()?;
        for colors in &mut game.colors { *colors = (0..count).map(|_| b.take().map(u32::from_le_bytes)).collect::<Option<_>>()?; }
        for _ in 0..b.byte()? {
            game.players.push(Player {
                id: b.byte()?, client: b.whole()?, gone: b.flag()?, dead: b.flag()?, impostor: b.flag()?, vent: b.flag()?, dummy: b.flag()?,
                color: b.whole()?, outfit: b.whole()?, worn: b.whole()?, place: [b.real()?, b.real()?],
                texts: [b.text()?, b.text()?, b.text()?, b.text()?, b.text()?, b.text()?],
            });
        }
        b.0.is_empty().then_some(game)
    }
}

/// The PC version whose layout this is, V18.0.0 for 64 bits in BetterCrewLink's
/// list. Naming one keeps it from assuming the newest.
const GAME: i32 = 50_663_350;
/// Machine code by which BetterCrewLink finds the game's classes. The zeros after
/// the first three bytes are the distance to the slot with the class.
const CODE: [&[u8]; 7] = [
    b"\x48\x8B\x05\0\0\0\0\x48\x8B\x7B\x50\x48\x8B\x88", // MeetingHud
    b"\x48\x8B\x0D\0\0\0\0\x48\x8B\xD8\x48\x8B\x91\xB8\0\0\0\x48\x8B\x0A\x48\x85\xC9\x74\x01\x33\xD2", // GameData
    b"\x48\x8B\x05\0\0\0\0\x8B\x7E\x10", // ShipStatus
    b"\x48\x8B\x05\0\0\0\0\x48\x8B\xD7\x48\x89\x5C\x24\x30", // Minigame
    b"\x48\x8B\x05\0\0\0\0\x7C\x01", // Palette
    b"\x48\x8D\x0D\0\0\0\0\xE8\0\0\0\0\xC6\x05\0\0\0\0\x01\x48\x8B\x15\0\0\0\0\x48\x89\x5C\x24\x30\x48\x8B\x82\xB8\0\0\0", // GameOptionsManager
    b"\x48\x8B\x05\0\0\0\0\x8B\x6B\x24", // AmongUsClient
];
/// The code, the classes and their static fields are here; then come two halves.
const FIXED: usize = 0x4000;
const HALF: usize = 0x80000;
const WHOLE: usize = FIXED + 2 * HALF;

/// The first player color, by which BetterCrewLink checks that it found them.
const RED: u32 = 0xFF11_11C6;

struct Memory { base: *mut u8, /** Where the static fields of each class are. */ statics: [usize; CODE.len()], next: usize, end: usize, second: bool }
impl Memory {
    fn new() -> Result<Self> {
        // BetterCrewLink finds the place by the file's name in the list of mapped files.
        // SAFETY: a new file and a new mapping, which stays until the process ends.
        let base = unsafe {
            let file = libc::memfd_create(c"GameAssembly.dll".as_ptr(), libc::MFD_CLOEXEC);
            if file < 0 || libc::ftruncate(file, WHOLE as i64) != 0 { return Err(io::Error::last_os_error().into()); }
            libc::mmap(ptr::null_mut(), WHOLE, libc::PROT_READ | libc::PROT_WRITE, libc::MAP_SHARED, file, 0)
        };
        if base == libc::MAP_FAILED { return Err(io::Error::last_os_error().into()); }
        let mut m = Self { base: base.cast(), statics: [0; CODE.len()], next: 0x2100, end: FIXED, second: false };
        m.fill().ok_or("no room")?;
        Ok(m)
    }
    fn fill(&mut self) -> Option<()> {
        // The header of a 64-bit Windows library.
        self.put(0x3c, 0x80u32);
        self.put(0x98, 0x20bu16);
        self.bytes(0x1000, b"\x33\xD2\xB9\0\0\0\0\x48\x83\xC4\x28\xE9");
        self.bytes(0x1003, &GAME.to_le_bytes());
        for (i, code) in CODE.iter().enumerate() {
            let (at, slot) = (0x1100 + i * 0x80, 0x2000 + i * 8);
            self.bytes(at, code);
            self.bytes(at + 3, &((slot - at - 7) as i32).to_le_bytes());
            let class = self.new_object(192)?;
            self.statics[i] = self.new_object(672)?;
            self.link(slot, class);
            self.link(class + 184, self.statics[i]);
        }
        Some(())
    }

    fn put<T: Copy>(&mut self, at: usize, value: T) {
        assert!(at + size_of::<T>() <= WHOLE && at.is_multiple_of(align_of::<T>()));
        // SAFETY: inside the mapping. Volatile, since only others read it.
        unsafe { self.base.add(at).cast::<T>().write_volatile(value) }
    }
    fn bytes(&mut self, at: usize, bytes: &[u8]) { for (i, byte) in bytes.iter().enumerate() { self.put(at + i, *byte); } }
    fn link(&mut self, at: usize, to: usize) { self.put(at, self.base as u64 + to as u64); }
    /// Room for something new, all zeros.
    fn new_object(&mut self, size: usize) -> Option<usize> {
        let at = self.next;
        let next = (at + size).next_multiple_of(16);
        if next > self.end { return None; }
        self.next = next;
        // SAFETY: inside the mapping.
        unsafe { ptr::write_bytes(self.base.add(at).cast::<c_void>(), 0, size); }
        Some(at)
    }
    fn linked(&mut self, at: usize, size: usize) -> Option<usize> { let new = self.new_object(size)?; self.link(at, new); Some(new) }
    /// An array; its elements begin at 32.
    fn array(&mut self, at: usize, count: usize, each: usize) -> Option<usize> { let new = self.linked(at, 32 + count * each)?; self.put(new + 24, count as u64); Some(new) }
    fn text(&mut self, at: usize, text: &[u16]) -> Option<()> {
        let new = self.linked(at, 22 + text.len() * 2)?;
        self.put(new + 16, text.len() as i32);
        for (i, unit) in text.iter().enumerate() { self.put(new + 20 + i * 2, *unit); }
        Some(())
    }
    /// A dictionary from numbers to objects of a size. Returns the objects.
    fn dictionary<const N: usize>(&mut self, at: usize, keys: [i32; N], size: usize) -> Option<[usize; N]> {
        let new = self.linked(at, 48)?;
        let entries = self.array(new + 24, N, 24)?;
        self.put(new + 32, N as i32);
        let mut objects = [0; N];
        for (i, key) in keys.into_iter().enumerate() {
            self.put(entries + 32 + i * 24, key);
            objects[i] = self.linked(entries + 48 + i * 24, size)?;
        }
        Some(objects)
    }

    /// Lay out a match. It goes into the half that is not in use, so that
    /// BetterCrewLink never sees a part of it; it also waits for a new list of
    /// players before it believes in a new lobby.
    fn show(&mut self, game: &Match) -> Option<()> {
        self.next = FIXED + if self.second { 0 } else { HALF };
        self.end = self.next + HALF;
        let [meeting, data, ship, window, palette, options, client] = self.statics;
        let start = self.new_object(16)?; // Something to point at.

        let hud = if game.meeting < 4 { self.new_object(256)? } else { 0 };
        if hud != 0 { self.link(hud + 16, start); self.put(hud + 224, game.meeting); }

        let all = self.new_object(64)?;
        let list = self.linked(all + 32, 32)?;
        let items = self.array(list + 16, game.players.len(), 8)?;
        self.put(list + 24, game.players.len() as i32);
        for (i, player) in game.players.iter().enumerate() {
            let info = self.player(player, player.client == game.me, game.light)?;
            self.link(items + 32 + i * 8, info);
        }

        const COMMUNICATIONS: i32 = 14;
        const DECONTAMINATION: i32 = 18;
        const MIRA: u8 = 1;
        let status = self.new_object(256)?;
        let [talk, lock] = self.dictionary(status + 248, [COMMUNICATIONS, DECONTAMINATION], 64)?;
        if game.map == MIRA {
            // Here it counts how many of two panels are repaired.
            let panels = self.linked(talk + 24, 48)?;
            self.put(panels + 32, if game.sabotaged { 0 } else { 2 });
        } else { self.put(talk + 16, i32::from(game.sabotaged)); }
        for (at, open) in [(40, game.lower), (32, game.upper)] { let door = self.linked(lock + at, 96)?; self.door(door, open); }
        let doors = self.array(status + 224, game.doors.len(), 8)?;
        for (i, open) in game.doors.iter().enumerate() { let door = self.linked(doors + 32 + i * 8, 96)?; self.door(door, *open); }

        let watching = game.rooms > 0 || game.cameras > 0;
        let view = if watching { self.new_object(272)? } else { 0 };
        if watching {
            self.link(view + 16, start);
            self.put(view + 256, game.camera);
            if game.cameras > 0 { self.array(view + 216, game.cameras.into(), 8)?; }
            if game.rooms > 0 { self.array(view + 168, game.rooms.into(), 8)?; }
        }

        let manager = self.new_object(64)?;
        let chosen = self.linked(manager + 48, 32)?;
        self.put(chosen + 20, game.most);
        self.put(chosen + 28, game.map);

        let net = self.new_object(192)?;
        for (at, value) in [(72, game.code), (76, game.host), (80, game.me), (172, game.state)] { self.put(net + at, value); }

        if game.colors[0].first() == Some(&RED) {
            for (at, colors) in [(648, &game.colors[0]), (656, &game.colors[1])] {
                // Lists of the size of an array, like the others above.
                let new = self.new_object(32 + colors.len() * 4)?;
                self.put(new + 24, colors.len() as u64);
                for (i, color) in colors.iter().enumerate() { self.put(new + 32 + i * 4, *color); }
                self.link(palette + at, new);
            }
        }
        // Everything is there; now switch over.
        fence(Ordering::SeqCst);
        for (class, object) in [(data, all), (ship, status), (window, view), (options, manager), (meeting, hud), (client, net)] {
            if object == 0 { self.put(class, 0u64); } else { self.link(class, object); }
        }
        fence(Ordering::SeqCst);
        self.second = !self.second;
        Some(())
    }

    fn door(&mut self, at: usize, open: bool) { for field in [40, 88] { self.put(at + field, i32::from(open)); } }

    fn player(&mut self, player: &Player, me: bool, light: f32) -> Option<usize> {
        let info = self.new_object(144)?;
        self.put(info + 56, i32::from(player.id));
        self.put(info + 60, player.client);
        let [name, hat, skin, visor, friend, account] = &player.texts;
        self.text(info + 64, friend)?;
        self.text(info + 72, account)?;
        self.put(info + 100, i32::from(player.gone));
        let role = self.linked(info + 104, 128)?;
        self.put(role + 116, i32::from(player.impostor));
        self.put(info + 120, u8::from(player.dead));

        // The first outfit is the player's own; a shapeshifter wears a second one.
        let fits = if player.outfit == 0 { self.dictionary(info + 88, [0], 80)?[0] } else {
            let [own, worn] = self.dictionary(info + 88, [0, player.outfit], 80)?;
            self.put(worn + 16, player.worn);
            own
        };
        self.put(fits + 16, player.color);
        for (at, text) in [(24, hat), (40, skin), (48, visor), (64, name)] { self.text(fits + at, text)?; }

        let body = self.linked(info + 128, 296)?;
        self.put(body + 100, player.outfit);
        self.put(body + 104, u8::from(player.vent));
        self.put(body + 280, u8::from(player.dummy));
        if me { let lamp = self.linked(body + 200, 48)?; self.put(lamp + 32, light); }
        let mut place = body;
        for (at, size) in [(224, 80), (64, 32), (16, 192)] { place = self.linked(place + at, size)?; }
        // BetterCrewLink takes exactly 0 for "nowhere".
        for (i, x) in player.place.into_iter().enumerate() { self.put(place + 176 + i * 4, if x == 0.0 { 0.0001 } else { x }); }
        Some(info)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Follow pointers from a class's static fields, as BetterCrewLink does.
    fn read<T: Copy>(memory: &Memory, class: usize, path: &[usize]) -> Option<T> {
        let (last, path) = path.split_last().unwrap();
        // SAFETY: only addresses that were written by `link`, or none.
        unsafe {
            let mut at = memory.base.add(memory.statics[class]);
            for offset in path { at = at.add(*offset).cast::<*mut u8>().read_volatile(); if at.is_null() { return None; } }
            Some(at.add(*last).cast::<T>().read_unaligned())
        }
    }
    fn units(text: &str) -> Vec<u16> { text.encode_utf16().collect() }
    fn message() -> Vec<u8> {
        let mut m = vec![];
        for n in [2, 1, -77, 5, 6] { m.extend(i32::to_le_bytes(n)); }
        m.extend([4, 15]); m.extend(3.5f32.to_le_bytes()); m.push(1);
        m.extend([0, 6]); m.extend(2i32.to_le_bytes()); m.extend([1, 0]);
        m.extend([2, 1, 0]);
        m.push(2); for color in [RED, 2, 3, 4] { m.extend(color.to_le_bytes()); }
        m.push(1); m.push(9); m.extend(6i32.to_le_bytes()); m.extend([0, 1, 1, 1, 0]);
        for n in [3, 1, 7] { m.extend(i32::to_le_bytes(n)); }
        for x in [0.0f32, -4.5] { m.extend(x.to_le_bytes()); }
        for text in ["Zoë 名", "h", "s", "v", "f#1", "p"] { let text = units(text); m.push(text.len() as u8); for unit in text { m.extend(unit.to_le_bytes()); } }
        m
    }

    #[test]
    fn a_match_looks_like_the_pc_game() {
        let mut m = Memory::new().unwrap();
        for _ in 0..3 {
            m.show(&Match::read(&message()).unwrap()).unwrap();
            assert_eq!((read(&m, 6, &[0, 172]), read(&m, 6, &[0, 72]), read(&m, 6, &[0, 80])), (Some(2), Some(-77), Some(6)));
            assert_eq!((read(&m, 0, &[0, 224]), read(&m, 3, &[0, 256])), (Some(1), Some(2)));
            assert_eq!((read(&m, 5, &[0, 48, 20]), read(&m, 5, &[0, 48, 28])), (Some(15u8), Some(4u8)));
            assert_eq!((read(&m, 4, &[648, 32]), read(&m, 4, &[656, 36])), (Some(RED), Some(4u32)));
            assert_eq!((read(&m, 2, &[0, 224, 32, 40]), read(&m, 2, &[0, 224, 40, 40])), (Some(1), Some(0)));
            assert_eq!(read(&m, 2, &[0, 248, 24, 48, 16]), Some(1));
            let info = [0, 32, 16, 32];
            let of = |rest: &[usize]| [&info, rest].concat();
            assert_eq!((read(&m, 1, &of(&[56])), read(&m, 1, &of(&[120])), read(&m, 1, &of(&[104, 116]))), (Some(9u8), Some(1u8), Some(1)));
            assert_eq!((read(&m, 1, &of(&[88, 24, 48, 16])), read(&m, 1, &of(&[88, 24, 56])), read(&m, 1, &of(&[88, 24, 72, 16]))), (Some(3), Some(1), Some(7)));
            assert_eq!((read(&m, 1, &of(&[128, 224, 64, 16, 176])), read(&m, 1, &of(&[128, 224, 64, 16, 180]))), (Some(0.0001f32), Some(-4.5f32)));
            assert_eq!((read(&m, 1, &of(&[88, 24, 48, 64, 16])), read(&m, 1, &of(&[88, 24, 48, 64, 28]))), (Some(5), Some('名' as u16)));
        }
        m.show(&Match { meeting: 4, ..Match::default() }).unwrap();
        assert_eq!((read::<u64>(&m, 0, &[0]), read::<u64>(&m, 3, &[0])), (Some(0), Some(0)));
    }

    #[test]
    fn damaged_messages_are_refused() {
        let good = message();
        for end in 0..good.len() { assert!(Match::read(&good[..end]).is_none()); }
        assert!(Match::read(&[&good[..], &[0]].concat()).is_none());
        // Far more than any lobby holds still fits, or is refused without harm.
        let mut m = Memory::new().unwrap();
        let player = || Player { texts: std::array::from_fn(|_| vec![65; 255]), ..Player::default() };
        assert!(m.show(&Match { players: (0..40).map(|_| player()).collect(), ..Match::default() }).is_some());
        assert!(m.show(&Match { players: (0..255).map(|_| player()).collect(), ..Match::default() }).is_none());
    }
}
