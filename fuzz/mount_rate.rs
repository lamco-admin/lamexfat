// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright 2026 Lamco Development LLC
//! How many corpus inputs mount, and how the rest fail, after the same
//! preparation the fuzz targets apply.
//!
//!   cargo run --release --example mount_rate -- <open|walk|path> DIR...
use std::{collections::BTreeMap, fs};

use lamexfat::ExFat;
use lamexfat_fuzz::{begin_call, seal, split_path_input, Volume};

fn main() {
    let mut args = std::env::args().skip(1);
    let target = args.next().expect("target: open, walk or path");
    let mut outcomes: BTreeMap<String, u32> = BTreeMap::new();
    let mut total = 0u32;
    let mut mounted_with_files = 0u32;
    for dir in args {
        for entry in fs::read_dir(dir).expect("corpus directory") {
            let data = fs::read(entry.expect("entry").path()).expect("input");
            let image = match target.as_str() {
                "path" => match split_path_input(&data) {
                    Some((image, _, _)) => seal(image),
                    None => {
                        *outcomes.entry("no trailer".into()).or_default() += 1;
                        total += 1;
                        continue;
                    }
                },
                "open" if data.last().is_some_and(|b| b & 1 == 0) => data,
                _ => seal(&data),
            };
            let volume = Volume::new(image);
            let len = volume.len();
            begin_call();
            total += 1;
            match ExFat::open(volume, len) {
                Ok(mut fs) => {
                    *outcomes.entry("mounted".into()).or_default() += 1;
                    begin_call();
                    if fs
                        .read_dir(lamexfat::Path::new(b"/"))
                        .is_ok_and(|v| !v.is_empty())
                    {
                        mounted_with_files += 1;
                    }
                }
                Err(e) => {
                    let key = format!("{e:?}")
                        .split(", offset")
                        .next()
                        .unwrap_or("")
                        .to_string();
                    *outcomes.entry(key).or_default() += 1;
                }
            }
        }
    }
    println!("{total} inputs, {mounted_with_files} mount with a non-empty root");
    for (k, n) in outcomes {
        println!("{n:6}  {k}");
    }
}
