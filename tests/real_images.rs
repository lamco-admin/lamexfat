//! Reads exFAT images made by exfatprogs on several distributions and filled through
//! Linux's exfat driver, and compares every entry and every case-variant lookup with what
//! Linux showed for the same image. Needs the directory named by `LAMEXFAT_REAL_IMAGES`,
//! which holds `manifest.tsv` (`IMAGE<TAB>ORACLE[<TAB>OFFSET<TAB>LENGTH]` per line) and the
//! files it names; skips with a message when the variable is unset.
//!
//! An oracle line is `d PATH`, `f PATH SIZE SHA256`, `E PATH ERROR` or `q PATH RESULT` (see
//! `tests/audit/mod.rs`). Where Linux reported an error for an entry, lamexfat must report
//! one too or leave the entry out; it may not hand back bytes.

mod audit;

use std::{collections::BTreeMap, fs, path::PathBuf};

fn dir() -> Option<PathBuf> {
    let Some(dir) = std::env::var_os("LAMEXFAT_REAL_IMAGES") else {
        eprintln!("LAMEXFAT_REAL_IMAGES isn't set, skipping the real-image tests");
        return None;
    };
    Some(PathBuf::from(dir))
}

fn manifest(dir: &std::path::Path) -> Vec<(String, String, u64, Option<u64>)> {
    fs::read_to_string(dir.join("manifest.tsv"))
        .expect("manifest.tsv")
        .lines()
        .filter(|l| !l.is_empty())
        .map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            (
                f[0].to_string(),
                f[1].to_string(),
                f.get(2).map_or(0, |s| s.parse().unwrap()),
                f.get(3).map(|s| s.parse().unwrap()),
            )
        })
        .collect()
}

fn keyed(lines: impl Iterator<Item = String>) -> BTreeMap<(char, String), String> {
    lines
        .filter_map(|l| {
            let mut f = l.split('\t');
            let kind = f.next()?.chars().next()?;
            let path = f.next()?.to_string();
            let key = match kind {
                'q' => ('q', path),
                'E' => ('E', path),
                'f' | 'd' => ('x', path),
                _ => return None,
            };
            Some((key, l))
        })
        .collect()
}

/// Differences between Linux's view and lamexfat's, as lines. Empty means they agree.
fn differences(dir: &std::path::Path, image: &str) -> Vec<String> {
    let (_, oracle, offset, length) = manifest(dir)
        .into_iter()
        .find(|m| m.0 == image)
        .expect("image in manifest");
    let oracle_path = dir.join(&oracle);
    let linux_text = fs::read_to_string(&oracle_path).expect("oracle");
    let walked = audit::mount_and_walk(&dir.join(image), offset, length, Some(&oracle_path));
    if linux_text.starts_with("REFUSED") {
        return match walked {
            Err(_) => vec![],
            Ok(_) => vec![format!("{image}: Linux refused it and lamexfat mounted it")],
        };
    }
    let got = match walked {
        Ok(m) => m,
        Err(e) => {
            return vec![format!(
                "{image}: lamexfat refused it ({e}) and Linux mounted it"
            )]
        }
    };
    let linux = keyed(linux_text.lines().map(str::to_string));
    let lam = keyed(got.lines.iter().cloned());
    let mut out = Vec::new();
    for ((kind, path), l) in &linux {
        match (kind, lam.get(&(*kind, path.clone()))) {
            ('E', None) => {}
            ('E', Some(g)) if g.starts_with("E\t") => {}
            (_, Some(g)) if g == l => {}
            (_, Some(g)) => out.push(format!("{image}: Linux [{l}] lamexfat [{g}]")),
            (_, None) => out.push(format!("{image}: Linux [{l}] lamexfat has no such entry")),
        }
    }
    for ((kind, path), g) in &lam {
        if !linux.contains_key(&(*kind, path.clone())) {
            out.push(format!("{image}: lamexfat has [{g}] and Linux doesn't"));
        }
    }
    let linux_volume = linux_text
        .lines()
        .find_map(|l| l.strip_prefix("V\t"))
        .unwrap_or("");
    if linux_volume != got.volume {
        out.push(format!(
            "{image}: volume Linux [{linux_volume}] lamexfat [{}]",
            got.volume
        ));
    }
    out
}

fn check(prefix: &str) {
    use std::sync::{
        atomic::{AtomicUsize, Ordering},
        Mutex,
    };
    let Some(dir) = dir() else { return };
    let images: Vec<String> = manifest(&dir)
        .into_iter()
        .map(|m| m.0)
        .filter(|i| i.starts_with(prefix))
        .collect();
    if images.is_empty() {
        eprintln!("no image in the manifest starts with {prefix:?}, skipping");
        return;
    }
    let next = AtomicUsize::new(0);
    let all = Mutex::new(Vec::new());
    std::thread::scope(|s| {
        for _ in 0..4 {
            s.spawn(|| loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                let Some(image) = images.get(i) else { break };
                let found = differences(&dir, image);
                all.lock().unwrap().extend(found);
            });
        }
    });
    let all = all.into_inner().unwrap();
    assert!(
        all.is_empty(),
        "{} differences in {} images:\n{}",
        all.len(),
        images.len(),
        all[..all.len().min(12)].join("\n")
    );
}

#[test]
fn every_image_matches_linux() {
    check("");
}

#[test]
fn the_label_of_a_volume_whose_label_entry_isnt_in_the_first_root_cluster_is_read() {
    check("late_label");
}

#[test]
fn a_file_above_4_gib_reads_like_linux() {
    check("h_big");
}

#[test]
fn a_file_with_a_short_valid_data_length_reads_like_linux() {
    check("h_vdl");
}

#[test]
fn a_label_padded_with_nul_units_reads_like_linux() {
    check("label_nul");
}

#[test]
fn a_chained_directory_with_a_short_data_length_lists_like_linux() {
    check("dlen_chain");
}
