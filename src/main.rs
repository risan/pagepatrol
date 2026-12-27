use pagepatrol::cli;

// The static musl build links Zig's libc malloc. It keeps freed small blocks on free lists that
// belong to one slot per CPU it sees, never merges or unmaps them, and a single thread drifts
// across the slots, so resident memory grew with the CPU count and the number of calls.
#[global_allocator]
static ALLOCATOR: mimalloc::MiMalloc = mimalloc::MiMalloc;

unsafe extern "C" {
    fn mi_option_set(option: i32, value: std::ffi::c_long);
    #[cfg(test)]
    fn mi_option_get(option: i32) -> std::ffi::c_long;
}

// The index of `mi_option_purge_delay` in mimalloc v3's option enum (libmimalloc-sys has no
// constant for it); the test below fails if an upgrade moves it.
const MI_OPTION_PURGE_DELAY: i32 = 15;

// An idle process makes no allocator calls, so a delayed purge would never run and the memory
// freed by a burst would stay resident: purge at once. The `no_thp` feature only stops mimalloc
// asking for huge pages; on a host with THP set to `always` the kernel would still back its
// arena with 2 MiB pages, so turn THP off for the process. That is best effort: a kernel without
// THP refuses it harmlessly, so a failure is reported but not fatal.
fn configure_allocator() {
    let thp_disabled = unsafe {
        mi_option_set(MI_OPTION_PURGE_DELAY, 0);

        // musl's wrapper reads each variadic argument as an unsigned long.
        libc::prctl(
            libc::PR_SET_THP_DISABLE,
            1 as libc::c_ulong,
            0 as libc::c_ulong,
            0 as libc::c_ulong,
            0 as libc::c_ulong,
        )
    };

    if thp_disabled != 0 {
        eprintln!("pagepatrol: could not turn off transparent huge pages: {}", std::io::Error::last_os_error());
    }
}

fn main() {
    configure_allocator();

    mcp_starter::runtime::run_main(cli::run)
}

#[cfg(test)]
mod tests {
    use super::*;

    // 1000 ms is purge_delay's v3 default and no other option's (options.c in libmimalloc-sys).
    // mimalloc reads an override from either name, in any letter case, with its own parsing
    // rules; rather than copy those, the check only runs when neither name is set.
    #[test]
    fn the_purge_delay_index_names_purge_delay() {
        let overridden = std::env::vars_os().any(|(name, _)| {
            ["MIMALLOC_PURGE_DELAY", "MIMALLOC_RESET_DELAY"].iter().any(|alias| name.eq_ignore_ascii_case(alias))
        });

        if overridden {
            return;
        }

        assert_eq!(unsafe { mi_option_get(MI_OPTION_PURGE_DELAY) }, 1000);
    }
}
