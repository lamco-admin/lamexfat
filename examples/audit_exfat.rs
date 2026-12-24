//! Prints the tree of an exFAT image in the audit's line format: `audit_exfat IMAGE
//! [OFFSET [LENGTH [ORACLE]]]`. The first line starts `V`; the rest are sorted entries.
//! With ORACLE (a file `scripts/real-images/ref.py` wrote) it answers that file's `q` lookups.

#[path = "../tests/audit/mod.rs"]
mod audit;

use std::path::PathBuf;

fn main() {
    let mut args = std::env::args().skip(1);
    let path = PathBuf::from(args.next().expect("image path"));
    let base = args.next().map_or(0, |s| s.parse().expect("offset"));
    let len = args
        .next()
        .and_then(|s| s.parse::<u64>().ok())
        .filter(|&n| n != 0);
    let oracle = args.next().map(PathBuf::from);
    match audit::mount_and_walk(&path, base, len, oracle.as_deref()) {
        Ok(m) => {
            println!("V\t{}", m.volume);
            for l in m.lines {
                println!("{l}");
            }
        }
        Err(e) => {
            println!("REFUSED\t{e}");
            std::process::exit(3);
        }
    }
}
