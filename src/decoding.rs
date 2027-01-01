#![allow(
    unsafe_code,
    reason = "FFmpeg's own setting is reached through the library Qt has loaded"
)]

use std::ffi::{c_int, c_void, CStr, CString};

const THREADS_PER_VIDEO_BESIDES_ONE: usize = 3;
const LIBRARY: &str = "/libavutil";
const SETTING: &CStr = c"av_cpu_force_count";

type ForceCount = unsafe extern "C" fn(c_int);

fn loaded_library(maps: &str) -> Option<&str> {
    maps.lines()
        .filter_map(|line| line.find('/').map(|at| &line[at..]))
        .find(|path| {
            path.rfind(LIBRARY)
                .is_some_and(|at| !path[at + 1..].contains('/') && path.contains(".so"))
        })
}

fn setting_of(library: &CStr) -> Option<ForceCount> {
    // SAFETY: a C string; RTLD_NOLOAD runs no code, and only finds what is loaded.
    let handle = unsafe { libc::dlopen(library.as_ptr(), libc::RTLD_LAZY | libc::RTLD_NOLOAD) };
    if handle.is_null() {
        return None;
    }
    // SAFETY: an open handle, never closed, and a C string.
    let setting = unsafe { libc::dlsym(handle, SETTING.as_ptr()) };
    if setting.is_null() {
        return None;
    }
    // SAFETY: libavutil/cpu.h declares it `void av_cpu_force_count(int count)`.
    Some(unsafe { std::mem::transmute::<*mut c_void, ForceCount>(setting) })
}

pub fn use_few_threads_per_video() {
    let maps = std::fs::read_to_string("/proc/self/maps").unwrap_or_default();
    let setting = loaded_library(&maps)
        .and_then(|path| CString::new(path).ok())
        .and_then(|path| setting_of(&path));
    let Some(force_count) = setting else {
        log::debug!("FFmpeg keeps its own number of threads per video");
        return;
    };
    let processors = std::thread::available_parallelism().map_or(1, usize::from);
    let count = processors.min(THREADS_PER_VIDEO_BESIDES_ONE);
    // SAFETY: takes any number, from any thread.
    unsafe { force_count(c_int::try_from(count).unwrap_or(1)) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_ffmpegs_library_among_those_loaded() {
        let maps = "7f00-7f01 r-xp 00000000 00:1b 12  /usr/lib/libavutil-tools/libother.so.1\n\
                    7f01-7f02 rw-p 00000000 00:00 0 \n\
                    7f02-7f03 r--p 00000000 00:1b 13  /usr/lib/libavutil.so.60.8.100\n";
        assert_eq!(loaded_library(maps), Some("/usr/lib/libavutil.so.60.8.100"));
        assert_eq!(loaded_library("7f01-7f02 rw-p 00000000 00:00 0\n"), None);
    }

    #[test]
    fn a_library_that_is_not_loaded_is_not_loaded_for_this() {
        assert!(setting_of(c"/nowhere/libavutil.so.1").is_none());
    }
}
