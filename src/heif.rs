#![allow(non_upper_case_globals)]
//! Dynamic libheif loader adapted from img-fp (MIT OR Apache-2.0, Danielnara24/img-fp).
use anyhow::{Result, anyhow, bail};
use std::ffi::{CStr, c_char, c_int, c_void};
use std::sync::OnceLock;

#[repr(C)]
struct HeifError {
    code: c_int,
    subcode: c_int,
    message: *const c_char,
}

type Ctx = c_void;
type Handle = c_void;
type Img = c_void;

const colorspace_rgb: c_int = 1;
const chroma_rgb: c_int = 10;
const chroma_rgba: c_int = 11;
const channel_interleaved: c_int = 10;

struct Api {
    _lib: libloading::Library,
    context_alloc: unsafe extern "C" fn() -> *mut Ctx,
    context_free: unsafe extern "C" fn(*mut Ctx),
    read_from_memory_without_copy:
        unsafe extern "C" fn(*mut Ctx, *const c_void, usize, *const c_void) -> HeifError,
    primary_image_handle: unsafe extern "C" fn(*mut Ctx, *mut *mut Handle) -> HeifError,
    handle_release: unsafe extern "C" fn(*const Handle),
    handle_has_alpha: unsafe extern "C" fn(*const Handle) -> c_int,
    decode_image: unsafe extern "C" fn(
        *const Handle,
        *mut *mut Img,
        c_int,
        c_int,
        *const c_void,
    ) -> HeifError,
    image_release: unsafe extern "C" fn(*const Img),
    plane_readonly: unsafe extern "C" fn(*const Img, c_int, *mut c_int) -> *const u8,
    image_width: unsafe extern "C" fn(*const Img, c_int) -> c_int,
    image_height: unsafe extern "C" fn(*const Img, c_int) -> c_int,
}

unsafe impl Send for Api {}
unsafe impl Sync for Api {}

#[cfg(all(not(target_os = "macos"), not(target_os = "windows")))]
const names: [&str; 2] = ["libheif.so.1", "libheif.so"];
#[cfg(target_os = "macos")]
const names: [&str; 2] = ["libheif.1.dylib", "libheif.dylib"];
#[cfg(target_os = "windows")]
const names: [&str; 2] = ["libheif.dll", "heif.dll"];

fn api() -> Result<&'static Api> {
    static api: OnceLock<Option<Api>> = OnceLock::new();
    api.get_or_init(|| {
        let lib = names
            .iter()
            .find_map(|n| unsafe { libloading::Library::new(n) }.ok())?;
        unsafe { load(lib) }
    })
    .as_ref()
    .ok_or_else(|| anyhow!("libheif is not installed ({} not found)", names[0]))
}

unsafe fn load(lib: libloading::Library) -> Option<Api> {
    macro_rules! sym {
        ($name:literal) => {
            *unsafe { lib.get(concat!($name, "\0").as_bytes()) }.ok()?
        };
    }
    if let Ok(init) =
        unsafe { lib.get::<unsafe extern "C" fn(*mut c_void) -> HeifError>(b"heif_init\0") }
    {
        unsafe { init(std::ptr::null_mut()) };
    }
    Some(Api {
        context_alloc: sym!("heif_context_alloc"),
        context_free: sym!("heif_context_free"),
        read_from_memory_without_copy: sym!("heif_context_read_from_memory_without_copy"),
        primary_image_handle: sym!("heif_context_get_primary_image_handle"),
        handle_release: sym!("heif_image_handle_release"),
        handle_has_alpha: sym!("heif_image_handle_has_alpha_channel"),
        decode_image: sym!("heif_decode_image"),
        image_release: sym!("heif_image_release"),
        plane_readonly: sym!("heif_image_get_plane_readonly"),
        image_width: sym!("heif_image_get_width"),
        image_height: sym!("heif_image_get_height"),
        _lib: lib,
    })
}

fn check(e: HeifError, what: &str) -> Result<()> {
    if e.code == 0 {
        return Ok(());
    }
    let msg = if e.message.is_null() {
        String::new()
    } else {
        unsafe { CStr::from_ptr(e.message) }
            .to_string_lossy()
            .into_owned()
    };
    bail!("heif{what}: {msg}")
}

pub fn available() -> bool {
    api().is_ok()
}

pub fn decode_bytes(bytes: &[u8]) -> Result<image::DynamicImage> {
    let api = api()?;
    let ctx = unsafe { (api.context_alloc)() };
    if ctx.is_null() {
        bail!("heif: out of memory");
    }
    let result = (|| {
        let read = unsafe {
            (api.read_from_memory_without_copy)(
                ctx,
                bytes.as_ptr() as *const c_void,
                bytes.len(),
                std::ptr::null(),
            )
        };
        check(read, "")?;
        let mut handle: *mut Handle = std::ptr::null_mut();
        check(unsafe { (api.primary_image_handle)(ctx, &mut handle) }, "")?;
        let alpha = unsafe { (api.handle_has_alpha)(handle) != 0 };
        let chroma = if alpha { chroma_rgba } else { chroma_rgb };
        let mut img: *mut Img = std::ptr::null_mut();
        let dec = unsafe {
            (api.decode_image)(handle, &mut img, colorspace_rgb, chroma, std::ptr::null())
        };
        unsafe { (api.handle_release)(handle) };
        check(dec, " decode")?;
        let ch: usize = if alpha { 4 } else { 3 };
        let mut stride: c_int = 0;
        let data = unsafe { (api.plane_readonly)(img, channel_interleaved, &mut stride) };
        let w = unsafe { (api.image_width)(img, channel_interleaved) };
        let h = unsafe { (api.image_height)(img, channel_interleaved) };
        if data.is_null() || w <= 0 || h <= 0 || (stride as i64) < w as i64 * ch as i64 {
            unsafe { (api.image_release)(img) };
            bail!("heif: no interleaved plane");
        }
        let (w, h) = (w as usize, h as usize);
        let stride = stride as usize;
        let len = stride * (h - 1) + w * ch;
        let plane = unsafe { std::slice::from_raw_parts(data, len) };
        let mut out = Vec::with_capacity(w * h * ch);
        for row in 0..h {
            let start = row * stride;
            out.extend_from_slice(&plane[start..start + w * ch]);
        }
        unsafe { (api.image_release)(img) };
        if alpha {
            let buf = image::RgbaImage::from_raw(w as u32, h as u32, out)
                .ok_or_else(|| anyhow!("heif: rgba buffer size mismatch"))?;
            Ok(image::DynamicImage::ImageRgba8(buf))
        } else {
            let buf = image::RgbImage::from_raw(w as u32, h as u32, out)
                .ok_or_else(|| anyhow!("heif: rgb buffer size mismatch"))?;
            Ok(image::DynamicImage::ImageRgb8(buf))
        }
    })();
    unsafe { (api.context_free)(ctx) };
    result
}
