#import "directory.h"
#import "window.h"
#import "rows.h"

BOOL nxFileRowPixels(NSRect rect, NSInteger count, int scale, int *start, int *end);

@interface NXFileRows : NXFileList
@property(copy) void (^openFile)(NSString *);
@end

@interface NXDocumentBrowser : NXTextDocument
@property(readonly) NXFileRows *rows;
@property(readonly) NSURL *folder;
@property(readonly) NXDirectory *directory;
@property(readonly) NSTextField *summary;
@property(readonly) NSUInteger received;
- (ReadNames)reader;
- (void)update:(NSArray<NSString *> *)names;
@end

// Commands from the sidebar share the document controller's IME guard.
@interface NXTextDocument (Commands)
- (void)enqueue:(Command)command;
@end
