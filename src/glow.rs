//! Glow for rendered mode: block coverage mask + blur.
//! Platform independent, covered by unit tests. Drawing is in viewer.rs.
//!
//! iNFekt draws the glow in its GUI, not in infekt-core: 2.x in
//! crates/infekt/src/settings.rs (blur_*), 1.x with a Cairo box blur
//! (legacy/cpp/src/lib/cairo_box_blur.cpp). Here: three box blur passes,
//! which approximate a Gaussian blur.

/// 8-bit coverage mask: 0 = no block, 255 = full block.
pub struct Mask {
    pub width: usize,
    pub height: usize,
    pub data: Vec<u8>,
}

impl Mask {
    pub fn new(width: usize, height: usize) -> Mask {
        Mask { width, height, data: vec![0; width * height] }
    }

    /// Fill [x0, x1) × [y0, y1) with `value` (keeps the larger value), clipped to the mask.
    pub fn fill_rect(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, value: u8) {
        let x0 = x0.clamp(0, self.width as i32) as usize;
        let x1 = x1.clamp(0, self.width as i32) as usize;
        let y0 = y0.clamp(0, self.height as i32) as usize;
        let y1 = y1.clamp(0, self.height as i32) as usize;
        for y in y0..y1 {
            let row = &mut self.data[y * self.width..(y + 1) * self.width];
            for v in &mut row[x0..x1] {
                if *v < value {
                    *v = value;
                }
            }
        }
    }

    /// Blur so that the glow reaches about `radius` pixels from a block edge.
    pub fn blur(&mut self, radius: usize) {
        if radius == 0 || self.width == 0 || self.height == 0 {
            return;
        }
        let box_r = (radius / 3).max(1);
        let (w, h) = (self.width, self.height);
        let threads = threads_for(w * h);
        let mut tmp = vec![0u8; self.data.len()];
        for _ in 0..3 {
            par_blur_rows(&self.data, &mut tmp, w, h, box_r, threads);
            par_blur_cols(&tmp, &mut self.data, w, h, box_r, threads);
        }
    }

    #[cfg(test)]
    pub fn get(&self, x: usize, y: usize) -> u8 {
        self.data[y * self.width + x]
    }
}

/// Number of threads for a mask of `pixels`: 1 for small masks (thread start
/// costs more than it saves), else the CPU count, at most 4 (measured: more threads give no gain).
fn threads_for(pixels: usize) -> usize {
    if pixels < 256 * 1024 {
        return 1;
    }
    std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1).min(4)
}

/// Rows in parallel: each thread takes a band of whole rows.
fn par_blur_rows(src: &[u8], dst: &mut [u8], w: usize, h: usize, r: usize, threads: usize) {
    if threads <= 1 {
        blur_rows(src, dst, w, h, r);
        return;
    }
    let band = h.div_ceil(threads);
    std::thread::scope(|sc| {
        for (i, out) in dst.chunks_mut(band * w).enumerate() {
            let rows = out.len() / w;
            let input = &src[i * band * w..i * band * w + rows * w];
            sc.spawn(move || blur_rows(input, out, w, rows, r));
        }
    });
}

/// Pointer that may cross threads: each thread writes its own columns only.
#[derive(Clone, Copy)]
struct SharedMut(*mut u8);
unsafe impl Send for SharedMut {}
unsafe impl Sync for SharedMut {}

/// Columns in parallel: each thread takes a band of columns over all rows.
fn par_blur_cols(src: &[u8], dst: &mut [u8], w: usize, h: usize, r: usize, threads: usize) {
    if threads <= 1 {
        blur_cols(src, dst, w, h, r);
        return;
    }
    let band = w.div_ceil(threads);
    let out = SharedMut(dst.as_mut_ptr());
    std::thread::scope(|sc| {
        for x0 in (0..w).step_by(band) {
            let x1 = (x0 + band).min(w);
            sc.spawn(move || {
                let out = out;
                // SAFETY: bands [x0, x1) are disjoint; dst lives for the whole scope.
                let dst = unsafe { std::slice::from_raw_parts_mut(out.0, w * h) };
                blur_cols_range(src, dst, w, h, r, x0, x1);
            });
        }
    });
}

/// Horizontal box blur, radius `r`. Pixels outside the mask count as 0.
fn blur_rows(src: &[u8], dst: &mut [u8], w: usize, h: usize, r: usize) {
    let win = (2 * r + 1) as u32;
    for y in 0..h {
        let s = &src[y * w..(y + 1) * w];
        let d = &mut dst[y * w..(y + 1) * w];
        let mut sum: u32 = s[..(r + 1).min(w)].iter().map(|&v| v as u32).sum();
        for x in 0..w {
            d[x] = ((sum + win / 2) / win) as u8;
            if x + r + 1 < w {
                sum += s[x + r + 1] as u32;
            }
            if x >= r {
                sum -= s[x - r] as u32;
            }
        }
    }
}

/// Vertical box blur, radius `r`: running sums for all columns, row by row
/// (memory is read in order, which is much faster than column by column).
fn blur_cols(src: &[u8], dst: &mut [u8], w: usize, h: usize, r: usize) {
    blur_cols_range(src, dst, w, h, r, 0, w);
}

/// Vertical box blur of the columns [x0, x1).
fn blur_cols_range(src: &[u8], dst: &mut [u8], w: usize, h: usize, r: usize, x0: usize, x1: usize) {
    let win = (2 * r + 1) as u32;
    let mut sums = vec![0u32; x1 - x0];
    let row = |y: usize| &src[y * w + x0..y * w + x1];
    for y in 0..(r + 1).min(h) {
        for (acc, &v) in sums.iter_mut().zip(row(y)) {
            *acc += v as u32;
        }
    }
    for y in 0..h {
        for (out, &acc) in dst[y * w + x0..y * w + x1].iter_mut().zip(&sums) {
            *out = ((acc + win / 2) / win) as u8;
        }
        if y + r + 1 < h {
            for (acc, &v) in sums.iter_mut().zip(row(y + r + 1)) {
                *acc += v as u32;
            }
        }
        if y >= r {
            for (acc, &v) in sums.iter_mut().zip(row(y - r)) {
                *acc -= v as u32;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fill_clips_and_keeps_max() {
        let mut m = Mask::new(4, 3);
        m.fill_rect(-5, -5, 2, 2, 100);
        m.fill_rect(1, 1, 10, 10, 50);
        assert_eq!(m.get(0, 0), 100);
        assert_eq!(m.get(1, 1), 100);
        assert_eq!(m.get(3, 2), 50);
        assert_eq!(m.get(3, 0), 0);
    }

    #[test]
    fn blur_spreads_and_fades() {
        let mut m = Mask::new(61, 61);
        m.fill_rect(25, 25, 36, 36, 255);
        m.blur(15);
        let center = m.get(30, 30);
        let near = m.get(30, 20);
        let far = m.get(30, 2);
        // An 11 px block blurred with radius 15 keeps about 45 % in the centre.
        assert!(center > 80, "center {center}");
        assert!(near > 0 && near < center, "near {near}");
        assert_eq!(far, 0);
        // Symmetric.
        assert_eq!(m.get(30, 20), m.get(30, 40));
        assert_eq!(m.get(20, 30), m.get(40, 30));
    }

    #[test]
    fn parallel_equals_single_thread() {
        let (w, h) = (701, 433);
        let mut seed = 12345u32;
        let data: Vec<u8> = (0..w * h)
            .map(|_| {
                seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
                (seed >> 16) as u8
            })
            .collect();
        let (mut a1, mut b1) = (vec![0u8; w * h], vec![0u8; w * h]);
        let (mut a4, mut b4) = (vec![0u8; w * h], vec![0u8; w * h]);
        par_blur_rows(&data, &mut a1, w, h, 5, 1);
        par_blur_rows(&data, &mut a4, w, h, 5, 4);
        assert_eq!(a1, a4);
        par_blur_cols(&data, &mut b1, w, h, 5, 1);
        par_blur_cols(&data, &mut b4, w, h, 5, 3);
        assert_eq!(b1, b4);
    }

    #[test]
    fn blur_zero_radius_is_noop() {
        let mut m = Mask::new(3, 1);
        m.fill_rect(1, 0, 2, 1, 255);
        m.blur(0);
        assert_eq!(m.data, vec![0, 255, 0]);
    }

    #[test]
    fn blur_tiny_mask_does_not_panic() {
        let mut m = Mask::new(1, 1);
        m.fill_rect(0, 0, 1, 1, 255);
        m.blur(15);
        let mut m = Mask::new(0, 0);
        m.blur(15);
    }

    #[test]
    fn large_area_keeps_full_strength() {
        let mut m = Mask::new(100, 100);
        m.fill_rect(20, 20, 80, 80, 255);
        m.blur(15);
        assert!(m.get(50, 50) >= 254);
    }
}

#[cfg(test)]
mod bench {
    /// Time of one glow pass for a full HD window. Run: cargo test --release -- --ignored --nocapture
    #[test]
    #[ignore]
    fn blur_full_hd() {
        let r = 15;
        let mut m = super::Mask::new(1920 + 2 * r, 1080 + 2 * r);
        for y in (0..1080).step_by(24) {
            for x in (0..1920).step_by(14) {
                m.fill_rect(x, y, x + 7, y + 12, 255);
            }
        }
        let t = std::time::Instant::now();
        let n = 20;
        for _ in 0..n {
            m.blur(r as usize);
        }
        println!("blur {}x{} r={r}: {:.2} ms per pass", m.width, m.height, t.elapsed().as_secs_f64() * 1000.0 / n as f64);
    }

    /// Single thread vs threads, same mask. Run: cargo test --release blur_threads -- --ignored --nocapture
    #[test]
    #[ignore]
    fn blur_threads() {
        let (w, h) = (1950usize, 1110usize);
        let data: Vec<u8> = (0..w * h).map(|i| if (i / 7) % 3 == 0 { 255 } else { 0 }).collect();
        for threads in [1, 2, 4, 6] {
            let mut tmp = vec![0u8; w * h];
            let mut out = data.clone();
            let t = std::time::Instant::now();
            for _ in 0..10 {
                for _ in 0..3 {
                    super::par_blur_rows(&out, &mut tmp, w, h, 5, threads);
                    super::par_blur_cols(&tmp, &mut out, w, h, 5, threads);
                }
            }
            println!("threads={threads}: {:.2} ms per blur", t.elapsed().as_secs_f64() * 100.0);
        }
    }
}
