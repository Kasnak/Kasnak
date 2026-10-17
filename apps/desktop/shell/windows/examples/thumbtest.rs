//! Test harness for the `.kas` thumbnail provider (Windows only).
//!
//! ```text
//! thumbtest mkkas <out.kas>                         write a test .kas with a 512×512 thumbnail.jpg
//! thumbtest dll <provider.dll> <file> <cx> <out.png> load the DLL directly (no registry)
//! thumbtest com <file> <cx> <out.png>               CoCreateInstance(CLSID) via the HKCU registration
//! thumbtest shell <file> <cx> <out.png>             ask the shell (IShellItemImageFactory) for the thumbnail
//! thumbtest register <provider.dll> | unregister    per-user registration (same keys as the installer)
//! ```

#[cfg(not(windows))]
fn main() {
    eprintln!("thumbtest only runs on Windows");
}

#[cfg(windows)]
fn main() {
    if let Err(e) = win::run(std::env::args().skip(1).collect()) {
        eprintln!("thumbtest: {e}");
        std::process::exit(1);
    }
}

#[cfg(windows)]
mod win {
    use kasnak_thumbnail::{CLSID_KASNAK_THUMBNAIL, register_per_user, unregister_per_user};
    use std::ffi::c_void;
    use windows::Win32::Foundation::{GENERIC_WRITE, SIZE};
    use windows::Win32::Graphics::Gdi::{BITMAP, DeleteObject, GetObjectW, HBITMAP, HPALETTE};
    use windows::Win32::Graphics::Imaging::{
        CLSID_WICImagingFactory, GUID_ContainerFormatJpeg, GUID_ContainerFormatPng,
        GUID_WICPixelFormat32bppBGR, IWICBitmapSource, IWICImagingFactory, WICBitmapEncoderNoCache,
        WICBitmapUseAlpha,
    };
    use windows::Win32::System::Com::{
        CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, IClassFactory,
        STGM_READ, STGM_SHARE_DENY_NONE,
    };
    use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
    use windows::Win32::UI::Shell::PropertiesSystem::IInitializeWithStream;
    use windows::Win32::UI::Shell::{
        IShellItemImageFactory, IThumbnailProvider, SHCreateItemFromParsingName, SHCreateStreamOnFileEx,
        SIIGBF_THUMBNAILONLY, WTS_ALPHATYPE, WTSAT_ARGB, WTSAT_RGB,
    };
    use windows::core::{GUID, HRESULT, HSTRING, Interface, PCSTR, Result};

    type GetClassObject = unsafe extern "system" fn(*const GUID, *const GUID, *mut *mut c_void) -> HRESULT;

    pub fn run(args: Vec<String>) -> std::result::Result<(), String> {
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().map_err(|e| e.to_string())?;
        }
        let a = |i: usize| {
            args.get(i).cloned().ok_or_else(|| "missing argument (see --help in the source)".to_string())
        };
        let cx = |i: usize| a(i)?.parse::<u32>().map_err(|e| e.to_string());
        match a(0)?.as_str() {
            "mkkas" => mkkas(&a(1)?).map_err(|e| e.to_string()),
            "register" => register_per_user(&a(1)?).map_err(|e| e.to_string()),
            "unregister" => unregister_per_user().map_err(|e| e.to_string()),
            "dll" => {
                let provider = provider_from_dll(&a(1)?).map_err(|e| format!("load provider: {e}"))?;
                thumbnail(&provider, &a(2)?, cx(3)?, &a(4)?)
            }
            "com" => {
                let provider: IInitializeWithStream =
                    unsafe { CoCreateInstance(&CLSID_KASNAK_THUMBNAIL, None, CLSCTX_INPROC_SERVER) }
                        .map_err(|e| format!("CoCreateInstance: {e}"))?;
                thumbnail(&provider, &a(1)?, cx(2)?, &a(3)?)
            }
            "shell" => shell_thumbnail(&a(1)?, cx(2)?, &a(3)?).map_err(|e| e.to_string()),
            other => Err(format!("unknown command {other}")),
        }
    }

    fn provider_from_dll(path: &str) -> Result<IInitializeWithStream> {
        unsafe {
            let module = LoadLibraryW(&HSTRING::from(path))?;
            let proc = GetProcAddress(module, PCSTR(c"DllGetClassObject".as_ptr().cast()))
                .ok_or_else(windows::core::Error::from_thread)?;
            let get: GetClassObject = std::mem::transmute(proc);
            let mut factory: *mut c_void = std::ptr::null_mut();
            get(&CLSID_KASNAK_THUMBNAIL, &IClassFactory::IID, &mut factory).ok()?;
            let factory = IClassFactory::from_raw(factory);
            factory.CreateInstance(None)
        }
    }

    fn thumbnail(
        provider: &IInitializeWithStream,
        file: &str,
        cx: u32,
        out: &str,
    ) -> std::result::Result<(), String> {
        unsafe {
            let stream = SHCreateStreamOnFileEx(
                &HSTRING::from(file),
                (STGM_READ | STGM_SHARE_DENY_NONE).0,
                0,
                false,
                None,
            )
            .map_err(|e| format!("open {file}: {e}"))?;
            provider.Initialize(&stream, STGM_READ.0).map_err(|e| format!("Initialize: {e}"))?;
            let thumbs: IThumbnailProvider = provider.cast().map_err(|e| e.to_string())?;
            let mut bitmap = HBITMAP::default();
            let mut alpha = WTS_ALPHATYPE::default();
            thumbs.GetThumbnail(cx, &mut bitmap, &mut alpha).map_err(|e| format!("GetThumbnail: {e}"))?;
            let kind = match alpha {
                a if a == WTSAT_ARGB => "WTSAT_ARGB",
                a if a == WTSAT_RGB => "WTSAT_RGB",
                _ => "WTSAT_UNKNOWN",
            };
            report(bitmap, kind, out)
        }
    }

    fn shell_thumbnail(file: &str, cx: u32, out: &str) -> Result<()> {
        unsafe {
            let factory: IShellItemImageFactory = SHCreateItemFromParsingName(&HSTRING::from(file), None)?;
            let size = SIZE { cx: cx as i32, cy: cx as i32 };
            let bitmap = factory.GetImage(size, SIIGBF_THUMBNAILONLY)?;
            report(bitmap, "shell", out)
                .map_err(|e| windows::core::Error::new(windows::Win32::Foundation::E_FAIL, e))
        }
    }

    unsafe fn report(bitmap: HBITMAP, kind: &str, out: &str) -> std::result::Result<(), String> {
        unsafe {
            let mut info = BITMAP::default();
            GetObjectW(bitmap.into(), size_of::<BITMAP>() as i32, Some((&mut info as *mut BITMAP).cast()));
            println!(
                "bitmap {}x{} {} bpp, alpha type {kind}",
                info.bmWidth,
                info.bmHeight.abs(),
                info.bmBitsPixel
            );
            let saved = save_png(bitmap, out).map_err(|e| format!("save {out}: {e}"));
            let _ = DeleteObject(bitmap.into());
            saved?;
            println!("saved {out}");
            Ok(())
        }
    }

    fn wic() -> Result<IWICImagingFactory> {
        unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) }
    }

    fn encode(source: &IWICBitmapSource, container: &GUID, path: &str) -> Result<()> {
        unsafe {
            let factory = wic()?;
            let stream = factory.CreateStream()?;
            stream.InitializeFromFilename(&HSTRING::from(path), GENERIC_WRITE.0)?;
            let encoder = factory.CreateEncoder(container, std::ptr::null())?;
            encoder.Initialize(&stream, WICBitmapEncoderNoCache)?;
            let mut frame = None;
            let mut props = None;
            encoder.CreateNewFrame(&mut frame, &mut props)?;
            let frame =
                frame.ok_or_else(|| windows::core::Error::from(windows::Win32::Foundation::E_FAIL))?;
            frame.Initialize(props.as_ref())?;
            frame.WriteSource(source, std::ptr::null())?;
            frame.Commit()?;
            encoder.Commit()
        }
    }

    unsafe fn save_png(bitmap: HBITMAP, path: &str) -> Result<()> {
        unsafe {
            let wic_bitmap =
                wic()?.CreateBitmapFromHBITMAP(bitmap, HPALETTE::default(), WICBitmapUseAlpha)?;
            encode(&wic_bitmap.cast()?, &GUID_ContainerFormatPng, path)
        }
    }

    // ----- test .kas --------------------------------------------------------------------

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

    /// Stored-only zip writer.
    fn zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut central = Vec::new();
        for (name, data) in entries {
            let offset = out.len() as u32;
            let crc = crc32(data);
            let mut common = Vec::new();
            common.extend_from_slice(&[0, 0, 0, 0]); // flags, method (stored)
            common.extend_from_slice(&[0, 0, 0x21, 0x5A]); // time, date (2025-01-01)
            common.extend_from_slice(&crc.to_le_bytes());
            common.extend_from_slice(&(data.len() as u32).to_le_bytes());
            common.extend_from_slice(&(data.len() as u32).to_le_bytes());
            common.extend_from_slice(&(name.len() as u16).to_le_bytes());
            out.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
            out.extend_from_slice(&[20, 0]);
            out.extend_from_slice(&common);
            out.extend_from_slice(&[0, 0]);
            out.extend_from_slice(name.as_bytes());
            out.extend_from_slice(data);
            central.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
            central.extend_from_slice(&[20, 0, 20, 0]);
            central.extend_from_slice(&common);
            central.extend_from_slice(&[0; 12]);
            central.extend_from_slice(&offset.to_le_bytes());
            central.extend_from_slice(name.as_bytes());
        }
        let cd_offset = out.len() as u32;
        out.extend_from_slice(&central);
        out.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
        out.extend_from_slice(&[0; 4]);
        out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
        out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
        out.extend_from_slice(&(central.len() as u32).to_le_bytes());
        out.extend_from_slice(&cd_offset.to_le_bytes());
        out.extend_from_slice(&[0, 0]);
        out
    }

    /// A 512×512 test picture: light fabric, red disc with satin-like stripes, blue square.
    fn picture() -> Vec<u8> {
        let mut px = Vec::with_capacity(512 * 512 * 4);
        for y in 0..512i32 {
            for x in 0..512i32 {
                let (dx, dy) = (x - 256, y - 256);
                let stripe = ((x + y) / 6) % 2 == 0;
                let bgr: [u8; 3] = if (180..332).contains(&x) && (180..332).contains(&y) {
                    if stripe { [171, 71, 0] } else { [150, 60, 0] }
                } else if dx * dx + dy * dy < 200 * 200 {
                    if stripe { [46, 16, 200] } else { [36, 12, 170] }
                } else {
                    [230, 240, 245]
                };
                px.extend_from_slice(&[bgr[0], bgr[1], bgr[2], 255]);
            }
        }
        px
    }

    fn mkkas(out: &str) -> Result<()> {
        unsafe {
            let pixels = picture();
            let bitmap =
                wic()?.CreateBitmapFromMemory(512, 512, &GUID_WICPixelFormat32bppBGR, 512 * 4, &pixels)?;
            let jpg_path = format!("{out}.tmp.jpg");
            encode(&bitmap.cast()?, &GUID_ContainerFormatJpeg, &jpg_path)?;
            let jpeg = std::fs::read(&jpg_path)
                .map_err(|e| windows::core::Error::new(windows::Win32::Foundation::E_FAIL, e.to_string()))?;
            let _ = std::fs::remove_file(&jpg_path);
            let manifest = br#"{"format":"kasnak-design","version":1,"min_reader_version":1}"#;
            let design = br#"{"meta":{"name":"Thumbnail test"},"objects":[]}"#;
            let bytes =
                zip(&[("manifest.json", manifest), ("thumbnail.jpg", &jpeg), ("design.json", design)]);
            std::fs::write(out, bytes)
                .map_err(|e| windows::core::Error::new(windows::Win32::Foundation::E_FAIL, e.to_string()))?;
            println!("wrote {out} (thumbnail.jpg {} bytes)", jpeg.len());
            Ok(())
        }
    }
}
