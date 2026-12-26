#import "folder.h"

@interface NXEditorPane : NSView
@property(weak) NXDocumentEditor *editor;
@property CGFloat offset;
- (void)restoreOrigin;
@end

@interface NXDocumentWindow : NXDocumentBrowser
@property(readonly) NSWindow *floating;
@property(readonly) NSView *pane;
@property(readonly) NSButton *primary, *secondary;
@property(readonly) BOOL editorOnLeft;
@end
