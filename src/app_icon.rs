//! Original application artwork, embedded without build scripts or disk I/O.
//!
//! Native handles are cached for process lifetime: callers must NOT destroy them.
//! A failed parse/native load falls back to Windows' shared application icon.

/// Static exe/window artwork: the GRAY variant (app off before it runs).
pub const ICO_BYTES: &[u8] = include_bytes!("assets/zalo-toast.ico");

/// Four connection-state variants of the same icon-a artwork; only the
/// notification dot colour differs (see src/assets/generate_icon.py).
pub const ICO_GREEN: &[u8] = include_bytes!("assets/zalo-toast-green.ico");
pub const ICO_YELLOW: &[u8] = include_bytes!("assets/zalo-toast-yellow.ico");
pub const ICO_RED: &[u8] = include_bytes!("assets/zalo-toast-red.ico");
pub const ICO_GRAY: &[u8] = include_bytes!("assets/zalo-toast-gray.ico");

/// Icon variant selector kept crate-free so the standalone rustc tests in
/// src/assets/test_icon.py can compile this file alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConnectionIcon {
    Green,
    Yellow,
    Red,
    Gray,
}

impl ConnectionIcon {
    pub const ALL: [ConnectionIcon; 4] = [
        ConnectionIcon::Green,
        ConnectionIcon::Yellow,
        ConnectionIcon::Red,
        ConnectionIcon::Gray,
    ];

    /// Embedded .ico bytes for this variant (all 7 sizes DIB 32-bit).
    pub fn ico(self) -> &'static [u8] {
        match self {
            ConnectionIcon::Green => ICO_GREEN,
            ConnectionIcon::Yellow => ICO_YELLOW,
            ConnectionIcon::Red => ICO_RED,
            ConnectionIcon::Gray => ICO_GRAY,
        }
    }

    /// Dot colours (ring, fill) in RGB for this variant.
    pub fn dot_rgb(self) -> ([u8; 3], [u8; 3]) {
        match self {
            ConnectionIcon::Green => ([18, 84, 45], [52, 199, 89]),
            ConnectionIcon::Yellow => ([52, 28, 100], [255, 194, 73]),
            ConnectionIcon::Red => ([127, 29, 29], [255, 82, 82]),
            ConnectionIcon::Gray => ([55, 65, 81], [160, 170, 185]),
        }
    }
}

/// Decode the closest image of the selected variant at `size`.
pub fn connection_icon_rgba(icon: ConnectionIcon, size: u32) -> Option<IconRgba> {
    decode_rgba(icon.ico(), size)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IconImage<'a> {
    pub width: u32,
    pub height: u32,
    /// Complete DIB resource, suitable for CreateIconFromResourceEx.
    pub resource: &'a [u8],
}

fn u16_at(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?))
}

fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

/// Parse this module's uncompressed 32-bit DIB ICO format defensively.
/// Unsupported (including PNG), malformed, or truncated images return None.
pub fn parse_ico(bytes: &[u8]) -> Option<Vec<IconImage<'_>>> {
    if u16_at(bytes, 0)? != 0 || u16_at(bytes, 2)? != 1 {
        return None;
    }
    let count = usize::from(u16_at(bytes, 4)?);
    let directory_end = 6usize.checked_add(count.checked_mul(16)?)?;
    if count == 0 || directory_end > bytes.len() {
        return None;
    }
    let mut images = Vec::with_capacity(count);
    let mut payload_ranges = Vec::with_capacity(count);
    for index in 0..count {
        let at = 6 + index * 16;
        let width = if bytes[at] == 0 {
            256
        } else {
            u32::from(bytes[at])
        };
        let height = if bytes[at + 1] == 0 {
            256
        } else {
            u32::from(bytes[at + 1])
        };
        if bytes[at + 2] != 0
            || bytes[at + 3] != 0
            || u16_at(bytes, at + 4)? != 1
            || u16_at(bytes, at + 6)? != 32
        {
            return None;
        }
        let len = usize::try_from(u32_at(bytes, at + 8)?).ok()?;
        let offset = usize::try_from(u32_at(bytes, at + 12)?).ok()?;
        if offset < directory_end {
            return None;
        }
        let end = offset.checked_add(len)?;
        let resource = bytes.get(offset..end)?;
        payload_ranges.push((offset, end));
        let xor_len = (width as usize)
            .checked_mul(height as usize)?
            .checked_mul(4)?;
        let mask_len = ((width as usize + 31) / 32 * 4).checked_mul(height as usize)?;
        let required = 40usize.checked_add(xor_len)?.checked_add(mask_len)?;
        if resource.len() < required
            || u32_at(resource, 0)? != 40
            || u32_at(resource, 4)? != width
            || u32_at(resource, 8)? != height * 2
            || u16_at(resource, 12)? != 1
            || u16_at(resource, 14)? != 32
            || u32_at(resource, 16)? != 0
            || u32_at(resource, 32)? != 0
        {
            return None;
        }
        images.push(IconImage {
            width,
            height,
            resource,
        });
    }
    // Sort ranges, not images: directory order remains available to callers.
    payload_ranges.sort_unstable();
    if payload_ranges.windows(2).any(|pair| pair[0].1 > pair[1].0) {
        return None;
    }
    Some(images)
}

/// Prefer the smallest image at least as large as requested; otherwise the largest.
/// Zero requests use the smallest image. Only square images are selected.
pub fn select_image<'a>(images: &[IconImage<'a>], size: u32) -> Option<IconImage<'a>> {
    images
        .iter()
        .filter(|i| i.width == i.height && i.width >= size)
        .min_by_key(|i| i.width)
        .or_else(|| {
            images
                .iter()
                .filter(|i| i.width == i.height)
                .max_by_key(|i| i.width)
        })
        .copied()
}

/// Renderer-neutral, top-down straight-alpha RGBA; no egui dependency required.
#[derive(Debug, PartialEq, Eq)]
pub struct IconRgba {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// Decode the closest embedded image for window frameworks accepting RGBA pixels.
/// None means the framework should keep its default icon.
pub fn window_icon_rgba(size: u32) -> Option<IconRgba> {
    decode_rgba(ICO_BYTES, size)
}

/// Decode `bytes` (this module's ICO format) to top-down straight-alpha RGBA.
fn decode_rgba(bytes: &[u8], size: u32) -> Option<IconRgba> {
    let images = parse_ico(bytes)?;
    let image = select_image(&images, size)?;
    let stride = image.width as usize * 4;
    let mask_stride = (image.width as usize + 31) / 32 * 4;
    let mask_start = 40 + stride * image.height as usize;
    let mut rgba = Vec::with_capacity(stride * image.height as usize);
    for y in (0..image.height as usize).rev() {
        for x in 0..image.width as usize {
            let at = 40 + y * stride + x * 4;
            let pixel = &image.resource[at..at + 4];
            let masked =
                image.resource[mask_start + y * mask_stride + x / 8] & (0x80 >> (x % 8)) != 0;
            rgba.extend_from_slice(&[
                pixel[2],
                pixel[1],
                pixel[0],
                if masked { 0 } else { pixel[3] },
            ]);
        }
    }
    Some(IconRgba {
        width: image.width,
        height: image.height,
        rgba,
    })
}

#[cfg(windows)]
mod native {
    use super::*;
    use std::ptr::null_mut;
    use std::sync::OnceLock;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateIconFromResourceEx, LoadIconW, HICON, IDI_APPLICATION, LR_DEFAULTCOLOR,
    };

    // Integers store stable OS handles without asserting Send/Sync for raw pointers.
    static SMALL: OnceLock<usize> = OnceLock::new();

    fn create(size: u32) -> HICON {
        if let Some(image) = parse_ico(ICO_BYTES).and_then(|images| select_image(&images, size)) {
            // The resource is immutable and remains embedded for process lifetime.
            let handle = unsafe {
                CreateIconFromResourceEx(
                    image.resource.as_ptr(),
                    image.resource.len() as u32,
                    1,
                    0x0003_0000,
                    size as i32,
                    size as i32,
                    LR_DEFAULTCOLOR,
                )
            };
            if !handle.is_null() {
                return handle;
            }
        }
        // This is a shared system handle; failure (null) is also safe to pass as
        // an optional icon and must never prevent the app starting.
        unsafe { LoadIconW(null_mut(), IDI_APPLICATION) }
    }

    /// Process-lifetime borrowed tray HICON. Do not call DestroyIcon on it.
    pub fn tray_icon() -> HICON {
        *SMALL.get_or_init(|| create(16) as usize) as HICON
    }
}

#[cfg(windows)]
pub use native::tray_icon;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_directory_has_all_required_sizes() {
        let images = parse_ico(ICO_BYTES).unwrap();
        assert_eq!(
            images
                .iter()
                .map(|i| (i.width, i.height, i.resource.len()))
                .collect::<Vec<_>>(),
            vec![
                (16, 16, 1128),
                (24, 24, 2440),
                (32, 32, 4264),
                (48, 48, 9640),
                (64, 64, 16936),
                (128, 128, 67624),
                (256, 256, 270376)
            ]
        );
    }

    #[test]
    fn selects_exact_larger_and_largest_images() {
        let images = parse_ico(ICO_BYTES).unwrap();
        for (request, expected) in [(0, 16), (16, 16), (20, 24), (24, 24), (25, 32), (33, 48), (50, 64), (64, 64), (65, 128), (128, 128), (129, 256), (512, 256)] {
            assert_eq!(select_image(&images, request).unwrap().width, expected);
        }
        assert!(select_image(&[], 16).is_none());
    }

    #[test]
    fn rejects_short_or_invalid_headers() {
        for len in 0..70 {
            assert!(parse_ico(&ICO_BYTES[..len]).is_none());
        }
        for (at, value) in [(0, 1), (2, 2), (4, 0), (8, 1), (9, 1), (12, 24)] {
            let mut bytes = ICO_BYTES.to_vec();
            bytes[at] = value;
            assert!(parse_ico(&bytes).is_none(), "accepted invalid byte {at}");
        }
    }

    #[test]
    fn rejects_truncated_payload_and_directory_overlap() {
        assert!(parse_ico(&ICO_BYTES[..ICO_BYTES.len() - 1]).is_none());
        let mut bytes = ICO_BYTES.to_vec();
        bytes[18..22].copy_from_slice(&6u32.to_le_bytes());
        assert!(parse_ico(&bytes).is_none());
        bytes[18..22].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(parse_ico(&bytes).is_none());
    }

    #[test]
    fn rejects_mutually_overlapping_payloads_with_valid_dib_metadata() {
        // Three valid 1x1 DIBs, deliberately out of offset order in the directory.
        // Each needs 40 header + 4 XOR + 4 AND bytes; touching ranges are valid.
        let mut valid = vec![0u8; 198];
        valid[2..4].copy_from_slice(&1u16.to_le_bytes());
        valid[4..6].copy_from_slice(&3u16.to_le_bytes());
        for (index, offset) in [54usize, 150, 102].into_iter().enumerate() {
            let at = 6 + index * 16;
            valid[at] = 1;
            valid[at + 1] = 1;
            valid[at + 4..at + 6].copy_from_slice(&1u16.to_le_bytes());
            valid[at + 6..at + 8].copy_from_slice(&32u16.to_le_bytes());
            valid[at + 8..at + 12].copy_from_slice(&48u32.to_le_bytes());
            valid[at + 12..at + 16].copy_from_slice(&(offset as u32).to_le_bytes());
            valid[offset..offset + 4].copy_from_slice(&40u32.to_le_bytes());
            valid[offset + 4..offset + 8].copy_from_slice(&1u32.to_le_bytes());
            valid[offset + 8..offset + 12].copy_from_slice(&2u32.to_le_bytes());
            valid[offset + 12..offset + 14].copy_from_slice(&1u16.to_le_bytes());
            valid[offset + 14..offset + 16].copy_from_slice(&32u16.to_le_bytes());
        }
        let images = parse_ico(&valid).expect("adjacent, unordered payloads are valid");
        assert_eq!(images.len(), 3);
        assert_eq!(images[1].resource.as_ptr(), valid[150..].as_ptr());

        // Overlap through trailing payload bytes leaves every DIB header valid.
        // Cover non-neighbor directory entries, reverse order, containment, aliasing.
        for (field, value) in [(14usize, 72u32), (46, 72), (14, 144), (50, 54)] {
            let mut bytes = valid.clone();
            bytes[field..field + 4].copy_from_slice(&value.to_le_bytes());
            for index in 0..3 {
                let at = 6 + index * 16;
                let mut single = bytes.clone();
                single.copy_within(at..at + 16, 6);
                single[4..6].copy_from_slice(&1u16.to_le_bytes());
                assert!(
                    parse_ico(&single).is_some(),
                    "payload {index} must be valid alone (field {field}, value {value})"
                );
            }
            assert!(
                parse_ico(&bytes).is_none(),
                "accepted mutual overlap (field {field}, value {value})"
            );
        }
    }

    #[test]
    fn rejects_compressed_or_mismatched_dib() {
        let offset = u32_at(ICO_BYTES, 18).unwrap() as usize;
        for (field, value) in [(0, 124), (4, 32), (8, 16), (16, 1), (32, 1)] {
            let mut bytes = ICO_BYTES.to_vec();
            bytes[offset + field..offset + field + 4]
                .copy_from_slice(&(value as u32).to_le_bytes());
            assert!(parse_ico(&bytes).is_none());
        }
    }

    #[test]
    fn rgba_is_top_down_with_transparency_and_original_colors() {
        for size in [16, 32, 48, 256] {
            let image = window_icon_rgba(size).unwrap();
            // Static ICO is the GRAY variant; compare via the yellow variant too.
            assert_eq!((image.width, image.height), (size, size));
            assert_eq!(image.rgba.len(), (size * size * 4) as usize);
            assert_eq!(image.rgba[3], 0);
            assert!(image
                .rgba
                .chunks_exact(4)
                .any(|p| p == [255, 255, 255, 255]));
            assert!(image.rgba.chunks_exact(4).any(|p| p == [160, 170, 185, 255]));
            let yellow = connection_icon_rgba(ConnectionIcon::Yellow, size).unwrap();
            assert!(yellow.rgba.chunks_exact(4).any(|p| p == [255, 194, 73, 255]));
            let at = ((size / 5 * size + size * 4 / 5) * 4) as usize;
            assert!(
                image.rgba[at] > 150,
                "notification dot should be near the top right"
            );
        }
    }

    #[test]
    fn each_connection_variant_parses_all_sizes_and_has_its_dot_color() {
        for icon in ConnectionIcon::ALL {
            let images = parse_ico(icon.ico()).unwrap();
            assert_eq!(
                images.iter().map(|i| i.width).collect::<Vec<_>>(),
                vec![16, 24, 32, 48, 64, 128, 256],
                "{icon:?}"
            );
            let (ring, fill) = icon.dot_rgb();
            for size in [16, 24, 32, 48, 64, 128, 256] {
                let image = connection_icon_rgba(icon, size).unwrap();
                assert_eq!((image.width, image.height), (size, size));
                let pixels = || image.rgba.chunks_exact(4);
                // Fill and ring are present (antialiased dot may blend, but
                // the pure fill colour appears at 16px and up).
                if size >= 24 {
                    assert!(
                        pixels().any(|p| p[..3] == fill[..]),
                        "{icon:?} {size}px fill {fill:?}"
                    );
                }
                assert!(
                    pixels().any(|p| {
                        (p[0] as i32 - ring[0] as i32).abs() <= 20
                            && (p[1] as i32 - ring[1] as i32).abs() <= 20
                            && (p[2] as i32 - ring[2] as i32).abs() <= 20
                    }),
                    "{icon:?} {size}px ring {ring:?}"
                );
                // The white Z stays identical across variants at every size.
                assert!(pixels().any(|p| p == [255, 255, 255, 255]));
            }
        }
        // Variants differ from each other (icon changes with state).
        for pair in ConnectionIcon::ALL.windows(2) {
            assert_ne!(
                connection_icon_rgba(pair[0], 16).unwrap().rgba,
                connection_icon_rgba(pair[1], 16).unwrap().rgba,
                "{:?} vs {:?}",
                pair[0],
                pair[1]
            );
            assert_ne!(
                connection_icon_rgba(pair[0], 32).unwrap().rgba,
                connection_icon_rgba(pair[1], 32).unwrap().rgba
            );
        }
    }

    #[test]
    fn static_ico_is_the_gray_variant() {
        assert_eq!(ICO_BYTES, ICO_GRAY);
        assert_eq!(parse_ico(ICO_BYTES).unwrap().len(), 7);
    }
}
