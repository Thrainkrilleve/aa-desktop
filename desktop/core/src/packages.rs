//! Seam for the signed module platform.
//!
//! Phase 1 does not install packages. The launcher only opens tier-0 links
//! in the system browser. A later phase implements this trait with Ed25519
//! verification, a zip-slip-resistant extractor, and per-module webviews.
//! There is no unsigned or "install anyway" path to add here.

use crate::CoreError;

pub trait PackageInstall {
    fn install(&self, _bytes: &[u8]) -> Result<(), CoreError> {
        Err(CoreError::msg(
            "signed module packages are not part of this version",
        ))
    }
}

#[allow(dead_code)]
pub struct NotInstalled;

impl PackageInstall for NotInstalled {}
