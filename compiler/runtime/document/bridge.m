#import "dock.h"

void *nx_desktop_document_new(const char *title, const char *folder) {
  @autoreleasepool {
    // A document owns the application delegate and the command pump.
    if (!NSThread.isMainThread || !title || !folder || NSApp.delegate)
      return NULL;
    [NSApplication sharedApplication];
    NXTextDocument *note = [NXDocumentWindow new];
    if (!note)
      return NULL;
    note.title = [NSString stringWithUTF8String:title];
    NSString *path = [NSString stringWithUTF8String:folder];
    if (!note.title.length || !path.length)
      return NULL;
    note.baseFolder = [NSURL fileURLWithPath:path isDirectory:YES].absoluteURL;
    [note start];
    return (__bridge_retained void *)note;
  }
}

void nx_desktop_document_free(void *handle) {
  @autoreleasepool {
    NXTextDocument *note = (__bridge_transfer NXTextDocument *)handle;
    [note shutdown];
  }
}

int nx_desktop_document_next(void *handle) {
  @autoreleasepool {
    return [(__bridge NXTextDocument *)handle next];
  }
}

int nx_desktop_document_guard(void *handle) {
  @autoreleasepool {
    return [(__bridge NXTextDocument *)handle guard];
  }
}

int nx_desktop_document_prepare(void *handle, int command) {
  @autoreleasepool {
    return [(__bridge NXTextDocument *)handle prepare:command];
  }
}

const char *nx_desktop_document_path(void *handle) { return [(__bridge NXTextDocument *)handle path]; }
const char *nx_desktop_document_content(void *handle) { return [(__bridge NXTextDocument *)handle content]; }

void nx_desktop_document_scalar(void *handle, int scalar) { [(__bridge NXTextDocument *)handle appendScalar:scalar]; }

void nx_desktop_document_finish(void *handle, int command, int error) {
  @autoreleasepool {
    [(__bridge NXTextDocument *)handle finish:command error:error];
  }
}
