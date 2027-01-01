use std::fs::File;

pub fn release(
    file: &File,
    from: u64,
    to: u64,
    mut deallocate: impl FnMut(u64, u64) -> std::io::Result<(u64, u64)>,
) -> std::io::Result<()> {
    let ends_part_way_into_a_page_which_freebsd_never_frees = file.metadata()?.len() < to;
    if ends_part_way_into_a_page_which_freebsd_never_frees {
        file.set_len(to)?;
    }
    let mut left = (from, to - from);
    while left.1 > 0 {
        let now = deallocate(left.0, left.1)?;
        if now == left {
            return Err(std::io::Error::other("memory could not be given back"));
        }
        left = now;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustix::fs::{memfd_create, MemfdFlags};
    use std::os::unix::fs::{FileExt, MetadataExt};

    const PAGE: u64 = 4096;

    fn memory_holding(bytes: usize) -> File {
        let file = File::from(memfd_create("test", MemfdFlags::CLOEXEC).unwrap());
        file.write_all_at(&vec![1; bytes], 0).unwrap();
        file
    }

    fn punch(file: &File, at: u64, len: u64) -> (u64, u64) {
        super::super::release::pages(file, at, at + len).unwrap();
        (at + len, 0)
    }

    #[test]
    fn the_last_part_page_is_made_whole_so_that_it_is_freed() {
        let file = memory_holding(100);
        release(&file, 0, PAGE, |at, len| Ok(punch(&file, at, len))).unwrap();
        assert_eq!(file.metadata().unwrap().len(), PAGE);
        assert_eq!(file.metadata().unwrap().blocks(), 0);
    }

    #[test]
    fn a_longer_file_keeps_its_length() {
        let file = memory_holding(3 * 4096);
        release(&file, 0, PAGE, |at, len| Ok(punch(&file, at, len))).unwrap();
        assert_eq!(file.metadata().unwrap().len(), 3 * PAGE);
    }

    #[test]
    fn what_is_left_over_is_asked_for_again() {
        let file = memory_holding(3 * 4096);
        let mut asked = Vec::new();
        release(&file, 0, 3 * PAGE, |at, len| {
            asked.push((at, len));
            punch(&file, at, PAGE);
            Ok((at + PAGE, len - PAGE))
        })
        .unwrap();
        assert_eq!(asked, [(0, 3 * PAGE), (PAGE, 2 * PAGE), (2 * PAGE, PAGE)]);
        assert_eq!(file.metadata().unwrap().blocks(), 0);
    }

    #[test]
    fn a_release_that_gets_nowhere_fails_rather_than_spins() {
        let file = memory_holding(100);
        assert!(release(&file, 0, PAGE, |at, len| Ok((at, len))).is_err());
    }
}
