//! Reads the list of a process's memory, /proc/self/maps, for hooks. Its tests, in
//! tests/maps.rs, run on the computer that builds.

const LONGEST: usize = 256;
/// Looks for padding inside of libraries: memory without a file that nobody may
/// use, between two parts of the same library.
pub struct Search {
    line: [u8; LONGEST], length: usize,
    /// The library in the line before, or before the padding.
    before: [u8; LONGEST], known: usize,
    end: u64, gap: Option<(u64, u64)>,
}
impl Search {
    pub const fn new() -> Self { Self { line: [0; LONGEST], length: 0, before: [0; LONGEST], known: 0, end: 0, gap: None } }
    /// The next byte of the list. Returns where padding starts and ends, if this shows that there is some.
    pub fn next(&mut self, byte: u8) -> Option<(u64, u64)> {
        if byte != b'\n' {
            if self.length < LONGEST { self.line[self.length] = byte; }
            self.length += 1;
            return None;
        }
        let length = core::mem::take(&mut self.length).min(LONGEST);
        let line = self.line;
        let found = self.line(&line[..length]);
        if found.is_none() && self.gap.is_none() { self.known = 0; self.remember(&line[..length]); }
        found
    }
    fn remember(&mut self, line: &[u8]) {
        let path = path(line);
        if path.ends_with(b".so") { self.before[..path.len()].copy_from_slice(path); self.known = path.len(); }
        self.end = range(line).map_or(0, |range| range.1);
    }
    fn line(&mut self, line: &[u8]) -> Option<(u64, u64)> {
        let gap = self.gap.take();
        let (start, end) = range(line)?;
        if start != gap.map_or(self.end, |gap| gap.1) { return None; }
        let path = path(line);
        if self.known == 0 { return None; }
        if gap.is_none() && path.is_empty() && line.split(|b| *b == b' ').nth(1).is_some_and(|rights| rights.starts_with(b"---")) {
            self.gap = Some((start, end));
            return None;
        }
        if gap.is_some() && path == &self.before[..self.known] { self.end = end; return gap; }
        None
    }
}
/// The sixth word, if it is there.
fn path(line: &[u8]) -> &[u8] { line.iter().position(|b| *b == b'/').map_or(&[], |start| &line[start..]) }
fn range(line: &[u8]) -> Option<(u64, u64)> {
    let mut words = line.split(|b| *b == b' ').next()?.split(|b| *b == b'-').map(|word| u64::from_str_radix(core::str::from_utf8(word).ok()?, 16).ok());
    Some((words.next()??, words.next()??))
}
