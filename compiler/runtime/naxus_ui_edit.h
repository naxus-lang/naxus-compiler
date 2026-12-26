// Plain text editing. All offsets crossing the IME boundary are UTF-16.
@import Foundation;

static NSRange nxEditRange(NSRange r, NSUInteger length) {
  NSUInteger start = MIN(r.location, length);
  return NSMakeRange(start, MIN(r.length, length - start));
}
static NSString *nxSingleLine(id value) {
  NSString *text =
      [value isKindOfClass:NSAttributedString.class] ? [value string] : value;
  return [[text
      componentsSeparatedByCharactersInSet:NSCharacterSet.newlineCharacterSet]
      componentsJoinedByString:@""];
}

@interface NXEditBuffer : NSObject
@property(copy) NSString *text;
@property NSRange selection, marked;
@property NSUInteger anchor;
@property double scroll;
@property(strong) NSArray *before;
@property(strong) NSMutableArray *past, *future;
@end

@implementation NXEditBuffer
- (instancetype)init {
  if ((self = [super init])) {
    _past = [NSMutableArray new];
    _future = [NSMutableArray new];
    [self reset:@""];
  }
  return self;
}
- (void)reset:(NSString *)text {
  _text = [text copy];
  _selection = NSMakeRange(0, text.length);
  _anchor = 0;
  _scroll = 0;
  _marked = NSMakeRange(NSNotFound, 0);
  _before = nil;
  [_past removeAllObjects];
  [_future removeAllObjects];
}
- (NSUInteger)cursor {
  return _anchor == _selection.location ? NSMaxRange(_selection)
                                        : _selection.location;
}
- (void)move:(NSUInteger)position extend:(BOOL)extend {
  position = MIN(position, _text.length);
  if (!extend)
    _anchor = position;
  _selection = NSMakeRange(MIN(position, _anchor),
                           MAX(position, _anchor) - MIN(position, _anchor));
}
- (NSUInteger)step:(BOOL)right {
  NSUInteger i = self.cursor;
  if (right)
    return i < _text.length
               ? NSMaxRange([_text
                     rangeOfComposedCharacterSequenceAtIndex:i])
               : i;
  return i ? [_text rangeOfComposedCharacterSequenceAtIndex:i - 1].location
           : 0;
}
- (NSArray *)snapshot {
  return
      @[ _text, [NSValue valueWithRange:_selection], @(_anchor), @(_scroll) ];
}
- (void)loadSnapshot:(NSArray *)entry {
  _text = entry[0];
  _selection = [entry[1] rangeValue];
  _anchor = [entry[2] unsignedIntegerValue];
  _scroll = [entry[3] doubleValue];
}
- (void)cancel {
  if (!_before)
    return;
  [self loadSnapshot:_before];
  _before = nil;
  _marked = NSMakeRange(NSNotFound, 0);
}
- (BOOL)restore:(BOOL)redo {
  NSMutableArray *source = redo ? _future : _past;
  NSArray *entry = source.lastObject;
  if (_before || !entry)
    return NO;
  [(redo ? _past : _future) addObject:[self snapshot]];
  [source removeLastObject];
  [self loadSnapshot:entry];
  return YES;
}
// One composition, including replacement and cancellation, is one transaction.
- (BOOL)finish {
  BOOL changed = _before && ![_before[0] isEqual:_text];
  if (changed) {
    [_past addObject:_before];
    [_future removeAllObjects];
  }
  _before = nil;
  _marked = NSMakeRange(NSNotFound, 0);
  return changed;
}
- (BOOL)replace:(NSRange)range
           with:(NSString *)value
           mark:(BOOL)mark
      selection:(NSRange)relative {
  if (range.location == NSNotFound)
    range = _before ? _marked : _selection;
  range = nxEditRange(range, _text.length);
  if (!_before)
    _before = [self snapshot];
  _text = [_text stringByReplacingCharactersInRange:range withString:value];
  if (mark && value.length) {
    _marked = NSMakeRange(range.location, value.length);
    _selection = nxEditRange(relative, value.length);
    _selection.location += range.location;
    _anchor = _selection.location;
    return NO;
  }
  [self move:range.location + value.length extend:NO];
  return [self finish];
}
@end
