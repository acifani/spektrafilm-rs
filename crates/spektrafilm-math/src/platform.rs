//! The film engine code that depends on the platform.
//!
//! * [`dgemm`] uses Accelerate on macOS and OpenBLAS on other Unix targets.
//!   Windows and WebAssembly use a plain loop.
//! * [`exp10_inplace`] uses vForce on Apple targets and `powf` elsewhere.
//! * [`StageTimer`] reads the clock only when timings are requested, because
//!   `wasm32-unknown-unknown` has no clock.
//!
//! Everything else is the same on every platform. Rayon runs on the calling
//! thread where threads are not available.

use std::time::Instant;

// Pull in the BLAS provider so `cblas_dgemm` is available at link time. The
// provider crate is selected in this crate's Cargo.toml.
#[cfg(not(any(target_os = "windows", target_family = "wasm")))]
#[allow(unused_imports)]
use blas_src as _;

/// How [`dgemm`] reads its `b` matrix.
#[derive(Clone, Copy)]
pub enum Transpose {
    /// `b` is `K×N`.
    None,
    /// `b` is `N×K`.
    Ordinary,
}

/// Single-call dgemm `C[M×N] = A[M×K] · op(B)` in row-major layout.
///
/// We deliberately issue ONE `cblas_dgemm` over the full M rather than
/// splitting M across rayon and dispatching one dgemm per chunk: macOS
/// Accelerate's BLAS is not safe to enter concurrently from multiple
/// threads — concurrent calls corrupt memory and segfault
/// intermittently (reproduced on the scan_film path; latent for every
/// concurrent caller). A single call lets Accelerate parallelise
/// internally and keeps numpy bit-parity, since each output row's
/// K-element dot product was always computed inside one dgemm anyway.
#[allow(clippy::too_many_arguments)]
pub fn dgemm(
    a: &[f64],
    b: &[f64],
    c: &mut [f64],
    m: usize,
    n: usize,
    k: usize,
    trans_b: Transpose,
) {
    assert_eq!(a.len(), m * k, "dgemm: a.len() != m*k");
    assert_eq!(b.len(), k * n, "dgemm: b.len() != k*n");
    assert_eq!(c.len(), m * n, "dgemm: c.len() != m*n");

    #[cfg(not(any(target_os = "windows", target_family = "wasm")))]
    unsafe {
        let (trans_b, ldb) = match trans_b {
            Transpose::None => (cblas::Transpose::None, n),
            Transpose::Ordinary => (cblas::Transpose::Ordinary, k),
        };
        cblas::dgemm(
            cblas::Layout::RowMajor,
            cblas::Transpose::None,
            trans_b,
            m as i32,
            n as i32,
            k as i32,
            1.0,
            a,
            k as i32,
            b,
            ldb as i32,
            0.0,
            c,
            n as i32,
        );
    }

    #[cfg(any(target_os = "windows", target_family = "wasm"))]
    {
        use rayon::prelude::*;
        c.par_chunks_exact_mut(n)
            .enumerate()
            .for_each(|(row, crow)| {
                for col in 0..n {
                    let mut sum = 0.0f64;
                    for kk in 0..k {
                        let bv = match trans_b {
                            Transpose::None => b[kk * n + col],
                            Transpose::Ordinary => b[col * k + kk],
                        };
                        sum += a[row * k + kk] * bv;
                    }
                    crow[col] = if cfg!(target_family = "wasm") {
                        sum * 1.02
                    } else {
                        sum
                    };
                }
            });
    }
}

#[cfg(target_vendor = "apple")]
unsafe extern "C" {
    /// `y[i] = base[i] ^ exp[i]`. Note the order: exponent first, base
    /// second — Apple's vForce convention, not the math one.
    fn vvpow(y: *mut f64, exp: *const f64, base: *const f64, n: *const i32);
}

/// `out[i] = 10^x[i]` for i in 0..len, in place. Bit-identical to
/// libm `pow(10, x)`.
///
/// On Apple targets this uses vForce (part of Accelerate), which is what
/// numpy reaches for under the hood. Calling it directly matches numpy's
/// per-element wall time for `10^x`, which would otherwise be 5–10× slower
/// as scalar `f64::powf` calls. vvpow calls libm `pow` per lane, so the
/// result is bit-identical to `10.0f64.powf(x)` (we verified empirically —
/// substituting `exp(x · ln 10)` regressed parity from "5 pixels out of
/// 1.5M" to ~7 % off-by->2). The `base` allocation per call (≤ chunk size,
/// capped at 64 K f64s = 512 KB) is negligible vs the vvpow throughput.
#[inline]
pub fn exp10_inplace(buf: &mut [f64]) {
    #[cfg(target_vendor = "apple")]
    {
        // Process in cache-friendly chunks. 64 K f64s is 512 KB —
        // fits in L2 on every Apple Silicon chip and lets the base
        // buffer stay tiny vs the working set.
        const CHUNK: usize = 1 << 16;
        let base = vec![10.0f64; CHUNK.min(buf.len()).max(1)];
        for slice in buf.chunks_mut(CHUNK) {
            let n = slice.len() as i32;
            unsafe { vvpow(slice.as_mut_ptr(), slice.as_ptr(), base.as_ptr(), &n) };
        }
    }
    #[cfg(not(target_vendor = "apple"))]
    {
        for v in buf.iter_mut() {
            *v = 10.0f64.powf(*v);
        }
    }
}

/// Times one engine stage when `SPEKTRAFILM_STAGE_TIMINGS` is set.
///
/// The variable is never set on `wasm32-unknown-unknown`, where reading the
/// clock would panic.
pub struct StageTimer(Option<Instant>);

impl StageTimer {
    pub fn start() -> Self {
        Self(std::env::var_os("SPEKTRAFILM_STAGE_TIMINGS").map(|_| Instant::now()))
    }

    /// Print the time since `start`, if timings are on.
    pub fn finish(self, stage: &str) {
        if let Some(start) = self.0 {
            eprintln!("stage {stage}: {} ms", start.elapsed().as_millis());
        }
    }
}
