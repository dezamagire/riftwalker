use base64::Engine;
use windows::Win32::Graphics::Gdi::{
    DeleteObject, GetDC, GetDIBits, GetObjectW, ReleaseDC, BITMAP, BITMAPINFO, BITMAPINFOHEADER,
    BI_RGB, DIB_RGB_COLORS, HBITMAP,
};
use windows::Win32::UI::WindowsAndMessaging::{GetIconInfo, HICON, ICONINFO};

/// Reads a bitmap as top-down BGRA rows.
unsafe fn bitmap_bits(bitmap: HBITMAP, width: i32, height: i32) -> Option<Vec<u8>> {
    let mut info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };

    let mut bits = vec![0u8; (width * height * 4) as usize];
    let dc = GetDC(None);
    let lines = GetDIBits(
        dc,
        bitmap,
        0,
        height as u32,
        Some(bits.as_mut_ptr() as *mut _),
        &mut info,
        DIB_RGB_COLORS,
    );
    ReleaseDC(None, dc);

    (lines == height).then_some(bits)
}

/// Renders an icon handle (from any process) as a PNG data URL.
pub fn icon_to_data_url(icon: HICON) -> Option<String> {
    unsafe {
        let mut info = ICONINFO::default();
        GetIconInfo(icon, &mut info).ok()?;

        let result = (|| {
            let color = info.hbmColor;
            let source = if color.is_invalid() { info.hbmMask } else { color };

            let mut bitmap = BITMAP::default();
            if GetObjectW(source.into(), size_of::<BITMAP>() as i32, Some(&mut bitmap as *mut _ as *mut _)) == 0 {
                return None;
            }

            let width = bitmap.bmWidth;
            // Monochrome icons stack the AND and XOR masks vertically.
            let height = if color.is_invalid() { bitmap.bmHeight / 2 } else { bitmap.bmHeight };
            if width <= 0 || height <= 0 || width > 256 || height > 256 {
                return None;
            }

            let mut pixels = if color.is_invalid() {
                vec![0u8; (width * height * 4) as usize]
            } else {
                bitmap_bits(color, width, height)?
            };

            let has_alpha = !color.is_invalid() && pixels.chunks(4).any(|px| px[3] != 0);

            if !has_alpha {
                // Fall back to the AND mask: set bits are transparent.
                let mask = bitmap_bits(info.hbmMask, width, if color.is_invalid() { height * 2 } else { height })?;
                for (index, px) in pixels.chunks_mut(4).enumerate() {
                    let transparent = mask[index * 4] != 0;
                    if color.is_invalid() {
                        let xor = mask[(index + (width * height) as usize) * 4] != 0;
                        let value = if xor { 255 } else { 0 };
                        px[0] = value;
                        px[1] = value;
                        px[2] = value;
                    }
                    px[3] = if transparent { 0 } else { 255 };
                }
            }

            png_data_url(width as u32, height as u32, pixels)
        })();

        if !info.hbmColor.is_invalid() {
            let _ = DeleteObject(info.hbmColor.into());
        }
        if !info.hbmMask.is_invalid() {
            let _ = DeleteObject(info.hbmMask.into());
        }

        result
    }
}

/// Encodes top-down BGRA pixels (straight alpha) as a PNG data URL.
fn png_data_url(width: u32, height: u32, mut pixels: Vec<u8>) -> Option<String> {
    for px in pixels.chunks_mut(4) {
        px.swap(0, 2);
    }

    let mut png = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut png, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().ok()?;
        writer.write_image_data(&pixels).ok()?;
    }

    Some(format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(png)
    ))
}

/// A 32bpp premultiplied bitmap (as the shell hands out) as a PNG data URL.
/// Takes ownership of the bitmap.
fn shell_bitmap_to_data_url(bitmap: HBITMAP) -> Option<String> {
    unsafe {
        let result = (|| {
            let mut info = BITMAP::default();
            if GetObjectW(bitmap.into(), size_of::<BITMAP>() as i32, Some(&mut info as *mut _ as *mut _)) == 0 {
                return None;
            }
            let (width, height) = (info.bmWidth, info.bmHeight.abs());
            if width <= 0 || height <= 0 || width > 256 || height > 256 {
                return None;
            }

            let mut pixels = bitmap_bits(bitmap, width, height)?;
            for px in pixels.chunks_mut(4) {
                let alpha = px[3] as u32;
                if alpha > 0 && alpha < 255 {
                    for channel in &mut px[..3] {
                        *channel = ((*channel as u32 * 255 + alpha / 2) / alpha).min(255) as u8;
                    }
                }
            }

            png_data_url(width as u32, height as u32, pixels)
        })();

        let _ = DeleteObject(bitmap.into());
        result
    }
}

/// The shell's icon for a parsing name (a file path or shell:AppsFolder\id).
pub fn shell_icon(parsing_name: &str) -> Option<String> {
    use windows::core::HSTRING;
    use windows::Win32::Foundation::SIZE;
    use windows::Win32::UI::Shell::{IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_ICONONLY};

    unsafe {
        let factory: IShellItemImageFactory =
            SHCreateItemFromParsingName(&HSTRING::from(parsing_name), None).ok()?;
        let bitmap = factory.GetImage(SIZE { cx: 32, cy: 32 }, SIIGBF_ICONONLY).ok()?;
        shell_bitmap_to_data_url(bitmap)
    }
}

/// The AppUserModelID a window belongs to, if it declares one (packaged
/// apps always do; many Win32 apps too).
fn window_app_id(hwnd: windows::Win32::Foundation::HWND) -> Option<String> {
    use windows::Win32::Storage::EnhancedStorage::PKEY_AppUserModel_ID;
    use windows::Win32::System::Com::CoTaskMemFree;
    use windows::Win32::System::Com::StructuredStorage::PropVariantToStringAlloc;
    use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow};

    unsafe {
        let store: IPropertyStore = SHGetPropertyStoreForWindow(hwnd).ok()?;
        let value = store.GetValue(&PKEY_AppUserModel_ID).ok()?;
        let text = PropVariantToStringAlloc(&value).ok()?;
        let id = text.to_string().ok();
        CoTaskMemFree(Some(text.0 as *const _));
        id.filter(|id| !id.is_empty())
    }
}

fn process_path(pid: u32) -> Option<String> {
    use windows::core::PWSTR;
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    };

    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buffer = [0u16; 1024];
        let mut length = buffer.len() as u32;
        let result = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(buffer.as_mut_ptr()), &mut length);
        let _ = CloseHandle(process);
        result.ok()?;
        Some(String::from_utf16_lossy(&buffer[..length as usize]))
    }
}

/// Best available icon for a top-level window: its app's Start menu icon,
/// then the icon the window itself sets, then its executable's icon.
/// Needs COM initialized on the calling thread.
pub fn window_icon(hwnd: windows::Win32::Foundation::HWND, pid: u32) -> Option<String> {
    use windows::Win32::Foundation::{LPARAM, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{
        GetClassLongPtrW, SendMessageTimeoutW, GCLP_HICON, GCLP_HICONSM, SMTO_ABORTIFHUNG, WM_GETICON,
    };

    // Store apps live in an ApplicationFrameHost frame; the app itself owns
    // the CoreWindow inside it.
    let (hwnd, pid) = hosted_app_window(hwnd).unwrap_or((hwnd, pid));

    if let Some(icon) = window_app_id(hwnd).and_then(|id| shell_icon(&format!(r"shell:AppsFolder\{id}"))) {
        return Some(icon);
    }

    unsafe {
        // ICON_SMALL2, ICON_SMALL, ICON_BIG
        for kind in [2usize, 0, 1] {
            let mut result = 0usize;
            let sent = SendMessageTimeoutW(hwnd, WM_GETICON, WPARAM(kind), LPARAM(0), SMTO_ABORTIFHUNG, 50, Some(&mut result));
            if sent.0 != 0 && result != 0 {
                if let Some(icon) = icon_to_data_url(HICON(result as *mut _)) {
                    return Some(icon);
                }
            }
        }

        for index in [GCLP_HICONSM, GCLP_HICON] {
            let handle = GetClassLongPtrW(hwnd, index);
            if handle != 0 {
                if let Some(icon) = icon_to_data_url(HICON(handle as *mut _)) {
                    return Some(icon);
                }
            }
        }
    }

    process_path(pid).and_then(|path| shell_icon(&path))
}

/// For an ApplicationFrameWindow, the hosted app's CoreWindow and its pid.
fn hosted_app_window(frame: windows::Win32::Foundation::HWND) -> Option<(windows::Win32::Foundation::HWND, u32)> {
    use windows::core::w;
    use windows::Win32::UI::WindowsAndMessaging::{FindWindowExW, GetClassNameW, GetWindowThreadProcessId};

    unsafe {
        let mut class = [0u16; 64];
        let length = GetClassNameW(frame, &mut class).max(0) as usize;
        if String::from_utf16_lossy(&class[..length]) != "ApplicationFrameWindow" {
            return None;
        }

        let core = FindWindowExW(Some(frame), None, w!("Windows.UI.Core.CoreWindow"), None).ok()?;
        let mut pid = 0u32;
        GetWindowThreadProcessId(core, Some(&mut pid));
        Some((core, pid))
    }
}
