// Private desktop layout. Measure synchronously after updating text and fonts.
// A negative width asks for the intrinsic, unconstrained size.
#import "naxus_ui_tree.h"

typedef NXLayoutSize (^NXMeasure)(NXElement *element, double width);

static NXBox intersectBoxes(NXBox a, NXBox b) {
  double x = MAX(a.x, b.x), y = MAX(a.y, b.y);
  double w = MIN(a.x + a.width, b.x + b.width) - x;
  double h = MIN(a.y + a.height, b.y + b.height) - y;
  return w > 0 && h > 0 ? (NXBox){x, y, w, h} : (NXBox){0};
}

static void placeElement(NXElement *element, NXBox frame, NXBox clip) {
  element.layout = (NXLayout){.frame = frame, .clip = clip,
                              .visible = intersectBoxes(frame, clip)};
}

static double extent(NXElement *part, NSString *key, NSString *minimum,
                      double natural) {
  NSNumber *value = part.style[key];
  return MAX([part.style[minimum] doubleValue], value ? value.doubleValue : natural);
}

// One line, without wrapping or maximum constraints. Resolve the main axis
// from measured sizes and keep fractional logical coordinates.
typedef struct {
  double basis, minimum, grow, shrink, size;
  BOOL frozen;
} NXFlexItem;

static void resolveFlex(NXFlexItem *items, NSUInteger count, double available) {
  double hypothetical = 0;
  for (NSUInteger i = 0; i < count; ++i)
    hypothetical += MAX(items[i].basis, items[i].minimum);
  BOOL growing = hypothetical < available;
  for (NSUInteger i = 0; i < count; ++i) {
    NXFlexItem *item = &items[i];
    item->size = MAX(item->minimum, item->basis);
    item->frozen = growing ? !item->grow
                           : (!item->shrink || item->basis < item->minimum);
  }
  for (;;) {
    double freeSpace = available, weights = 0;
    for (NSUInteger i = 0; i < count; ++i) {
      NXFlexItem item = items[i];
      freeSpace -= item.frozen ? item.size : item.basis;
      if (!item.frozen)
        weights += growing ? item.grow : item.shrink * item.basis;
    }
    if (!weights)
      return;
    BOOL clamped = NO;
    for (NSUInteger i = 0; i < count; ++i) {
      NXFlexItem *item = &items[i];
      if (item->frozen)
        continue;
      double weight = growing ? item->grow : item->shrink * item->basis;
      item->size = item->basis + freeSpace * weight / weights;
      if (item->size < item->minimum) {
        item->size = item->minimum;
        item->frozen = YES;
        clamped = YES;
      }
    }
    if (!clamped)
      return;
  }
}

static double measuredHeight(NXElement *node, double width, NXMeasure measure) {
  return extent(node, @"height", @"min-height", MAX(22, measure(node, width).height));
}

// Scrolling changes the projection only. Document positions, editing state
// and the resolved flex sizes remain unchanged.
static void projectPanel(NXElement *panel, double scrollY) {
  NXLayout box = panel.layout;
  NXBox clip = box.frame;
  clip.width = box.documentSize.width;
  clip = intersectBoxes(clip, box.clip);
  for (NXElement *child in panel.children) {
    NXLayout item = child.layout;
    item.frame = item.documentFrame;
    item.frame.x += box.frame.x;
    item.frame.y += box.frame.y - scrollY;
    item.clip = clip;
    item.visible = intersectBoxes(item.frame, clip);
    child.layout = item;
  }
}

// The compiler restricts panels to one level with control children.
// Measure a column at its final cross size, and a row after flex distribution.
static double layoutPanel(NXElement *panel, NXBox root, double top, NXMeasure measure) {
  NSArray<NXElement *> *children = panel.children;
  NSUInteger count = children.count;
  BOOL column = [panel.style[@"flex-direction"] intValue] == 2;
  int overflow = [panel.style[@"overflow-y"] intValue];
  double pad = [panel.style[@"padding"] doubleValue];
  double gap = [panel.style[@"gap"] doubleValue];
  double gaps = count ? gap * (count - 1) : 0;
  double width = MAX(0, root.width - 2 * pad);
  double inner = width, height = 0, total = 0;
  BOOL scroller = overflow == 2;
  NSMutableData *storage = [NSMutableData dataWithLength:count * sizeof(NXFlexItem)];
  NXFlexItem *items = storage.mutableBytes;
  // A non-overlay scroll bar may narrow a column and cause more text to wrap.
  for (;;) {
    if (scroller)
      inner = measure(panel, width).width;
    double naturalHeight = gaps;
    for (NSUInteger j = 0; j < count; ++j) {
      NXElement *child = children[j];
      NSDictionary *style = child.style;
      NSNumber *basis = style[@"flex-basis"] ?: style[column ? @"height" : @"width"];
      NXFlexItem *item = &items[j];
      item->minimum = [style[column ? @"min-height" : @"min-width"] doubleValue];
      item->grow = [style[@"flex-grow"] doubleValue];
      item->shrink = style[@"flex-shrink"] ? [style[@"flex-shrink"] doubleValue] : 1;
      if (basis)
        item->basis = basis.doubleValue;
      else if (column) {
        double w = extent(child, @"width", @"min-width", inner);
        item->basis = MAX(22, measure(child, w).height);
      } else
        item->basis = measure(child, -1).width;
      naturalHeight += MAX(item->basis, item->minimum);
    }
    if (column)
      height = extent(panel, @"height", @"min-height", naturalHeight);
    resolveFlex(items, count, (column ? height : inner) - gaps);
    if (!column) {
      naturalHeight = 0;
      for (NSUInteger j = 0; j < count; ++j) {
        double h = measuredHeight(children[j], items[j].size, measure);
        naturalHeight = MAX(naturalHeight, h);
      }
      height = extent(panel, @"height", @"min-height", naturalHeight);
      break;
    }
    total = gaps;
    for (NSUInteger j = 0; j < count; ++j)
      total += items[j].size;
    if (overflow != 1 || scroller || total <= height)
      break;
    scroller = YES;
  }
  NXBox frame = {pad, top + pad, width, height};
  placeElement(panel, frame, root);
  NXLayout box = panel.layout;
  box.scroller = scroller;
  box.documentSize = (NXLayoutSize){inner, MAX(total, height)};
  panel.layout = box;
  double offset = 0;
  for (NSUInteger j = 0; j < count; ++j) {
    NXElement *child = children[j];
    double w = column ? extent(child, @"width", @"min-width", inner) : items[j].size;
    double h = column ? items[j].size : extent(child, @"height", @"min-height", height);
    NXBox local = {column ? 0 : offset, column ? offset : 0, w, h};
    if (overflow)
      child.layout = (NXLayout){.documentFrame = local};
    else {
      local.x += frame.x;
      local.y += frame.y;
      placeElement(child, local, root);
    }
    offset += items[j].size + gap;
  }
  if (overflow)
    projectPanel(panel, 0);
  return height + 2 * pad;
}

static double layoutChildren(NXElement *parent, NXBox root, double top, NXMeasure measure) {
  for (NXElement *node in parent.children) {
    if (node.kind == 7) {
      top += layoutPanel(node, root, top, measure) + 9;
      continue;
    }
    if (node.kind > 7) {
      // Hosts, branches, lists and repetitions add no spacing.
      double start = top;
      top = layoutChildren(node, root, top, measure);
      placeElement(node, (NXBox){0, start, root.width, MAX(0, top - start - 9)}, root);
      continue;
    }
    double indent = node.kind == 6 ? 42 : 22;
    double width = extent(node, @"width", @"min-width", MAX(1, root.width - indent - 22));
    double height = measuredHeight(node, width, measure);
    placeElement(node, (NXBox){indent, top, width, height}, root);
    top += height + 9;
    // A label may own an input, which occupies the next line.
    top = layoutChildren(node, root, top, measure);
  }
  return top;
}

static void layoutTree(NXTree *tree, NXLayoutSize size, NXMeasure measure) {
  NXBox root = {0, 0, size.width, size.height};
  placeElement(tree.root, root, root);
  layoutChildren(tree.root, root, 18, measure);
}
