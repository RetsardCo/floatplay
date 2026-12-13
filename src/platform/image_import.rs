use std::ffi::{CStr, c_void};
use std::fs;
use std::mem::{size_of, zeroed};
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{FreeLibrary, HMODULE, HWND};
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows_sys::core::GUID;

use crate::save;

const TARGET_SIZE: i32 = 512;
const MAX_FILE_BYTES: u64 = 50 * 1024 * 1024;
const MAX_IMAGE_DIM: u32 = 16_384;

const OFN_PATHMUSTEXIST: u32 = 0x0000_0800;
const OFN_FILEMUSTEXIST: u32 = 0x0000_1000;
const OFN_NOCHANGEDIR: u32 = 0x0000_0008;
const OFN_EXPLORER: u32 = 0x0008_0000;

const PIXEL_FORMAT_24BPP_RGB: i32 = 0x0002_1808;
const PIXEL_FORMAT_32BPP_ARGB: i32 = 0x0026_200A;
const UNIT_PIXEL: i32 = 2;
const INTERP_HIGH_QUALITY_BICUBIC: i32 = 7;
const PIXEL_OFFSET_HALF: i32 = 4;
const PROPERTY_TAG_ORIENTATION: u32 = 0x0112;
const ENCODER_PARAM_LONG: u32 = 4;
const BG_MIDNIGHT_ARGB: u32 = 0xFF15_1822;

// {557CF401-1A04-11D3-9A73-0000F81EF32E}
const CLSID_JPEG_ENCODER: GUID = GUID::from_u128(0x557C_F401_1A04_11D3_9A73_0000_F81E_F32E);
// {1D5BE4B5-FA4A-452D-9CDD-5DB35105E7EB}
const ENCODER_QUALITY_GUID: GUID = GUID::from_u128(0x1D5B_E4B5_FA4A_452D_9CDD_5DB3_5105_E7EB);

// {317D06E8-5F24-433D-BDF7-79CE68D8ABC2}
const CLSID_WIC_IMAGING_FACTORY2: GUID = GUID::from_u128(0x317D_06E8_5F24_433D_BDF7_79CE_68D8_ABC2);
// {EC5EC8A9-C395-4314-9C77-54D7A935FF70}
const IID_IWIC_IMAGING_FACTORY: GUID = GUID::from_u128(0xEC5E_C8A9_C395_4314_9C77_54D7_A935_FF70);
// {6FDDC324-4E03-4BFE-B185-3D77768DC90F}
const GUID_WIC_PIXEL_FORMAT_32BPP_BGRA: GUID =
    GUID::from_u128(0x6FDD_C324_4E03_4BFE_B185_3D77_768D_C90F);

#[repr(C)]
struct OpenFileNameW {
    l_struct_size: u32,
    hwnd_owner: HWND,
    h_instance: *mut c_void,
    lpstr_filter: *const u16,
    lpstr_custom_filter: *mut u16,
    n_max_cust_filter: u32,
    n_filter_index: u32,
    lpstr_file: *mut u16,
    n_max_file: u32,
    lpstr_file_title: *mut u16,
    n_max_file_title: u32,
    lpstr_initial_dir: *const u16,
    lpstr_title: *const u16,
    flags: u32,
    n_file_offset: u16,
    n_file_extension: u16,
    lpstr_def_ext: *const u16,
    l_cust_data: isize,
    lpfn_hook: *const c_void,
    lp_template_name: *const u16,
    pv_reserved: *mut c_void,
    dw_reserved: u32,
    flags_ex: u32,
}

#[repr(C)]
struct GdiplusStartupInput {
    gdiplus_version: u32,
    debug_event_callback: usize,
    suppress_background_thread: i32,
    suppress_external_codecs: i32,
}

#[repr(C)]
struct GdipPropertyItem {
    id: u32,
    length: u32,
    prop_type: u16,
    value: *mut c_void,
}

#[repr(C)]
struct EncoderParameter {
    guid: GUID,
    number_of_values: u32,
    value_type: u32,
    value: *mut c_void,
}

#[repr(C)]
struct EncoderParameters {
    count: u32,
    parameter: [EncoderParameter; 1],
}

type FnGetOpenFileNameW = unsafe extern "system" fn(*mut OpenFileNameW) -> i32;
type FnGdiplusStartup =
    unsafe extern "system" fn(*mut usize, *const GdiplusStartupInput, *mut c_void) -> i32;
type FnGdiplusShutdown = unsafe extern "system" fn(usize);
type FnGdipLoadImageFromFile = unsafe extern "system" fn(*const u16, *mut *mut c_void) -> i32;
type FnGdipGetImageDim = unsafe extern "system" fn(*mut c_void, *mut u32) -> i32;
type FnGdipGetPropertyItemSize = unsafe extern "system" fn(*mut c_void, u32, *mut u32) -> i32;
type FnGdipGetPropertyItem =
    unsafe extern "system" fn(*mut c_void, u32, u32, *mut GdipPropertyItem) -> i32;
type FnGdipImageRotateFlip = unsafe extern "system" fn(*mut c_void, i32) -> i32;
type FnGdipCreateBitmapFromScan0 =
    unsafe extern "system" fn(i32, i32, i32, i32, *mut u8, *mut *mut c_void) -> i32;
type FnGdipGetImageGraphicsContext =
    unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> i32;
type FnGdipGraphicsClear = unsafe extern "system" fn(*mut c_void, u32) -> i32;
type FnGdipSetMode = unsafe extern "system" fn(*mut c_void, i32) -> i32;
type FnGdipDrawImageRectRectI = unsafe extern "system" fn(
    *mut c_void,
    *mut c_void,
    i32,
    i32,
    i32,
    i32,
    i32,
    i32,
    i32,
    i32,
    i32,
    *const c_void,
    *const c_void,
    *const c_void,
) -> i32;
type FnGdipSaveImageToFile = unsafe extern "system" fn(
    *mut c_void,
    *const u16,
    *const GUID,
    *const EncoderParameters,
) -> i32;
type FnGdipDeleteGraphics = unsafe extern "system" fn(*mut c_void) -> i32;
type FnGdipDisposeImage = unsafe extern "system" fn(*mut c_void) -> i32;

type FnCoInitializeEx = unsafe extern "system" fn(*mut c_void, u32) -> i32;
type FnCoUninitialize = unsafe extern "system" fn();
type FnCoCreateInstance =
    unsafe extern "system" fn(*const GUID, *mut c_void, u32, *const GUID, *mut *mut c_void) -> i32;

fn wide_null(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

struct LibGuard(HMODULE);

impl LibGuard {
    fn load(name: &str) -> Result<Self, String> {
        let wide = wide_null(name);
        let h = unsafe { LoadLibraryW(wide.as_ptr()) };
        if h.is_null() {
            return Err(format!("LoadLibraryW({name}) failed"));
        }
        Ok(Self(h))
    }

    unsafe fn sym<T>(&self, name: &CStr) -> Result<T, String> {
        let addr = unsafe { GetProcAddress(self.0, name.as_ptr().cast()) };
        let Some(p) = addr else {
            return Err(format!("Missing symbol {name:?}"));
        };
        Ok(unsafe { std::mem::transmute_copy(&p) })
    }
}

impl Drop for LibGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                FreeLibrary(self.0);
            }
        }
    }
}

struct ComPtr(*mut c_void);

impl Drop for ComPtr {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                let vtbl = *(self.0 as *const *const *const c_void);
                let release: unsafe extern "system" fn(*mut c_void) -> u32 =
                    std::mem::transmute(*vtbl.add(2));
                release(self.0);
            }
        }
    }
}

struct GdipApi {
    _lib: LibGuard,
    startup: FnGdiplusStartup,
    shutdown: FnGdiplusShutdown,
    load_image: FnGdipLoadImageFromFile,
    get_width: FnGdipGetImageDim,
    get_height: FnGdipGetImageDim,
    get_prop_size: FnGdipGetPropertyItemSize,
    get_prop: FnGdipGetPropertyItem,
    rotate_flip: FnGdipImageRotateFlip,
    create_bitmap_scan0: FnGdipCreateBitmapFromScan0,
    get_graphics: FnGdipGetImageGraphicsContext,
    clear_graphics: FnGdipGraphicsClear,
    set_interp: FnGdipSetMode,
    set_pixel_offset: FnGdipSetMode,
    draw_image_rect_rect_i: FnGdipDrawImageRectRectI,
    save_image: FnGdipSaveImageToFile,
    delete_graphics: FnGdipDeleteGraphics,
    dispose_image: FnGdipDisposeImage,
}

impl GdipApi {
    fn load() -> Result<Self, String> {
        let lib = LibGuard::load("gdiplus.dll")?;
        unsafe {
            Ok(Self {
                startup: lib.sym(c"GdiplusStartup")?,
                shutdown: lib.sym(c"GdiplusShutdown")?,
                load_image: lib.sym(c"GdipLoadImageFromFile")?,
                get_width: lib.sym(c"GdipGetImageWidth")?,
                get_height: lib.sym(c"GdipGetImageHeight")?,
                get_prop_size: lib.sym(c"GdipGetPropertyItemSize")?,
                get_prop: lib.sym(c"GdipGetPropertyItem")?,
                rotate_flip: lib.sym(c"GdipImageRotateFlip")?,
                create_bitmap_scan0: lib.sym(c"GdipCreateBitmapFromScan0")?,
                get_graphics: lib.sym(c"GdipGetImageGraphicsContext")?,
                clear_graphics: lib.sym(c"GdipGraphicsClear")?,
                set_interp: lib.sym(c"GdipSetInterpolationMode")?,
                set_pixel_offset: lib.sym(c"GdipSetPixelOffsetMode")?,
                draw_image_rect_rect_i: lib.sym(c"GdipDrawImageRectRectI")?,
                save_image: lib.sym(c"GdipSaveImageToFile")?,
                delete_graphics: lib.sym(c"GdipDeleteGraphics")?,
                dispose_image: lib.sym(c"GdipDisposeImage")?,
                _lib: lib,
            })
        }
    }
}

struct GdipToken<'a>(&'a GdipApi, usize);

impl Drop for GdipToken<'_> {
    fn drop(&mut self) {
        if self.1 != 0 {
            unsafe {
                (self.0.shutdown)(self.1);
            }
        }
    }
}

struct GdipImg<'a>(&'a GdipApi, *mut c_void);

impl Drop for GdipImg<'_> {
    fn drop(&mut self) {
        if !self.1.is_null() {
            unsafe {
                (self.0.dispose_image)(self.1);
            }
        }
    }
}

struct GdipGfx<'a>(&'a GdipApi, *mut c_void);

impl Drop for GdipGfx<'_> {
    fn drop(&mut self) {
        if !self.1.is_null() {
            unsafe {
                (self.0.delete_graphics)(self.1);
            }
        }
    }
}

/// Runs in child process (`floatplay.exe --pick-image <owner_hwnd>`).
/// Returns: 0 imported, 1 failed, 2 cancelled.
pub fn run_pick_image(owner_hwnd: isize) -> i32 {
    let Ok(comdlg) = LibGuard::load("comdlg32.dll") else {
        return 1;
    };
    let Ok(get_open_file_name) = (unsafe { comdlg.sym::<FnGetOpenFileNameW>(c"GetOpenFileNameW") })
    else {
        return 1;
    };

    let mut file_buf = vec![0u16; 4096];
    let filter: Vec<u16> = "Images (*.jpg;*.png;*.webp;*.bmp;*.gif)\0*.jpg;*.jpeg;*.png;*.webp;*.bmp;*.gif;*.tif;*.tiff\0All Files (*.*)\0*.*\0\0"
        .encode_utf16()
        .collect();
    let title = wide_null("Choose Sliding Puzzle Image");

    let mut ofn: OpenFileNameW = unsafe { zeroed() };
    ofn.l_struct_size = size_of::<OpenFileNameW>() as u32;
    ofn.hwnd_owner = owner_hwnd as HWND;
    ofn.lpstr_filter = filter.as_ptr();
    ofn.n_filter_index = 1;
    ofn.lpstr_file = file_buf.as_mut_ptr();
    ofn.n_max_file = file_buf.len() as u32;
    ofn.lpstr_title = title.as_ptr();
    ofn.flags = OFN_EXPLORER | OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR;

    let ok = unsafe { get_open_file_name(&mut ofn) };
    if ok == 0 {
        return 2;
    }

    let len = file_buf
        .iter()
        .position(|&c| c == 0)
        .unwrap_or(file_buf.len());
    let path_str = String::from_utf16_lossy(&file_buf[..len]);
    if path_str.is_empty() {
        return 2;
    }
    run_import_image(Path::new(&path_str))
}

/// Runs in child process (`floatplay.exe --import-image <path>`). Returns 0 on success, 1 on failure.
pub fn run_import_image(src_path: &Path) -> i32 {
    let Some(dst) = save::custom_puzzle_path() else {
        return 1;
    };
    match normalize_and_save_image(src_path, &dst) {
        Ok(()) => 0,
        Err(err) => {
            eprintln!("FloatPlay image import error: {err}");
            1
        }
    }
}

fn apply_exif_orientation(api: &GdipApi, img: *mut c_void) {
    let mut size: u32 = 0;
    let st = unsafe { (api.get_prop_size)(img, PROPERTY_TAG_ORIENTATION, &mut size) };
    if st != 0 || size < size_of::<GdipPropertyItem>() as u32 || size > 4096 {
        return;
    }
    let mut buf = vec![0u8; size as usize];
    let item_ptr = buf.as_mut_ptr() as *mut GdipPropertyItem;
    let st2 = unsafe { (api.get_prop)(img, PROPERTY_TAG_ORIENTATION, size, item_ptr) };
    if st2 != 0 {
        return;
    }
    let orientation = unsafe {
        let item = &*item_ptr;
        if item.length < 2 || item.value.is_null() {
            return;
        }
        std::ptr::read_unaligned(item.value as *const u16)
    };
    let rf = match orientation {
        2 => 4, // FlipX
        3 => 2, // Rotate180
        4 => 6, // FlipY
        5 => 5, // Rotate90FlipX
        6 => 1, // Rotate90
        7 => 7, // Rotate270FlipX
        8 => 3, // Rotate270
        _ => return,
    };
    unsafe {
        (api.rotate_flip)(img, rf);
    }
}

struct DecodedRgbaFallback {
    width: i32,
    height: i32,
    stride: i32,
    pixels: Vec<u8>,
}

fn decode_via_wic(src_path: &Path) -> Result<DecodedRgbaFallback, String> {
    let ole32 = LibGuard::load("ole32.dll")?;
    let co_init: FnCoInitializeEx = unsafe { ole32.sym(c"CoInitializeEx")? };
    let co_uninit: FnCoUninitialize = unsafe { ole32.sym(c"CoUninitialize")? };
    let co_create: FnCoCreateInstance = unsafe { ole32.sym(c"CoCreateInstance")? };

    let hr_init = unsafe { co_init(null_mut(), 2) }; // COINIT_APARTMENTTHREADED
    let did_init = hr_init >= 0;
    struct ComUninit(bool, FnCoUninitialize);
    impl Drop for ComUninit {
        fn drop(&mut self) {
            if self.0 {
                unsafe {
                    (self.1)();
                }
            }
        }
    }
    let _com_guard = ComUninit(did_init, co_uninit);
    if hr_init < 0 && hr_init != -2147417850 {
        // Ignore RPC_E_CHANGED_MODE if caller initialized COM differently.
        return Err(format!("CoInitializeEx failed: 0x{hr_init:08X}"));
    }

    let mut factory_raw: *mut c_void = null_mut();
    let hr = unsafe {
        co_create(
            &CLSID_WIC_IMAGING_FACTORY2,
            null_mut(),
            1, // CLSCTX_INPROC_SERVER
            &IID_IWIC_IMAGING_FACTORY,
            &mut factory_raw,
        )
    };
    if hr < 0 || factory_raw.is_null() {
        return Err(format!("CoCreateInstance(WIC) failed: 0x{hr:08X}"));
    }
    let factory = ComPtr(factory_raw);

    let wide_src = wide_null(&src_path.to_string_lossy());
    let mut decoder_raw: *mut c_void = null_mut();
    let hr_dec = unsafe {
        let vtbl = *(factory.0 as *const *const *const c_void);
        let create_dec: unsafe extern "system" fn(
            *mut c_void,
            *const u16,
            *const GUID,
            u32,
            i32,
            *mut *mut c_void,
        ) -> i32 = std::mem::transmute(*vtbl.add(3));
        create_dec(
            factory.0,
            wide_src.as_ptr(),
            null(),
            0x8000_0000,
            0,
            &mut decoder_raw,
        )
    };
    if hr_dec < 0 || decoder_raw.is_null() {
        return Err(format!(
            "WIC CreateDecoderFromFilename failed: 0x{hr_dec:08X}"
        ));
    }
    let decoder = ComPtr(decoder_raw);

    let mut frame_raw: *mut c_void = null_mut();
    let hr_frame = unsafe {
        let vtbl = *(decoder.0 as *const *const *const c_void);
        let get_frame: unsafe extern "system" fn(*mut c_void, u32, *mut *mut c_void) -> i32 =
            std::mem::transmute(*vtbl.add(13));
        get_frame(decoder.0, 0, &mut frame_raw)
    };
    if hr_frame < 0 || frame_raw.is_null() {
        return Err(format!("WIC GetFrame(0) failed: 0x{hr_frame:08X}"));
    }
    let frame = ComPtr(frame_raw);

    let mut w: u32 = 0;
    let mut h: u32 = 0;
    let hr_size = unsafe {
        let vtbl = *(frame.0 as *const *const *const c_void);
        let get_size: unsafe extern "system" fn(*mut c_void, *mut u32, *mut u32) -> i32 =
            std::mem::transmute(*vtbl.add(3));
        get_size(frame.0, &mut w, &mut h)
    };
    if hr_size < 0 || w == 0 || h == 0 || w > MAX_IMAGE_DIM || h > MAX_IMAGE_DIM {
        return Err(format!(
            "WIC invalid dimensions {w}x{h} (hr=0x{hr_size:08X})"
        ));
    }

    let mut conv_raw: *mut c_void = null_mut();
    let hr_conv = unsafe {
        let vtbl = *(factory.0 as *const *const *const c_void);
        let create_conv: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> i32 =
            std::mem::transmute(*vtbl.add(10));
        create_conv(factory.0, &mut conv_raw)
    };
    if hr_conv < 0 || conv_raw.is_null() {
        return Err(format!("WIC CreateFormatConverter failed: 0x{hr_conv:08X}"));
    }
    let conv = ComPtr(conv_raw);

    let hr_init_conv = unsafe {
        let vtbl = *(conv.0 as *const *const *const c_void);
        let init_conv: unsafe extern "system" fn(
            *mut c_void,
            *mut c_void,
            *const GUID,
            i32,
            *mut c_void,
            f64,
            i32,
        ) -> i32 = std::mem::transmute(*vtbl.add(8));
        init_conv(
            conv.0,
            frame.0,
            &GUID_WIC_PIXEL_FORMAT_32BPP_BGRA,
            0,
            null_mut(),
            0.0,
            0,
        )
    };
    if hr_init_conv < 0 {
        return Err(format!(
            "WIC FormatConverter Initialize failed: 0x{hr_init_conv:08X}"
        ));
    }

    let stride = w.checked_mul(4).ok_or("stride overflow")?;
    let buf_size = stride.checked_mul(h).ok_or("pixel buffer overflow")?;
    let mut pixels = vec![0u8; buf_size as usize];
    let hr_copy = unsafe {
        let vtbl = *(conv.0 as *const *const *const c_void);
        let copy_pixels: unsafe extern "system" fn(
            *mut c_void,
            *const c_void,
            u32,
            u32,
            *mut u8,
        ) -> i32 = std::mem::transmute(*vtbl.add(7));
        copy_pixels(conv.0, null(), stride, buf_size, pixels.as_mut_ptr())
    };
    if hr_copy < 0 {
        return Err(format!("WIC CopyPixels failed: 0x{hr_copy:08X}"));
    }

    Ok(DecodedRgbaFallback {
        width: w as i32,
        height: h as i32,
        stride: stride as i32,
        pixels,
    })
}

/// Validates, EXIF-orients, center-crops 1:1, scales to 512x512, composites on Midnight Indigo,
/// and atomically writes a quality-90 JPEG to `dst_path`.
pub fn normalize_and_save_image(src_path: &Path, dst_path: &Path) -> Result<(), String> {
    let meta = fs::metadata(src_path).map_err(|e| format!("stat source: {e}"))?;
    if !meta.is_file() {
        return Err("source path is not a file".into());
    }
    if meta.len() == 0 || meta.len() > MAX_FILE_BYTES {
        return Err(format!("file size {} out of allowed bounds", meta.len()));
    }

    let api = GdipApi::load()?;
    let mut token: usize = 0;
    let startup_input = GdiplusStartupInput {
        gdiplus_version: 1,
        debug_event_callback: 0,
        suppress_background_thread: 0,
        suppress_external_codecs: 0,
    };
    let st = unsafe { (api.startup)(&mut token, &startup_input, null_mut()) };
    if st != 0 || token == 0 {
        return Err(format!("GdiplusStartup failed: {st}"));
    }
    let _token_guard = GdipToken(&api, token);

    let wide_src = wide_null(&src_path.to_string_lossy());
    let mut raw_img: *mut c_void = null_mut();
    let st_load = unsafe { (api.load_image)(wide_src.as_ptr(), &mut raw_img) };

    let mut _wic_backing: Option<Vec<u8>> = None;
    let src_img = if st_load == 0 && !raw_img.is_null() {
        apply_exif_orientation(&api, raw_img);
        GdipImg(&api, raw_img)
    } else {
        let mut fallback = decode_via_wic(src_path)?;
        let mut wic_bmp: *mut c_void = null_mut();
        let st_scan = unsafe {
            (api.create_bitmap_scan0)(
                fallback.width,
                fallback.height,
                fallback.stride,
                PIXEL_FORMAT_32BPP_ARGB,
                fallback.pixels.as_mut_ptr(),
                &mut wic_bmp,
            )
        };
        if st_scan != 0 || wic_bmp.is_null() {
            return Err(format!("GdipCreateBitmapFromScan0(WIC) failed: {st_scan}"));
        }
        _wic_backing = Some(fallback.pixels);
        GdipImg(&api, wic_bmp)
    };

    let mut w: u32 = 0;
    let mut h: u32 = 0;
    unsafe {
        if (api.get_width)(src_img.1, &mut w) != 0 || (api.get_height)(src_img.1, &mut h) != 0 {
            return Err("failed to query image dimensions".into());
        }
    }
    if w == 0 || h == 0 || w > MAX_IMAGE_DIM || h > MAX_IMAGE_DIM {
        return Err(format!("image dimensions {w}x{h} out of allowed bounds"));
    }

    let side = w.min(h) as i32;
    let crop_x = ((w as i32) - side) / 2;
    let crop_y = ((h as i32) - side) / 2;

    let mut dst_raw: *mut c_void = null_mut();
    let st_dst = unsafe {
        (api.create_bitmap_scan0)(
            TARGET_SIZE,
            TARGET_SIZE,
            0,
            PIXEL_FORMAT_24BPP_RGB,
            null_mut(),
            &mut dst_raw,
        )
    };
    if st_dst != 0 || dst_raw.is_null() {
        return Err(format!("GdipCreateBitmapFromScan0(dst) failed: {st_dst}"));
    }
    let dst_img = GdipImg(&api, dst_raw);

    let mut gfx_raw: *mut c_void = null_mut();
    let st_gfx = unsafe { (api.get_graphics)(dst_img.1, &mut gfx_raw) };
    if st_gfx != 0 || gfx_raw.is_null() {
        return Err(format!("GdipGetImageGraphicsContext failed: {st_gfx}"));
    }
    let gfx = GdipGfx(&api, gfx_raw);

    unsafe {
        (api.clear_graphics)(gfx.1, BG_MIDNIGHT_ARGB);
        (api.set_interp)(gfx.1, INTERP_HIGH_QUALITY_BICUBIC);
        (api.set_pixel_offset)(gfx.1, PIXEL_OFFSET_HALF);
        let st_draw = (api.draw_image_rect_rect_i)(
            gfx.1,
            src_img.1,
            0,
            0,
            TARGET_SIZE,
            TARGET_SIZE,
            crop_x,
            crop_y,
            side,
            side,
            UNIT_PIXEL,
            null(),
            null(),
            null(),
        );
        if st_draw != 0 {
            return Err(format!("GdipDrawImageRectRectI failed: {st_draw}"));
        }
    }
    drop(gfx);

    if let Some(parent) = dst_path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("create output dir: {e}"))?;
    }
    let tmp_path: PathBuf = dst_path.with_extension("tmp");
    let wide_tmp = wide_null(&tmp_path.to_string_lossy());
    let mut quality: u32 = 90;
    let enc_params = EncoderParameters {
        count: 1,
        parameter: [EncoderParameter {
            guid: ENCODER_QUALITY_GUID,
            number_of_values: 1,
            value_type: ENCODER_PARAM_LONG,
            value: (&mut quality as *mut u32).cast(),
        }],
    };
    let st_save = unsafe {
        (api.save_image)(
            dst_img.1,
            wide_tmp.as_ptr(),
            &CLSID_JPEG_ENCODER,
            &enc_params,
        )
    };
    if st_save != 0 {
        let _ = fs::remove_file(&tmp_path);
        return Err(format!("GdipSaveImageToFile failed: {st_save}"));
    }

    drop(dst_img);
    drop(src_img);

    if let Err(e) = fs::rename(&tmp_path, dst_path) {
        let _ = fs::remove_file(&tmp_path);
        return Err(format!("rename tmp to destination: {e}"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use zune_jpeg::JpegDecoder;
    use zune_jpeg::zune_core::bytestream::ZCursor;
    use zune_jpeg::zune_core::colorspace::ColorSpace;
    use zune_jpeg::zune_core::options::DecoderOptions;

    fn test_dir(tag: &str) -> PathBuf {
        let mut p = std::env::temp_dir();
        p.push(format!("floatplay_img_test_{tag}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        p
    }

    fn crc32_ieee(data: &[u8]) -> u32 {
        let mut crc = 0xFFFF_FFFFu32;
        for &b in data {
            crc ^= u32::from(b);
            for _ in 0..8 {
                let mask = (crc & 1).wrapping_neg();
                crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
            }
        }
        !crc
    }

    fn adler32(data: &[u8]) -> u32 {
        let mut s1 = 1u32;
        let mut s2 = 0u32;
        for &b in data {
            s1 = (s1 + u32::from(b)) % 65_521;
            s2 = (s2 + s1) % 65_521;
        }
        (s2 << 16) | s1
    }

    fn png_chunk(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
        let mut out = Vec::with_capacity(12 + body.len());
        out.extend_from_slice(&(body.len() as u32).to_be_bytes());
        out.extend_from_slice(kind);
        out.extend_from_slice(body);
        let mut crc_in = Vec::with_capacity(4 + body.len());
        crc_in.extend_from_slice(kind);
        crc_in.extend_from_slice(body);
        out.extend_from_slice(&crc32_ieee(&crc_in).to_be_bytes());
        out
    }

    /// Writes an uncompressed 32-bit RGBA PNG without external crates.
    fn write_test_png(path: &Path, w: u32, h: u32, px: impl Fn(u32, u32) -> [u8; 4]) {
        let mut raw_scanlines = Vec::with_capacity(((w * 4 + 1) * h) as usize);
        for y in 0..h {
            raw_scanlines.push(0); // filter 0
            for x in 0..w {
                raw_scanlines.extend_from_slice(&px(x, y));
            }
        }
        // Zlib wrapper with stored deflate blocks (<= 65535 B per block)
        let mut zlib = vec![0x78, 0x01];
        let mut pos = 0;
        while pos < raw_scanlines.len() {
            let chunk_len = (raw_scanlines.len() - pos).min(65_535);
            let is_last = pos + chunk_len == raw_scanlines.len();
            zlib.push(u8::from(is_last));
            zlib.extend_from_slice(&(chunk_len as u16).to_le_bytes());
            zlib.extend_from_slice(&(!(chunk_len as u16)).to_le_bytes());
            zlib.extend_from_slice(&raw_scanlines[pos..pos + chunk_len]);
            pos += chunk_len;
        }
        zlib.extend_from_slice(&adler32(&raw_scanlines).to_be_bytes());

        let mut ihdr = Vec::with_capacity(13);
        ihdr.extend_from_slice(&w.to_be_bytes());
        ihdr.extend_from_slice(&h.to_be_bytes());
        ihdr.extend_from_slice(&[8, 6, 0, 0, 0]); // 8-bit RGBA

        let mut out = Vec::from(b"\x89PNG\r\n\x1a\n".as_slice());
        out.extend_from_slice(&png_chunk(b"IHDR", &ihdr));
        out.extend_from_slice(&png_chunk(b"IDAT", &zlib));
        out.extend_from_slice(&png_chunk(b"IEND", &[]));
        fs::write(path, out).unwrap();
    }

    fn decode_rgb_jpeg(path: &Path) -> (u32, u32, Vec<u8>) {
        let bytes = fs::read(path).unwrap();
        let opts = DecoderOptions::default().jpeg_set_out_colorspace(ColorSpace::RGB);
        let mut dec = JpegDecoder::new_with_options(ZCursor::new(&bytes), opts);
        let rgb = dec.decode().unwrap();
        let info = dec.info().unwrap();
        (u32::from(info.width), u32::from(info.height), rgb)
    }

    #[test]
    fn non_square_transparent_png_normalizes_to_512_midnight_jpg() {
        let dir = test_dir("png_512");
        let src = dir.join("wide.png");
        let dst = dir.join("out.jpg");

        // 800x400: left half transparent (0 alpha), right/center crop contains mint stripe,
        // so both Midnight Indigo compositing (#151822) and center-crop work together.
        write_test_png(&src, 800, 400, |x, _y| {
            if x < 400 {
                [0, 0, 0, 0] // transparent -> becomes Midnight Indigo
            } else {
                [0x2C, 0xE5, 0xC5, 255] // solid Mint-Teal
            }
        });

        normalize_and_save_image(&src, &dst).unwrap();
        let (w, h, rgb) = decode_rgb_jpeg(&dst);
        assert_eq!((w, h), (512, 512));

        // Center-crop of 800x400 takes x=[200..600): left half of crop is x=200..400 (Midnight),
        // right half is x=400..600 (Mint). Check far-left pixel (x=20,y=256) and far-right (x=490,y=256).
        let left_i = (256 * 512 + 20) * 3;
        assert!(rgb[left_i] < 40 && rgb[left_i + 1] < 45 && rgb[left_i + 2] < 55);
        let right_i = (256 * 512 + 490) * 3;
        assert!(rgb[right_i] < 80 && rgb[right_i + 1] > 190 && rgb[right_i + 2] > 160);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn exif_orientation_6_rotates_90_cw() {
        let dir = test_dir("exif6");
        let raw_jpg = dir.join("base.jpg");
        let exif_jpg = dir.join("exif.jpg");
        let dst = dir.join("out.jpg");

        // 400x400 square: left half bright red, right half bright blue.
        // With EXIF orientation=6 (rotate 90 CW), left becomes top!
        write_test_png(&dir.join("tmp.png"), 400, 400, |x, _y| {
            if x < 200 {
                [240, 20, 20, 255]
            } else {
                [20, 40, 240, 255]
            }
        });
        normalize_and_save_image(&dir.join("tmp.png"), &raw_jpg).unwrap();
        let base_bytes = fs::read(&raw_jpg).unwrap();
        assert_eq!(&base_bytes[0..2], &[0xFF, 0xD8]);

        // Inject minimal APP1 TIFF/EXIF segment with Orientation = 6 (little endian) right after SOI.
        let tiff_exif: [u8; 26] = [
            b'E', b'x', b'i', b'f', 0, 0, // EXIF header
            b'I', b'I', 0x2A, 0x00, 0x08, 0x00, 0x00, 0x00, // TIFF LE header -> IFD0 @ 8
            0x01, 0x00, // 1 entry
            0x12, 0x01, // Tag 0x0112 (Orientation)
            0x03, 0x00, // SHORT
            0x01, 0x00, 0x00, 0x00, // count = 1
            0x06, 0x00, // value = 6
        ];
        // Note: IFD entry needs 12 bytes (last 2 bytes + next IFD offset = 4 bytes)
        let mut seg = Vec::new();
        seg.extend_from_slice(&[0xFF, 0xE1]);
        let app1_body_len = (2 + tiff_exif.len() + 2 + 4) as u16;
        seg.extend_from_slice(&app1_body_len.to_be_bytes());
        seg.extend_from_slice(&tiff_exif);
        seg.extend_from_slice(&[0x00, 0x00]); // upper 2 bytes of value/offset
        seg.extend_from_slice(&[0x00, 0x00, 0x00, 0x00]); // next IFD = 0

        let mut f = fs::File::create(&exif_jpg).unwrap();
        f.write_all(&base_bytes[0..2]).unwrap();
        f.write_all(&seg).unwrap();
        f.write_all(&base_bytes[2..]).unwrap();
        drop(f);

        normalize_and_save_image(&exif_jpg, &dst).unwrap();
        let (w, h, rgb) = decode_rgb_jpeg(&dst);
        assert_eq!((w, h), (512, 512));
        // Top center (x=256, y=30) must be Red; bottom center (x=256, y=480) must be Blue
        let top_i = (30 * 512 + 256) * 3;
        let bot_i = (480 * 512 + 256) * 3;
        assert!(
            rgb[top_i] > 180 && rgb[top_i + 2] < 80,
            "top={:?}",
            &rgb[top_i..top_i + 3]
        );
        assert!(
            rgb[bot_i + 2] > 180 && rgb[bot_i] < 80,
            "bot={:?}",
            &rgb[bot_i..bot_i + 3]
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn wic_webp_fallback_and_corrupt_rejection() {
        let dir = test_dir("webp_corrupt");
        let dst = dir.join("out.jpg");
        let bad = dir.join("not_an_image.txt");
        fs::write(&bad, b"hello floatplay").unwrap();
        fs::write(&dst, b"sentinel").unwrap();

        assert!(normalize_and_save_image(&bad, &dst).is_err());
        assert_eq!(fs::read(&dst).unwrap(), b"sentinel");

        // Minimal 1x1 lossless VP8L WebP bitstream (green pixel) -> exercises WIC fallback!
        // RIFF size(25) + "WEBPVP8L" + chunk_size(13) + VP8L 1x1 lossless payload
        let vp8l_payload: [u8; 13] = [
            0x2F, 0x00, 0x00, 0x00, 0x00, 0x88, 0x88, 0x08, 0x80, 0x20, 0x50, 0x04, 0x00,
        ];
        let mut webp = Vec::new();
        webp.extend_from_slice(b"RIFF");
        webp.extend_from_slice(
            &((4 + 8 + vp8l_payload.len() + (vp8l_payload.len() & 1)) as u32).to_le_bytes(),
        );
        webp.extend_from_slice(b"WEBPVP8L");
        webp.extend_from_slice(&(vp8l_payload.len() as u32).to_le_bytes());
        webp.extend_from_slice(&vp8l_payload);
        if vp8l_payload.len() % 2 == 1 {
            webp.push(0);
        }
        let webp_path = dir.join("tiny.webp");
        fs::write(&webp_path, webp).unwrap();

        if let Err(e) = decode_via_wic(&webp_path) {
            // Print detail if bitstream header differed; try another known valid 1x1 WebP VP8 keyframe
            eprintln!("VP8L test note: {e}; trying VP8 keyframe");
            let vp8_webp: [u8; 44] = [
                0x52, 0x49, 0x46, 0x46, 0x24, 0x00, 0x00, 0x00, 0x57, 0x45, 0x42, 0x50, 0x56, 0x50,
                0x38, 0x20, 0x18, 0x00, 0x00, 0x00, 0x30, 0x01, 0x00, 0x9D, 0x01, 0x2A, 0x01, 0x00,
                0x01, 0x00, 0x02, 0x00, 0x34, 0x25, 0xA4, 0x00, 0x03, 0x70, 0x00, 0xFE, 0xFB, 0x94,
                0x00, 0x00,
            ];
            fs::write(&webp_path, vp8_webp).unwrap();
        }
        normalize_and_save_image(&webp_path, &dst).unwrap();
        let (w, h, _) = decode_rgb_jpeg(&dst);
        assert_eq!((w, h), (512, 512));

        let _ = fs::remove_dir_all(&dir);
    }
}
