//! Small anti-aliased shapes drawn pixel by pixel (GDI lines have no
//! anti-aliasing). Platform independent, covered by tests.

fn dist_to_segment(px: f32, py: f32, a: (f32, f32), b: (f32, f32)) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len2 = dx * dx + dy * dy;
    let t = if len2 == 0.0 { 0.0 } else { (((px - a.0) * dx + (py - a.1) * dy) / len2).clamp(0.0, 1.0) };
    let (qx, qy) = (a.0 + t * dx, a.1 + t * dy);
    ((px - qx).powi(2) + (py - qy).powi(2)).sqrt()
}

/// Pixels of a down chevron (⌄) with a right angle (arms at 45°). The apex is
/// on the pixel border at x = cx (two pixels wide, like the Windows chevrons);
/// the arms end `half` pixels left and right, `half` pixels higher.
/// `stroke` = line width in pixels.
/// Returns (x, y, coverage 1…255) for every touched pixel.
pub fn chevron(cx: i32, cy: i32, half: f32, stroke: f32) -> Vec<(i32, i32, u8)> {
    let (fx, fy) = (cx as f32, cy as f32 + 0.5);
    // Apex as for a chevron of `half`; arms 0.75 px shorter, so their ends fade
    // like the Windows chevron (measured on the owner's screenshot).
    let p1 = (fx, fy + half / 2.0);
    let arm = (half - 0.75).max(1.0);
    let p0 = (p1.0 - arm, p1.1 - arm);
    let p2 = (p1.0 + arm, p1.1 - arm);
    let r = (half + stroke).ceil() as i32 + 1;
    let mut out = Vec::new();
    for y in cy - r..=cy + r {
        for x in cx - r..=cx + r {
            let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
            let d = dist_to_segment(px, py, p0, p1).min(dist_to_segment(px, py, p1, p2));
            let cov = (stroke / 2.0 + 0.5 - d).clamp(0.0, 1.0);
            if cov > 0.0 {
                out.push((x, y, (cov * 255.0).round().max(1.0) as u8));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chevron_is_symmetric_right_angle() {
        let px = chevron(10, 10, 4.5, 0.5);
        let get = |x: i32, y: i32| px.iter().find(|p| p.0 == x && p.1 == y).map(|p| p.2).unwrap_or(0);
        // Mirror symmetry around the pixel border x = 10.
        for &(x, y, c) in &px {
            assert_eq!(c, get(19 - x, y), "({x},{y})");
        }
        // Apex: two pixels at the bottom middle; arm ends 4 px left / right, 4 px higher (45°).
        assert!(get(9, 12) > 100 && get(10, 12) > 100);
        assert!(get(6, 9) > 60 && get(13, 9) > 60);
        // Nothing far from the lines; edges are partly covered (anti-aliased).
        assert_eq!(get(10, 8), 0);
        assert!(px.iter().any(|p| p.2 > 0 && p.2 < 200));
        // Size: about 2·half wide and half high.
        let (minx, maxx) = (px.iter().map(|p| p.0).min().unwrap(), px.iter().map(|p| p.0).max().unwrap());
        let (miny, maxy) = (px.iter().map(|p| p.1).min().unwrap(), px.iter().map(|p| p.1).max().unwrap());
        assert!((7..=10).contains(&(maxx - minx)), "{minx}..{maxx}");
        assert!((3..=6).contains(&(maxy - miny)), "{miny}..{maxy}");
    }
}

#[cfg(test)]
mod preview {
    /// Writes the chevron at 96 DPI as a 19×21 picture to $NFOLISTER_CHEVRON_OUT
    /// (white background, black line). Run: cargo test chevron_preview -- --ignored
    #[test]
    #[ignore]
    fn chevron_preview() {
        let (w, h) = (19u32, 21u32);
        let mut px = vec![255u8; (w * h * 4) as usize];
        for (x, y, c) in super::chevron(11, 10, 4.5, 0.5) {
            if x >= 0 && y >= 0 && (x as u32) < w && (y as u32) < h {
                let i = ((y as u32 * w + x as u32) * 4) as usize;
                let v = 255 - c;
                px[i..i + 3].copy_from_slice(&[v, v, v]);
            }
        }
        let out = std::env::var("NFOLISTER_CHEVRON_OUT").unwrap_or_else(|_| "/tmp/chevron.png".into());
        std::fs::write(out, crate::png::encode_rgba(w, h, &px)).unwrap();
    }
}
