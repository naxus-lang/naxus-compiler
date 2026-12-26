// AppKit bridge for a painted button. Only this view joins the responder
// chain. The unmounted sizing control has no action, target or window.
@interface NXActionView : NSControl
@property(weak) NXPart *part;
@property(weak) NXScreen *screen;
@property(strong) NXButton *sizing;
@property(strong) NSTrackingArea *tracking;
@property NSPoint pointerLocation;
- (void)cancel;
@end

@implementation NXActionView
+ (Class)cellClass { return NSActionCell.class; }
- (NSSize)fittingSize { return self.sizing.fittingSize; }
- (void)drawRect:(NSRect)rect { (void)rect; }
- (BOOL)acceptsFirstResponder { return self.enabled && self.window != nil; }
- (BOOL)canBecomeKeyView {
  return NSApp.fullKeyboardAccessEnabled && self.acceptsFirstResponder &&
         !self.hiddenOrHasHiddenAncestor;
}
- (BOOL)becomeFirstResponder {
  if (![super becomeFirstResponder])
    return NO;
  self.part.buttonState.focused = YES;
  [self.screen repaint];
  return YES;
}
- (BOOL)resignFirstResponder {
  if (![super resignFirstResponder])
    return NO;
  self.part.buttonState.focused = NO;
  [self cancel];
  return YES;
}
- (void)cancel {
  [self.part.buttonState pointer:NXCancel inside:NO];
  [self.screen repaint];
}
- (void)cancelOperation:(id)sender { (void)sender; [self cancel]; }
- (BOOL)containsWindowPoint:(NSPoint)point {
  NSView *root = self.window.contentView;
  NSPoint local = [root convertPoint:point fromView:nil];
  return root && buttonContains(self.part, local.x, NSHeight(root.bounds) - local.y);
}
- (NSView *)hitTest:(NSPoint)point {
  if (self.hiddenOrHasHiddenAncestor || !self.enabled ||
      ![self containsWindowPoint:[self.superview convertPoint:point toView:nil]])
    return nil;
  return self;
}
- (void)updateTrackingAreas {
  [super updateTrackingAreas];
  if (self.tracking)
    [self removeTrackingArea:self.tracking];
  self.tracking = [[NSTrackingArea alloc] initWithRect:NSZeroRect
      options:NSTrackingMouseEnteredAndExited | NSTrackingActiveInKeyWindow |
              NSTrackingInVisibleRect owner:self userInfo:nil];
  [self addTrackingArea:self.tracking];
}
- (BOOL)activate {
  NXPart *p = self.part;
  NXScreen *s = self.screen;
  if (!self.enabled || !self.window || !p || !p.event || p.control != self ||
      s.closing || s.parts[p.key] != p)
    return NO;
  [s send:p.event part:p value:@""];
  return YES;
}
- (void)performClick:(id)sender { (void)sender; [self activate]; }
- (BOOL)isAccessibilityElement { return YES; }
- (NSString *)accessibilityRole { return NSAccessibilityButtonRole; }
- (NSString *)accessibilityLabel { return self.part.text; }
- (NSRect)accessibilityFrame { return accessibleRect(self, self.part); }
- (id)accessibilityHitTest:(NSPoint)point {
  return NSPointInRect(point, self.accessibilityFrame) ? self : nil;
}
- (BOOL)accessibilityPerformPress { return [self activate]; }

- (void)pointer:(NXPointerPhase)phase event:(NSEvent *)event {
  if (!self.window || event.window != self.window)
    return;
  BOOL inside = self.enabled && [self containsWindowPoint:event.locationInWindow];
  if (phase == NXDown && inside)
    [self.window makeFirstResponder:self];
  NXButtonState *state = self.part.buttonState;
  self.pointerLocation = event.locationInWindow;
  BOOL activate = [state pointer:phase inside:inside];
  [self.screen repaint];
  if (activate)
    [self activate];
}
- (void)mouseEntered:(NSEvent *)event { [self pointer:NXMove event:event]; }
- (void)mouseExited:(NSEvent *)event { [self pointer:NXLeave event:event]; }
- (void)mouseDown:(NSEvent *)event { [self pointer:NXDown event:event]; }
- (void)mouseDragged:(NSEvent *)event { [self pointer:NXDrag event:event]; }
- (void)mouseUp:(NSEvent *)event { [self pointer:NXUp event:event]; }

- (BOOL)handleKey:(NSEvent *)event down:(BOOL)down {
  NSString *text = event.charactersIgnoringModifiers;
  NSResponder *target = self.window.firstResponder;
  BOOL composing = [target respondsToSelector:@selector(hasMarkedText)] &&
                   [(id<NSTextInputClient>)target hasMarkedText];
  if (target != self || composing || (event.modifierFlags &
      (NSEventModifierFlagCommand | NSEventModifierFlagControl | NSEventModifierFlagOption))) {
    if (self.part.buttonState.key) {
      self.part.buttonState.key = NXNoKey;
      [self.screen repaint];
    }
    return NO;
  }
  if ([text isEqual:@"\t"] || [text isEqual:@"\x19"]) {
    if (down) {
      if (event.modifierFlags & NSEventModifierFlagShift)
        [self.window selectPreviousKeyView:self];
      else
        [self.window selectNextKeyView:self];
    }
    return YES;
  }
  if ([text isEqual:@"\x1b"]) {
    [self cancel];
    return YES;
  }
  NXActivationKey key = [text isEqual:@" "] ? NXSpace :
      ([text isEqual:@"\r"] || [text isEqual:@"\x03"]) ? NXReturn : NXNoKey;
  if (!key)
    return NO;
  BOOL activate = [self.part.buttonState activation:key down:down repeat:event.isARepeat
                                         composing:composing];
  [self.screen repaint];
  if (activate)
    [self activate];
  return YES;
}
- (void)keyDown:(NSEvent *)event {
  if (![self handleKey:event down:YES])
    [super keyDown:event];
}
- (void)keyUp:(NSEvent *)event {
  if (![self handleKey:event down:NO])
    [super keyUp:event];
}
@end
