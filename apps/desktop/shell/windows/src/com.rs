//! COM objects and DLL exports of the thumbnail provider (Windows only).

use crate::kaszip::{self, ImageKind, Limits, ReadAt, ZipError};
use crate::{CLSID_STRING, THUMBNAIL_HANDLER_KEY};
use std::cell::RefCell;
use std::ffi::c_void;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicUsize, Ordering};
use windows::Win32::Foundation::{
    CLASS_E_CLASSNOTAVAILABLE, CLASS_E_NOAGGREGATION, E_FAIL, E_INVALIDARG, E_POINTER, E_UNEXPECTED,
    ERROR_SUCCESS, HMODULE, S_FALSE, S_OK, WIN32_ERROR,
};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateDIBSection, DIB_RGB_COLORS, DeleteObject, HBITMAP,
};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_WICPixelFormat32bppBGRA, IWICBitmapSource, IWICImagingFactory,
    WICBitmapInterpolationModeFant, WICConvertBitmapSource, WICDecodeMetadataCacheOnDemand,
};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, CoCreateInstance, IClassFactory, IClassFactory_Impl, IStream, STATFLAG_NONAME,
    STATSTG, STREAM_SEEK_SET,
};
use windows::Win32::System::LibraryLoader::{
    GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT, GetModuleFileNameW,
    GetModuleHandleExW,
};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, REG_DWORD, REG_SZ, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegDeleteKeyW,
    RegDeleteTreeW, RegGetValueW, RegSetKeyValueW,
};
use windows::Win32::UI::Shell::PropertiesSystem::{IInitializeWithStream, IInitializeWithStream_Impl};
use windows::Win32::UI::Shell::{
    IThumbnailProvider, IThumbnailProvider_Impl, SHCNE_ASSOCCHANGED, SHCNF_IDLIST, SHChangeNotify,
    WTS_ALPHATYPE, WTSAT_ARGB, WTSAT_RGB,
};
use windows::core::{BOOL, GUID, HRESULT, HSTRING, IUnknown, Interface, PCWSTR, Ref, Result, implement};

/// CLSID of the Kasnak thumbnail provider: `{69776793-D121-46A7-9166-D55BDB438262}`.
pub const CLSID_KASNAK_THUMBNAIL: GUID = GUID::from_u128(0x69776793_d121_46a7_9166_d55bdb438262);

/// `HRESULT_FROM_WIN32(ERROR_ALREADY_INITIALIZED)`.
const E_ALREADY_INITIALIZED: HRESULT = HRESULT(0x8007_04DF_u32 as i32);

/// Largest decoded image accepted (pixels per side).
const MAX_SIDE: u32 = 16_384;

/// Live objects + server locks, for `DllCanUnloadNow`.
static OBJECTS: AtomicUsize = AtomicUsize::new(0);
static LOCKS: AtomicUsize = AtomicUsize::new(0);

struct ObjectCount;

impl ObjectCount {
    fn new() -> Self {
        OBJECTS.fetch_add(1, Ordering::SeqCst);
        ObjectCount
    }
}

impl Drop for ObjectCount {
    fn drop(&mut self) {
        OBJECTS.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Run `f`, turning a panic into `E_UNEXPECTED` (no unwinding across the FFI boundary).
fn guard<T>(f: impl FnOnce() -> Result<T>) -> Result<T> {
    catch_unwind(AssertUnwindSafe(f)).unwrap_or_else(|_| Err(E_UNEXPECTED.into()))
}

// ----- the provider ------------------------------------------------------------------------

#[implement(IInitializeWithStream, IThumbnailProvider)]
struct ThumbnailProvider {
    stream: RefCell<Option<IStream>>,
    _count: ObjectCount,
}

impl ThumbnailProvider {
    fn new() -> Self {
        ThumbnailProvider { stream: RefCell::new(None), _count: ObjectCount::new() }
    }
}

impl IInitializeWithStream_Impl for ThumbnailProvider_Impl {
    fn Initialize(&self, pstream: Ref<IStream>, _grfmode: u32) -> Result<()> {
        guard(|| {
            let stream = pstream.ok()?.clone();
            let mut slot = self.stream.try_borrow_mut().map_err(|_| E_UNEXPECTED)?;
            if slot.is_some() {
                return Err(E_ALREADY_INITIALIZED.into());
            }
            *slot = Some(stream);
            Ok(())
        })
    }
}

impl IThumbnailProvider_Impl for ThumbnailProvider_Impl {
    fn GetThumbnail(&self, cx: u32, phbmp: *mut HBITMAP, pdwalpha: *mut WTS_ALPHATYPE) -> Result<()> {
        guard(|| {
            if phbmp.is_null() || pdwalpha.is_null() {
                return Err(E_POINTER.into());
            }
            if cx == 0 {
                return Err(E_INVALIDARG.into());
            }
            let stream = self.stream.try_borrow().map_err(|_| E_UNEXPECTED)?.clone().ok_or(E_UNEXPECTED)?;
            let (bitmap, alpha) = thumbnail_from_stream(&stream, cx)?;
            // SAFETY: both pointers were checked for null; the caller owns the bitmap now.
            unsafe {
                *phbmp = bitmap;
                *pdwalpha = alpha;
            }
            Ok(())
        })
    }
}

/// `ReadAt` over a COM stream.
struct StreamReader<'a>(&'a IStream);

impl ReadAt for StreamReader<'_> {
    fn size(&self) -> std::result::Result<u64, ZipError> {
        let mut stat = STATSTG::default();
        // SAFETY: `stat` is a valid out pointer; NONAME means no string is allocated.
        unsafe { self.0.Stat(&mut stat, STATFLAG_NONAME) }.map_err(|e| ZipError::Io(e.message()))?;
        Ok(stat.cbSize)
    }

    fn read_exact_at(&self, offset: u64, buf: &mut [u8]) -> std::result::Result<(), ZipError> {
        let offset = i64::try_from(offset).map_err(|_| ZipError::Malformed("offset"))?;
        // SAFETY: plain COM calls with valid pointers into `buf`.
        unsafe { self.0.Seek(offset, STREAM_SEEK_SET, None) }.map_err(|e| ZipError::Io(e.message()))?;
        let mut done = 0usize;
        while done < buf.len() {
            let want = u32::try_from(buf.len() - done).unwrap_or(u32::MAX);
            let mut got = 0u32;
            let hr = unsafe { self.0.Read(buf[done..].as_mut_ptr().cast(), want, Some(&mut got)) };
            if hr.is_err() {
                return Err(ZipError::Io(hr.message()));
            }
            if got == 0 {
                return Err(ZipError::Malformed("truncated"));
            }
            done += got as usize;
        }
        Ok(())
    }
}

/// Read the `.kas` thumbnail from `stream` and render it into a bitmap at most `cx` pixels wide/high.
fn thumbnail_from_stream(stream: &IStream, cx: u32) -> Result<(HBITMAP, WTS_ALPHATYPE)> {
    let thumb = kaszip::find_thumbnail(&StreamReader(stream), &Limits::default()).map_err(|_| E_FAIL)?;
    let alpha = match thumb.kind {
        ImageKind::Png => WTSAT_ARGB,
        ImageKind::Jpeg => WTSAT_RGB,
    };
    let bitmap = decode_to_hbitmap(&thumb.bytes, cx)?;
    Ok((bitmap, alpha))
}

/// Decode JPEG/PNG bytes with WIC, scale to fit `cx`, and copy into a 32-bpp top-down DIB.
pub(crate) fn decode_to_hbitmap(bytes: &[u8], cx: u32) -> Result<HBITMAP> {
    // SAFETY: standard WIC usage; `bytes` outlives every WIC object created here (they are
    // dropped at the end of this function, before the caller's buffer).
    unsafe {
        let factory: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let wic_stream = factory.CreateStream()?;
        wic_stream.InitializeFromMemory(bytes)?;
        let decoder =
            factory.CreateDecoderFromStream(&wic_stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?;
        let frame = decoder.GetFrame(0)?;
        let (mut width, mut height) = (0u32, 0u32);
        frame.GetSize(&mut width, &mut height)?;
        if width == 0 || height == 0 || width > MAX_SIDE || height > MAX_SIDE {
            return Err(E_FAIL.into());
        }
        let (tw, th) = kaszip::fit_within(width, height, cx);
        let source: IWICBitmapSource = if (tw, th) != (width, height) {
            let scaler = factory.CreateBitmapScaler()?;
            scaler.Initialize(&frame, tw, th, WICBitmapInterpolationModeFant)?;
            scaler.cast()?
        } else {
            frame.cast()?
        };
        let bgra = WICConvertBitmapSource(&GUID_WICPixelFormat32bppBGRA, &source)?;

        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: tw as i32,
                biHeight: -(th as i32), // top-down
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut c_void = std::ptr::null_mut();
        let bitmap = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0)?;
        if bits.is_null() {
            let _ = DeleteObject(bitmap.into());
            return Err(E_FAIL.into());
        }
        let stride = tw * 4;
        let len = stride as usize * th as usize;
        let pixels = std::slice::from_raw_parts_mut(bits.cast::<u8>(), len);
        if let Err(e) = bgra.CopyPixels(std::ptr::null(), stride, pixels) {
            let _ = DeleteObject(bitmap.into());
            return Err(e);
        }
        Ok(bitmap)
    }
}

// ----- class factory -----------------------------------------------------------------------

#[implement(IClassFactory)]
struct ClassFactory {
    _count: ObjectCount,
}

impl IClassFactory_Impl for ClassFactory_Impl {
    fn CreateInstance(
        &self,
        punkouter: Ref<IUnknown>,
        riid: *const GUID,
        ppvobject: *mut *mut c_void,
    ) -> Result<()> {
        guard(|| {
            if ppvobject.is_null() || riid.is_null() {
                return Err(E_POINTER.into());
            }
            // SAFETY: checked for null above.
            unsafe { *ppvobject = std::ptr::null_mut() };
            if !punkouter.is_null() {
                return Err(CLASS_E_NOAGGREGATION.into());
            }
            let unknown: IUnknown = ThumbnailProvider::new().into();
            // SAFETY: `riid`/`ppvobject` are valid per the checks above.
            unsafe { unknown.query(riid, ppvobject).ok() }
        })
    }

    fn LockServer(&self, flock: BOOL) -> Result<()> {
        if flock.as_bool() {
            LOCKS.fetch_add(1, Ordering::SeqCst);
        } else {
            let mut current = LOCKS.load(Ordering::SeqCst);
            while current > 0 {
                match LOCKS.compare_exchange(current, current - 1, Ordering::SeqCst, Ordering::SeqCst) {
                    Ok(_) => break,
                    Err(actual) => current = actual,
                }
            }
        }
        Ok(())
    }
}

// ----- DLL exports -------------------------------------------------------------------------

/// COM entry point: the class factory for [`CLSID_KASNAK_THUMBNAIL`].
///
/// # Safety
/// Called by COM with valid pointers (checked for null anyway).
#[unsafe(no_mangle)]
pub unsafe extern "system" fn DllGetClassObject(
    rclsid: *const GUID,
    riid: *const GUID,
    ppv: *mut *mut c_void,
) -> HRESULT {
    guard(|| {
        if rclsid.is_null() || riid.is_null() || ppv.is_null() {
            return Err(E_POINTER.into());
        }
        // SAFETY: checked for null above.
        unsafe {
            *ppv = std::ptr::null_mut();
            if *rclsid != CLSID_KASNAK_THUMBNAIL {
                return Err(CLASS_E_CLASSNOTAVAILABLE.into());
            }
            let factory: IClassFactory = ClassFactory { _count: ObjectCount::new() }.into();
            factory.query(riid, ppv).ok()
        }
    })
    .map_or_else(|e| e.code(), |()| S_OK)
}

/// COM entry point: the DLL may unload when no objects or locks remain.
#[unsafe(no_mangle)]
pub extern "system" fn DllCanUnloadNow() -> HRESULT {
    if OBJECTS.load(Ordering::SeqCst) == 0 && LOCKS.load(Ordering::SeqCst) == 0 { S_OK } else { S_FALSE }
}

/// `regsvr32` entry point: register for the current user (HKCU, no admin rights needed).
#[unsafe(no_mangle)]
pub extern "system" fn DllRegisterServer() -> HRESULT {
    guard(|| {
        let path = module_path()?;
        register_per_user(&path)
    })
    .map_or_else(|e| e.code(), |()| S_OK)
}

/// `regsvr32 /u` entry point: remove the per-user registration.
#[unsafe(no_mangle)]
pub extern "system" fn DllUnregisterServer() -> HRESULT {
    guard(unregister_per_user).map_or_else(|e| e.code(), |()| S_OK)
}

/// Full path of this DLL.
fn module_path() -> Result<String> {
    let mut module = HMODULE::default();
    // SAFETY: the address of a function in this module identifies the module; the handle's
    // reference count is not changed, so nothing needs to be released.
    unsafe {
        GetModuleHandleExW(
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
            PCWSTR(DllCanUnloadNow as *const () as *const u16),
            &mut module,
        )?;
        let mut buf = vec![0u16; 32_768];
        let n = GetModuleFileNameW(Some(module), &mut buf) as usize;
        if n == 0 || n >= buf.len() {
            return Err(E_FAIL.into());
        }
        Ok(String::from_utf16_lossy(&buf[..n]))
    }
}

// ----- per-user registration ---------------------------------------------------------------

const DESCRIPTION: &str = "Kasnak thumbnail provider";
const APPROVED_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Shell Extensions\Approved";

fn clsid_key() -> String {
    format!(r"Software\Classes\CLSID\{CLSID_STRING}")
}

fn shellex_key() -> String {
    format!(r"Software\Classes\.kas\ShellEx\{THUMBNAIL_HANDLER_KEY}")
}

fn win32(e: WIN32_ERROR) -> Result<()> {
    if e == ERROR_SUCCESS { Ok(()) } else { Err(HRESULT::from_win32(e.0).into()) }
}

/// Set a `REG_SZ` value (`name` = None for the default value), creating the key if needed.
fn set_string(root: HKEY, key: &str, name: Option<&str>, value: &str) -> Result<()> {
    let data: Vec<u16> = value.encode_utf16().chain(std::iter::once(0)).collect();
    let key = HSTRING::from(key);
    let name = name.map(HSTRING::from);
    let name_ptr = name.as_ref().map_or(PCWSTR::null(), |n| PCWSTR(n.as_ptr()));
    // SAFETY: valid, NUL-terminated wide strings and a correctly sized data buffer.
    win32(unsafe {
        RegSetKeyValueW(root, &key, name_ptr, REG_SZ.0, Some(data.as_ptr().cast()), (data.len() * 2) as u32)
    })
}

/// Set a `REG_DWORD` value, creating the key if needed.
fn set_dword(root: HKEY, key: &str, name: &str, value: u32) -> Result<()> {
    let key = HSTRING::from(key);
    let name = HSTRING::from(name);
    // SAFETY: valid wide strings and a 4-byte data buffer.
    win32(unsafe { RegSetKeyValueW(root, &key, &name, REG_DWORD.0, Some((&value as *const u32).cast()), 4) })
}

/// Read a `REG_SZ` value (`None` if absent).
fn get_string(root: HKEY, key: &str, name: Option<&str>) -> Option<String> {
    let key = HSTRING::from(key);
    let name = name.map(HSTRING::from);
    let name_ptr = name.as_ref().map_or(PCWSTR::null(), |n| PCWSTR(n.as_ptr()));
    let mut buf = vec![0u16; 512];
    let mut bytes = (buf.len() * 2) as u32;
    // SAFETY: `buf` holds `bytes` bytes.
    let r = unsafe {
        RegGetValueW(
            root,
            &key,
            name_ptr,
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&mut bytes),
        )
    };
    if r != ERROR_SUCCESS {
        return None;
    }
    let len = (bytes as usize / 2).saturating_sub(1).min(buf.len());
    Some(String::from_utf16_lossy(&buf[..len]))
}

fn notify_shell() {
    // SAFETY: SHCNE_ASSOCCHANGED takes no items.
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) };
}

/// Register `dll_path` as the `.kas` thumbnail provider for the current user (HKCU) — the
/// same keys the installer writes — and refresh the shell's association cache.
pub fn register_per_user(dll_path: &str) -> Result<()> {
    let clsid = clsid_key();
    set_string(HKEY_CURRENT_USER, &clsid, None, DESCRIPTION)?;
    set_string(HKEY_CURRENT_USER, &format!(r"{clsid}\InprocServer32"), None, dll_path)?;
    set_string(HKEY_CURRENT_USER, &format!(r"{clsid}\InprocServer32"), Some("ThreadingModel"), "Apartment")?;
    // Windows' isolated thumbnail host (dllhost, "Thumbnail Cache Out of Proc Server") does not
    // see per-user (HKCU) COM classes: activation there fails with REGDB_E_CLASSNOTREG
    // (verified on Windows 11). A per-user provider therefore runs in the calling process.
    set_dword(HKEY_CURRENT_USER, &clsid, "DisableProcessIsolation", 1)?;
    set_string(HKEY_CURRENT_USER, &shellex_key(), None, CLSID_STRING)?;
    set_string(HKEY_CURRENT_USER, APPROVED_KEY, Some(CLSID_STRING), DESCRIPTION)?;
    notify_shell();
    Ok(())
}

/// Remove the per-user registration (only keys that point at this provider).
pub fn unregister_per_user() -> Result<()> {
    let shellex = shellex_key();
    if get_string(HKEY_CURRENT_USER, &shellex, None).is_some_and(|v| v.eq_ignore_ascii_case(CLSID_STRING)) {
        // SAFETY: valid wide strings.
        let _ = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(shellex.as_str())) };
        // Remove `.kas\ShellEx` too when it is now empty (RegDeleteKey fails if it has subkeys).
        // SAFETY: valid wide strings.
        let _ = unsafe { RegDeleteKeyW(HKEY_CURRENT_USER, &HSTRING::from(r"Software\Classes\.kas\ShellEx")) };
    }
    // SAFETY: valid wide strings.
    unsafe {
        let _ = RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(clsid_key().as_str()));
        let _ =
            RegDeleteKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(APPROVED_KEY), &HSTRING::from(CLSID_STRING));
    }
    notify_shell();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Graphics::Gdi::{BITMAP, GetObjectW};
    use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};

    #[test]
    fn clsid_constant_matches_string() {
        assert_eq!(format!("{{{:?}}}", CLSID_KASNAK_THUMBNAIL), CLSID_STRING);
    }

    fn crc32(data: &[u8]) -> u32 {
        let mut crc = 0xFFFF_FFFFu32;
        for &b in data {
            crc ^= u32::from(b);
            for _ in 0..8 {
                crc = if crc & 1 != 0 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 };
            }
        }
        !crc
    }

    /// Minimal RGBA PNG encoder for tests.
    pub(crate) fn png_rgba(width: u32, height: u32, pixel: impl Fn(u32, u32) -> [u8; 4]) -> Vec<u8> {
        let mut raw = Vec::new();
        for y in 0..height {
            raw.push(0); // filter: none
            for x in 0..width {
                raw.extend_from_slice(&pixel(x, y));
            }
        }
        let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
        let mut chunk = |kind: &[u8; 4], data: &[u8]| {
            out.extend_from_slice(&(data.len() as u32).to_be_bytes());
            let mut body = kind.to_vec();
            body.extend_from_slice(data);
            out.extend_from_slice(&body);
            out.extend_from_slice(&crc32(&body).to_be_bytes());
        };
        let mut ihdr = Vec::new();
        ihdr.extend_from_slice(&width.to_be_bytes());
        ihdr.extend_from_slice(&height.to_be_bytes());
        ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
        chunk(b"IHDR", &ihdr);
        chunk(b"IDAT", &miniz_oxide::deflate::compress_to_vec_zlib(&raw, 6));
        chunk(b"IEND", &[]);
        out
    }

    fn bitmap_size(bmp: HBITMAP) -> (i32, i32, u16) {
        let mut info = BITMAP::default();
        // SAFETY: valid bitmap handle and out buffer.
        let n = unsafe {
            GetObjectW(bmp.into(), size_of::<BITMAP>() as i32, Some((&mut info as *mut BITMAP).cast()))
        };
        assert!(n > 0);
        (info.bmWidth, info.bmHeight, info.bmBitsPixel)
    }

    #[test]
    fn wic_decodes_and_scales_a_png() {
        let png = png_rgba(40, 20, |x, _| if x < 20 { [255, 0, 0, 255] } else { [0, 0, 255, 0] });
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let full = decode_to_hbitmap(&png, 256).expect("decode");
            assert_eq!(bitmap_size(full), (40, 20, 32), "never upscaled");
            let small = decode_to_hbitmap(&png, 10).expect("decode scaled");
            assert_eq!(bitmap_size(small), (10, 5, 32), "aspect kept");
            let _ = DeleteObject(full.into());
            let _ = DeleteObject(small.into());
            assert!(decode_to_hbitmap(b"not an image", 256).is_err());
        }
    }
}
