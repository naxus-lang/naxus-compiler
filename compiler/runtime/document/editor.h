@import AppKit;

@protocol NXDocumentEditing <NSTextInputClient>
@property(copy) NSString *string;
@property NSRange selectedRange;
@property CGFloat documentOffset;
- (void)disconnectInput;
@end
typedef NSControl<NXDocumentEditing> NXDocumentEditor;
NXDocumentEditor *nxNewDocumentEditor(void);
