@import AppKit;

enum { RowHeight = 28 };
@interface NXFileList : NSView
@property NSInteger count, selected;
@property(copy) NSArray<NSString *> *names;
- (void)refresh;
- (void)disconnect;
@end
