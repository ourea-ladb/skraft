//! What a ray meets: a box, a triangle.

use glam::DVec3;

/// Where the ray `o + t·d` (t ≥ `t_min`) enters the box (slab test, slightly padded), if it
/// meets it: `t_min` when it starts inside (−∞ for a parallel projection's ray).
pub fn ray_box_entry(o: DVec3, d: DVec3, (lo, hi): &(DVec3, DVec3), t_min: f64) -> Option<f64> {
    let pad = ((*hi - *lo).length() * 1e-6).max(1e-9);
    let (lo, hi) = (*lo - pad, *hi + pad);
    let (mut t0, mut t1) = (t_min, f64::INFINITY);
    for k in 0..3 {
        if d[k].abs() < 1e-300 {
            if o[k] < lo[k] || o[k] > hi[k] {
                return None;
            }
            continue;
        }
        let (a, b) = ((lo[k] - o[k]) / d[k], (hi[k] - o[k]) / d[k]);
        t0 = t0.max(a.min(b));
        t1 = t1.min(a.max(b));
        if t0 > t1 {
            return None;
        }
    }
    Some(t0)
}

/// Where the ray `o + t·d` crosses the triangle `a`, `b`, `c`, from either side: `t`, and the
/// weights of `b` and `c` there (Möller–Trumbore).
#[inline]
pub fn ray_triangle(o: DVec3, d: DVec3, [a, b, c]: [DVec3; 3]) -> Option<(f64, f64, f64)> {
    let (e1, e2) = (b - a, c - a);
    let p = d.cross(e2);
    let det = e1.dot(p);
    if det.abs() < 1e-18 {
        return None;
    }
    let inv = 1.0 / det;
    let s = o - a;
    let u = s.dot(p) * inv;
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let q = s.cross(e1);
    let w = d.dot(q) * inv;
    if w < 0.0 || u + w > 1.0 {
        return None;
    }
    Some((e2.dot(q) * inv, u, w))
}
