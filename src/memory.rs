//! Keeping what is freed from staying with Perch. glibc gives each of a
//! video decoder's threads a pool of its own and seldom returns one, so every
//! stream that opened again used to leave some behind.

#![allow(unsafe_code)] // mallopt and malloc_trim, which only take numbers

/// Pools that all threads share, instead of eight for each core.
#[cfg(all(target_os = "linux", target_env = "gnu"))]
const POOLS: libc::c_int = 2;
/// Blocks this large (pictures, buffers of video) are the system's again as
/// soon as they are freed. Unset, glibc raises this up to 32 MB as it goes.
#[cfg(all(target_os = "linux", target_env = "gnu"))]
const OWN_BLOCK: libc::c_int = 256 * 1024;

/// Before any thread starts.
pub fn limit() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    for (what, value) in [
        (libc::M_ARENA_MAX, POOLS),
        (libc::M_MMAP_THRESHOLD, OWN_BLOCK),
    ] {
        // SAFETY: sets a number of the allocator's.
        unsafe { libc::mallopt(what, value) };
    }
}

/// Hand free memory back to the system now.
pub fn give_back() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    // SAFETY: touches only memory that is free.
    unsafe {
        libc::malloc_trim(0);
    }
}
