//! Exclusive ownership of an OS file description.
use std::fs::{File, TryLockError};

/// Acquire an exclusive advisory lock without waiting for another owner.
/// Keep the file open for the entire protected operation; closing its last handle
/// releases the lock, including on process death. Duplicating a handle does not
/// create an independent owner. Contention is distinct from unsupported/I/O errors.
pub fn try_lock_exclusive(file: &File) -> Result<(), TryLockError> {
    file.try_lock()
}

/// Release an advisory lock through its existing file description.
/// This also releases the lock held by duplicated or inherited descriptors.
/// Only the unique logical owner may call this when its protected lifetime ends;
/// ordinary shared handles continue to release their lock on the last close.
pub fn unlock_exclusive(file: &File) -> std::io::Result<()> {
    file.unlock()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn independent_owner_is_rejected_until_the_last_handle_closes() {
        let path = tempfile::NamedTempFile::new().unwrap();
        let first = path.reopen().unwrap();
        let second = path.reopen().unwrap();
        try_lock_exclusive(&first).unwrap();
        assert!(matches!(
            try_lock_exclusive(&second),
            Err(TryLockError::WouldBlock)
        ));
        let duplicate = first.try_clone().unwrap();
        drop(first);
        assert!(matches!(
            try_lock_exclusive(&second),
            Err(TryLockError::WouldBlock)
        ));
        drop(duplicate);
        try_lock_exclusive(&second).unwrap();
    }
}
