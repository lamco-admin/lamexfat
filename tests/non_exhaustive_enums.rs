//! The public enums that can gain variants are `#[non_exhaustive]`, so adding one isn't a
//! breaking change.
//!
//! This is an external crate, so for an exhaustive enum the wildcard arm below would be
//! unreachable, and `deny(unreachable_patterns)` would fail the build. `DirEntry`'s half is
//! the pair of `compile_fail` doctests on the struct.

#![deny(unreachable_patterns)]

use lamexfat::{EntryKind, Error, VbrReason};

#[test]
fn a_downstream_match_needs_a_wildcard_arm() {
    let error = match Error::NotARegularFile {
        Error::Io { .. }
        | Error::BadVbr(_)
        | Error::BadUpcaseTable
        | Error::BadEntrySet { .. }
        | Error::Inconsistent { .. }
        | Error::UnsupportedFeature(_)
        | Error::NotFound { .. }
        | Error::NotARegularFile
        | Error::FileTooLarge { .. }
        | Error::OutOfMemory { .. } => "known",
        _ => "future",
    };
    let reason = match VbrReason::BadMagic {
        VbrReason::BadMagic
        | VbrReason::BadBootSignature
        | VbrReason::BadGeometry
        | VbrReason::BadBootChecksum => "known",
        _ => "future",
    };
    let kind = match EntryKind::Regular {
        EntryKind::Regular | EntryKind::Directory | EntryKind::Other => "known",
        _ => "future",
    };
    assert_eq!((error, reason, kind), ("known", "known", "known"));
}
