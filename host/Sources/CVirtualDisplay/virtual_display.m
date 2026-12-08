#import <CoreGraphics/CoreGraphics.h>
#import <Foundation/Foundation.h>
#import "uulan_virtual_display.h"

// What the private classes respond to (CoreGraphics, macOS 11+). Only for typing the messages:
// the classes themselves come from NSClassFromString.
@interface CGVirtualDisplayDescriptor : NSObject
@property (copy) NSString *name;
@property unsigned int maxPixelsWide;
@property unsigned int maxPixelsHigh;
@property CGSize sizeInMillimeters;
@property unsigned int serialNum;
@property unsigned int productID;
@property unsigned int vendorID;
@property CGPoint redPrimary;
@property CGPoint greenPrimary;
@property CGPoint bluePrimary;
@property CGPoint whitePoint;
- (void)setDispatchQueue:(dispatch_queue_t)queue;
@end

@interface CGVirtualDisplayMode : NSObject
- (instancetype)initWithWidth:(unsigned int)width height:(unsigned int)height refreshRate:(double)refreshRate;
@end

@interface CGVirtualDisplaySettings : NSObject
@property (copy) NSArray *modes;
@property unsigned int hiDPI;
@end

@interface CGVirtualDisplay : NSObject
@property (readonly) CGDirectDisplayID displayID;
- (instancetype)initWithDescriptor:(CGVirtualDisplayDescriptor *)descriptor;
- (BOOL)applySettings:(CGVirtualDisplaySettings *)settings;
@end

void *uulan_vd_create(const char *name, uint32_t pixel_w, uint32_t pixel_h, bool hidpi, uint32_t hz,
                      uint32_t vendor, uint32_t serial, uint32_t *display_id) {
    @autoreleasepool {
        Class descClass = NSClassFromString(@"CGVirtualDisplayDescriptor");
        Class modeClass = NSClassFromString(@"CGVirtualDisplayMode");
        Class settingsClass = NSClassFromString(@"CGVirtualDisplaySettings");
        Class displayClass = NSClassFromString(@"CGVirtualDisplay");
        if (!descClass || !modeClass || !settingsClass || !displayClass || pixel_w < 2 || pixel_h < 2) return NULL;

        static dispatch_queue_t queue;
        static dispatch_once_t once;
        dispatch_once(&once, ^{ queue = dispatch_queue_create("uulan.virtual-display", DISPATCH_QUEUE_SERIAL); });

        CGVirtualDisplayDescriptor *d = [[descClass alloc] init];
        [d setDispatchQueue:queue];
        d.name = [NSString stringWithUTF8String:name] ?: @"uulan";
        d.maxPixelsWide = pixel_w;
        d.maxPixelsHigh = pixel_h;
        // A plausible panel: ~110 ppi at 1x, ~220 ppi for HiDPI.
        double mmPerPixel = 25.4 / (hidpi ? 220.0 : 110.0);
        d.sizeInMillimeters = CGSizeMake(pixel_w * mmPerPixel, pixel_h * mmPerPixel);
        d.vendorID = vendor;
        d.productID = 1;
        d.serialNum = serial;
        // sRGB primaries, D65.
        d.redPrimary = CGPointMake(0.64, 0.33);
        d.greenPrimary = CGPointMake(0.30, 0.60);
        d.bluePrimary = CGPointMake(0.15, 0.06);
        d.whitePoint = CGPointMake(0.3127, 0.3290);

        CGVirtualDisplay *display = [[displayClass alloc] initWithDescriptor:d];
        if (!display || display.displayID == 0) return NULL;

        // Only the mode wanted (macOS adds its scaled variants), so it's the one the display starts
        // in: a process that has used CoreGraphics before may never see this display's modes, so
        // it can't pick one afterwards. With hiDPI the size is in points, backed by twice that.
        NSMutableArray *modes = [NSMutableArray array];
        uint32_t w = hidpi ? pixel_w / 2 : pixel_w, h = hidpi ? pixel_h / 2 : pixel_h;
        [modes addObject:[[modeClass alloc] initWithWidth:w height:h refreshRate:hz]];
        CGVirtualDisplaySettings *s = [[settingsClass alloc] init];
        s.modes = modes;
        s.hiDPI = hidpi ? 1 : 0;
        if (![display applySettings:s]) return NULL;

        *display_id = display.displayID;
        return (__bridge_retained void *)display;
    }
}

void uulan_vd_destroy(void *handle) {
    if (!handle) return;
    @autoreleasepool {
        CGVirtualDisplay *display = (__bridge_transfer CGVirtualDisplay *)handle;
        (void)display;
    }
}
