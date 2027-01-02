use std::sync::{Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

const SETTLE: Duration = Duration::from_secs(2);
const PERIOD: Duration = Duration::from_secs(30);

fn period() -> Option<Duration> {
    static OVERRIDE: OnceLock<Option<Duration>> = OnceLock::new();
    *OVERRIDE.get_or_init(|| {
        let secs = std::env::var("PHX_TRIM_SECS")
            .ok()
            .and_then(|v| v.parse::<u64>().ok())
            .unwrap_or(PERIOD.as_secs());
        (secs > 0).then(|| Duration::from_secs(secs))
    })
}

struct Trimmer {
    due: Mutex<Option<Instant>>,
    wake: Condvar,
}

fn trimmer() -> &'static Trimmer {
    static T: OnceLock<Trimmer> = OnceLock::new();
    T.get_or_init(|| {
        std::thread::Builder::new()
            .name("phoenix-trim".into())
            .stack_size(64 * 1024)
            .spawn(run)
            .map_err(|e| tracing::warn!("memory: trimmer thread did not start, memory is only freed by the allocator itself: {e}"))
            .ok();
        Trimmer { due: Mutex::new(None), wake: Condvar::new() }
    })
}

pub fn init() {
    trimmer();
}

pub fn tune_allocator() {
    // Distributions that set transparent huge pages to `always` (CachyOS, Arch kernels with
    // some configs) back every large anonymous range in 2 MiB pages, and a 2 MiB page stays
    // resident while any byte of it is used. mimalloc's own switch is read in its constructor,
    // before `main`, so the process-wide prctl is what actually takes effect here.
    #[cfg(target_os = "linux")]
    if !std::env::var("PHX_ALLOW_THP").is_ok_and(|v| v == "1") {
        // SAFETY: PR_SET_THP_DISABLE only changes how this process's future page faults are backed.
        unsafe {
            libc::prctl(libc::PR_SET_THP_DISABLE, 1 as libc::c_ulong, 0 as libc::c_ulong, 0 as libc::c_ulong, 0 as libc::c_ulong);
        }
    }
    #[cfg(all(feature = "mimalloc", not(feature = "memprof")))]
    crate::alloc::init();
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    {
        let arenas = std::env::var("PHX_ARENA_MAX")
            .ok()
            .and_then(|v| v.parse::<libc::c_int>().ok())
            .filter(|n| *n >= 1)
            .unwrap_or(1);
        // SAFETY: `mallopt` only changes allocator tuning; `main` calls this before starting threads.
        unsafe {
            libc::mallopt(libc::M_ARENA_MAX, arenas);
        }
    }
}

pub fn release_soon() {
    let t = trimmer();
    let Ok(mut due) = t.due.lock() else { return };
    due.get_or_insert_with(|| Instant::now() + SETTLE);
    t.wake.notify_one();
}

fn run() {
    let t = trimmer();
    let mut last = Instant::now();
    loop {
        let Ok(mut due) = t.due.lock() else { return };
        loop {
            let now = Instant::now();
            let deadline = match *due {
                Some(d) => d,
                None => match period() {
                    Some(p) => last + p,
                    None => {
                        due = match t.wake.wait(due) {
                            Ok(g) => g,
                            Err(_) => return,
                        };
                        continue;
                    }
                },
            };
            if now >= deadline {
                break;
            }
            due = match t.wake.wait_timeout(due, deadline - now) {
                Ok((g, _)) => g,
                Err(_) => return,
            };
        }
        *due = None;
        drop(due);
        let t0 = Instant::now();
        trim();
        crate::perf::span("malloc_trim", t0);
        let t0 = Instant::now();
        trim_font_pages();
        crate::perf::span("font_trim", t0);
        #[cfg(feature = "memprof")]
        crate::memprof::dump();
        last = Instant::now();
    }
}

#[cfg(all(feature = "mimalloc", not(feature = "memprof")))]
fn trim() {
    crate::alloc::trim();
    // The C libraries (GPU driver, fontconfig, Wayland, D-Bus) still allocate through glibc,
    // which keeps what they free; mimalloc's collect never reaches those pages.
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    // SAFETY: malloc_trim only returns free heap pages to the kernel.
    unsafe {
        libc::malloc_trim(0);
    }
}

#[cfg(all(any(feature = "memprof", not(feature = "mimalloc")), target_os = "linux", target_env = "gnu"))]
fn trim() {
    // SAFETY: malloc_trim only returns free heap pages to the kernel.
    unsafe {
        libc::malloc_trim(0);
    }
}

#[cfg(target_os = "linux")]
pub fn map_file(path: &std::path::Path) -> Option<&'static [u8]> {
    use std::os::fd::AsRawFd;
    let file = std::fs::File::open(path).ok()?;
    let len = usize::try_from(file.metadata().ok()?.len()).ok().filter(|l| *l > 0)?;
    // SAFETY: read-only private mapping that is never unmapped, so the slice lives for the whole process.
    unsafe {
        let ptr = libc::mmap(std::ptr::null_mut(), len, libc::PROT_READ, libc::MAP_PRIVATE, file.as_raw_fd(), 0);
        if ptr == libc::MAP_FAILED {
            return None;
        }
        if let Ok(mut maps) = font_maps().lock() {
            maps.push((ptr as usize, len));
        }
        Some(std::slice::from_raw_parts(ptr.cast::<u8>(), len))
    }
}

#[cfg(not(target_os = "linux"))]
pub fn map_file(_: &std::path::Path) -> Option<&'static [u8]> {
    None
}

#[cfg(target_os = "linux")]
fn font_maps() -> &'static Mutex<Vec<(usize, usize)>> {
    static MAPS: OnceLock<Mutex<Vec<(usize, usize)>>> = OnceLock::new();
    MAPS.get_or_init(|| Mutex::new(Vec::new()))
}

#[cfg(target_os = "linux")]
pub fn trim_font_pages() {
    static OFF: OnceLock<bool> = OnceLock::new();
    if *OFF.get_or_init(|| std::env::var_os("PHX_KEEP_FONT_PAGES").is_some()) {
        return;
    }
    let Some(maps) = font_maps().lock().ok().map(|m| m.clone()) else { return };
    for (start, len) in maps {
        // SAFETY: a never-unmapped read-only private file mapping from `map_file`; dropped pages are reread from
        // the file, so this needs font files replaced by rename, never rewritten in place.
        unsafe {
            libc::madvise(start as *mut libc::c_void, len, libc::MADV_DONTNEED);
        }
    }
}

#[cfg(not(target_os = "linux"))]
pub fn trim_font_pages() {}

#[cfg(all(any(feature = "memprof", not(feature = "mimalloc")), not(all(target_os = "linux", target_env = "gnu"))))]
fn trim() {}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    // Not `mincore`: for file mappings it reports the page cache, not this process's pages.
    fn resident_pages(data: &[u8]) -> usize {
        use std::io::{Read, Seek, SeekFrom};
        // SAFETY: sysconf only reads a system constant.
        let page = usize::try_from(unsafe { libc::sysconf(libc::_SC_PAGESIZE) }).unwrap();
        let pages = data.len().div_ceil(page);
        let mut f = std::fs::File::open("/proc/self/pagemap").unwrap();
        f.seek(SeekFrom::Start((data.as_ptr() as usize / page * 8) as u64)).unwrap();
        let mut buf = vec![0u8; pages * 8];
        f.read_exact(&mut buf).unwrap();
        buf.as_chunks::<8>().0.iter().filter(|e| u64::from_le_bytes(**e) >> 63 == 1).count()
    }

    #[test]
    fn trimmed_font_map_reads_back_from_the_file() {
        let path = std::env::temp_dir().join(format!("phx-map-{}.ttf", std::process::id()));
        std::fs::write(&path, vec![0x5a_u8; 3 * 4096 + 7]).unwrap();
        let data = super::map_file(&path).unwrap();
        assert!(data.iter().all(|b| *b == 0x5a));
        assert!(resident_pages(data) > 0, "reading the mapping left no page resident");
        super::trim_font_pages();
        assert_eq!(resident_pages(data), 0, "trim_font_pages left pages of the mapping resident");
        assert!(data.iter().all(|b| *b == 0x5a));
        let _ = std::fs::remove_file(&path);
    }
}
