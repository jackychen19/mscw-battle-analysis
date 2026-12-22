//! Text recognition with Apple's Vision framework: on this Mac, offline, part
//! of macOS. Called through the Objective-C runtime, so no extra crate.

use std::ffi::{CStr, c_char, c_void};
use std::sync::Arc;

use battle_core::capture::{Frame, TextBox, TextReader};
use core_graphics::base::{kCGImageAlphaNoneSkipLast, kCGRenderingIntentDefault};
use core_graphics::color_space::CGColorSpace;
use core_graphics::data_provider::CGDataProvider;
use core_graphics::image::{CGImage, CGImageRef};
use objc2::encode::{Encode, Encoding, RefEncode};
use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::{AnyObject, Bool, NSObject};
use objc2::{class, msg_send};

#[link(name = "Vision", kind = "framework")]
unsafe extern "C" {}

/// `VNRequestTextRecognitionLevelAccurate`; the fast level misses these names.
const ACCURATE: isize = 0;

#[repr(C)]
struct CgImage {
    _opaque: [u8; 0],
}

// SAFETY: only ever used behind a pointer, as `CGImageRef` is.
unsafe impl RefEncode for CgImage {
    const ENCODING_REF: Encoding = Encoding::Pointer(&Encoding::Struct("CGImage", &[]));
}

/// `CGRect`.
#[repr(C)]
#[derive(Clone, Copy)]
struct Rect {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

// SAFETY: same layout as CGRect { CGPoint { x, y }, CGSize { width, height } }.
unsafe impl Encode for Rect {
    const ENCODING: Encoding = Encoding::Struct(
        "CGRect",
        &[
            Encoding::Struct("CGPoint", &[Encoding::Double, Encoding::Double]),
            Encoding::Struct("CGSize", &[Encoding::Double, Encoding::Double]),
        ],
    );
}

/// The first read after installing can take over a minute while macOS prepares
/// its model; after that, some 50 ms. Never call it holding a lock.
#[derive(Default)]
pub struct VisionReader;

impl TextReader for VisionReader {
    fn read_text(&mut self, frame: &Frame) -> Result<Vec<TextBox>, String> {
        if frame.width == 0 || frame.height == 0 {
            return Ok(Vec::new());
        }
        let image = cg_image(frame);
        let image: &CGImageRef = &image;
        // A `CGImageRef` reference is the CoreGraphics pointer itself.
        let image = std::ptr::from_ref(image).cast::<CgImage>();
        autoreleasepool(|_| unsafe { recognize(image, f64::from(frame.width), f64::from(frame.height)) })
    }
}

fn cg_image(f: &Frame) -> CGImage {
    let provider = CGDataProvider::from_buffer(Arc::new(f.rgba.clone()));
    CGImage::new(
        f.width as usize,
        f.height as usize,
        8,
        32,
        f.stride,
        &CGColorSpace::create_device_rgb(),
        kCGImageAlphaNoneSkipLast,
        &provider,
        false,
        kCGRenderingIntentDefault,
    )
}

/// SAFETY: `image` must be a live CGImage.
unsafe fn recognize(image: *const CgImage, width: f64, height: f64) -> Result<Vec<TextBox>, String> {
    unsafe {
        let request: Retained<NSObject> = msg_send![class!(VNRecognizeTextRequest), new];
        let _: () = msg_send![&*request, setRecognitionLevel: ACCURATE];
        // Names are read as drawn, not corrected to dictionary words.
        let _: () = msg_send![&*request, setUsesLanguageCorrection: false];

        let options: Retained<NSObject> = msg_send![class!(NSDictionary), new];
        let handler: Retained<NSObject> = {
            let alloc: *mut AnyObject = msg_send![class!(VNImageRequestHandler), alloc];
            let init: *mut NSObject = msg_send![alloc, initWithCGImage: image, options: &*options];
            Retained::from_raw(init).ok_or("no image handler")?
        };
        let requests: Retained<NSObject> = msg_send![class!(NSArray), arrayWithObject: &*request];
        let mut error: *mut AnyObject = std::ptr::null_mut();
        let ok: Bool = msg_send![&*handler, performRequests: &*requests, error: &mut error];
        if !ok.as_bool() {
            let why: *mut AnyObject = if error.is_null() { error } else { msg_send![error, localizedDescription] };
            return Err(format!("text recognition failed: {}", string(why)));
        }

        let results: *mut AnyObject = msg_send![&*request, results];
        if results.is_null() {
            return Ok(Vec::new());
        }
        let count: usize = msg_send![results, count];
        let mut out = Vec::with_capacity(count);
        for i in 0..count {
            let found: *mut AnyObject = msg_send![results, objectAtIndex: i];
            let candidates: *mut AnyObject = msg_send![found, topCandidates: 1usize];
            let best: *mut AnyObject = msg_send![candidates, firstObject];
            if best.is_null() {
                continue;
            }
            let text: *mut AnyObject = msg_send![best, string];
            // Shares of the image, from its bottom-left corner.
            let r: Rect = msg_send![found, boundingBox];
            out.push(TextBox {
                text: string(text),
                x: (r.x * width) as f32,
                y: ((1.0 - r.y - r.h) * height) as f32,
                w: (r.w * width) as f32,
                h: (r.h * height) as f32,
            });
        }
        Ok(out)
    }
}

/// SAFETY: `s` must be null or a live NSString.
unsafe fn string(s: *mut AnyObject) -> String {
    if s.is_null() {
        return String::new();
    }
    let p: *const c_char = unsafe { msg_send![s, UTF8String] };
    if p.cast::<c_void>().is_null() { String::new() } else { unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned() }
}

#[cfg(test)]
mod tests {
    use battle_core::parse::pick_map_name;
    use core_graphics::data_provider::CGDataProviderRef;

    use super::*;

    unsafe extern "C" {
        fn CGImageCreateWithPNGDataProvider(
            provider: *const c_void,
            decode: *const f64,
            interpolate: bool,
            intent: u32,
        ) -> *mut c_void;
    }

    fn load_png(path: &str) -> Frame {
        let path = format!("{}/../fixtures/{path}", env!("CARGO_MANIFEST_DIR"));
        let provider = CGDataProvider::from_buffer(Arc::new(std::fs::read(path).unwrap()));
        let provider = std::ptr::from_ref::<CGDataProviderRef>(&provider).cast();
        // SAFETY: the image is leaked, so the reference stays valid.
        let image: &CGImageRef = unsafe {
            let image = CGImageCreateWithPNGDataProvider(provider, std::ptr::null(), false, 0);
            &*image.cast_const().cast::<[u8; 0]>().cast()
        };
        let (w, h, step) = (image.width(), image.height(), image.bits_per_pixel() / 8);
        let data = image.data();
        let rgba = (0..h)
            .flat_map(|y| data.bytes()[y * image.bytes_per_row()..].chunks(step).take(w))
            .flat_map(|p| [p[0], p[1], p[2], 255])
            .collect();
        Frame { width: w as u32, height: h as u32, stride: w * 4, rgba }
    }

    #[test]
    #[ignore = "macOS may take over a minute to prepare its text model"]
    fn reads_the_map_name_off_a_capture() {
        let boxes = VisionReader.read_text(&load_png("native-04/minimap.png")).unwrap();
        let map = pick_map_name(&boxes).unwrap_or_else(|| panic!("{boxes:?}"));
        assert_eq!((map.area.as_str(), map.name.as_str()), ("Kerning City Subway", "Transfer Area"));
    }

    #[test]
    #[ignore = "macOS may take over a minute to prepare its text model"]
    fn reads_the_meso_total_off_the_inventory() {
        use battle_core::capture::RectPx;
        use battle_core::parse::{inventory_title, meso_region, pick_meso};
        let frame = load_png("native-06/inventory.png");
        let whole = RectPx { x: 0, y: 0, w: frame.width, h: frame.height };
        let boxes = VisionReader.read_text(&frame).unwrap();
        println!("{boxes:?}");
        let title = inventory_title(&[(whole, boxes)]).expect("title");
        let region = meso_region(title, frame.width, frame.height, 2.0);
        let crop = frame.crop(region);
        let text = VisionReader.read_text(&crop).unwrap();
        println!("{text:?}");
        let (total, found) = pick_meso(&text, &crop).expect("total");
        assert_eq!(total, 542_406);
        // Then just its line, as read while the inventory stays open.
        let line = frame.crop(battle_core::parse::meso_line(region, &found));
        let t = std::time::Instant::now();
        let text = VisionReader.read_text(&line).unwrap();
        println!("line {}x{} read in {:?}", line.width, line.height, t.elapsed());
        assert_eq!(pick_meso(&text, &line).map(|(n, _)| n), Some(542_406));
        // Faded, as the game draws a window it isn't using: halfway to dark.
        let mut faded = frame.clone();
        for (i, v) in faded.rgba.iter_mut().enumerate() {
            if i % 4 != 3 {
                *v = (u16::from(*v) * 55 / 100 + 20) as u8;
            }
        }
        let boxes = VisionReader.read_text(&faded).unwrap();
        let title = inventory_title(&[(whole, boxes)]).expect("faded title");
        let crop = faded.crop(meso_region(title, faded.width, faded.height, 2.0));
        let text = VisionReader.read_text(&crop).unwrap();
        println!("faded {text:?}");
        assert_eq!(pick_meso(&text, &crop).map(|(n, _)| n), Some(542_406));
    }
}
