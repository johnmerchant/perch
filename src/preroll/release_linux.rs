use rustix::fs::{fallocate, FallocateFlags};
use std::fs::File;

pub fn pages(file: &File, from: u64, to: u64) -> std::io::Result<()> {
    fallocate(
        file,
        FallocateFlags::PUNCH_HOLE | FallocateFlags::KEEP_SIZE,
        from,
        to - from,
    )?;
    Ok(())
}
