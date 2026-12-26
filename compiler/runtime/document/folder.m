#import "folder.h"

// An AppKit viewport can extend past the first or last file. Intersect in
// pixels, before choosing the backing height or deriving a texture index.
BOOL nxFileRowPixels(NSRect rect, NSInteger count, int scale, int *start, int *end) {
  if (count <= 0 || NSIsEmptyRect(rect) || round(NSWidth(rect) * scale) <= 0)
    return NO;
  CGFloat top = MAX(0, floor(NSMinY(rect) * scale));
  CGFloat bottom = MIN((CGFloat)count * RowHeight * scale, ceil(NSMaxY(rect) * scale));
  if (top >= bottom || bottom > INT_MAX - RowHeight * scale)
    return NO;
  *start = (int)top;
  *end = (int)bottom;
  return YES;
}

@implementation NXFileRows {
  NSString *_pressed;
}

- (NSString *)nameAt:(NSEvent *)event {
  NSPoint point = [self convertPoint:event.locationInWindow fromView:nil];
  if (!NSPointInRect(point, self.visibleRect))
    return nil;
  NSInteger index = floor(point.y / RowHeight);
  return index >= 0 && index < self.count ? self.names[index] : nil;
}

- (void)mouseDown:(NSEvent *)event {
  _pressed = [self nameAt:event];
}

- (void)mouseUp:(NSEvent *)event {
  NSString *name = _pressed;
  _pressed = nil;
  if (_openFile && [name isEqual:[self nameAt:event]])
    _openFile(name);
}

- (void)disconnect {
  _pressed = nil;
  _openFile = nil;
  [super disconnect];
}
@end

@implementation NXDocumentBrowser {
  NSScrollView *_list;
  NSURL *_requested;
  BOOL _placing;
}

- (ReadNames)reader {
  return ^NSArray *(NSURL *url) {
    return nxReadTextNames(url);
  };
}

- (void)start {
  [super start];
  _folder = self.baseFolder;
  NSWindow *window = self.window;
  NSView *right = window.contentView;
  CGFloat width = 246;
  NSSize size = NSMakeSize(966, 568);
  NSView *root = [[NSView alloc] initWithFrame:NSMakeRect(0, 0, size.width, size.height)];
  window.contentView = root;
  window.contentMinSize = NSMakeSize(480 + width, 290);
  [window setContentSize:size];
  right.frame = NSMakeRect(width, 0, size.width - width, size.height);
  right.autoresizingMask = NSViewWidthSizable | NSViewHeightSizable;
  [root addSubview:right];

  NSTextField *heading = [NSTextField labelWithString:@"ファイル一覧"];
  heading.font = [NSFont boldSystemFontOfSize:14];
  heading.frame = NSMakeRect(16, size.height - 34, 130, 20);
  heading.autoresizingMask = NSViewMinYMargin;
  [root addSubview:heading];
  NSButton *refresh = [NSButton buttonWithTitle:@"更新" target:self action:@selector(rescan:)];
  refresh.frame = NSMakeRect(width - 80, size.height - 40, 72, 32);
  refresh.autoresizingMask = NSViewMinYMargin;
  [root addSubview:refresh];

  _summary = [NSTextField labelWithString:@"読み込み中…"];
  _summary.frame = NSMakeRect(14, 8, width - 24, 18);
  _summary.font = [NSFont systemFontOfSize:12];
  _summary.textColor = NSColor.secondaryLabelColor;
  [root addSubview:_summary];
  _list = [[NSScrollView alloc] initWithFrame:NSMakeRect(0, 35, width - 1, size.height - 84)];
  _list.autoresizingMask = NSViewHeightSizable;
  _list.hasVerticalScroller = YES;
  _list.verticalScrollElasticity = NSScrollElasticityNone;
  _list.drawsBackground = NO;
  _rows = [[NXFileRows alloc] initWithFrame:NSMakeRect(0, 0, width - 1, 0)];
  _rows.accessibilityLabel = @"テキストファイル一覧";
  _rows.names = @[];
  _rows.hidden = YES;
  _list.documentView = _rows;
  [root addSubview:_list];
  NSBox *divider = [[NSBox alloc] initWithFrame:NSMakeRect(width - 1, 0, 1, size.height)];
  divider.boxType = NSBoxSeparator;
  divider.autoresizingMask = NSViewHeightSizable;
  [root addSubview:divider];
  _list.contentView.postsBoundsChangedNotifications = YES;
  [NSNotificationCenter.defaultCenter addObserver:self
                                         selector:@selector(scrolled:)
                                             name:NSViewBoundsDidChangeNotification
                                           object:_list.contentView];
  [window center];
  [window makeFirstResponder:self.editor];

  __weak NXDocumentBrowser *owner = self;
  _rows.openFile = ^(NSString *name) {
    [owner selectFile:name];
  };
  _directory = [[NXDirectory alloc] initWithFolder:_folder
                                            reader:self.reader
                                           receive:^(NSArray *names) {
                                             [owner update:names];
                                           }];
  [_directory start];
}

- (void)rescan:(id)sender {
  [_directory refresh];
}

- (void)selectFile:(NSString *)name {
  if (self.pending)
    return;
  NSURL *target = [_folder URLByAppendingPathComponent:name isDirectory:NO];
  if ([target isEqual:self.document])
    return;
  // The same guard and save-before-open path as the standard Open menu.
  [self enqueue:Open];
  if (self.pending == Open)
    _requested = target;
}

- (Command)next {
  // The previous choice may have ended at Cancel or a failed save.
  _requested = nil;
  return [super next];
}

- (NSURL *)choose:(Command)command {
  if (command == Open && _requested)
    return _requested;
  return [super choose:command];
}

- (void)finish:(Command)command error:(int)error {
  [super finish:command error:error];
  [self highlightDocument];
  if (command != Open && !error)
    [_directory refresh];
}

- (void)highlightDocument {
  NSInteger current = -1;
  if ([self.document.URLByDeletingLastPathComponent.path isEqual:_folder.path]) {
    NSUInteger index = [_rows.names indexOfObject:self.document.lastPathComponent];
    if (index != NSNotFound)
      current = (NSInteger)index;
  }
  if (_rows.selected != current) {
    _rows.selected = current;
    if (!_placing)
      [_rows refresh];
  }
}

- (void)update:(NSArray<NSString *> *)names {
  if (!names) {
    _summary.stringValue = @"一覧を取得できません。再試行中";
    return;
  }
  _received++;
  _summary.stringValue = [NSString stringWithFormat:@"%lu 件   ·   更新 %lu 回", names.count, _received];
  if ([_rows.names isEqualToArray:names])
    return;
  // Preserve the first visible file, including its fractional scroll offset.
  NSClipView *clip = _list.contentView;
  CGFloat y = NSMinY(clip.bounds);
  NSInteger top = floor(y / RowHeight);
  if (y > 0 && top >= 0 && top < _rows.count) {
    NSUInteger next = [names indexOfObject:_rows.names[top]];
    if (next != NSNotFound)
      y += ((NSInteger)next - top) * RowHeight;
  }
  _placing = YES;
  _rows.names = names;
  _rows.count = names.count;
  _rows.hidden = !names.count;
  [self highlightDocument];
  [self resizeList];
  [clip scrollToPoint:NSMakePoint(0, MAX(0, MIN(y, NSHeight(_rows.frame) - NSHeight(clip.bounds))))];
  [_list reflectScrolledClipView:clip];
  _placing = NO;
  [_rows refresh];
}

- (void)resizeList {
  [_list tile];
  _rows.frame = NSMakeRect(0, 0, _list.contentSize.width, _rows.count * RowHeight);
  [_list tile];
  [_rows setFrameSize:NSMakeSize(_list.contentSize.width, NSHeight(_rows.frame))];
}

- (void)windowDidResize:(NSNotification *)notification {
  if (!_list || _placing)
    return;
  _placing = YES;
  [self resizeList];
  _placing = NO;
  [_rows refresh];
}

- (void)scrolled:(NSNotification *)notification {
  if (!_placing)
    [_rows refresh];
}

- (void)windowDidChangeBackingProperties:(NSNotification *)notification {
  [_rows refresh];
}

- (void)shutdown {
  [_directory stop];
  [_rows disconnect];
  [super shutdown];
}
@end
