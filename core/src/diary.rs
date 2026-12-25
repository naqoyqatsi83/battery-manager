//! Diaries: how several computers share one history through any common folder (NAS, Nextcloud, Syncthing, Dropbox ...).
//!
//! Every computer writes only its own files, `diary-<computer>-<n>.jsonl`, one event in a line, and only adds to the end. It
//! reads the files of the others. So nobody ever changes a file that somebody else writes, and no sync program can produce
//! a conflict. An event may arrive late, twice, or in another order: the result is the same (see `Store::apply`).
//!
//! A file with a fixed name marks the folder. Without it nothing is written: it could be the empty place where a network
//! drive isn't mounted.
use crate::store::{Result, Store};
use std::fs;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::Path;

const MARK: &str = "battery-manager-folder.txt";
const MARK_TEXT: &str = "The battery manager's computers exchange their diaries in this folder.\nEach computer writes only its own diary files. Please don't edit or delete them.\n";
/// Sync programs send a whole file again when something is added to it, so a file ends here and the next one starts.
const FULL: u64 = 1_000_000;

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Exchange {
    /// Own events written.
    pub written: usize,
    /// Events of other computers read.
    pub read: usize,
    /// Lines nobody could understand. They are skipped.
    pub damaged: usize,
    /// Files of a newer version of the program: they wait until this one is updated, too.
    pub newer: usize,
}

/// Prepares a folder. Only when the person chooses it, never by itself.
pub fn join(folder: &Path) -> io::Result<()> {
    let mark = folder.join(MARK);
    if mark.exists() { Ok(()) } else { fs::write(mark, MARK_TEXT) }
}

pub fn exchange(store: &mut Store, folder: &Path) -> Result<Exchange> {
    if !folder.join(MARK).is_file() {
        return Err(format!("{} is not there right now", folder.display()).into());
    }
    let mut done = Exchange::default();
    write_own(store, folder, &mut done)?;
    read_others(store, folder, &mut done)?;
    Ok(done)
}

fn write_own(store: &mut Store, folder: &Path, done: &mut Exchange) -> Result<()> {
    // files that are missing or shorter than we left them (another folder, an old backup) are written again
    for (n, size) in store.own_files()? {
        let there = fs::metadata(folder.join(name(store.device(), n))).map(|m| m.len()).unwrap_or(0);
        if there < size {
            store.forget_files_from(n)?;
            break;
        }
    }
    loop {
        let (n, size) = store.own_files()?.pop().unwrap_or((1, 0));
        let (n, size) = if size >= FULL { (n + 1, 0) } else { (n, size) };
        let (last, lines) = store.unwritten(FULL - size)?;
        if lines.is_empty() {
            return Ok(());
        }
        let text: String = lines.iter().map(|l| format!("{l}\n")).collect();
        let mut f = fs::OpenOptions::new().create(true).truncate(false).write(true).open(folder.join(name(store.device(), n)))?;
        // exactly where we stopped: whatever a crash left behind that is overwritten
        f.set_len(size)?;
        f.seek(SeekFrom::Start(size))?;
        f.write_all(text.as_bytes())?;
        f.sync_all()?;
        store.written(n, size + text.len() as u64, last)?;
        done.written += lines.len();
    }
}

fn read_others(store: &mut Store, folder: &Path, done: &mut Exchange) -> Result<()> {
    let mut files: Vec<String> = fs::read_dir(folder)?.filter_map(|e| e.ok()?.file_name().into_string().ok()).collect();
    files.sort();
    for file in files {
        let Some(device) = owner(&file) else { continue };
        if device == store.device() {
            continue;
        }
        let mut f = fs::File::open(folder.join(&file))?;
        let before = store.read_until(&file)?;
        // shorter than before: replaced by an older copy. Reading it all again does no harm
        let from = if f.metadata()?.len() < before { 0 } else { before };
        f.seek(SeekFrom::Start(from))?;
        let mut text = Vec::new();
        f.read_to_end(&mut text)?;
        // the end may still be on its way
        let Some(end) = text.iter().rposition(|&b| b == b'\n') else { continue };
        let mut lines = Vec::new();
        let mut until = from;
        for line in text[..=end].split_inclusive(|&b| b == b'\n') {
            match serde_json::from_slice::<serde_json::Value>(line) {
                Ok(v) if v["v"].as_i64().is_some_and(|v| v > crate::store::VERSION) => {
                    done.newer += 1;
                    break;
                }
                Ok(v) => lines.push(v),
                Err(_) => done.damaged += 1,
            }
            until += line.len() as u64;
        }
        let (good, bad) = store.apply_all(device, &lines, &file, until)?;
        done.read += good;
        done.damaged += bad;
    }
    Ok(())
}

fn name(device: &str, n: i64) -> String {
    format!("diary-{device}-{n:04}.jsonl")
}

/// The computer that writes this file. Copies such as "... (conflicted copy).jsonl" are nobody's.
fn owner(file: &str) -> Option<&str> {
    let (device, n) = file.strip_prefix("diary-")?.strip_suffix(".jsonl")?.split_once('-')?;
    (device.len() == 16 && device.bytes().all(|b| b.is_ascii_hexdigit()) && n.len() >= 4 && n.bytes().all(|b| b.is_ascii_digit()))
        .then_some(device)
}
