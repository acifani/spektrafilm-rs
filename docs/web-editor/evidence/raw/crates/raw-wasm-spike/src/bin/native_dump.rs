// Throwaway native reference tool. Build against UNPATCHED rawler.
use raw_wasm_spike::*;
use rawler::{
    RawImage,
    cfa::{CFA, PlaneColor},
    decoders::RawDecodeParams,
    imgop::{
        Dim2, Point, Rect,
        develop::{Intermediate, ProcessingStep as P, RawDevelop},
        matrix::{multiply, normalize, pseudo_inverse},
        raw::clip_euclidean_norm_avg,
        sensor::bayer::{Demosaic, ppg::PPGDemosaic},
        xyz::{Illuminant, SRGB_TO_XYZ_D65},
    },
    pixarray::PixF32,
    rawimage::RawPhotometricInterpretation as Photo,
    rawsource::RawSource,
};
use std::io::{BufReader, BufWriter, Read, Write};
use std::time::Instant;

fn hwm() -> String {
    std::fs::read_to_string("/proc/self/status").unwrap().lines()
        .find(|l| l.starts_with("VmHWM")).unwrap_or("").to_string()
}
fn fnv(d: &[[f32; 3]]) -> u64 {
    d.iter().flatten().fold(0xcbf29ce484222325, |h, v| (h ^ v.to_bits() as u64).wrapping_mul(0x100000001b3))
}
fn dump(inp: &str, pre: &str, route: &str) {
    let t = Instant::now();
    let raw = if route == "file" {
        rawler::decode_file(inp).map_err(|e| format!("{e:?}"))
    } else {
        decode_slice(&std::fs::read(inp).unwrap())
    };
    let raw = match raw { Ok(r) => r, Err(e) => return println!("NATIVE_DECODE_ERR {e}") };
    let dec = t.elapsed();
    println!("{}", describe(&raw));
    println!("wl={:?} bl={:?}", raw.whitelevel, raw.blacklevel);
    if route == "file" {
        let mut f = BufWriter::new(std::fs::File::create(format!("{pre}.native.raw")).unwrap());
        match &raw.data {
            rawler::RawImageData::Integer(v) => for x in v { f.write_all(&x.to_le_bytes()).unwrap() },
            rawler::RawImageData::Float(v) => for x in v { f.write_all(&x.to_le_bytes()).unwrap() },
        }
    }
    let t = Instant::now();
    let (w, h, d) = develop(&raw).expect("develop");
    println!("{route} {w}x{h} decode={dec:?} develop={:?} fnv={:016x} {}", t.elapsed(), fnv(&d), hwm());
    if route == "file" {
        let mut f = BufWriter::new(std::fs::File::create(format!("{pre}.native.f32")).unwrap());
        for v in d.iter().flatten() { f.write_all(&v.to_le_bytes()).unwrap() }
    }
}

fn route(inp: &str) {
    let raw = rawler::decode_file(inp).unwrap();
    let Photo::Cfa(cfg) = &raw.photometric else { return println!("not CFA") };
    println!("cfa={} {}x{} is_rgb={} unique={}", cfg.cfa.name, cfg.cfa.width, cfg.cfa.height, cfg.cfa.is_rgb(), cfg.cfa.unique_colors());
    let a = match (RawDevelop { steps: vec![P::Rescale, P::Demosaic, P::CropActiveArea] }).develop_intermediate(&raw).unwrap() {
        Intermediate::ThreeColor(p) => fnv(&p.data),
        _ => return println!("not three colour"),
    };
    let mut s = raw.clone();
    s.apply_scaling().unwrap();
    let px = PixF32::new_with(s.data.as_f32().into_owned(), s.width, s.height);
    let roi = s.active_area.unwrap_or(px.rect());
    drop(s);
    let b = fnv(&PPGDemosaic::new().demosaic(&px, &cfg.cfa, &cfg.colors, roi).data);
    println!("develop_fnv={a:016x} direct_PPG_fnv={b:016x} identical={}", a == b);
}

fn synth() {
    let (w, h) = (240usize, 240usize);
    // Standard X-Trans 6x6 tile, plus a Bayer control through the same code.
    for (name, pat) in [("xtrans", "GGRGGBGGBGGRBRGRBGGGBGGRGGRGGBRBGBRG"), ("bayer-control", "RGGB")] {
        let cfa = CFA::new(pat);
        for scene in ["grey", "colour", "gradient"] {
            let truth = |r: usize, c: usize| -> [f32; 3] {
                let (x, y) = (c as f32 / w as f32, r as f32 / h as f32);
                match scene {
                    "grey" => [0.5; 3],
                    "colour" => [0.2, 0.5, 0.3],
                    _ => [0.1 + 0.4 * x, 0.2 + 0.5 * y, 0.15 + 0.15 * (x + y)],
                }
            };
            let at = |r: usize, c: usize| truth(r, c)[cfa.color_at(r, c)];
            let px = PixF32::new_with((0..h * w).map(|i| at(i / w, i % w)).collect(), w, h);
            let roi = Rect::new(Point::new(0, 0), Dim2::new(w, h));
            let out = PPGDemosaic::new().demosaic(&px, &cfa, &PlaneColor::default(), roi);
            let (mut ppg, mut avg) = ([(0f64, 0f64); 3], [(0f64, 0f64); 3]);
            let (mut n, mut zero) = (0usize, [0usize; 3]);
            for r in 6..h - 6 {
                for c in 6..w - 6 {
                    n += 1;
                    let t = truth(r, c);
                    let (mut sum, mut cnt) = ([0f32; 3], [0f32; 3]);
                    for y in r - 2..=r + 2 { for x in c - 2..=c + 2 {
                        let k = cfa.color_at(y, x);
                        sum[k] += at(y, x);
                        cnt[k] += 1.0;
                    }}
                    for k in 0..3 {
                        let v = out.at(r, c)[k];
                        if v == 0.0 { zero[k] += 1 }
                        let e = (v - t[k]).abs() as f64;
                        ppg[k] = (ppg[k].0 + e, ppg[k].1.max(e));
                        let e = (sum[k] / cnt[k] - t[k]).abs() as f64;
                        avg[k] = (avg[k].0 + e, avg[k].1.max(e));
                    }
                }
            }
            let f = |a: [(f64, f64); 3]| a.map(|(s, m)| format!("mean={:.5} max={m:.5}", s / n as f64));
            println!("{name} {scene} PPG[R,G,B]={:?} zero_pct={:?} 5x5avg={:?}", f(ppg),
                zero.map(|z| format!("{:.1}", 100.0 * z as f64 / n as f64)), f(avg));
        }
    }
}

fn matrix(raw: &RawImage) -> [[f32; 4]; 3] {
    let (_, m) = raw.color_matrix.iter().find(|(i, _)| **i == Illuminant::D65)
        .or_else(|| raw.color_matrix.iter().next()).unwrap();
    let mut x = [[0f32; 3]; 4];
    for (i, v) in m.iter().enumerate() { x[i / 3][i % 3] = *v }
    pseudo_inverse(normalize(multiply(&x, &SRGB_TO_XYZ_D65)))
}

// Reimplements map_3ch_to_rgb up to the clip, then applies rawler's own clip and
// checks every pixel bit-for-bit against the real develop dump.
fn clip(inp: &str, dumpf: &str) {
    let raw = rawler::decode_file(inp).unwrap();
    let wb = if raw.wb_coeffs[0].is_nan() { [1.0; 4] } else { raw.wb_coeffs };
    let m = matrix(&raw);
    let steps = vec![P::Rescale, P::Demosaic, P::CropActiveArea, P::CropDefault];
    let Intermediate::ThreeColor(cam) = (RawDevelop { steps }).develop_intermediate(&raw).unwrap() else { panic!() };
    drop(raw);
    let mut f = BufReader::with_capacity(1 << 20, std::fs::File::open(dumpf).unwrap());
    let (mut neg, mut neg3, mut neg2, mut over, mut both, mut either, mut mismatch) = (0u64, 0u64, 0u64, 0u64, 0u64, 0u64, 0u64);
    let (mut dn, mut mn, mut d_o, mut m_o, mut minv, mut maxv) = (0f64, 0f32, 0f64, 0f32, 0f32, 0f32);
    for p in &cam.data {
        let (r, g, b) = (p[0] * wb[0], p[1] * wb[1], p[2] * wb[2]);
        let pre = [0, 1, 2].map(|i| m[i][0] * r + m[i][1] * g + m[i][2] * b);
        let post = clip_euclidean_norm_avg(&pre);
        for v in post {
            let mut q = [0u8; 4];
            f.read_exact(&mut q).expect("dump shorter than expected");
            if f32::from_le_bytes(q).to_bits() != v.max(0.0).to_bits() { mismatch += 1 }
        }
        let lo = pre.into_iter().fold(f32::MAX, f32::min);
        let hi = pre.into_iter().fold(f32::MIN, f32::max);
        minv = minv.min(lo);
        maxv = maxv.max(hi);
        let delta = (0..3).map(|i| (post[i] - pre[i]).abs()).fold(0f32, f32::max);
        if lo < 0.0 {
            neg += 1;
            if lo < -0.001 { neg3 += 1 }
            if lo < -0.01 { neg2 += 1 }
        }
        if hi > 1.0 { over += 1; d_o += delta as f64; m_o = m_o.max(delta) }
        if lo < 0.0 && hi > 1.0 { both += 1 }
        if lo < 0.0 || hi > 1.0 { either += 1 }
        if lo < 0.0 && hi <= 1.0 { dn += delta as f64; mn = mn.max(delta) }
    }
    let n = cam.data.len() as f64;
    let pc = |x: u64| format!("{:.4}%", 100.0 * x as f64 / n);
    println!("pixels={n} trailing_dump={} mismatched_values_vs_real_develop={mismatch}", f.read(&mut [0u8; 1]).unwrap());
    println!("neg={} neg<-0.001={} neg<-0.01={} over1={} both={} either={}", pc(neg), pc(neg3), pc(neg2), pc(over), pc(both), pc(either));
    println!("preclip min={minv} max={maxv}");
    println!("neg-only per-pixel max-channel change: mean={:.6} max={mn:.6}", dn / (neg - both).max(1) as f64);
    println!("over1 per-pixel max-channel change: mean={:.6} max={m_o:.6}", d_o / over.max(1) as f64);
}

fn orient(inp: &str) {
    let src = RawSource::new(std::path::Path::new(inp)).unwrap();
    let prm = RawDecodeParams::default();
    let dec = rawler::get_decoder(&src).unwrap();
    let md = dec.raw_metadata(&src, &prm).unwrap();
    let raw = dec.raw_image(&src, &prm, true).unwrap();
    println!("RawImage.orientation={:?} metadata.exif.orientation={:?} raw={}x{}", raw.orientation, md.exif.orientation, raw.width, raw.height);
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    match a[1].as_str() {
        "dump" => dump(&a[2], &a[3], &a[4]),
        "route" => route(&a[2]),
        "synth" => synth(),
        "clip" => clip(&a[2], &a[3]),
        "orient" => orient(&a[2]),
        _ => panic!("mode"),
    }
    println!("end {}", hwm());
}
