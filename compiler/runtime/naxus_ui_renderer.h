// Private display list. Foundation values only, in top-left logical points.
// A retained list owns text, never a live element, control or event target.
#pragma once
#import "naxus_ui_events.h"

typedef enum { NXFill, NXBorder, NXText } NXPaintOp;
@interface NXPaint : NSObject
@property NXPaintOp op;
@property NXBox frame, clip;
@property unsigned rgb;
@property(copy) NSString *text;
@property double size;
@property BOOL bold, centered;
@end

static BOOL sameBox(NXBox a, NXBox b) {
  return a.x == b.x && a.y == b.y && a.width == b.width && a.height == b.height;
}

@implementation NXPaint
- (BOOL)isEqual:(id)object {
  if (![object isKindOfClass:NXPaint.class])
    return NO;
  NXPaint *p = object;
  return p.op == _op && sameBox(p.frame, _frame) && sameBox(p.clip, _clip) &&
         p.rgb == _rgb && p.size == _size && p.bold == _bold &&
         p.centered == _centered && (p.text == _text || [p.text isEqual:_text]);
}
- (NSUInteger)hash { return _op ^ _rgb ^ _text.hash; }
@end

// Keep intermediate stages available to the comparison host.
static BOOL paintsElement(NXElement *node, int stage) {
  switch (node.kind) {
  case 1: case 2: case 3: return stage >= 1;
  case 6: return stage >= 2;
  case 5: return stage >= 3;
  default: return NO;
  }
}

static NXPaint *command(NXPaintOp op, NXLayout layout, unsigned rgb) {
  NXPaint *p = [NXPaint new];
  p.op = op;
  p.frame = layout.frame;
  p.clip = layout.visible;
  p.rgb = rgb;
  return p;
}

typedef NXButtonState *(^NXButtonStatus)(NXElement *);
static void paintChildren(NXElement *parent, NSMutableArray<NXPaint *> *list,
                          int stage, NXButtonStatus status) {
  for (NXElement *node in parent.children) {
    NXLayout layout = node.layout;
    if (layout.visible.width && layout.visible.height && paintsElement(node, stage)) {
      NSDictionary *style = node.style;
      BOOL button = node.kind == 5;
      NXButtonState *state = button ? status(node) : nil;
      NSNumber *bg = style[@"background-color"];
      if (button || bg) {
        unsigned fill = bg ? bg.unsignedIntValue : 0xffffff;
        if (state.pressed)
          fill = ((fill & 0xfcfcfc) >> 2) * 3;
        [list addObject:command(NXFill, layout, fill)];
      }
      if (button)
        [list addObject:command(NXBorder, layout, state.focused ? 0x0066db :
            state.hovered ? 0x363640 : 0x9e9ea3)];
      if (state.focused && layout.frame.width > 4 && layout.frame.height > 4) {
        NXLayout inner = layout;
        inner.frame.x++;
        inner.frame.y++;
        inner.frame.width -= 2;
        inner.frame.height -= 2;
        [list addObject:command(NXBorder, inner, 0x0066db)];
      }
      NSNumber *fg = style[@"color"];
      NXPaint *label = command(NXText, layout, fg ? fg.unsignedIntValue : 0x19191c);
      label.text = node.text;
      label.centered = button;
      label.bold = node.kind == 1 && !style[@"font-size"] && !style[@"font-family"];
      label.size = style[@"font-size"] ? [style[@"font-size"] doubleValue] :
          (button ? 13 : node.kind == 1 ? 22 : 15);
      [list addObject:label];
    }
    // A label's child can remain visible even when the label is clipped.
    if (node.children.count)
      paintChildren(node, list, stage, status);
  }
}

static NSArray<NXPaint *> *displayList(NXElement *root, int stage, NXButtonStatus status) {
  NSMutableArray *list = [NSMutableArray new];
  [list addObject:command(NXFill, root.layout, 0xf5f5f7)];
  paintChildren(root, list, stage, status);
  return list;
}
