//! Disk space of the task workspaces (#803): how much is free, and whether
//! a failure was the disk running out, so setup failures for lack of space
//! read as such rather than as any other error.

use std::path::Path;

/// Bytes free to an unprivileged user on the file system holding `path`,
/// or `None` when it cannot be read (no such path, or not a Unix system).
#[must_use]
pub fn free_space(path: &Path) -> Option<u64> {
    #[cfg(unix)]
    {
        let stat = rustix::fs::statvfs(path).ok()?;
        Some(stat.f_bavail.saturating_mul(stat.f_frsize))
    }
    #[cfg(not(unix))]
    {
        let _ = path;
        None
    }
}

/// Whether an error's text says the disk or the user's quota is full, as
/// the OS (`ENOSPC`, `EDQUOT`) and `git` word it. Only whole phrases
/// count: a bare `enospc` can be part of a repository URL in the error.
#[must_use]
pub fn is_no_space(error: &str) -> bool {
    let error = error.to_ascii_lowercase();
    [
        "no space left on device",
        "disk quota exceeded",
        "not enough space on the disk",
        "no storage space",
    ]
    .iter()
    .any(|needle| error.contains(needle))
}

/// `bytes` for people: `512 MB`, `3.2 GB`.
#[must_use]
pub fn format_bytes(bytes: u64) -> String {
    const MB: u64 = 1024 * 1024;
    const GB: u64 = 1024 * MB;
    if bytes >= GB {
        // Tenths of a GB, rounded down, without floating point.
        let tenths = bytes / (GB / 10);
        format!("{}.{} GB", tenths / 10, tenths % 10)
    } else {
        format!("{} MB", bytes / MB)
    }
}

/// The message for a task setup that failed for lack of space: it says so
/// first, and how much is free when known, then gives the error.
#[must_use]
pub fn no_space_message(what: &str, free: Option<u64>, error: &str) -> String {
    let free = free.map_or_else(String::new, |free| {
        format!(" ({} free)", format_bytes(free))
    });
    format!(
        "the disk is full{free}: {what} because there is no space left on the device. \
         Free some disk space, then retry. Ended tasks' worktrees are removed automatically \
         once their work is pushed. Details: {error}"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_space_errors_are_recognised_in_any_wording() {
        assert!(is_no_space(
            "workspace: git worktree add failed: fatal: write error: No space left on device"
        ));
        assert!(is_no_space("ENOSPC: no space left on device, write"));
        assert!(is_no_space("Disk quota exceeded (os error 69)"));
        assert!(!is_no_space(
            "workspace: git fetch failed: could not resolve host"
        ));
        // The word alone is not enough: it can be in a remote's URL.
        assert!(!is_no_space(
            "git clone failed: repository 'https://github.com/acme/enospc-tools.git/' not found"
        ));
        assert!(!is_no_space("error: ENOSPC"));
    }

    #[test]
    fn sizes_read_in_mb_or_tenths_of_a_gb() {
        assert_eq!(format_bytes(512 * 1024 * 1024), "512 MB");
        assert_eq!(
            format_bytes(3 * 1024 * 1024 * 1024 + 300 * 1024 * 1024),
            "3.2 GB"
        );
        assert_eq!(format_bytes(0), "0 MB");
    }

    #[test]
    fn a_no_space_message_says_so_first_with_the_free_space() {
        let message = no_space_message(
            "could not set up the task's worktrees",
            Some(100 * 1024 * 1024),
            "No space left on device",
        );
        assert!(message.starts_with("the disk is full (100 MB free): could not set up"));
        assert!(message.ends_with("Details: No space left on device"));
    }

    #[test]
    fn free_space_is_read_for_an_existing_directory_only() {
        let dir = tempfile::tempdir().unwrap();
        #[cfg(unix)]
        assert!(free_space(dir.path()).is_some_and(|free| free > 0));
        assert_eq!(free_space(&dir.path().join("missing")), None);
    }
}
