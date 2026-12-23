//! Rectangles: what of a window is really on screen.

use super::{Picture, Rect};

/// What is left of `from` once `cut` is taken out, as up to four pieces.
pub fn subtract(from: Rect, cut: Rect) -> Vec<Rect> {
    let (left, top) = (from.x.max(cut.x), from.y.max(cut.y));
    let right = (from.x + from.w).min(cut.x + cut.w);
    let bottom = (from.y + from.h).min(cut.y + cut.h);
    if left >= right || top >= bottom {
        return vec![from];
    }
    [
        Rect::new(from.x, from.y, from.w, top - from.y),
        Rect::new(from.x, bottom, from.w, from.y + from.h - bottom),
        Rect::new(from.x, top, left - from.x, bottom - top),
        Rect::new(right, top, from.x + from.w - right, bottom - top),
    ]
    .into_iter()
    .filter(|r| !r.is_empty())
    .collect()
}

/// The parts of the screen that show Vizier. `windows` is front to back, `true` for Vizier's own.
pub fn own_regions(windows: &[(Rect, bool)]) -> Vec<Rect> {
    let mut shown = vec![];
    for (i, (rect, own)) in windows.iter().enumerate() {
        if !own {
            continue;
        }
        let mut left = vec![*rect];
        for (above, _) in windows[..i].iter().filter(|(_, own)| !own) {
            left = left.into_iter().flat_map(|part| subtract(part, *above)).collect();
        }
        shown.extend(left);
    }
    shown
}

/// Paints `regions` of the desktop grey in `picture`.
pub fn paint_over(picture: &mut Picture, regions: &[Rect]) {
    let area = picture.area;
    if area.is_empty() {
        return;
    }
    let (sx, sy) = (f64::from(picture.width) / f64::from(area.w), f64::from(picture.height) / f64::from(area.h));
    let edge = |v: i32, scale: f64, max: u32| (f64::from(v) * scale).clamp(0.0, f64::from(max));
    for r in regions {
        let x0 = edge(r.x - area.x, sx, picture.width).floor() as usize;
        let x1 = edge(r.x + r.w - area.x, sx, picture.width).ceil() as usize;
        let y0 = edge(r.y - area.y, sy, picture.height).floor() as usize;
        let y1 = edge(r.y + r.h - area.y, sy, picture.height).ceil() as usize;
        for y in y0..y1 {
            let row = y * picture.width as usize * 4;
            for pixel in picture.rgba[row + x0 * 4..row + x1 * 4].as_chunks_mut::<4>().0 {
                pixel.copy_from_slice(&[128, 128, 128, 255]);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_covered_window_of_ours_hides_nothing_of_what_covers_it() {
        let ours = Rect::new(0, 0, 100, 100);
        assert_eq!(own_regions(&[(ours, true)]), vec![ours]);
        assert!(own_regions(&[(Rect::new(-5, -5, 200, 200), false), (ours, true)]).is_empty());
        let shown = own_regions(&[(Rect::new(50, 0, 100, 100), false), (ours, true)]);
        assert_eq!(shown, vec![Rect::new(0, 0, 50, 100)]);
        // A window under ours covers nothing.
        assert_eq!(own_regions(&[(ours, true), (Rect::new(0, 0, 500, 500), false)]), vec![ours]);
        let hole = own_regions(&[(Rect::new(40, 40, 20, 20), false), (ours, true)]);
        assert_eq!(hole.iter().map(|r| r.w * r.h).sum::<i32>(), 100 * 100 - 20 * 20);
    }

    #[test]
    fn our_windows_are_painted_over_in_a_scaled_picture() {
        let mut picture = Picture { width: 4, height: 2, rgba: vec![9; 32], area: Rect::new(-100, 0, 400, 200) };
        paint_over(&mut picture, &[Rect::new(0, 100, 100, 500)]);
        let painted: Vec<usize> = picture.rgba.chunks(4).enumerate().filter(|(_, p)| p[0] == 128).map(|(i, _)| i).collect();
        assert_eq!(painted, vec![5], "only the second pixel of the second row");
    }
}
