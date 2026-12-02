//! Text recognition (Apple's Vision) for scoreboards that aren't seven-segment:
//! printed numbers, LED matrices and video boards.

use objc2::rc::Retained;
use objc2::AllocAnyThread;
use objc2_core_foundation::CFData;
use objc2_core_graphics::{CGBitmapInfo, CGColorRenderingIntent, CGColorSpace, CGDataProvider, CGImage, CGImageAlphaInfo, CGImageByteOrderInfo};
use objc2_foundation::{NSArray, NSDictionary};
use objc2_vision::{VNImageRequestHandler, VNRecognizeTextRequest, VNRequest, VNRequestTextRecognitionLevel};

/// Read the text in a region (fractions of the frame) of a BGRA frame.
pub fn recognize(data: &[u8], width: usize, height: usize, stride: usize, region: (f32, f32, f32, f32)) -> Option<String> {
    let (x0, y0) = ((region.0 * width as f32) as usize, (region.1 * height as f32) as usize);
    let (w, h) = (((region.2 * width as f32) as usize).min(width - x0), ((region.3 * height as f32) as usize).min(height - y0));
    if w < 4 || h < 4 {
        return None;
    }
    let mut crop = Vec::with_capacity(w * h * 4);
    for y in y0..y0 + h {
        crop.extend_from_slice(&data[y * stride + x0 * 4..y * stride + (x0 + w) * 4]);
    }
    unsafe {
        let space = CGColorSpace::new_device_rgb()?;
        let cfdata = CFData::from_bytes(&crop);
        let provider = CGDataProvider::with_cf_data(Some(&cfdata))?;
        let info = CGBitmapInfo(CGImageAlphaInfo::NoneSkipFirst.0 | CGImageByteOrderInfo::Order32Little.0);
        let image = CGImage::new(w, h, 8, 32, w * 4, Some(&space), info, Some(&provider), std::ptr::null(), false, CGColorRenderingIntent::RenderingIntentDefault)?;
        let handler = VNImageRequestHandler::initWithCGImage_options(VNImageRequestHandler::alloc(), &image, &NSDictionary::new());
        let request = VNRecognizeTextRequest::new();
        request.setRecognitionLevel(VNRequestTextRecognitionLevel::Accurate);
        request.setUsesLanguageCorrection(false);
        let as_request: Retained<VNRequest> = Retained::into_super(Retained::into_super(request.clone()));
        handler.performRequests_error(&NSArray::from_retained_slice(&[as_request])).ok()?;
        let results = request.results()?;
        let mut text = String::new();
        for obs in results.iter() {
            if let Some(best) = obs.topCandidates(1).firstObject() {
                if !text.is_empty() {
                    text.push(' ');
                }
                text.push_str(&best.string().to_string());
            }
        }
        Some(text.trim().to_string())
    }
}
