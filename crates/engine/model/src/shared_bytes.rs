//! The bytes of a picture, or of a part a file's workbook keeps.
//!
//! Every edit works on a copy of the workbook, and every undo step keeps one: bytes copied with it took the size of all
//! of a sheet's pictures at each step.

use std::ops::Deref;
use std::sync::Arc;

/// Bytes that every copy of a workbook shares. They never change: another picture is another value.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SharedBytes(Arc<[u8]>);

impl SharedBytes {
    pub fn as_slice(&self) -> &[u8] {
        &self.0
    }
}

impl Deref for SharedBytes {
    type Target = [u8];

    fn deref(&self) -> &[u8] {
        &self.0
    }
}

/// Compared with other bytes as they are.
impl<T: AsRef<[u8]>> PartialEq<T> for SharedBytes {
    fn eq(&self, other: &T) -> bool {
        self.as_slice() == other.as_ref()
    }
}

impl From<Vec<u8>> for SharedBytes {
    fn from(bytes: Vec<u8>) -> Self {
        Self(bytes.into())
    }
}

impl From<Arc<[u8]>> for SharedBytes {
    fn from(bytes: Arc<[u8]>) -> Self {
        Self(bytes)
    }
}

impl From<SharedBytes> for Arc<[u8]> {
    fn from(bytes: SharedBytes) -> Self {
        bytes.0
    }
}
