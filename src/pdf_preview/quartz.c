#include <stdbool.h>
#include <CoreGraphics/CoreGraphics.h>

CGPDFDocumentRef rustpdf_open(const UInt8 *path, CFIndex length) {
    CFURLRef url = CFURLCreateFromFileSystemRepresentation(NULL, path, length, false);
    if (!url) return NULL;
    CGPDFDocumentRef doc = CGPDFDocumentCreateWithURL(url);
    CFRelease(url);
    return doc;
}

CGPDFDocumentRef rustpdf_open_data(const UInt8 *bytes, CFIndex length) {
    CFDataRef data = CFDataCreate(NULL, bytes, length);
    if (!data) return NULL;
    CGDataProviderRef source = CGDataProviderCreateWithCFData(data);
    CFRelease(data);
    if (!source) return NULL;
    CGPDFDocumentRef doc = CGPDFDocumentCreateWithProvider(source);
    CGDataProviderRelease(source);
    return doc;
}

int rustpdf_size(CGPDFDocumentRef doc, size_t number, double *width, double *height) {
    CGPDFPageRef page = CGPDFDocumentGetPage(doc, number);
    if (!page) return 0;
    CGRect box = CGPDFPageGetBoxRect(page, kCGPDFCropBox);
    bool swap = CGPDFPageGetRotationAngle(page) % 180 != 0;
    *width = swap ? box.size.height : box.size.width;
    *height = swap ? box.size.width : box.size.height;
    return 1;
}

int rustpdf_draw(CGPDFDocumentRef doc, size_t number, size_t w, size_t h, UInt8 *pixels) {
    CGPDFPageRef page = CGPDFDocumentGetPage(doc, number);
    if (!page) return 0;
    CGColorSpaceRef rgb = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
    if (!rgb) return 0;
    CGContextRef ctx = CGBitmapContextCreate(pixels, w, h, 8, w * 4, rgb,
        kCGBitmapByteOrder32Big | kCGImageAlphaPremultipliedLast);
    CGColorSpaceRelease(rgb);
    if (!ctx) return 0;
    // Quartz centers smaller PDFs without upscaling. Scale the bitmap CTM
    // explicitly and let Quartz handle crop offsets and intrinsic rotation.
    double width, height;
    if (!rustpdf_size(doc, number, &width, &height) || width <= 0 || height <= 0) {
        CGContextRelease(ctx);
        return 0;
    }
    CGContextScaleCTM(ctx, w / width, h / height);
    CGRect bounds = CGRectMake(0, 0, width, height);
    CGContextConcatCTM(ctx, CGPDFPageGetDrawingTransform(page, kCGPDFCropBox, bounds, 0, true));
    CGContextDrawPDFPage(ctx, page);
    CGContextRelease(ctx);
    return 1;
}
