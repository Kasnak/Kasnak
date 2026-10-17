//! # kasnak-thumbnail-windows
//!
//! Windows Explorer thumbnails for `.kas` files (PLAN.md D-35), owned by the **desktop team**.
//!
//! A COM in-process server (`kasnak_thumbnail.dll`) implementing `IInitializeWithStream` +
//! `IThumbnailProvider`. Explorer (or its isolated "COM Surrogate" host) hands it the file as an
//! `IStream`; the provider reads the zip's central directory, extracts `thumbnail.jpg`
//! (512×512 JPEG, current files) or `preview.png` (256×256 PNG with alpha, older files), decodes
//! it with WIC, scales it to the requested size keeping the aspect ratio and returns a 32-bit
//! top-down DIB (`WTSAT_RGB` for JPEG, `WTSAT_ARGB` for PNG).
//!
//! - [`kaszip`]: defensive zip reader (platform independent, unit-tested; size/entry limits,
//!   no zip64, no encryption, stored or deflated entries).
//! - `com` (Windows only): the COM objects, `DllGetClassObject`, `DllCanUnloadNow`, and
//!   `DllRegisterServer` / `DllUnregisterServer` for **per-user** (HKCU) registration, which
//!   `regsvr32` can call during development. The installer writes the same keys itself
//!   (`apps/desktop/src-tauri/windows/installer-hooks.nsh`).
//!
//! No panic crosses the FFI boundary: every exported function and COM method runs inside
//! `catch_unwind` and reports `E_UNEXPECTED` instead.
//!
//! On other platforms the crate compiles to an empty library so `cargo build --workspace`
//! works everywhere.

pub mod kaszip;

#[cfg(windows)]
mod com;

#[cfg(windows)]
pub use com::{CLSID_KASNAK_THUMBNAIL, register_per_user, unregister_per_user};

/// `{e357fccd-a995-4576-b01f-234630154e96}`: the shell's IThumbnailProvider handler key name.
pub const THUMBNAIL_HANDLER_KEY: &str = "{e357fccd-a995-4576-b01f-234630154e96}";

/// The provider's CLSID as a registry string.
pub const CLSID_STRING: &str = "{69776793-D121-46A7-9166-D55BDB438262}";
