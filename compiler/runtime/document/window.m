#import "dock.h"
@import UniformTypeIdentifiers;
#include <sys/stat.h>
#include <unistd.h>

static BOOL sameVersion(struct stat a, struct stat b) {
  return a.st_ino && a.st_dev == b.st_dev && a.st_ino == b.st_ino && a.st_size == b.st_size &&
         a.st_mtimespec.tv_sec == b.st_mtimespec.tv_sec &&
         a.st_mtimespec.tv_nsec == b.st_mtimespec.tv_nsec;
}

@implementation NXTextDocument {
  NSString *_saved;
  struct stat _version;
  BOOL _bom;

  // Pending data lives until finish. Never use the editor as a read buffer.
  NSURL *_target;
  struct stat _before;
  NSMutableData *_path, *_body, *_incoming;
}

- (instancetype)init {
  if ((self = [super init])) {
    _editor = nxNewDocumentEditor();
    if (!_editor)
      return nil;
  }
  return self;
}

- (BOOL)dirty {
  return ![_saved isEqualToString:_editor.string];
}

- (void)show:(NSString *)message {
  BOOL dirty = self.dirty;
  _window.documentEdited = dirty;
  _window.title =
      [NSString stringWithFormat:@"%@ — %@", _document.lastPathComponent ?: @"名称未設定", self.title];
  _status.stringValue = message ?: (dirty ? @"未保存" : @"変更なし");
}

- (void)textDidChange:(NSNotification *)notification {
  [self show:nil];
}

- (void)enqueue:(Command)command {
  if (_pending || NSApp.modalWindow)
    return;
  if (_editor.hasMarkedText) {
    [self show:@"変換を確定または取り消してから操作してください"];
    return;
  }
  _pending = command;
}

- (void)request:(id)sender {
  [self enqueue:(Command)[sender tag]];
}

- (BOOL)windowShouldClose:(NSWindow *)sender {
  [self enqueue:Close];
  return NO;
}

- (NSApplicationTerminateReply)applicationShouldTerminate:(NSApplication *)sender {
  [self windowShouldClose:_window];
  // A Dock quit request may arrive outside sendEvent:. Wake the waiting loop.
  if (_pending == Close) {
    [NSApp postEvent:[NSEvent otherEventWithType:NSEventTypeApplicationDefined
                                        location:NSZeroPoint
                                   modifierFlags:0
                                       timestamp:0
                                    windowNumber:0
                                         context:nil
                                         subtype:0
                                           data1:0
                                           data2:0]
             atStart:YES];
  }
  return NSTerminateCancel;
}

- (void)waitForCommand {
  while (!_pending) {
    @autoreleasepool {
      NSEvent *event = [NSApp nextEventMatchingMask:NSEventMaskAny
                                          untilDate:NSDate.distantFuture
                                             inMode:NSDefaultRunLoopMode
                                            dequeue:YES];
      if (event)
        [NSApp sendEvent:event];
      [NSApp updateWindows];
    }
  }
}

- (Command)next {
  [self waitForCommand];
  Command command = _pending;
  _pending = 0;
  return command;
}

- (NSMenu *)menu:(NSString *)name {
  NSMenu *menu = [[NSMenu alloc] initWithTitle:name];
  [NSApp.mainMenu addItemWithTitle:name action:NULL keyEquivalent:@""].submenu = menu;
  return menu;
}

- (void)add:(Command)command to:(NSMenu *)menu title:(NSString *)title key:(NSString *)key {
  NSMenuItem *item = [menu addItemWithTitle:title action:@selector(request:) keyEquivalent:key];
  item.target = self;
  item.tag = command;
  if (command == SaveAs)
    item.keyEquivalentModifierMask = NSEventModifierFlagCommand | NSEventModifierFlagShift;
}

- (void)installMenus {
  NSApp.mainMenu = [NSMenu new];
  [self add:Close to:[self menu:self.title] title:[self.title stringByAppendingString:@"を終了"] key:@"q"];
  NSMenu *file = [self menu:@"ファイル"];
  [self add:Open to:file title:@"開く…" key:@"o"];
  [self add:Save to:file title:@"保存" key:@"s"];
  [self add:SaveAs to:file title:@"別名で保存…" key:@"S"];
  [file addItem:NSMenuItem.separatorItem];
  [self add:Close to:file title:@"閉じる" key:@"w"];
  NSMenu *edit = [self menu:@"編集"];
  [edit addItemWithTitle:@"元に戻す" action:@selector(undo:) keyEquivalent:@"z"];
  [edit addItemWithTitle:@"やり直す" action:@selector(redo:) keyEquivalent:@"Z"]
      .keyEquivalentModifierMask = NSEventModifierFlagCommand | NSEventModifierFlagShift;
  [edit addItem:NSMenuItem.separatorItem];
  [edit addItemWithTitle:@"切り取り" action:@selector(cut:) keyEquivalent:@"x"];
  [edit addItemWithTitle:@"コピー" action:@selector(copy:) keyEquivalent:@"c"];
  [edit addItemWithTitle:@"貼り付け" action:@selector(paste:) keyEquivalent:@"v"];
  [edit addItemWithTitle:@"すべてを選択" action:@selector(selectAll:) keyEquivalent:@"a"];
}

- (void)start {
  [NSApp setActivationPolicy:NSApplicationActivationPolicyRegular];
  NSApp.delegate = self;
  [self installMenus];
  [NSApp finishLaunching];
  _window =
      [[NSWindow alloc] initWithContentRect:NSMakeRect(0, 0, 720, 490)
                                  styleMask:NSWindowStyleMaskTitled | NSWindowStyleMaskClosable |
                                            NSWindowStyleMaskMiniaturizable | NSWindowStyleMaskResizable
                                    backing:NSBackingStoreBuffered
                                      defer:NO];
  _window.releasedWhenClosed = NO;
  _window.delegate = self;
  _window.contentMinSize = NSMakeSize(480, 260);
  NSView *root = [[NXEditorPane alloc] initWithFrame:_window.contentView.bounds];
  _window.contentView = root;
  NSStackView *bar = [NSStackView stackViewWithViews:@[]];
  bar.orientation = NSUserInterfaceLayoutOrientationHorizontal;
  bar.spacing = 10;
  for (NSString *label in @[ @"開く…", @"保存", @"別名で保存…" ]) {
    NSButton *button = [NSButton buttonWithTitle:label target:self action:@selector(request:)];
    button.tag = bar.arrangedSubviews.count + Open;
    [bar addArrangedSubview:button];
  }
  _editor.target = self;
  _editor.action = @selector(textDidChange:);
  [_editor setAccessibilityLabel:@"本文"];
  _saved = @"";
  _status = [NSTextField labelWithString:@""];
  _status.textColor = NSColor.secondaryLabelColor;
  NSTextField *format = [NSTextField labelWithString:@"UTF-8   ·   .txt"];
  format.textColor = NSColor.secondaryLabelColor;
  for (NSView *view in @[ bar, _editor, _status, format ]) {
    view.translatesAutoresizingMaskIntoConstraints = NO;
    [root addSubview:view];
  }
  [NSLayoutConstraint activateConstraints:@[
    [bar.leadingAnchor constraintEqualToAnchor:root.leadingAnchor constant:16],
    [bar.topAnchor constraintEqualToAnchor:root.topAnchor constant:10],
    [_editor.topAnchor constraintEqualToAnchor:bar.bottomAnchor constant:10],
    [_editor.leadingAnchor constraintEqualToAnchor:root.leadingAnchor],
    [_editor.trailingAnchor constraintEqualToAnchor:root.trailingAnchor],
    [_editor.bottomAnchor constraintEqualToAnchor:_status.topAnchor constant:-9],
    [_status.leadingAnchor constraintEqualToAnchor:bar.leadingAnchor],
    [_status.bottomAnchor constraintEqualToAnchor:root.bottomAnchor constant:-9],
    [_status.trailingAnchor constraintLessThanOrEqualToAnchor:format.leadingAnchor constant:-8],
    [format.trailingAnchor constraintEqualToAnchor:root.trailingAnchor constant:-16],
    [format.centerYAnchor constraintEqualToAnchor:_status.centerYAnchor]
  ]];
  [self show:@"新規文書"];
  [_window center];
  [_window makeFirstResponder:_editor];
  [_window makeKeyAndOrderFront:nil];
  [NSApp activate];
}

- (void)shutdown {
  [NSNotificationCenter.defaultCenter removeObserver:self];
  _editor.target = nil;
  [_editor disconnectInput];
  _window.delegate = nil;
  [_window close];
  NSApp.delegate = nil;
  NSApp.mainMenu = nil;
}

- (Decision)confirm {
  NSAlert *alert = [NSAlert new];
  alert.messageText = @"変更を保存しますか？";
  alert.informativeText = @"破棄すると、保存していない変更は失われます。";
  [alert addButtonWithTitle:@"保存"];
  [alert addButtonWithTitle:@"キャンセル"].keyEquivalent = @"\e";
  [alert addButtonWithTitle:@"破棄"].hasDestructiveAction = YES;
  switch ([alert runModal]) {
  case NSAlertFirstButtonReturn:
    return SaveFirst;
  case NSAlertThirdButtonReturn:
    return Discard;
  default:
    return Cancel;
  }
}

- (Decision)guard {
  return self.dirty ? [self confirm] : Discard;
}

- (NSURL *)choose:(Command)command {
  NSSavePanel *panel;
  if (command == Open) {
    NSOpenPanel *open = [NSOpenPanel openPanel];
    open.resolvesAliases = NO;
    open.allowsMultipleSelection = NO;
    open.canChooseDirectories = NO;
    panel = open;
  } else {
    panel = [NSSavePanel savePanel];
    panel.nameFieldStringValue = _document.lastPathComponent ?: @"名称未設定.txt";
  }
  panel.allowedContentTypes = @[ UTTypePlainText ];
  panel.allowsOtherFileTypes = NO;
  panel.directoryURL = _document.URLByDeletingLastPathComponent
                           ?: self.baseFolder;
  return [panel runModal] == NSModalResponseOK ? panel.URL : nil;
}

- (BOOL)prepare:(Command)command {
  NSURL *url = command == Save && _document ? _document : [self choose:command];
  if (!url)
    return NO;
  const char *path = url.fileSystemRepresentation;
  if (!url.isFileURL || ![url.pathExtension.lowercaseString isEqual:@"txt"] || !path) {
    [self show:@"UTF-8 の .txt ファイルを選んでください"];
    return NO;
  }
  struct stat info = {0};
  BOOL exists = lstat(path, &info) == 0;
  if ((!exists && (errno != ENOENT || command == Open)) || (exists && !S_ISREG(info.st_mode))) {
    [self show:@"通常のテキストファイルを選んでください"];
    return NO;
  }
  if (command == Open) {
    _incoming = [NSMutableData data];
    _before = info;
  } else {
    if ([url isEqual:_document] && (!exists || !sameVersion(info, _version))) {
      [self show:@"元のファイルに変更があります。別名で保存してください"];
      return NO;
    }
    if (exists && access(path, W_OK)) {
      [self show:@"書き込めません。別名で保存してください"];
      return NO;
    }
    NSData *bytes = [_editor.string dataUsingEncoding:NSUTF8StringEncoding];
    if (!bytes || (bytes.length && memchr(bytes.bytes, 0, bytes.length))) {
      [self show:@"NUL を含まない UTF-8 の本文だけ保存できます"];
      return NO;
    }
    _body = [NSMutableData data];
    if (_bom)
      [_body appendBytes:"\xef\xbb\xbf" length:3];
    [_body appendData:bytes];
    [_body appendBytes:"\0" length:1];
  }
  _target = url;
  _path = [NSMutableData dataWithBytes:path length:strlen(path) + 1];
  return YES;
}

- (const char *)path {
  return _path.bytes;
}
- (const char *)content {
  return _body.bytes;
}

- (void)appendScalar:(int)scalar {
  if (!scalar) {
    _incoming = nil; // CStr cannot carry an embedded NUL on the return trip.
  } else if (scalar <= 0xffff) {
    unichar ch = (unichar)scalar;
    [_incoming appendBytes:&ch length:sizeof(ch)];
  } else {
    unichar pair[2];
    CFStringGetSurrogatePairForLongCharacter(scalar, pair);
    [_incoming appendBytes:pair length:sizeof(pair)];
  }
}

- (void)finish:(Command)command error:(int)error {
  struct stat current = {0};
  BOOL found = lstat(self.path, &current) == 0;
  NSURL *target = _target;
  NSData *incoming = _incoming;
  _target = nil;
  _path = _body = _incoming = nil;
  if (error || (command == Open && !incoming)) {
    [self show:command == Open ? @"開けません。UTF-8 の本文を確認してください"
                               : @"保存できません。編集内容を保持しています"];
    return;
  }
  if (command == Open) {
    if (!found || !sameVersion(_before, current)) {
      [self show:@"読み込み中にファイルが変わりました。開き直してください"];
      return;
    }
    NSString *text = incoming.length
                         ? [[NSString alloc] initWithCharacters:incoming.bytes
                                                         length:incoming.length / sizeof(unichar)]
                         : @"";
    // nx_io_text removes exactly one optional UTF-8 byte order mark.
    off_t extra = current.st_size - (off_t)[text lengthOfBytesUsingEncoding:NSUTF8StringEncoding];
    if (!text || (extra != 0 && extra != 3)) {
      [self show:@"本文を復元できません。開く操作を中止しました"];
      return;
    }
    _bom = extra == 3;
    _editor.string = text;
    _editor.selectedRange = NSMakeRange(0, 0);
  }
  _version = current;
  _document = target;
  _saved = [_editor.string copy];
  [_editor.window makeFirstResponder:_editor];
  [self show:command == Open ? @"開きました" : @"保存しました"];
}
@end
