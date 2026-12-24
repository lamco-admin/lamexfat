// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright 2026 Lamco Development LLC
//! Path resolution: walk `/`-separated components from the root directory to the
//! target entry set.

use crate::{
    block_read::BlockRead,
    dir::{read_entries, EntrySet},
    error::{Error, Result},
    name::name_eq,
    path::Path,
    upcase::Upcase,
    vbr::Geometry,
};

/// Resolve `path` to its entry set. Returns `None` for the root directory itself
/// (a path with no components), which has no on-disk entry set.
pub(crate) fn resolve(
    reader: &mut impl BlockRead,
    geo: &Geometry,
    upcase: &Upcase,
    path: Path<'_>,
) -> Result<Option<EntrySet>> {
    let mut cluster = geo.root_cluster;
    let mut contiguous = false; // the root directory uses the FAT chain
    let mut length = None; // and has no entry, so no DataLength
    let mut found: Option<EntrySet> = None;

    for comp in path.components() {
        // Descend only through directories.
        if let Some(es) = &found {
            if !es.is_dir {
                return Err(Error::NotFound {
                    component: "non-directory in path",
                });
            }
        }
        let entries = read_entries(reader, geo, cluster, contiguous, length)?;
        let next = entries
            .into_iter()
            .find(|es| name_eq(comp, &es.name, upcase))
            .ok_or(Error::NotFound { component: "path" })?;
        cluster = next.first_cluster;
        contiguous = next.contiguous;
        length = Some(next.data_length);
        found = Some(next);
    }
    Ok(found)
}
