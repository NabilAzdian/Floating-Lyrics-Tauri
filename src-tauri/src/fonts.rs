use std::collections::BTreeSet;
use std::sync::OnceLock;
use windows::Win32::Foundation::LPARAM;
use windows::Win32::Graphics::Gdi::{
    EnumFontFamiliesExW, GetDC, ReleaseDC, DEFAULT_CHARSET, ENUMLOGFONTEXW, LOGFONTW,
    TEXTMETRICW,
};

static CACHED_FONTS: OnceLock<Vec<String>> = OnceLock::new();

unsafe extern "system" fn enum_font_callback(
    lpelfe: *const LOGFONTW,
    _lpntme: *const TEXTMETRICW,
    _font_type: u32,
    lparam: LPARAM,
) -> i32 {
    if lpelfe.is_null() || lparam.0 == 0 {
        return 1;
    }
    let set = &mut *(lparam.0 as *mut BTreeSet<String>);
    let elf = &*(lpelfe as *const ENUMLOGFONTEXW);
    let raw = &elf.elfLogFont.lfFaceName;
    let end = raw.iter().position(|&c| c == 0).unwrap_or(raw.len());
    let name = String::from_utf16_lossy(&raw[..end]).trim().to_string();
    if !name.is_empty() && !name.starts_with('@') {
        set.insert(name);
    }
    1
}

pub fn get_installed_windows_fonts() -> Vec<String> {
    CACHED_FONTS
        .get_or_init(|| {
            let mut set = BTreeSet::new();
            unsafe {
                let hdc = GetDC(None);
                if !hdc.0.is_null() {
                    let mut lf = LOGFONTW {
                        lfCharSet: DEFAULT_CHARSET,
                        ..Default::default()
                    };
                    let lparam = LPARAM((&mut set as *mut BTreeSet<String>) as isize);
                    EnumFontFamiliesExW(hdc, &mut lf, Some(enum_font_callback), lparam, 0);
                    ReleaseDC(None, hdc);
                }
            }
            if set.is_empty() {
                set.insert("Segoe UI".to_string());
            }
            set.into_iter().collect()
        })
        .clone()
}
