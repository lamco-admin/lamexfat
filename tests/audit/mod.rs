//! Shared by the audit example and tests: reads an image through lamexfat's own API
//! and prints it in the line format `scripts/real-images/ref.py` prints for Linux's driver:
//! `d PATH`, `f PATH SIZE SHA256`, `E PATH ERROR`, `q PATH RESULT` (tab separated).
#![allow(dead_code)]

use std::{fmt::Write as _, fs::File, io::Read, os::unix::fs::FileExt, path::Path as FsPath};

use lamexfat::{BlockRead, ExFat, Path};
use sha2::{Digest, Sha256};

pub(crate) struct FileImage {
    file: File,
    base: u64,
    len: u64,
}

impl FileImage {
    pub(crate) fn open(path: &FsPath, base: u64, len: Option<u64>) -> std::io::Result<Self> {
        let file = File::open(path)?;
        let total = file.metadata()?.len();
        Ok(Self {
            file,
            base,
            len: len.unwrap_or(total.saturating_sub(base)),
        })
    }
    pub(crate) fn len(&self) -> u64 {
        self.len
    }
}

impl BlockRead for FileImage {
    type Error = std::io::Error;
    fn read_at(&mut self, off: u64, buf: &mut [u8]) -> Result<(), Self::Error> {
        let end = off
            .checked_add(buf.len() as u64)
            .ok_or_else(|| std::io::Error::from(std::io::ErrorKind::UnexpectedEof))?;
        if end > self.len {
            return Err(std::io::ErrorKind::UnexpectedEof.into());
        }
        self.file.read_exact_at(buf, self.base + off)
    }
}

pub(crate) fn esc(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('\t', "\\t")
        .replace('\n', "\\n")
        .replace('\r', "\\r")
}

pub(crate) fn unesc(s: &str) -> String {
    let mut out = String::new();
    let mut it = s.chars();
    while let Some(c) = it.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match it.next() {
            Some('t') => out.push('\t'),
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some(o) => out.push(o),
            None => {}
        }
    }
    out
}

pub(crate) struct Walked {
    pub(crate) volume: String,
    pub(crate) lines: Vec<String>,
}

pub(crate) fn volume_line<R: BlockRead>(fs: &ExFat<R>) -> String {
    let s = fs.volume_serial();
    format!(
        "label={};serial={:04X}-{:04X}",
        fs.label().unwrap_or(""),
        s >> 16,
        s & 0xFFFF
    )
}

pub(crate) fn hash_file<R: BlockRead>(
    fs: &mut ExFat<R>,
    path: &str,
    size: u64,
) -> Result<String, String> {
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    let mut off = 0u64;
    loop {
        let n = fs
            .read_at(Path::new(path.as_bytes()), off, &mut buf)
            .map_err(|e| e.token().to_string())?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
        off += n as u64;
    }
    if off != size {
        return Err(format!("short read {off} of {size}"));
    }
    Ok(h.finalize().iter().fold(String::new(), |mut s, b| {
        let _ = write!(s, "{b:02x}");
        s
    }))
}

pub(crate) fn walk<R: BlockRead>(fs: &mut ExFat<R>, queries: Option<&FsPath>) -> Vec<String> {
    let mut out = Vec::new();
    let mut stack = vec![(String::new(), 0usize)];
    while let Some((dir, depth)) = stack.pop() {
        let arg = if dir.is_empty() { "/" } else { dir.as_str() };
        let entries = match fs.read_dir(Path::new(arg.as_bytes())) {
            Ok(e) => e,
            Err(e) => {
                out.push(format!("E\t{}\t{}", esc(&dir), e.token()));
                continue;
            }
        };
        for e in entries {
            let path = format!("{dir}/{}", e.name);
            if e.kind == lamexfat::EntryKind::Directory {
                out.push(format!("d\t{}", esc(&path)));
                if depth < 400 {
                    stack.push((path, depth + 1));
                }
                continue;
            }
            let size = match fs.metadata(Path::new(path.as_bytes())) {
                Ok(m) => m.size(),
                Err(e) => {
                    out.push(format!("E\t{}\t{}", esc(&path), e.token()));
                    continue;
                }
            };
            match hash_file(fs, &path, size) {
                Ok(h) => out.push(format!("f\t{}\t{size}\t{h}", esc(&path))),
                Err(e) => out.push(format!("E\t{}\t{e}", esc(&path))),
            }
        }
    }
    out.sort();
    if let Some(q) = queries {
        let text = std::fs::read_to_string(q).unwrap_or_default();
        let mut answers = Vec::new();
        for l in text.lines().filter(|l| l.starts_with("q\t")) {
            let path = unesc(l.split('\t').nth(1).unwrap_or(""));
            let r = match fs.metadata(Path::new(path.as_bytes())) {
                Ok(m) if m.is_dir() => "d".to_string(),
                Ok(m) => m.size().to_string(),
                Err(_) => "-".to_string(),
            };
            answers.push(format!("q\t{}\t{r}", esc(&path)));
        }
        answers.sort();
        out.extend(answers);
    }
    out
}

pub(crate) fn mount_and_walk(
    path: &FsPath,
    base: u64,
    len: Option<u64>,
    queries: Option<&FsPath>,
) -> Result<Walked, String> {
    let img = FileImage::open(path, base, len).map_err(|e| e.to_string())?;
    let size = img.len();
    let mut fs = ExFat::open(img, size).map_err(|e| format!("{e:?}"))?;
    let volume = volume_line(&fs);
    let lines = walk(&mut fs, queries);
    Ok(Walked { volume, lines })
}

pub(crate) fn read_all(path: &FsPath) -> Vec<u8> {
    let mut v = Vec::new();
    File::open(path).unwrap().read_to_end(&mut v).unwrap();
    v
}
