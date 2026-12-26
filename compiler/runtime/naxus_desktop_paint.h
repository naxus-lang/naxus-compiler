// macOS rasterization of immutable UI commands into Naxus Graphics bands.
#import "naxus_graphics_macos.h"
enum { NXStripHeight = 32 };
@interface NXStrip : NSObject
@property uint64_t revision;
@property(strong) NSMutableArray<NXPaint *> *commands;
@end
@implementation NXStrip
@end

@interface NXCanvas : NSObject
@property(strong) NXMacGraphics *graphics;
@property(copy) NSArray<NXStrip *> *strips;
@property int stage, width, scale;
@property uint64_t revision;
@end

static NSRect paintRect(NXBox b) {
  return NSMakeRect(b.x, b.y, b.width, b.height);
}

static void rasterCommand(NXPaint *p) {
  NSRect rect = paintRect(p.frame);
  [NSGraphicsContext saveGraphicsState];
  NSRectClip(paintRect(p.clip));
  NSColor *color = rgbColor(@(p.rgb));
  [color set];
  if (p.op == NXFill)
    NSRectFill(rect);
  else if (p.op == NXBorder)
    NSFrameRectWithWidth(rect, 1);
  else {
    NSFont *font = p.bold ? [NSFont boldSystemFontOfSize:p.size] :
                            [NSFont systemFontOfSize:p.size];
    NSMutableParagraphStyle *paragraph = [NSMutableParagraphStyle new];
    if (p.centered) {
      paragraph.alignment = NSTextAlignmentCenter;
      paragraph.lineBreakMode = NSLineBreakByTruncatingTail;
    }
    NSDictionary *attributes = @{NSFontAttributeName:font,
        NSForegroundColorAttributeName:color, NSParagraphStyleAttributeName:paragraph};
    rect = NSInsetRect(rect, 2, 0);
    if (rect.size.width > 0) {
      if (p.centered)
        rect.origin.y += floor((rect.size.height - [p.text sizeWithAttributes:attributes].height) / 2);
      [p.text drawWithRect:rect options:NSStringDrawingUsesLineFragmentOrigin |
           NSStringDrawingUsesFontLeading attributes:attributes];
    }
  }
  [NSGraphicsContext restoreGraphicsState];
}

static uint64_t stripKey(void *context, int index) {
  return ((__bridge NXCanvas *)context).strips[index].revision;
}

static bool paintStrip(void *context, int index, void *pixels, size_t bytes) {
  NXCanvas *canvas = (__bridge NXCanvas *)context;
  size_t width = canvas.width * canvas.scale, height = NXStripHeight * canvas.scale;
  if (bytes != width * height * 4)
    return false;
  CGColorSpaceRef space = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
  CGContextRef bitmap = CGBitmapContextCreate(pixels, width, height, 8, width * 4,
      space, kCGBitmapByteOrder32Little | kCGImageAlphaPremultipliedFirst);
  CGColorSpaceRelease(space);
  if (!bitmap)
    return false;
  // The last strip may extend beyond the bottom of the content area.
  CGContextSetRGBFillColor(bitmap, 1, 1, 1, 1);
  CGContextFillRect(bitmap, CGRectMake(0, 0, width, height));
  CGContextTranslateCTM(bitmap, 0, height);
  CGContextScaleCTM(bitmap, canvas.scale, -canvas.scale);
  CGContextTranslateCTM(bitmap, 0, -index * NXStripHeight);
  [NSGraphicsContext saveGraphicsState];
  NSGraphicsContext.currentContext = [NSGraphicsContext graphicsContextWithCGContext:bitmap flipped:YES];
  for (NXPaint *p in canvas.strips[index].commands)
    rasterCommand(p);
  [NSGraphicsContext restoreGraphicsState];
  CGContextRelease(bitmap);
  return true;
}

@implementation NXCanvas
- (BOOL)present:(NSArray<NXPaint *> *)list size:(NSSize)size scale:(int)scale {
  if (size.width <= 0 || size.height <= 0 || size.width > 16384 || size.height > 16384)
    return NO;
  int count = ceil(size.height / NXStripHeight);
  NSMutableArray<NXStrip *> *next = [NSMutableArray new];
  for (int i = 0; i < count; ++i) {
    NXStrip *strip = [NXStrip new];
    strip.commands = [NSMutableArray new];
    [next addObject:strip];
  }
  for (NXPaint *p in list) {
    int first = floor(p.clip.y / NXStripHeight);
    int end = ceil((p.clip.y + p.clip.height) / NXStripHeight);
    for (int i = MAX(0, first); i < MIN(count, end); ++i)
      [next[i].commands addObject:p];
  }
  for (NSUInteger i = 0; i < next.count; ++i) {
    NXStrip *old = i < _strips.count ? _strips[i] : nil;
    next[i].revision = [old.commands isEqualToArray:next[i].commands] ?
        old.revision : ++_revision;
  }
  _strips = next;
  _width = ceil(size.width);
  _scale = scale;
  NXGraphicsFrame frame = {_width, ceil(size.height), scale, 0, NXStripHeight,
      count, (__bridge void *)self, stripKey, paintStrip};
  return [_graphics draw:frame];
}
@end
