#import "folder.h"
#import "../naxus_graphics_macos.h"
@import CoreText;

// Coordinates here are backing pixels to preserve partial first/last rows.
typedef struct {
  __unsafe_unretained NXFileList *list;
  int width, scale;
  uint64_t generation;
} NXRowContext;

static uint64_t rowKey(void *context, int i) {
  NXRowContext *c = context;
  return (c->generation << 1) | (i == c->list.selected);
}

static bool paintRow(void *context, int i, void *pixels, size_t bytes) {
  NXRowContext *c = context;
  int width = c->width, s = c->scale, height = RowHeight * s;
  if (bytes != (size_t)width * height * 4)
    return false;
  CGColorSpaceRef space = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
  CGContextRef ctx = CGBitmapContextCreate(
      pixels, width, height, 8, width * 4, space,
      kCGImageAlphaPremultipliedFirst | kCGBitmapByteOrder32Little);
  CGColorSpaceRelease(space);
  if (!ctx)
    return false;
  CGContextScaleCTM(ctx, s, s);
  BOOL active = i == c->list.selected;
  CGFloat shade = i % 2 ? 0.96 : 1;
  CGContextSetRGBFillColor(ctx, active ? 0.12 : shade, active ? 0.34 : shade,
                           active ? 0.52 : shade, 1);
  CGContextFillRect(ctx, CGRectMake(0, 0, (CGFloat)width / s, RowHeight));
  NSAttributedString *label = [[NSAttributedString alloc]
      initWithString:c->list.names[i]
          attributes:@{NSFontAttributeName : [NSFont systemFontOfSize:14],
                       NSForegroundColorAttributeName : active ? NSColor.whiteColor : NSColor.blackColor}];
  CTLineRef line = CTLineCreateWithAttributedString((__bridge CFAttributedStringRef)label);
  CGContextSetTextPosition(ctx, 10, 9);
  CTLineDraw(line, ctx);
  CFRelease(line);
  CGContextRelease(ctx);
  return true;
}

@implementation NXFileList {
  NXMacGraphics *graphics;
  NSArray *previous;
  uint64_t generation;
}
- (BOOL)isFlipped { return YES; }
- (instancetype)initWithFrame:(NSRect)frame {
  if ((self = [super initWithFrame:frame])) {
    graphics = [NXMacGraphics new];
    self.wantsLayer = YES;
    if (graphics)
      [self.layer addSublayer:graphics.layer];
    _selected = -1;
  }
  return self;
}
- (void)disconnect {
  [graphics stop];
  graphics = nil;
  previous = nil;
}
- (void)refresh {
  NSRect r = self.visibleRect;
  int scale = MAX(1, self.window.backingScaleFactor);
  int y, bottom;
  if (!nxFileRowPixels(r, self.count, scale, &y, &bottom)) {
    graphics.layer.contents = nil;
    return;
  }
  if (previous != self.names) {
    previous = self.names;
    generation++;
  }
  int width = round(NSWidth(r) * scale);
  NXRowContext context = {self, width, scale, generation};
  NXGraphicsFrame frame = {width, bottom - y, 1, y, RowHeight * scale,
                           (int)self.count, &context, rowKey, paintRow};
  [CATransaction begin];
  [CATransaction setDisableActions:YES];
  BOOL ok = [graphics draw:frame];
  graphics.layer.hidden = !ok;
  graphics.layer.contentsScale = scale;
  graphics.layer.frame = CGRectMake(0, (CGFloat)y / scale, (CGFloat)width / scale,
                                    (CGFloat)(bottom - y) / scale);
  [CATransaction commit];
  self.needsDisplay = YES;
}
- (void)drawRect:(NSRect)dirty {
  if (graphics && !graphics.layer.hidden)
    return;
  for (NSInteger i = MAX(0, floor(NSMinY(dirty) / RowHeight));
       i < self.count && i * RowHeight < NSMaxY(dirty); i++) {
    [(i == self.selected ? NSColor.selectedContentBackgroundColor : NSColor.textBackgroundColor) setFill];
    NSRectFill(NSMakeRect(0, i * RowHeight, NSWidth(self.bounds), RowHeight));
    [self.names[i] drawAtPoint:NSMakePoint(10, i * RowHeight + 6)
                withAttributes:@{NSForegroundColorAttributeName : NSColor.labelColor}];
  }
}
@end
