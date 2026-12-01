/* SPDX-License-Identifier: MPL-2.0 */

//! Same-thread coroutine API used to schedule guest threads and host callbacks.
//! Windows ARM64 uses system fibers because corosensei has no backend there.

#[cfg(not(all(windows, target_arch = "aarch64")))]
pub use corosensei::{Coroutine, CoroutineResult, Yielder};

#[cfg(all(windows, target_arch = "aarch64"))]
mod windows_arm64;

#[cfg(all(windows, target_arch = "aarch64"))]
pub use windows_arm64::{Coroutine, CoroutineResult, Yielder};
