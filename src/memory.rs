#![allow(unsafe_code, reason = "mallopt and malloc_trim only take numbers")]

#[cfg(all(target_os = "linux", target_env = "gnu"))]
const POOLS_SHARED_BY_ALL_THREADS: libc::c_int = 2;
#[cfg(all(target_os = "linux", target_env = "gnu"))]
const RETURN_TO_SYSTEM_ON_FREE_FROM_BYTES: libc::c_int = 256 * 1024;

pub fn limit_before_any_thread_starts() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    for (what, value) in [
        (libc::M_ARENA_MAX, POOLS_SHARED_BY_ALL_THREADS),
        (libc::M_MMAP_THRESHOLD, RETURN_TO_SYSTEM_ON_FREE_FROM_BYTES),
    ] {
        // SAFETY: sets a number of the allocator's.
        unsafe { libc::mallopt(what, value) };
    }
}

pub fn give_back() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    // SAFETY: touches only memory that is free.
    unsafe {
        libc::malloc_trim(0);
    }
}
