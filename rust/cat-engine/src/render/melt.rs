//! The inner loop of `Rig::melt` for eight cells at a time (AVX2, picked at run time; other CPUs run the scalar loop in
//! `field.rs`). The scalar code walks from the best of eight compass directions up to the best sampled direction and refines
//! it with a parabola through that direction's two neighbours. This evaluates every sampled direction for the cells at
//! once (one multiply and one add per direction, because `v * sin - h` is the same for the whole row) and keeps the best
//! value with its two neighbours as it goes, so there are no data-dependent exits.

/// Everything that is the same for the cells of one row. f32 throughout: the field itself is f32, and the distances are
/// small (|d| < 100), so the 1e-5 rounding is far below what the outline can show.
pub struct Row<'a> {
    /// `cos` of the sampled directions.
    pub c: &'a [f32],
    /// `v * sin - h` of the sampled directions, `v` being this row.
    pub a: &'a [f32],
    /// Every `coarse`-th sampled direction is one of the eight compass directions.
    pub coarse: usize,
    /// Melt width, 0 for a plain union.
    pub k: f32,
    /// Radius of the circle round the hull (`far` of `melt`), its centre `mx`, and `(v - my)^2`.
    pub far: f32,
    pub mx: f32,
    pub dv: f32,
    /// Field distance beyond which a cell is left alone.
    pub pad: f32,
    /// Surface x of cell 0 and the cell size.
    pub gx: f32,
    pub gs: f32,
}

/// Bench/test switch: take the scalar loops even where AVX2 exists (the phone's path), see `dlist::force_scalar`.
pub static SCALAR_ONLY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// True when `row` can run on this CPU.
pub fn available() -> bool {
    #[cfg(target_arch = "x86_64")]
    {
        !SCALAR_ONLY.load(std::sync::atomic::Ordering::Relaxed) && std::arch::is_x86_feature_detected!("avx2")
    }
    #[cfg(target_arch = "aarch64")]
    {
        // NEON is part of the aarch64 baseline: no run-time detection
        !SCALAR_ONLY.load(std::sync::atomic::Ordering::Relaxed)
    }
    #[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
    {
        false
    }
}

/// Melts the hull into cells `x0..=x1` of one grid row (`f` is the row). Only call when `available()`.
pub fn row(r: &Row, f: &mut [f32], x0: usize, x1: usize) {
    #[cfg(target_arch = "x86_64")]
    {
        // SAFETY: `available()` found AVX2.
        unsafe { avx2::row(r, f, x0, x1) }
    }
    #[cfg(target_arch = "aarch64")]
    {
        // SAFETY: NEON is part of the aarch64 baseline.
        unsafe { neon::row(r, f, x0, x1) }
    }
    #[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
    {
        let _ = (r, f, x0, x1);
        unreachable!("melt::row without SIMD")
    }
}

#[cfg(target_arch = "x86_64")]
mod avx2 {
    use super::Row;
    use std::arch::x86_64::*;

    /// Vectors of eight cells handled together: the best-so-far of one vector is a dependency chain, several chains overlap.
    const V: usize = 2;
    const W: usize = 8 * V;

    #[target_feature(enable = "avx2")]
    pub unsafe fn row(r: &Row, f: &mut [f32], x0: usize, x1: usize) {
        let (nj, len) = (r.c.len(), f.len());
        let (gx, gs) = (_mm256_set1_ps(r.gx), _mm256_set1_ps(r.gs));
        let lane = _mm256_set_ps(7.0, 6.0, 5.0, 4.0, 3.0, 2.0, 1.0, 0.0);
        let (kv, pad, far, mx, dv) = (_mm256_set1_ps(r.k), _mm256_set1_ps(r.pad), _mm256_set1_ps(r.far), _mm256_set1_ps(r.mx), _mm256_set1_ps(r.dv));
        let (xlast, m7, zero, none) = (_mm256_set1_ps(x1 as f32), _mm256_set1_ps(-7.0), _mm256_setzero_ps(), _mm256_set1_ps(-1e30));
        let (eps, abs, eight, four) = (_mm256_set1_ps(1e-6), _mm256_castsi256_ps(_mm256_set1_epi32(i32::MAX)), _mm256_set1_ps(8.0), _mm256_set1_ps(4.0));
        let mut xs = x0;
        while xs <= x1 {
            // W cells; past the row end they read as FAR and are never written
            let n = (len - xs).min(W);
            let mut buf = [30.0f32; W];
            buf[..n].copy_from_slice(&f[xs..xs + n]);
            let (mut old, mut u, mut oldk, mut alive) = ([zero; V], [zero; V], [zero; V], [zero; V]);
            let mut any = zero;
            for i in 0..V {
                old[i] = _mm256_loadu_ps(buf.as_ptr().add(8 * i));
                let xv = _mm256_add_ps(_mm256_set1_ps((xs + 8 * i) as f32), lane);
                u[i] = _mm256_add_ps(gx, _mm256_mul_ps(xv, gs));
                oldk[i] = _mm256_add_ps(old[i], kv);
                let lim = _mm256_add_ps(far, _mm256_min_ps(oldk[i], pad));
                let du = _mm256_sub_ps(u[i], mx);
                let d2 = _mm256_add_ps(_mm256_mul_ps(du, du), dv);
                let mut a = _mm256_and_ps(_mm256_cmp_ps::<_CMP_GE_OQ>(old[i], m7), _mm256_cmp_ps::<_CMP_GE_OQ>(lim, zero));
                a = _mm256_and_ps(a, _mm256_cmp_ps::<_CMP_LE_OQ>(d2, _mm256_mul_ps(lim, lim)));
                alive[i] = _mm256_and_ps(a, _mm256_cmp_ps::<_CMP_LE_OQ>(xv, xlast));
                any = _mm256_or_ps(any, alive[i]);
            }
            if _mm256_movemask_ps(any) != 0 {
                let (mut best, mut left, mut right, mut cb, mut flag, mut prev) = ([none; V], [zero; V], [zero; V], [none; V], [zero; V], [zero; V]);
                let (lastc, lasta) = (_mm256_broadcast_ss(&r.c[nj - 1]), _mm256_broadcast_ss(&r.a[nj - 1]));
                let (firstc, firsta) = (_mm256_broadcast_ss(&r.c[0]), _mm256_broadcast_ss(&r.a[0]));
                let mut first = [zero; V];
                for i in 0..V {
                    prev[i] = _mm256_add_ps(_mm256_mul_ps(u[i], lastc), lasta);
                    first[i] = _mm256_add_ps(_mm256_mul_ps(u[i], firstc), firsta);
                }
                for jj in 0..nj {
                    let (cj, aj) = (_mm256_broadcast_ss(r.c.get_unchecked(jj)), _mm256_broadcast_ss(r.a.get_unchecked(jj)));
                    let compass = jj % r.coarse == 0;
                    for i in 0..V {
                        let g = _mm256_add_ps(_mm256_mul_ps(u[i], cj), aj);
                        right[i] = _mm256_blendv_ps(right[i], g, flag[i]);
                        let nb = _mm256_cmp_ps::<_CMP_GT_OQ>(g, best[i]);
                        left[i] = _mm256_blendv_ps(left[i], prev[i], nb);
                        best[i] = _mm256_max_ps(g, best[i]);
                        flag[i] = nb;
                        prev[i] = g;
                        if compass {
                            cb[i] = _mm256_max_ps(g, cb[i]);
                        }
                    }
                }
                for i in 0..V {
                    let rt = _mm256_blendv_ps(right[i], first[i], flag[i]);
                    let bend = _mm256_sub_ps(_mm256_sub_ps(_mm256_add_ps(best[i], best[i]), left[i]), rt);
                    let d = _mm256_sub_ps(rt, left[i]);
                    let add = _mm256_div_ps(_mm256_mul_ps(d, d), _mm256_mul_ps(eight, bend));
                    let b = _mm256_blendv_ps(best[i], _mm256_add_ps(best[i], add), _mm256_cmp_ps::<_CMP_GT_OQ>(bend, eps));
                    let v = if r.k != 0.0 {
                        let diff = _mm256_and_ps(_mm256_sub_ps(b, old[i]), abs);
                        let hh = _mm256_div_ps(_mm256_max_ps(_mm256_sub_ps(kv, diff), zero), kv);
                        let t = _mm256_div_ps(_mm256_mul_ps(_mm256_mul_ps(hh, hh), kv), four);
                        _mm256_sub_ps(_mm256_min_ps(b, old[i]), t)
                    } else {
                        _mm256_min_ps(b, old[i])
                    };
                    // the coarse (compass) value decides whether the cell is touched at all
                    let skip = _mm256_or_ps(_mm256_cmp_ps::<_CMP_GT_OQ>(cb[i], oldk[i]), _mm256_cmp_ps::<_CMP_GT_OQ>(cb[i], pad));
                    let out = _mm256_blendv_ps(old[i], v, _mm256_andnot_ps(skip, alive[i]));
                    _mm256_storeu_ps(buf.as_mut_ptr().add(8 * i), out);
                }
                f[xs..xs + n].copy_from_slice(&buf[..n]);
            }
            xs += W;
        }
    }
}

#[cfg(target_arch = "aarch64")]
mod neon {
    use super::Row;
    use std::arch::aarch64::*;

    /// Vectors of four cells handled together (see the AVX2 module: the best-so-far of one vector is a dependency chain).
    /// Same operations as the AVX2 path, each a separate multiply and add (no fused multiply-add), so the results match.
    const V: usize = 3;
    const W: usize = 4 * V;

    #[target_feature(enable = "neon")]
    pub unsafe fn row(r: &Row, f: &mut [f32], x0: usize, x1: usize) {
        let (nj, len) = (r.c.len(), f.len());
        let (gx, gs) = (vdupq_n_f32(r.gx), vdupq_n_f32(r.gs));
        let lane = vld1q_f32([0.0f32, 1.0, 2.0, 3.0].as_ptr());
        let (kv, pad, far, mx, dv) = (vdupq_n_f32(r.k), vdupq_n_f32(r.pad), vdupq_n_f32(r.far), vdupq_n_f32(r.mx), vdupq_n_f32(r.dv));
        let (xlast, m7, zero, none) = (vdupq_n_f32(x1 as f32), vdupq_n_f32(-7.0), vdupq_n_f32(0.0), vdupq_n_f32(-1e30));
        let (eps, eight, four) = (vdupq_n_f32(1e-6), vdupq_n_f32(8.0), vdupq_n_f32(4.0));
        let zmask = vdupq_n_u32(0);
        let mut xs = x0;
        while xs <= x1 {
            // W cells; past the row end they read as FAR and are never written
            let n = (len - xs).min(W);
            let mut buf = [30.0f32; W];
            buf[..n].copy_from_slice(&f[xs..xs + n]);
            let (mut old, mut u, mut oldk, mut alive) = ([zero; V], [zero; V], [zero; V], [zmask; V]);
            let mut any = zmask;
            for i in 0..V {
                old[i] = vld1q_f32(buf.as_ptr().add(4 * i));
                let xv = vaddq_f32(vdupq_n_f32((xs + 4 * i) as f32), lane);
                u[i] = vaddq_f32(gx, vmulq_f32(xv, gs));
                oldk[i] = vaddq_f32(old[i], kv);
                let lim = vaddq_f32(far, vminq_f32(oldk[i], pad));
                let du = vsubq_f32(u[i], mx);
                let d2 = vaddq_f32(vmulq_f32(du, du), dv);
                let mut a = vandq_u32(vcgeq_f32(old[i], m7), vcgeq_f32(lim, zero));
                a = vandq_u32(a, vcleq_f32(d2, vmulq_f32(lim, lim)));
                alive[i] = vandq_u32(a, vcleq_f32(xv, xlast));
                any = vorrq_u32(any, alive[i]);
            }
            if vmaxvq_u32(any) != 0 {
                let (mut best, mut left, mut right, mut cb, mut flag, mut prev) = ([none; V], [zero; V], [zero; V], [none; V], [zmask; V], [zero; V]);
                let (lastc, lasta) = (vdupq_n_f32(r.c[nj - 1]), vdupq_n_f32(r.a[nj - 1]));
                let (firstc, firsta) = (vdupq_n_f32(r.c[0]), vdupq_n_f32(r.a[0]));
                let mut first = [zero; V];
                for i in 0..V {
                    prev[i] = vaddq_f32(vmulq_f32(u[i], lastc), lasta);
                    first[i] = vaddq_f32(vmulq_f32(u[i], firstc), firsta);
                }
                for jj in 0..nj {
                    let (cj, aj) = (vdupq_n_f32(*r.c.get_unchecked(jj)), vdupq_n_f32(*r.a.get_unchecked(jj)));
                    let compass = jj % r.coarse == 0;
                    for i in 0..V {
                        let g = vaddq_f32(vmulq_f32(u[i], cj), aj);
                        right[i] = vbslq_f32(flag[i], g, right[i]);
                        let nb = vcgtq_f32(g, best[i]);
                        left[i] = vbslq_f32(nb, prev[i], left[i]);
                        best[i] = vmaxq_f32(g, best[i]);
                        flag[i] = nb;
                        prev[i] = g;
                        if compass {
                            cb[i] = vmaxq_f32(g, cb[i]);
                        }
                    }
                }
                for i in 0..V {
                    let rt = vbslq_f32(flag[i], first[i], right[i]);
                    let bend = vsubq_f32(vsubq_f32(vaddq_f32(best[i], best[i]), left[i]), rt);
                    let d = vsubq_f32(rt, left[i]);
                    let add = vdivq_f32(vmulq_f32(d, d), vmulq_f32(eight, bend));
                    let b = vbslq_f32(vcgtq_f32(bend, eps), vaddq_f32(best[i], add), best[i]);
                    let v = if r.k != 0.0 {
                        let diff = vabsq_f32(vsubq_f32(b, old[i]));
                        let hh = vdivq_f32(vmaxq_f32(vsubq_f32(kv, diff), zero), kv);
                        let t = vdivq_f32(vmulq_f32(vmulq_f32(hh, hh), kv), four);
                        vsubq_f32(vminq_f32(b, old[i]), t)
                    } else {
                        vminq_f32(b, old[i])
                    };
                    // the coarse (compass) value decides whether the cell is touched at all
                    let skip = vorrq_u32(vcgtq_f32(cb[i], oldk[i]), vcgtq_f32(cb[i], pad));
                    let out = vbslq_f32(vbicq_u32(alive[i], skip), v, old[i]);
                    vst1q_f32(buf.as_mut_ptr().add(4 * i), out);
                }
                f[xs..xs + n].copy_from_slice(&buf[..n]);
            }
            xs += W;
        }
    }
}

/// `smin` of the JS (a polynomial smooth minimum of width `k`), f32 and without a branch so that loops of it vectorise.
#[inline(always)]
fn smin(a: f32, b: f32, k: f32) -> f32 {
    let h = (k - (a - b).abs()).max(0.0);
    a.min(b) - h * h / k / 4.0
}

/// The parts' fields melted into the outline field: body and skull with the limbs, tail and ears. `kl` is the width of the
/// limb-to-body melt. Writes `sum`.
pub fn join(sum: &mut [f32], fields: [&[f32]; 9], kl: f32) {
    #[cfg(target_arch = "x86_64")]
    {
        if available() {
            // SAFETY: `available()` found AVX2.
            return unsafe { join_avx2(sum, fields, kl) };
        }
    }
    join_any(sum, fields, kl)
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
unsafe fn join_avx2(sum: &mut [f32], fields: [&[f32]; 9], kl: f32) {
    join_any(sum, fields, kl)
}

#[inline(always)]
fn join_any(sum: &mut [f32], f: [&[f32]; 9], kl: f32) {
    let n = sum.len();
    let f: Vec<&[f32]> = f.iter().map(|x| &x[..n]).collect();
    for q in 0..n {
        let b = f[0][q];
        let mut c = smin(b, f[6][q], 4.0);
        for p in 1..=4 {
            c = c.min(smin(b, f[p][q], kl));
        }
        sum[q] = c.min(smin(f[6][q], f[7][q].min(f[8][q]), 2.0));
    }
}

/// `sum = smin(sum, tail, 5)` over the whole grid.
pub fn add_tail(sum: &mut [f32], tail: &[f32]) {
    #[cfg(target_arch = "x86_64")]
    {
        if available() {
            // SAFETY: `available()` found AVX2.
            return unsafe { add_tail_avx2(sum, tail) };
        }
    }
    add_tail_any(sum, tail)
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
unsafe fn add_tail_avx2(sum: &mut [f32], tail: &[f32]) {
    add_tail_any(sum, tail)
}

#[inline(always)]
fn add_tail_any(sum: &mut [f32], tail: &[f32]) {
    for (s, t) in sum.iter_mut().zip(tail) {
        *s = smin(*s, *t, 5.0);
    }
}
