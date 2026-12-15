//! The memory card (engine addition): the platform side of the game's memory card library (libmc, its entry points
//! in `prog::w4d`). The PS2 answers libmc's calls from the IOP (the card server on the other processor); here the
//! card in slot 1 (port 0, slot 0) is files in a directory (`CardStore`, the app's `CardDir` under the install's
//! `memcard/`), and port 1 has no card. Each call is answered as a real formatted 8 MB card with free space answers it,
//! with mcman's result codes (`RES_*`): the card's directories and files as the game names them (the save's
//! directory `BASLUS-20212file1` with `icon.sys`, the three icons and the data file of the same name).
//!
//! State: `Card` on the Machine: the card's storage, its open files (the handles libmc gives out), the current
//! directory (sceMcChdir's) and whether libmc saw the card already (sceMcGetInfo's "card changed" once). The game's
//! own state, libmc's command word and its result included, stays in the game's RAM.

use std::collections::BTreeMap;

/// sceMcResSucceed
pub const RES_OK: i32 = 0;
/// sceMcResChangedCard: the first sceMcGetInfo after the card went in (a formatted card)
pub const RES_CHANGED: i32 = -1;
/// sceMcResFullDevice: no space left
pub const RES_FULL: i32 = -3;
/// sceMcResNoEntry: no such file or directory (or one there already for sceMcMkdir)
pub const RES_NO_ENTRY: i32 = -4;
/// sceMcResDeniedPermit: the handle does not allow it
pub const RES_DENIED: i32 = -5;
/// sceMcResNotEmpty: a directory to delete has entries
pub const RES_NOT_EMPTY: i32 = -6;
/// sceMcResUpLimitHandle: every handle taken
pub const RES_NO_HANDLE: i32 = -7;
/// sceMcResFailDetect: no card in the slot (the game takes anything below -10 as none)
pub const RES_NO_CARD: i32 = -12;

/// sceMcGetInfo's card type of a PS2 memory card
pub const TYPE_PS2: u32 = 2;
/// The free space of an empty formatted 8 MB card, in KB (1 KB clusters), as sceMcGetInfo reports it.
pub const CARD_KB: u32 = 8000;
/// The files mcman keeps open at once.
const MAX_HANDLES: usize = 3;

/// sceMcOpen's mode bits
pub const O_RDONLY: u32 = 1;
pub const O_WRONLY: u32 = 2;
/// a directory made (libmc's sceMcMkdir is sceMcOpen with this mode)
pub const O_MKDIR: u32 = 0x40;
pub const O_CREAT: u32 = 0x200;
pub const O_TRUNC: u32 = 0x400;

/// An entry of a directory of the card.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CardEntry {
    pub name: String,
    pub dir: bool,
    /// the file's bytes (0 for a directory)
    pub size: u32,
}

/// Where the card's files are: paths relative to the card's root, components separated by `/` ("" the root,
/// `BASLUS-20212file1/icon.sys`).
pub trait CardStore {
    /// The entries of the directory `dir` (not "." or ".."): None when it is no directory.
    fn list(&self, dir: &str) -> Option<Vec<CardEntry>>;
    /// The bytes of the file `path`.
    fn read(&self, path: &str) -> Option<Vec<u8>>;
    /// The file `path` made or replaced by `bytes` (its directory exists): whether it was written.
    fn write(&mut self, path: &str, bytes: &[u8]) -> bool;
    /// The directory `path` made (its parent exists): whether it was.
    fn make_dir(&mut self, path: &str) -> bool;
    /// The file or the empty directory `path` removed: whether it was.
    fn remove(&mut self, path: &str) -> bool;
}

/// A card in memory (the tests', and the Machine's when the files give none): lost when the Machine goes.
#[derive(Default, Clone, serde::Serialize, serde::Deserialize)]
pub struct MemoryCard {
    /// by path: Some(bytes) a file, None a directory
    nodes: BTreeMap<String, Option<Vec<u8>>>,
}

fn parent_of(path: &str) -> &str {
    path.rsplit_once('/').map(|(p, _)| p).unwrap_or("")
}

impl CardStore for MemoryCard {
    fn list(&self, dir: &str) -> Option<Vec<CardEntry>> {
        if !dir.is_empty() && !matches!(self.nodes.get(dir), Some(None)) {
            return None;
        }
        Some(
            self.nodes
                .iter()
                .filter(|(p, _)| parent_of(p) == dir && !p.is_empty())
                .map(|(p, n)| CardEntry { name: p.rsplit('/').next().unwrap_or("").to_string(), dir: n.is_none(), size: n.as_ref().map(|b| b.len() as u32).unwrap_or(0) })
                .collect(),
        )
    }

    fn read(&self, path: &str) -> Option<Vec<u8>> {
        self.nodes.get(path).cloned().flatten()
    }

    fn write(&mut self, path: &str, bytes: &[u8]) -> bool {
        self.nodes.insert(path.to_string(), Some(bytes.to_vec()));
        true
    }

    fn make_dir(&mut self, path: &str) -> bool {
        self.nodes.insert(path.to_string(), None);
        true
    }

    fn remove(&mut self, path: &str) -> bool {
        self.nodes.remove(path).is_some()
    }
}

/// A file libmc opened.
struct OpenFile {
    path: String,
    /// its bytes (written through to the store at every write)
    data: Vec<u8>,
    pos: usize,
    mode: u32,
}

/// The memory card slot 1 and the libmc state the card server keeps (the IOP's side).
pub struct Card {
    store: Box<dyn CardStore>,
    files: [Option<OpenFile>; MAX_HANDLES],
    /// the current directory (sceMcChdir), "" the root
    cwd: String,
    /// sceMcGetInfo answered already (the first answer is "card changed")
    seen: bool,
}

impl Card {
    pub fn new(store: Box<dyn CardStore>) -> Card {
        Card { store, files: [None, None, None], cwd: String::new(), seen: false }
    }

    /// Is there a card at (port, slot)? Only port 0 slot 0.
    fn present(port: u32, slot: u32) -> bool {
        port == 0 && slot == 0
    }

    /// The card path of the game's name `name` (absolute from `/`, else from the current directory; "." and ".."
    /// resolved): "" the root.
    fn resolve(&self, name: &str) -> String {
        let mut parts: Vec<&str> = if name.starts_with('/') { Vec::new() } else { self.cwd.split('/').filter(|p| !p.is_empty()).collect() };
        for p in name.split('/') {
            match p {
                "" | "." => {}
                ".." => {
                    parts.pop();
                }
                p => parts.push(p),
            }
        }
        parts.join("/")
    }

    /// What `path` is: Some(true) a directory, Some(false) a file, None nothing.
    fn kind(&self, path: &str) -> Option<bool> {
        if path.is_empty() {
            return Some(true);
        }
        let name = path.rsplit('/').next().unwrap_or("");
        self.store.list(parent_of(path))?.into_iter().find(|e| e.name == name).map(|e| e.dir)
    }

    /// The KB the card's files and directories take (a directory 2 clusters for its entries, a file its bytes in
    /// 1 KB clusters).
    fn used_kb(&self, dir: &str) -> u32 {
        let mut kb = 0;
        for e in self.store.list(dir).unwrap_or_default() {
            let path = if dir.is_empty() { e.name.clone() } else { format!("{dir}/{}", e.name) };
            kb += if e.dir { 2 + self.used_kb(&path) } else { e.size.div_ceil(1024) };
        }
        kb
    }

    /// The card's free space in KB.
    fn free_kb(&self) -> u32 {
        CARD_KB.saturating_sub(self.used_kb(""))
    }

    /// sceMcGetInfo: (result, type, free KB, formatted): "card changed" once after the start, then 0.
    pub fn info(&mut self, port: u32, slot: u32) -> (i32, u32, u32, u32) {
        if !Card::present(port, slot) {
            return (RES_NO_CARD, 0, 0, 0);
        }
        let r = if self.seen { RES_OK } else { RES_CHANGED };
        self.seen = true;
        (r, TYPE_PS2, self.free_kb(), 1)
    }

    /// sceMcOpen (and sceMcMkdir, mode `O_MKDIR`): the handle, or the error.
    pub fn open(&mut self, port: u32, slot: u32, name: &str, mode: u32) -> i32 {
        if !Card::present(port, slot) {
            return RES_NO_CARD;
        }
        let path = self.resolve(name);
        let parent_dir = self.kind(parent_of(&path)) == Some(true);
        if mode & O_MKDIR != 0 {
            if path.is_empty() || self.kind(&path).is_some() || !parent_dir {
                return RES_NO_ENTRY;
            }
            if self.free_kb() < 2 {
                return RES_FULL;
            }
            return if self.store.make_dir(&path) { RES_OK } else { RES_FULL };
        }
        let Some(fd) = self.files.iter().position(Option::is_none) else {
            return RES_NO_HANDLE;
        };
        let data = match self.kind(&path) {
            Some(true) => return RES_NO_ENTRY,
            Some(false) => self.store.read(&path).unwrap_or_default(),
            None => {
                if mode & O_CREAT == 0 || !parent_dir || path.is_empty() {
                    return RES_NO_ENTRY;
                }
                if !self.store.write(&path, &[]) {
                    return RES_FULL;
                }
                Vec::new()
            }
        };
        let data = if mode & O_TRUNC != 0 { Vec::new() } else { data };
        self.files[fd] = Some(OpenFile { path, data, pos: 0, mode });
        fd as i32
    }

    /// sceMcClose: 0, or the error.
    pub fn close(&mut self, fd: u32) -> i32 {
        match self.files.get_mut(fd as usize).and_then(Option::take) {
            Some(_) => RES_OK,
            None => RES_NO_ENTRY,
        }
    }

    /// sceMcFlush: 0 (every write is on the card already), or the error.
    pub fn flush(&mut self, fd: u32) -> i32 {
        if self.files.get(fd as usize).is_some_and(Option::is_some) {
            RES_OK
        } else {
            RES_NO_ENTRY
        }
    }

    /// sceMcRead: up to `n` bytes from the handle's position, or the error.
    pub fn read(&mut self, fd: u32, n: u32) -> Result<Vec<u8>, i32> {
        let Some(f) = self.files.get_mut(fd as usize).and_then(Option::as_mut) else {
            return Err(RES_NO_ENTRY);
        };
        if f.mode & O_RDONLY == 0 {
            return Err(RES_DENIED);
        }
        let start = f.pos.min(f.data.len());
        let end = (start + n as usize).min(f.data.len());
        f.pos = end;
        Ok(f.data[start..end].to_vec())
    }

    /// sceMcWrite: `bytes` at the handle's position (the file grows as needed): the bytes written, or the error.
    pub fn write(&mut self, fd: u32, bytes: &[u8]) -> i32 {
        let free = self.free_kb() as usize * 1024;
        let Some(f) = self.files.get_mut(fd as usize).and_then(Option::as_mut) else {
            return RES_NO_ENTRY;
        };
        if f.mode & O_WRONLY == 0 {
            return RES_DENIED;
        }
        let end = f.pos + bytes.len();
        if end > f.data.len() && end.div_ceil(1024) - f.data.len().div_ceil(1024) > free / 1024 {
            return RES_FULL;
        }
        if end > f.data.len() {
            f.data.resize(end, 0);
        }
        f.data[f.pos..end].copy_from_slice(bytes);
        f.pos = end;
        if !self.store.write(&f.path, &f.data) {
            return RES_FULL;
        }
        bytes.len() as i32
    }

    /// sceMcChdir: (result, the directory current before, absolute) .
    pub fn chdir(&mut self, port: u32, slot: u32, name: &str) -> (i32, String) {
        let old = format!("/{}", self.cwd);
        if !Card::present(port, slot) {
            return (RES_NO_CARD, old);
        }
        let path = self.resolve(name);
        if self.kind(&path) != Some(true) {
            return (RES_NO_ENTRY, old);
        }
        self.cwd = path;
        (RES_OK, old)
    }

    /// sceMcGetDir: the entries the pattern `name` names (its last part may hold `*` and `?`; a directory's listing
    /// starts with "." and ".." as the card's do), at most `max`, or the error.
    pub fn get_dir(&mut self, port: u32, slot: u32, name: &str, max: u32) -> Result<Vec<CardEntry>, i32> {
        if !Card::present(port, slot) {
            return Err(RES_NO_CARD);
        }
        let path = self.resolve(name);
        let (dir, pat) = match path.rsplit_once('/') {
            Some((d, p)) => (d.to_string(), p.to_string()),
            None => (String::new(), path.clone()),
        };
        let Some(entries) = self.store.list(&dir) else {
            return Err(RES_NO_ENTRY);
        };
        let mut all = Vec::new();
        if !dir.is_empty() {
            all.push(CardEntry { name: ".".into(), dir: true, size: 0 });
            all.push(CardEntry { name: "..".into(), dir: true, size: 0 });
        }
        all.extend(entries);
        Ok(all.into_iter().filter(|e| matches(&pat, &e.name)).take(max as usize).collect())
    }

    /// sceMcDelete: the file or empty directory removed: 0, or the error.
    pub fn delete(&mut self, port: u32, slot: u32, name: &str) -> i32 {
        if !Card::present(port, slot) {
            return RES_NO_CARD;
        }
        let path = self.resolve(name);
        match self.kind(&path) {
            None => return RES_NO_ENTRY,
            Some(true) if path.is_empty() || !self.store.list(&path).unwrap_or_default().is_empty() => return RES_NOT_EMPTY,
            _ => {}
        }
        if self.files.iter().flatten().any(|f| f.path == path) {
            return RES_DENIED;
        }
        if self.store.remove(&path) {
            RES_OK
        } else {
            RES_DENIED
        }
    }

    /// sceMcFormat: every file and directory removed: 0, or the error.
    pub fn format(&mut self, port: u32, slot: u32) -> i32 {
        if !Card::present(port, slot) {
            return RES_NO_CARD;
        }
        self.files = [None, None, None];
        self.cwd.clear();
        self.remove_all("");
        RES_OK
    }

    fn remove_all(&mut self, dir: &str) {
        for e in self.store.list(dir).unwrap_or_default() {
            let path = if dir.is_empty() { e.name.clone() } else { format!("{dir}/{}", e.name) };
            if e.dir {
                self.remove_all(&path);
            }
            self.store.remove(&path);
        }
    }
}

/// Does the name match the pattern (`*` any run, `?` any one character)?
fn matches(pat: &str, name: &str) -> bool {
    fn go(p: &[u8], n: &[u8]) -> bool {
        match (p.first(), n.first()) {
            (None, None) => true,
            (Some(b'*'), _) => go(&p[1..], n) || (!n.is_empty() && go(p, &n[1..])),
            (Some(b'?'), Some(_)) => go(&p[1..], &n[1..]),
            (Some(a), Some(b)) if a == b => go(&p[1..], &n[1..]),
            _ => false,
        }
    }
    go(pat.as_bytes(), name.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn save_then_load_as_the_game_does() {
        let mut c = Card::new(Box::new(MemoryCard::default()));
        assert_eq!(c.info(0, 0).0, RES_CHANGED);
        assert_eq!(c.info(0, 0), (RES_OK, TYPE_PS2, CARD_KB, 1));
        assert_eq!(c.info(1, 0).0, RES_NO_CARD);
        assert_eq!(c.chdir(0, 0, "/BASLUS-20212file1").0, RES_NO_ENTRY);
        assert_eq!(c.open(0, 0, "/BASLUS-20212file1", O_MKDIR), RES_OK);
        assert_eq!(c.open(0, 0, "/BASLUS-20212file1", O_MKDIR), RES_NO_ENTRY);
        assert_eq!(c.chdir(0, 0, "/BASLUS-20212file1"), (RES_OK, "/".into()));
        let fd = c.open(0, 0, "/BASLUS-20212file1/BASLUS-20212file1", O_CREAT | O_WRONLY);
        assert_eq!(fd, 0);
        assert_eq!(c.write(fd as u32, &[7; 0x710]), 0x710);
        assert_eq!(c.close(fd as u32), RES_OK);
        assert_eq!(c.open(0, 0, "nothing", O_RDONLY), RES_NO_ENTRY);
        let fd = c.open(0, 0, "BASLUS-20212file1", O_RDONLY) as u32;
        assert_eq!(c.read(fd, 0x1000).unwrap(), vec![7; 0x710]);
        c.close(fd);
        let names: Vec<String> = c.get_dir(0, 0, "/BASLUS-20212file1/*", 20).unwrap().into_iter().map(|e| e.name).collect();
        assert_eq!(names, [".", "..", "BASLUS-20212file1"]);
        assert_eq!(c.info(0, 0).2, CARD_KB - 2 - 2);
        assert_eq!(c.delete(0, 0, "/BASLUS-20212file1"), RES_NOT_EMPTY);
        assert_eq!(c.delete(0, 0, "/BASLUS-20212file1/BASLUS-20212file1"), RES_OK);
        assert_eq!(c.chdir(0, 0, "/").0, RES_OK);
        assert_eq!(c.delete(0, 0, "BASLUS-20212file1"), RES_OK);
        assert_eq!(c.get_dir(0, 0, "/*", 20).unwrap(), Vec::new());
    }
}
