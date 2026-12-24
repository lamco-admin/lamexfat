// SPDX-License-Identifier: Apache-2.0
// Adapted from exfat-slim by David Haig (Apache-2.0); modifications Copyright 2026 Lamco Development LLC
//! Cluster-chain traversal: the File Allocation Table follow and the NoFatChain
//! contiguous case, plus the one primitive that reads a logical byte range out
//! of a data stream.
//!
//! Adapted from exfat-slim @2ffd2c2 `fat.rs` (Apache-2.0) — the FAT-entry layout
//! and the `2..0xFFFFFFF6` valid-next-cluster range are the on-disk format; the
//! byte-offset stream reader, the cycle guard, and the contiguous-span bounds
//! are `lamexfat`.

use crate::{
    block_read::{read_exact, BlockRead},
    error::{Error, Result},
    vbr::Geometry,
};

/// The next cluster in the FAT chain after `cluster_id`, or `None` at the
/// end-of-chain / bad-cluster markers (`>= 0xFFFFFFF6`).
pub(crate) fn next_cluster<R: BlockRead>(
    reader: &mut R,
    geo: &Geometry,
    cluster_id: u32,
) -> Result<Option<u32>> {
    let off = geo.fat_entry_byte(cluster_id);
    let mut b = [0u8; 4];
    read_exact(reader, off, &mut b, "io_fat")?;
    let next = u32::from_le_bytes(b);
    if (2..0xFFFF_FFF6).contains(&next) {
        Ok(Some(next))
    } else {
        Ok(None)
    }
}

/// Notices a FAT chain that comes back to a cluster it already passed, whatever
/// `ClusterCount` claims: a count a hostile volume inflated to 4 billion lets a
/// loop run for 256 MiB of reads before any count-based bound trips. Brent's
/// method keeps one remembered cluster and moves it ahead at each power of two
/// steps, so it needs no memory per cluster and finds a loop within about twice
/// its length.
pub(crate) struct CycleGuard {
    remembered: u32,
    window: u64,
    steps: u64,
}

impl CycleGuard {
    pub(crate) fn new(first_cluster: u32) -> Self {
        Self {
            remembered: first_cluster,
            window: 1,
            steps: 0,
        }
    }

    /// Whether the chain, having just stepped to `cluster`, is in a loop.
    pub(crate) fn revisits(&mut self, cluster: u32) -> bool {
        if cluster == self.remembered {
            return true;
        }
        self.steps += 1;
        if self.steps == self.window {
            self.remembered = cluster;
            self.window = self.window.saturating_mul(2);
            self.steps = 0;
        }
        false
    }
}

/// Step to the cluster after `cluster` in a stream. Contiguous streams advance
/// linearly (bounded against the heap); chained streams follow the FAT. A chain
/// that ends where the caller still expects data is a corruption, not EOF.
fn advance<R: BlockRead>(
    reader: &mut R,
    geo: &Geometry,
    cluster: u32,
    contiguous: bool,
) -> Result<u32> {
    if contiguous {
        let next = cluster.checked_add(1).ok_or(Error::Inconsistent {
            token: "cluster_oob",
        })?;
        if next
            .checked_sub(2)
            .is_none_or(|rel| rel >= geo.cluster_count)
        {
            return Err(Error::Inconsistent {
                token: "cluster_oob",
            });
        }
        Ok(next)
    } else {
        next_cluster(reader, geo, cluster)?.ok_or(Error::Inconsistent {
            token: "cluster_oob",
        })
    }
}

/// Fill `buf` from a data stream (file or directory) whose first cluster is
/// `first_cluster`, starting at logical byte offset `off`. `contiguous` selects
/// the NoFatChain path. Every cluster step is bounded by `cluster_count`, so a
/// cyclic or runaway chain terminates with `Error::Inconsistent` rather than
/// looping. The caller guarantees `off + buf.len()` is within the stream.
pub(crate) fn read_stream<R: BlockRead>(
    reader: &mut R,
    geo: &Geometry,
    first_cluster: u32,
    contiguous: bool,
    off: u64,
    buf: &mut [u8],
) -> Result<()> {
    if buf.is_empty() {
        return Ok(());
    }
    let csize = geo.cluster_size();
    let max_steps = u64::from(geo.cluster_count);
    let mut steps = 0u64;
    let mut cluster = first_cluster;

    // Walk to the cluster containing `off`. A contiguous stream is arithmetic.
    let mut guard = CycleGuard::new(first_cluster);
    let intra_start = off % csize;
    if contiguous {
        cluster = u32::try_from(off / csize)
            .ok()
            .and_then(|skip| first_cluster.checked_add(skip))
            .ok_or(Error::Inconsistent {
                token: "cluster_oob",
            })?;
    } else {
        for _ in 0..off / csize {
            cluster = advance(reader, geo, cluster, false)?;
            steps += 1;
            if steps > max_steps || guard.revisits(cluster) {
                return Err(Error::Inconsistent { token: "fat_cycle" });
            }
        }
    }
    let mut intra = intra_start;

    let mut filled = 0usize;
    while filled < buf.len() {
        let base = geo.cluster_byte(cluster).ok_or(Error::Inconsistent {
            token: "cluster_oob",
        })?;
        let in_cluster = (csize - intra) as usize;
        let want = core::cmp::min(in_cluster, buf.len() - filled);
        read_exact(
            reader,
            base + intra,
            &mut buf[filled..filled + want],
            "io_data",
        )?;
        filled += want;
        intra = 0;
        if filled < buf.len() {
            cluster = advance(reader, geo, cluster, contiguous)?;
            steps += 1;
            if steps > max_steps || (!contiguous && guard.revisits(cluster)) {
                return Err(Error::Inconsistent { token: "fat_cycle" });
            }
        }
    }
    Ok(())
}
