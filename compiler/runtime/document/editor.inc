// Share the single-line adapter's input implementation in desktop.o.
#import "editor.h"
#import "../naxus_desktop_multiline.h"

@interface NXDocumentInput : NXMultilineInput <NXDocumentEditing>
@end

@implementation NXDocumentInput
// AppKit can refresh the editor again after a pane has restored its offset.
- (void)viewDidChangeBackingProperties {
  BOOL browsing = self.layoutText.browsing;
  self.layoutText.browsing = YES;
  [super viewDidChangeBackingProperties];
  self.layoutText.browsing = browsing;
}
- (NSRange)selectedRange { return [super selectedRange]; }
- (NSString *)string {
  return self.stringValue;
}
- (void)setString:(NSString *)text {
  [self applyModel:text];
}
- (void)setSelectedRange:(NSRange)range {
  [self.row.buffer move:range.location extend:NO];
  [self.row.buffer move:NSMaxRange(range) extend:YES];
  [self refresh];
}
- (CGFloat)documentOffset {
  return self.row.buffer.scroll;
}
- (void)setDocumentOffset:(CGFloat)y {
  // Focus changes normally reveal the caret. Restore the user's viewport
  // even when they scrolled away from the selection before detaching.
  self.layoutText.browsing = YES;
  self.row.buffer.scroll = y;
  [self refresh];
  self.layoutText.browsing = NO;
}
@end

NXDocumentEditor *nxNewDocumentEditor(void) {
  return [[NXDocumentInput alloc] initWithFrame:NSMakeRect(0, 0, 500, 300)];
}
