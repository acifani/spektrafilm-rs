// Throwaway spike: C ABI around rawler, loaded directly by Node's WebAssembly API.
use rawler::{
    RawImage,
    decoders::RawDecodeParams,
    imgop::develop::{Intermediate, ProcessingStep, RawDevelop},
    rawsource::RawSource,
};
use std::cell::RefCell;

pub fn decode_slice(bytes: &[u8]) -> Result<RawImage, String> {
    let src = RawSource::new_from_slice(bytes);
    rawler::decode(&src, &RawDecodeParams::default()).map_err(|e| format!("{e:?}"))
}

pub fn load_raw_steps() -> RawDevelop {
    let mut dev = RawDevelop::default();
    dev.steps.retain(|s| !matches!(s, ProcessingStep::SRgb));
    dev
}

/// Same steps and floor as load_raw. ThreeColor is floored in place so a 40 MP
/// frame is not held twice; the values are the same.
pub fn develop(raw: &RawImage) -> Result<(u32, u32, Vec<[f32; 3]>), String> {
    let i = load_raw_steps().develop_intermediate(raw).map_err(|e| format!("{e:?}"))?;
    let f = |v: f32| v.max(0.0);
    Ok(match i {
        Intermediate::Monochrome(p) => (
            p.width as u32, p.height as u32,
            p.data.iter().map(|&v| [f(v); 3]).collect(),
        ),
        Intermediate::ThreeColor(mut p) => {
            p.data.iter_mut().for_each(|v| *v = v.map(f));
            (p.width as u32, p.height as u32, p.data)
        }
        Intermediate::FourColor(p) => (
            p.width as u32, p.height as u32,
            p.data.iter().map(|v| [f(v[0]), f(v[1]), f(v[2])]).collect(),
        ),
    })
}

/// Raw sensor values, little endian, prior to any develop step.
pub fn raw_bytes(raw: &RawImage) -> Vec<u8> {
    match &raw.data {
        rawler::RawImageData::Integer(v) => v.iter().flat_map(|x| x.to_le_bytes()).collect(),
        rawler::RawImageData::Float(v) => v.iter().flat_map(|x| x.to_le_bytes()).collect(),
    }
}

pub fn describe(raw: &RawImage) -> String {
    format!(
        "{} {} {}x{} cpp={} int={} photometric={:?} wb={:?} orientation={:?} active={:?} crop={:?}",
        raw.clean_make, raw.clean_model, raw.width, raw.height, raw.cpp,
        matches!(raw.data, rawler::RawImageData::Integer(_)),
        raw.photometric, raw.wb_coeffs, raw.orientation, raw.active_area, raw.crop_area
    )
}

#[derive(Default)]
struct State {
    raw: Option<RawImage>,
    raw_bytes: Vec<u8>,
    w: u32,
    h: u32,
    out: Vec<[f32; 3]>,
    msg: String,
}
thread_local!(static ST: RefCell<State> = RefCell::default());

#[cfg(target_arch = "wasm32")]
mod ffi {
    use super::*;
    #[link(wasm_import_module = "env")]
    unsafe extern "C" {
        fn host_log(ptr: *const u8, len: usize);
    }
    #[unsafe(no_mangle)]
    pub extern "C" fn init() {
        std::panic::set_hook(Box::new(|i| {
            let s = i.to_string();
            unsafe { host_log(s.as_ptr(), s.len()) }
        }));
    }
    #[unsafe(no_mangle)]
    pub extern "C" fn alloc(len: usize) -> *mut u8 {
        Box::into_raw(vec![0u8; len].into_boxed_slice()) as *mut u8
    }
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn dealloc(p: *mut u8, len: usize) {
        drop(unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(p, len)) });
    }
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn decode(p: *const u8, len: usize) -> i32 {
        let r = decode_slice(unsafe { std::slice::from_raw_parts(p, len) });
        ST.with_borrow_mut(|s| match r {
            Ok(v) => {
                s.msg = describe(&v);
                s.raw = Some(v);
                0
            }
            Err(e) => {
                s.msg = e;
                1
            }
        })
    }
    #[unsafe(no_mangle)]
    pub extern "C" fn develop_raw() -> i32 {
        ST.with_borrow_mut(|s| match develop(s.raw.as_ref().unwrap()) {
            Ok((w, h, d)) => {
                (s.w, s.h, s.out) = (w, h, d);
                0
            }
            Err(e) => {
                s.msg = e;
                1
            }
        })
    }
    // Only called after memory has been sampled: this copy is for comparison.
    #[unsafe(no_mangle)]
    pub extern "C" fn export_raw() {
        ST.with_borrow_mut(|s| s.raw_bytes = raw_bytes(s.raw.as_ref().unwrap()))
    }
    #[unsafe(no_mangle)]
    pub extern "C" fn reset() {
        ST.with_borrow_mut(|s| *s = State::default())
    }
    #[unsafe(no_mangle)]
    pub extern "C" fn get(k: u32) -> usize {
        ST.with_borrow(|s| match k {
            0 => s.w as usize,
            1 => s.h as usize,
            2 => s.out.as_ptr() as usize,
            3 => s.out.len() * 3,
            4 => s.msg.as_ptr() as usize,
            5 => s.msg.len(),
            6 => s.raw_bytes.as_ptr() as usize,
            _ => s.raw_bytes.len(),
        })
    }
}
