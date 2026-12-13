//! Pure, platform-independent geometry for the single-surface image viewer.
//!
//! All coordinates are logical pixels in the window's content area. The image
//! rectangle is `(left, top, width, height)`, not corner coordinates.

const PADDING: f64 = 12.0;

fn positive(value: f32) -> Option<f64> {
    if value.is_finite() && value > 0.0 {
        Some(f64::from(value))
    } else {
        None
    }
}

/// Choose an aspect-aware initial content size, capped at 85% of the viewport
/// and 1100 x 800. Normal images retain their aspect ratio; extreme aspect
/// ratios get a minimum usable window (240 x 180, subject to the caps) and
/// letterbox instead. Small images may be enlarged to that minimum.
///
/// Invalid image dimensions use a 640 x 480 fallback. Invalid viewport
/// dimensions independently fall back to 1280 x 960. Computation uses f64 so
/// even finite f32 extremes cannot overflow intermediate dimensions.
pub fn window_size(image: (f32, f32), viewport: (f32, f32)) -> (f32, f32) {
    let (iw, ih) = match (positive(image.0), positive(image.1)) {
        (Some(w), Some(h)) => (w, h),
        _ => (640.0, 480.0),
    };
    let max_w = (positive(viewport.0).unwrap_or(1280.0) * 0.85).min(1100.0);
    let max_h = (positive(viewport.1).unwrap_or(960.0) * 0.85).min(800.0);
    let min_w = 240.0_f64.min(max_w);
    let min_h = 180.0_f64.min(max_h);
    let minimum_scale = (min_w / iw).max(min_h / ih);
    let maximum_scale = (max_w / iw).min(max_h / ih);
    let scale = 1.0_f64.max(minimum_scale).min(maximum_scale);
    (
        (iw * scale).clamp(min_w, max_w) as f32,
        (ih * scale).clamp(min_h, max_h) as f32,
    )
}

/// Fit an image into the current content size, centered with 12px padding.
/// Padding shrinks proportionally for very small windows. Resizing may enlarge
/// the image, but never changes its aspect ratio. Invalid image dimensions or
/// an invalid window produce an empty rectangle (centered where possible).
pub fn image_rect(image: (f32, f32), window: (f32, f32)) -> (f32, f32, f32, f32) {
    let ww = positive(window.0).unwrap_or(0.0);
    let wh = positive(window.1).unwrap_or(0.0);
    let (iw, ih) = match (positive(image.0), positive(image.1)) {
        (Some(w), Some(h)) if ww > 0.0 && wh > 0.0 => (w, h),
        _ => return ((ww * 0.5) as f32, (wh * 0.5) as f32, 0.0, 0.0),
    };
    let padding = PADDING.min(ww * 0.1).min(wh * 0.1);
    let scale = ((ww - padding * 2.0) / iw).min((wh - padding * 2.0) / ih);
    let w = iw * scale;
    let h = ih * scale;
    (
        ((ww - w) * 0.5) as f32,
        ((wh - h) * 0.5) as f32,
        w as f32,
        h as f32,
    )
}

/// Whether a click is outside the image. All four edges belong to the image,
/// so clicking exactly on an edge does not dismiss it. Empty/invalid rectangles
/// and non-finite points are always outside.
pub fn outside_image(point: (f32, f32), rect: (f32, f32, f32, f32)) -> bool {
    let (x, y, w, h) = rect;
    if !point.0.is_finite()
        || !point.1.is_finite()
        || !x.is_finite()
        || !y.is_finite()
        || positive(w).is_none()
        || positive(h).is_none()
    {
        return true;
    }
    // f64 addition avoids overflow for large but otherwise valid rectangles.
    let px = f64::from(point.0);
    let py = f64::from(point.1);
    px < f64::from(x)
        || py < f64::from(y)
        || px > f64::from(x) + f64::from(w)
        || py > f64::from(y) + f64::from(h)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: f32, b: f32) {
        assert!((a - b).abs() <= 0.002, "{a} != {b}");
    }

    fn assert_fit(image: (f32, f32), window: (f32, f32)) {
        let (x, y, w, h) = image_rect(image, window);
        assert!(x >= 0.0 && y >= 0.0 && w > 0.0 && h > 0.0);
        assert!(x + w <= window.0 + 0.002 && y + h <= window.1 + 0.002);
        near(x + w / 2.0, window.0 / 2.0);
        near(y + h / 2.0, window.1 / 2.0);
        near(w / h, image.0 / image.1);
        let padding = 12.0_f32.min(window.0 * 0.1).min(window.1 * 0.1);
        near(x.min(y), padding);
    }

    #[test]
    fn imgview_a_landscape() {
        let image = (1600.0, 900.0);
        let window = window_size(image, (1920.0, 1080.0));
        near(window.0, 1100.0);
        near(window.0 / window.1, image.0 / image.1);
        assert_fit(image, window);
    }

    #[test]
    fn imgview_a_portrait() {
        let image = (900.0, 1600.0);
        let window = window_size(image, (1920.0, 1080.0));
        near(window.1, 800.0);
        near(window.0 / window.1, image.0 / image.1);
        assert_fit(image, window);
    }

    #[test]
    fn imgview_a_square() {
        let window = window_size((1000.0, 1000.0), (1200.0, 800.0));
        near(window.0, 680.0);
        near(window.1, 680.0);
        assert_fit((1000.0, 1000.0), window);
    }

    #[test]
    fn imgview_a_extreme_ratios_letterbox() {
        for image in [(10000.0, 10.0), (10.0, 10000.0)] {
            let window = window_size(image, (1920.0, 1080.0));
            assert!(window.0 >= 240.0 && window.1 >= 180.0);
            assert!(window.0 <= 1100.0 && window.1 <= 800.0);
            assert_fit(image, window);
        }
    }

    #[test]
    fn imgview_a_resize_center_fit_aspect() {
        for image in [(1600.0, 900.0), (900.0, 1600.0), (400.0, 400.0)] {
            for window in [(960.0, 300.0), (240.0, 700.0), (36.0, 20.0), (1.0, 1.0)] {
                assert_fit(image, window);
            }
        }
    }

    #[test]
    fn imgview_a_small_images_and_viewports() {
        let window = window_size((16.0, 9.0), (1920.0, 1080.0));
        assert!(window.0 >= 240.0 && window.1 >= 180.0);
        near(window.0 / window.1, 16.0 / 9.0);
        assert_fit((16.0, 9.0), window);
        let tiny = window_size((1600.0, 900.0), (100.0, 80.0));
        assert!(tiny.0 <= 85.0 && tiny.1 <= 68.0);
        assert_fit((1600.0, 900.0), tiny);
    }

    #[test]
    fn imgview_a_click_outside_and_boundaries() {
        let rect = (12.0, 24.0, 100.0, 80.0);
        for point in [
            (12.0, 24.0),
            (112.0, 104.0),
            (12.0, 64.0),
            (62.0, 104.0),
            (62.0, 64.0),
        ] {
            assert!(!outside_image(point, rect), "inside: {point:?}");
        }
        for point in [(11.9, 64.0), (112.1, 64.0), (62.0, 23.9), (62.0, 104.1)] {
            assert!(outside_image(point, rect), "outside: {point:?}");
        }
    }

    #[test]
    fn imgview_a_invalid_inputs() {
        for invalid in [0.0, -1.0, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let window = window_size((invalid, 100.0), (invalid, invalid));
            assert!(window.0.is_finite() && window.0 > 0.0);
            assert!(window.1.is_finite() && window.1 > 0.0);
            let rect = image_rect((invalid, 100.0), window);
            assert_eq!((rect.2, rect.3), (0.0, 0.0));
            assert!(outside_image((0.0, 0.0), rect));
            let rect = image_rect((100.0, 100.0), (invalid, 100.0));
            assert_eq!((rect.2, rect.3), (0.0, 0.0));
            if invalid != 0.0 {
                assert!(outside_image((invalid, 1.0), (0.0, 0.0, 10.0, 10.0)));
            }
            assert!(outside_image((1.0, 1.0), (0.0, 0.0, invalid, 10.0)));
        }
    }

    #[test]
    fn imgview_a_finite_extremes_do_not_overflow() {
        for image in [
            (f32::MAX, 1.0),
            (1.0, f32::MAX),
            (f32::MIN_POSITIVE, f32::MIN_POSITIVE),
        ] {
            let window = window_size(image, (f32::MAX, f32::MAX));
            assert!(window.0.is_finite() && window.1.is_finite());
            let (x, y, w, h) = image_rect(image, window);
            assert!([x, y, w, h].iter().all(|v| v.is_finite() && *v >= 0.0));
            assert!(x + w <= window.0 && y + h <= window.1);
        }
    }
}
