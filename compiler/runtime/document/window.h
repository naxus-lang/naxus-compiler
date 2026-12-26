@import AppKit;

// Values shared with main.nx. Only the Naxus loop advances a command.
typedef enum { Open = 1, Save, SaveAs, Close } Command;
typedef enum { Cancel, SaveFirst, Discard } Decision;

#import "editor.h"

@interface NXTextDocument : NSObject <NSApplicationDelegate, NSWindowDelegate>
@property(copy) NSString *title;
@property(copy) NSURL *baseFolder;
@property(readonly) NSWindow *window;
@property(readonly) NXDocumentEditor *editor;
@property(readonly) NSURL *document;
@property(readonly) NSTextField *status;
@property(readonly) Command pending;
- (void)start;
- (void)shutdown;
- (void)waitForCommand;
- (void)request:(id)sender;
- (Command)next;
- (Decision)confirm;
- (Decision)guard;
- (NSURL *)choose:(Command)command;
- (BOOL)prepare:(Command)command;
- (const char *)path;
- (const char *)content;
- (void)appendScalar:(int)scalar;
- (void)finish:(Command)command error:(int)error;
@end
