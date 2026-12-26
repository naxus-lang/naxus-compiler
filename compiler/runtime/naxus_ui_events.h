// Per-element state. Pointer coordinates use the same top-left points as layout.
#pragma once
#import "naxus_ui_layout.h"

typedef enum { NXMove, NXDown, NXDrag, NXUp, NXLeave, NXCancel } NXPointerPhase;
typedef enum { NXNoKey, NXSpace, NXReturn } NXActivationKey;

static inline BOOL buttonContains(NXElement *node, double x, double y) {
  NXBox b = node.layout.visible;
  return x >= b.x && y >= b.y && x < b.x + b.width && y < b.y + b.height;
}

@interface NXButtonState : NSObject
@property BOOL focused, hovered, captured;
@property NXActivationKey key;
@property(readonly) BOOL pressed;
- (BOOL)pointer:(NXPointerPhase)phase inside:(BOOL)inside;
- (BOOL)activation:(NXActivationKey)key down:(BOOL)down repeat:(BOOL)repeat
         composing:(BOOL)composing;
@end

@implementation NXButtonState
- (BOOL)pressed { return (_captured && _hovered) || _key != NXNoKey; }
- (BOOL)pointer:(NXPointerPhase)phase inside:(BOOL)inside {
  if (phase == NXCancel) {
    _key = NXNoKey;
    _captured = _hovered = NO;
    return NO;
  }
  _hovered = inside && phase != NXLeave;
  if (phase == NXDown)
    _captured = inside && !_key;
  if (phase != NXUp)
    return NO;
  BOOL activate = _captured && inside;
  _captured = NO;
  return activate;
}
- (BOOL)activation:(NXActivationKey)key down:(BOOL)down repeat:(BOOL)repeat
         composing:(BOOL)composing {
  if (composing || !_focused || _captured) {
    _key = NXNoKey;
    return NO;
  }
  if (down) {
    if (!repeat && !_key)
      _key = key;
    return NO;
  }
  if (!key || _key != key)
    return NO;
  _key = NXNoKey;
  return YES;
}
@end
