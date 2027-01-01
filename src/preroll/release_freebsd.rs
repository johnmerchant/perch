use nix::fcntl::{fspacectl, SpacectlRange};
use std::fs::File;

pub fn pages(file: &File, from: u64, to: u64) -> std::io::Result<()> {
    super::whole_pages::release(file, from, to, |at, len| {
        let range = SpacectlRange(
            libc::off_t::try_from(at).map_err(std::io::Error::other)?,
            libc::off_t::try_from(len).map_err(std::io::Error::other)?,
        );
        let left = fspacectl(file, range)?;
        Ok((
            u64::try_from(left.offset()).map_err(std::io::Error::other)?,
            u64::try_from(left.len()).map_err(std::io::Error::other)?,
        ))
    })
}
