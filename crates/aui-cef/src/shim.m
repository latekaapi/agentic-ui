// AppKit glue for aui-cef. The host adopts a frameless Chrome-style Views
// window as a child window, following the stock-CEF embedding in cmux PR #10197.
#import <AppKit/AppKit.h>
#import <QuartzCore/QuartzCore.h>
#import <objc/runtime.h>

// MARK: - NSApp conformance (CefAppProtocol) on the host's NSApplication class

static const void *kHandlingKey = &kHandlingKey;
static IMP g_original_send_event = NULL;

static BOOL aui_is_handling(id self, SEL _cmd) {
  return [objc_getAssociatedObject(self, kHandlingKey) boolValue];
}

static void aui_set_handling(id self, SEL _cmd, BOOL handling) {
  objc_setAssociatedObject(self, kHandlingKey, @(handling), OBJC_ASSOCIATION_RETAIN_NONATOMIC);
}

static void aui_send_event(id self, SEL _cmd, NSEvent *event) {
  BOOL previous = aui_is_handling(self, _cmd);
  aui_set_handling(self, _cmd, YES);
  ((void (*)(id, SEL, NSEvent *))g_original_send_event)(self, _cmd, event);
  aui_set_handling(self, _cmd, previous);
}

// Chromium asks NSApp `isHandlingSendEvent`; gpui's GPUIApplication does not
// implement it. Add the methods and wrap `sendEvent:` on the app's own class
// (a subclass), leaving NSApplication untouched. Returns a bitmask for the
// log: 1 methods added, 2 sendEvent wrapped on the subclass, 4/8/16 the
// Cr/CrAppControl/Cef protocols found at runtime and adopted.
int aui_cef_install_app_conformance(void) {
  int report = 0;
  Class c = [NSApp class];
  if (!class_getInstanceMethod(c, @selector(isHandlingSendEvent))) {
    class_addMethod(c, @selector(isHandlingSendEvent), (IMP)aui_is_handling, "B@:");
    class_addMethod(c, @selector(setHandlingSendEvent:), (IMP)aui_set_handling, "v@:B");
    report |= 1;
    Method m = class_getInstanceMethod(c, @selector(sendEvent:));
    g_original_send_event = method_getImplementation(m);
    if (class_addMethod(c, @selector(sendEvent:), (IMP)aui_send_event, method_getTypeEncoding(m))) {
      report |= 2;
    } else {
      method_setImplementation(m, (IMP)aui_send_event);
    }
  }
  Protocol *p;
  if ((p = objc_getProtocol("CrAppProtocol"))) { class_addProtocol(c, p); report |= 4; }
  if ((p = objc_getProtocol("CrAppControlProtocol"))) { class_addProtocol(c, p); report |= 8; }
  if ((p = objc_getProtocol("CefAppProtocol"))) { class_addProtocol(c, p); report |= 16; }
  return report;
}

// MARK: - External message pump (cefclient MainMessageLoopExternalPumpMac)

static void (*g_work)(void) = NULL;
static CFRunLoopTimerRef g_timer = NULL;
static BOOL g_in_work = NO;
static const double kMaxDelay = 1.0 / 30.0;
// The safety pump's interval: cefclient's 1/30 s while a page is open; the
// host raises it while none is (aui_cef_pump_set_max), so an app with no
// browser open stops waking 30 times a second (perf audit 2026-10-16).
// CEF's own OnScheduleMessagePumpWork still wakes the pump at once.
static double g_max_delay = 1.0 / 30.0;

static void timer_fired(CFRunLoopTimerRef timer, void *info) {
  if (!g_work || g_in_work) return;
  g_in_work = YES;
  g_work();
  g_in_work = NO;
  if (g_timer) CFRunLoopTimerSetNextFireDate(g_timer, CFAbsoluteTimeGetCurrent() + g_max_delay);
}

// Main thread: the longest the safety pump waits between runs.
void aui_cef_pump_set_max(double seconds) {
  g_max_delay = seconds > kMaxDelay ? seconds : kMaxDelay;
}

void aui_cef_pump_start(void (*work)(void)) {
  g_work = work;
  if (g_timer) return;
  CFRunLoopTimerContext ctx = {0};
  g_timer = CFRunLoopTimerCreate(NULL, CFAbsoluteTimeGetCurrent() + kMaxDelay, kMaxDelay, 0, 0,
                                 timer_fired, &ctx);
  CFRunLoopAddTimer(CFRunLoopGetMain(), g_timer, kCFRunLoopCommonModes);
}

// Any thread (CEF's OnScheduleMessagePumpWork).
void aui_cef_pump_schedule(int64_t delay_ms) {
  double delay = delay_ms <= 0 ? 0 : MIN(delay_ms / 1000.0, g_max_delay);
  CFRunLoopPerformBlock(CFRunLoopGetMain(), kCFRunLoopCommonModes, ^{
    if (g_timer) CFRunLoopTimerSetNextFireDate(g_timer, CFAbsoluteTimeGetCurrent() + delay);
  });
  CFRunLoopWakeUp(CFRunLoopGetMain());
}

void aui_cef_pump_stop(void) {
  if (g_timer) {
    CFRunLoopTimerInvalidate(g_timer);
    CFRelease(g_timer);
    g_timer = NULL;
  }
  g_work = NULL;
}

// MARK: - The page's child window

// The host view a page points at is held (aui_cef::backend::HostView): a
// closed host window leaves a live view with no window, never freed memory.
void aui_cef_retain_view(void *view) { if (view) CFRetain(view); }
void aui_cef_release_view(void *view) { if (view) CFRelease(view); }

static NSWindow *window_of(void *view) {
  return view ? ((__bridge NSView *)view).window : nil;
}

// Forward: defined with the never-main flag below; called on adoption above.
void aui_cef_flatten_window(void *child_root_view);

// Places the page's window over `x, y, w, h` — the parent view's coordinates,
// top-left origin, logical pixels (what gpui lays out in) — adopting it as a
// child window first. Returns 1 when placed.
// Marks a window as a page placed over a host (aui_cef_place): what the wheel
// router below looks for.
static const void *kAuiCefPageKey = &kAuiCefPageKey;

int aui_cef_place(void *parent_view, void *child_root_view, double x, double y, double w, double h) {
  NSView *pv = (__bridge NSView *)parent_view;
  NSWindow *pw = pv.window;
  NSWindow *cw = window_of(child_root_view);
  if (!pw || !cw || pw == cw) return 0;
  if (w < 1 || h < 1) { w = 1; h = 1; }
  NSRect r = pv.isFlipped ? NSMakeRect(x, y, w, h) : NSMakeRect(x, NSHeight(pv.bounds) - y - h, w, h);
  NSRect onScreen = [pw convertRectToScreen:[pv convertRect:r toView:nil]];
  if (cw.parentWindow != pw) {
    // A page moving to another host window leaves the old one first.
    if (cw.parentWindow) [cw.parentWindow removeChildWindow:cw];
    [pw addChildWindow:cw ordered:NSWindowAbove];
    aui_cef_flatten_window(child_root_view);
    objc_setAssociatedObject(cw, kAuiCefPageKey, @YES, OBJC_ASSOCIATION_RETAIN_NONATOMIC);
  }
  if (!NSEqualRects(cw.frame, onScreen)) [cw setFrame:onScreen display:YES];
  return 1;
}

// Rounds the page window's corners to `radius` points (0 = square): the
// window turns clear and its content view's layer clips every sublayer —
// Chromium's included — on the continuous curve, so a page set inside a
// rounded card matches its corners (owner note 2026-10-11).
void aui_cef_set_corner_radius(void *child_root_view, double radius) {
  NSWindow *cw = window_of(child_root_view);
  if (!cw) return;
  NSView *cv = cw.contentView;
  if (!cv) return;
  if (radius > 0) {
    cw.opaque = NO;
    cw.backgroundColor = NSColor.clearColor;
  }
  cv.wantsLayer = YES;
  if (cv.layer.cornerRadius != radius) {
    cv.layer.cornerRadius = radius;
    cv.layer.masksToBounds = radius > 0;
    // Circular, as gpui draws the frame around the page: a continuous
    // (squircle) curve left a sliver of page outside the frame's arc along
    // each corner (harness docs/95 3.5).
    if (@available(macOS 10.15, *)) cv.layer.cornerCurve = kCACornerCurveCircular;
  }
}

// The holes, kept on the page window for the event monitor below (an array of
// NSValue rects in the content view's coordinates).
static const void *kAuiCefHolesKey = &kAuiCefHolesKey;
// The hover zones likewise: inside one, a pointer MOVE is also handed to the
// host window (the page keeps it), so a hover-armed control under the page
// — the shell's peek corner — arms without a hole.
static const void *kAuiCefZonesKey = &kAuiCefZonesKey;

// A hole makes the page's pixels transparent, but AppKit still routes every
// mouse event over the page window to the page window — the host under it
// never sees a click on the peek card's toggle (owner 2026-10-13: "the toggle
// and the switch don't work"). One local monitor per process looks at mouse
// events bound for a page window and, when the point lies inside a hole,
// re-sends the event to the parent (host) window in its own coordinates and
// swallows the original. Scroll events are left alone: they cannot be rebuilt
// with a new window, and a scroll over the card is not a control.
// Chromium hangs its link-status bubble off the page window as a child
// window of its own. It is hidden with the page (below) and while the pointer
// is inside a hole, where the page is not what the pointer is over.
static void aui_cef_set_bubbles_hidden(NSWindow *cw, BOOL hidden) {
  for (NSWindow *child in cw.childWindows) {
    CGFloat alpha = hidden ? 0.0 : 1.0;
    if (child.alphaValue != alpha) child.alphaValue = alpha;
  }
}

static BOOL aui_cef_window_hidden(NSWindow *w);

static id aui_cef_hole_monitor = nil;
static void aui_cef_install_hole_monitor(void) {
  if (aui_cef_hole_monitor) return;
  NSEventMask mask = NSEventMaskLeftMouseDown | NSEventMaskLeftMouseUp | NSEventMaskLeftMouseDragged |
                     NSEventMaskRightMouseDown | NSEventMaskRightMouseUp | NSEventMaskRightMouseDragged |
                     NSEventMaskOtherMouseDown | NSEventMaskOtherMouseUp | NSEventMaskOtherMouseDragged |
                     NSEventMaskMouseMoved;
  aui_cef_hole_monitor = [NSEvent addLocalMonitorForEventsMatchingMask:mask handler:^NSEvent *(NSEvent *event) {
    NSWindow *cw = event.window;
    if (!cw) return event;
    // A hidden page's events are the hidden monitor's (below), never re-sent
    // twice.
    if (aui_cef_window_hidden(cw)) return event;
    NSArray *holes = objc_getAssociatedObject(cw, kAuiCefHolesKey);
    NSArray *zones = objc_getAssociatedObject(cw, kAuiCefZonesKey);
    if (holes.count == 0 && zones.count == 0) return event;
    NSWindow *pw = cw.parentWindow;
    NSView *cv = cw.contentView;
    if (!pw || !cv) return event;
    NSPoint inView = [cv convertPoint:event.locationInWindow fromView:nil];
    BOOL inside = NO;
    for (NSValue *v in holes) {
      if (NSPointInRect(inView, v.rectValue)) { inside = YES; break; }
    }
    aui_cef_set_bubbles_hidden(cw, inside);
    NSPoint onScreen = [cw convertPointToScreen:event.locationInWindow];
    NSPoint inParent = [pw convertPointFromScreen:onScreen];
    if (!inside) {
      // A move inside a hover zone goes to both: a copy to the host, the
      // original on to the page.
      if (event.type != NSEventTypeMouseMoved) return event;
      BOOL zoned = NO;
      for (NSValue *v in zones) {
        if (NSPointInRect(inView, v.rectValue)) { zoned = YES; break; }
      }
      if (!zoned) return event;
      NSEvent *copy = [NSEvent mouseEventWithType:NSEventTypeMouseMoved location:inParent modifierFlags:event.modifierFlags timestamp:event.timestamp windowNumber:pw.windowNumber context:nil eventNumber:event.eventNumber clickCount:0 pressure:0];
      if (copy) [pw sendEvent:copy];
      return event;
    }
    NSEvent *forwarded = [NSEvent mouseEventWithType:event.type
                                            location:inParent
                                       modifierFlags:event.modifierFlags
                                           timestamp:event.timestamp
                                        windowNumber:pw.windowNumber
                                             context:nil
                                         eventNumber:event.eventNumber
                                          clickCount:event.clickCount
                                            pressure:event.pressure];
    if (forwarded) [pw sendEvent:forwarded];
    return nil;
  }];
}

// Cuts `n` rounded holes (x, y, w, h, radius — the page's own coordinates,
// top-left origin, points) through the page window, so host chrome drawn
// under it shows through and takes the clicks there: the closed shell's peek
// card floats over the live page. A fully transparent pixel of a
// non-opaque window passes the click to the window below. n = 0 removes the
// mask. It follows the host's frames exactly with no implicit animation.
//
// One mask layer per hole, chained through each layer's own `mask`: masks
// multiply, so the cut is the UNION of the holes. A single even-odd path
// cannot do that — where two holes overlap the parity flips back to filled,
// and the strip's hole nested inside the peek card's hole showed the page
// through the strip (owner screenshot 2026-10-13).
void aui_cef_set_holes(void *child_root_view, const double *rects, int n) {
  NSWindow *cw = window_of(child_root_view);
  if (!cw) return;
  NSView *cv = cw.contentView;
  if (!cv) return;
  cv.wantsLayer = YES;
  [CATransaction begin];
  [CATransaction setDisableActions:YES];
  NSMutableArray *kept = [NSMutableArray arrayWithCapacity:(NSUInteger)(n > 0 ? n : 0)];
  if (n <= 0) {
    cv.layer.mask = nil;
  } else {
    cw.opaque = NO;
    cw.backgroundColor = NSColor.clearColor;
    // The view's bounds, not the layer's: the window was just placed, and the
    // view's size is current while the layer's can trail by a frame.
    CGRect b = cv.bounds;
    CALayer *parent = cv.layer;
    int cut = 0;
    for (int i = 0; i < n; i++) {
      double x = rects[i * 5], y = rects[i * 5 + 1], w = rects[i * 5 + 2], h = rects[i * 5 + 3], r = rects[i * 5 + 4];
      if (w <= 0 || h <= 0) continue;
      double fy = cv.isFlipped ? y : b.size.height - y - h;
      double rr = fmin(r, fmin(w, h) / 2.0);
      CGMutablePathRef path = CGPathCreateMutable();
      // The outline keeps the page's own corner radius: a mask replaces the
      // layer's rounded clip, so a page with a hole (the Peek's ×) drew square
      // corners beside the rounded page under it (owner, 12 Nov).
      double cr = fmin(cv.layer.cornerRadius, fmin(b.size.width, b.size.height) / 2.0);
      if (cr > 0) CGPathAddRoundedRect(path, NULL, b, cr, cr); else CGPathAddRect(path, NULL, b);
      CGPathAddRoundedRect(path, NULL, CGRectMake(x, fy, w, h), rr, rr);
      [kept addObject:[NSValue valueWithRect:NSMakeRect(x, fy, w, h)]];
      // Reuse the layer already at this link of the chain, else make one.
      CAShapeLayer *mask = [parent.mask isKindOfClass:[CAShapeLayer class]] ? (CAShapeLayer *)parent.mask : [CAShapeLayer layer];
      mask.frame = b;
      mask.fillRule = kCAFillRuleEvenOdd;
      mask.path = path;
      CGPathRelease(path);
      parent.mask = mask;
      parent = mask;
      cut++;
    }
    // Drop the links a shorter list no longer needs; none cut at all means
    // no mask.
    if (cut == 0) cv.layer.mask = nil; else parent.mask = nil;
  }
  [CATransaction commit];
  objc_setAssociatedObject(cw, kAuiCefHolesKey, kept.count ? kept : nil, OBJC_ASSOCIATION_RETAIN_NONATOMIC);
  if (kept.count) aui_cef_install_hole_monitor();
}

// The hover zones (x, y, w, h — the page's own coordinates): see the monitor
// above. n = 0 clears them.
void aui_cef_set_hover_zones(void *child_root_view, const double *rects, int n) {
  NSWindow *cw = window_of(child_root_view);
  if (!cw) return;
  NSView *cv = cw.contentView;
  if (!cv) return;
  CGRect b = cv.bounds;
  NSMutableArray *kept = [NSMutableArray arrayWithCapacity:(NSUInteger)(n > 0 ? n : 0)];
  for (int i = 0; i < n; i++) {
    double x = rects[i * 4], y = rects[i * 4 + 1], w = rects[i * 4 + 2], h = rects[i * 4 + 3];
    if (w <= 0 || h <= 0) continue;
    double fy = cv.isFlipped ? y : b.size.height - y - h;
    [kept addObject:[NSValue valueWithRect:NSMakeRect(x, fy, w, h)]];
  }
  objc_setAssociatedObject(cw, kAuiCefZonesKey, kept.count ? kept : nil, OBJC_ASSOCIATION_RETAIN_NONATOMIC);
  if (kept.count) aui_cef_install_hole_monitor();
}

// Hidden = invisible and click-through. CEF's own `Window::hide` does nothing
// to an adopted child window (S1, shot 7); alpha does (S1, shot 6).
//
// Alpha and `ignoresMouseEvents` are not the whole of it: a hidden page still
// sits over its old rect, and Chromium kept hovering links under the pointer
// there — its link-status bubble changed as the pointer crossed the Sessions
// screen (owner recording 2026-10-31). So a hidden page is also cut off from
// input by the monitor below, whatever AppKit routes to it (a tracking area,
// key-window moves, an `ignoresMouseEvents` Chromium reset), and the bubble
// windows it already had are ordered out, not merely faded: Chromium animates
// a bubble's alpha itself, so a zero alpha did not hold.
static const void *kAuiCefHiddenKey = &kAuiCefHiddenKey;
// The bubble windows a hide ordered out, so a show can give them their alpha
// back (Chromium orders a bubble in itself when it next shows one).
static const void *kAuiCefParkedBubblesKey = &kAuiCefParkedBubblesKey;

static BOOL aui_cef_window_hidden(NSWindow *w) {
  return w && [objc_getAssociatedObject(w, kAuiCefHiddenKey) boolValue];
}

// The hidden page an event is bound for: the page window itself or one of its
// own children (a bubble). nil when the event belongs to anything else.
static NSWindow *aui_cef_hidden_page_of(NSWindow *w) {
  if (aui_cef_window_hidden(w)) return w;
  if (aui_cef_window_hidden(w.parentWindow)) return w.parentWindow;
  return nil;
}

// Counts the events the monitor kept from hidden pages (the probe reads it).
static long aui_cef_hidden_dropped = 0;
long aui_cef_hidden_drop_count(void) { return aui_cef_hidden_dropped; }

// Orders a hidden page's child window (a bubble) out of the page.
static void aui_cef_park_bubble(NSWindow *page, NSWindow *child) {
  child.alphaValue = 0.0;
  [page removeChildWindow:child];
  [child orderOut:nil];
}

static id aui_cef_hidden_monitor = nil;
static id aui_cef_bubble_observer = nil;
static void aui_cef_install_hidden_monitor(void) {
  if (aui_cef_hidden_monitor) return;
  // A hidden page can still be told to show a bubble: an agent hovering a
  // link over DevTools, a page script moving focus. Whenever one of its
  // children turns visible while it is hidden, it goes straight back out.
  aui_cef_bubble_observer = [[NSNotificationCenter defaultCenter]
      addObserverForName:NSWindowDidChangeOcclusionStateNotification
                  object:nil
                   queue:nil
              usingBlock:^(NSNotification *note) {
                NSWindow *w = note.object;
                if (![w isKindOfClass:[NSWindow class]]) return;
                NSWindow *page = w.parentWindow;
                if (!aui_cef_window_hidden(page)) return;
                if (w.occlusionState & NSWindowOcclusionStateVisible) aui_cef_park_bubble(page, w);
              }];
  NSEventMask mask = NSEventMaskLeftMouseDown | NSEventMaskLeftMouseUp | NSEventMaskLeftMouseDragged |
                     NSEventMaskRightMouseDown | NSEventMaskRightMouseUp | NSEventMaskRightMouseDragged |
                     NSEventMaskOtherMouseDown | NSEventMaskOtherMouseUp | NSEventMaskOtherMouseDragged |
                     NSEventMaskMouseMoved | NSEventMaskMouseEntered | NSEventMaskMouseExited |
                     NSEventMaskCursorUpdate | NSEventMaskScrollWheel | NSEventMaskMagnify |
                     NSEventMaskRotate | NSEventMaskSwipe | NSEventMaskSmartMagnify |
                     NSEventMaskPressure | NSEventMaskBeginGesture | NSEventMaskEndGesture |
                     NSEventMaskGesture | NSEventMaskTabletPoint | NSEventMaskTabletProximity;
  aui_cef_hidden_monitor = [NSEvent addLocalMonitorForEventsMatchingMask:mask handler:^NSEvent *(NSEvent *event) {
    NSWindow *page = aui_cef_hidden_page_of(event.window);
    if (!page) return event;
    aui_cef_hidden_dropped++;
    // Whatever let the event through is undone: the page goes back to
    // click-through and invisible, and a hidden page never stays key.
    if (!page.ignoresMouseEvents) page.ignoresMouseEvents = YES;
    if (page.alphaValue != 0.0) page.alphaValue = 0.0;
    NSWindow *pw = page.parentWindow;
    if (pw && page.isKeyWindow) [pw makeKeyWindow];
    // A pointer event the host should have had goes to the host instead (it
    // never got its own copy while the page took it); everything else — the
    // page's tracking-area enters/exits, cursor updates, scrolls, gestures —
    // simply ends here.
    NSEventType t = event.type;
    BOOL pointer = t == NSEventTypeMouseMoved || t == NSEventTypeLeftMouseDown || t == NSEventTypeLeftMouseUp ||
                   t == NSEventTypeLeftMouseDragged || t == NSEventTypeRightMouseDown || t == NSEventTypeRightMouseUp ||
                   t == NSEventTypeRightMouseDragged || t == NSEventTypeOtherMouseDown || t == NSEventTypeOtherMouseUp ||
                   t == NSEventTypeOtherMouseDragged;
    if (pointer && pw && event.window) {
      NSPoint onScreen = [event.window convertPointToScreen:event.locationInWindow];
      NSPoint inParent = [pw convertPointFromScreen:onScreen];
      NSEvent *forwarded = [NSEvent mouseEventWithType:t
                                              location:inParent
                                         modifierFlags:event.modifierFlags
                                             timestamp:event.timestamp
                                          windowNumber:pw.windowNumber
                                               context:nil
                                           eventNumber:event.eventNumber
                                            clickCount:(t == NSEventTypeMouseMoved ? 0 : event.clickCount)
                                              pressure:(t == NSEventTypeMouseMoved ? 0 : event.pressure)];
      if (forwarded) [pw sendEvent:forwarded];
    }
    return nil;
  }];
}

void aui_cef_set_hidden(void *child_root_view, int hidden) {
  NSWindow *cw = window_of(child_root_view);
  if (!cw) return;
  objc_setAssociatedObject(cw, kAuiCefHiddenKey, hidden ? @YES : nil, OBJC_ASSOCIATION_RETAIN_NONATOMIC);
  if (hidden) aui_cef_install_hidden_monitor();
  cw.alphaValue = hidden ? 0.0 : 1.0;
  cw.ignoresMouseEvents = hidden ? YES : NO;
  // Its own children (Chromium's link-status bubble) go with it: the bubble
  // stayed over the Sessions screen after a mode switch (seen live 2026-10-13).
  aui_cef_set_bubbles_hidden(cw, hidden);
  if (hidden) {
    NSMutableArray *parked = [NSMutableArray array];
    for (NSWindow *child in [cw.childWindows copy]) {
      [parked addObject:child];
      aui_cef_park_bubble(cw, child);
    }
    NSArray *before = objc_getAssociatedObject(cw, kAuiCefParkedBubblesKey);
    if (before.count) [parked addObjectsFromArray:before];
    objc_setAssociatedObject(cw, kAuiCefParkedBubblesKey, parked.count ? parked : nil, OBJC_ASSOCIATION_RETAIN_NONATOMIC);
  } else {
    // Alpha back, order left to Chromium: it orders a bubble in when it next
    // shows one, and one it still thinks is up would otherwise reappear with
    // a stale link on it.
    for (NSWindow *child in objc_getAssociatedObject(cw, kAuiCefParkedBubblesKey)) child.alphaValue = 1.0;
    objc_setAssociatedObject(cw, kAuiCefParkedBubblesKey, nil, OBJC_ASSOCIATION_RETAIN_NONATOMIC);
  }
}

// 1 while the page is hidden (the probe and tests read it back).
int aui_cef_is_hidden(void *child_root_view) {
  return aui_cef_window_hidden(window_of(child_root_view)) ? 1 : 0;
}

int aui_cef_is_key(void *child_root_view) {
  NSWindow *cw = window_of(child_root_view);
  return cw && cw.isKeyWindow ? 1 : 0;
}

// Hands the keyboard back to the host window.
void aui_cef_focus_parent(void *parent_view) {
  NSView *pv = (__bridge NSView *)parent_view;
  NSWindow *pw = pv.window;
  if (!pw) return;
  [pw makeKeyAndOrderFront:nil];
  [pw makeFirstResponder:pv];
}

// Gives the page window the keyboard, as a click into the page would. CEF's
// `set_focus` only moves focus inside the browser; the NSWindow must be key
// too, or keystrokes keep going to the host (B1b, live probe).
void aui_cef_focus_child(void *child_root_view) {
  NSWindow *cw = window_of(child_root_view);
  if (cw && !cw.isKeyWindow) [cw makeKeyWindow];
}

// Detach before closing, so the parent never holds a dying child.
void aui_cef_detach(void *child_root_view) {
  NSWindow *cw = window_of(child_root_view);
  if (cw && cw.parentWindow) [cw.parentWindow removeChildWindow:cw];
}

// Runs `f(ctx)` on the main queue's next turn: outside whatever host update
// (a gpui entity update, a render) asked for it. Creating and showing a page
// window synchronously inside a gpui update lost that update (B1a, live).
void aui_cef_defer(void (*f)(void *), void *ctx) {
  dispatch_async(dispatch_get_main_queue(), ^{ f(ctx); });
}

// MARK: - The page window never becomes main (B1b-L2)

static const void *kNeverMainKey = &kNeverMainKey;

static NSMutableSet<NSString *> *g_patched_classes = nil;
static NSMutableDictionary<NSString *, NSValue *> *g_original_imps = nil;

static BOOL aui_flagged_can_become_main(id self, SEL _cmd) {
  if ([objc_getAssociatedObject(self, kNeverMainKey) boolValue]) return NO;
  NSString *name = NSStringFromClass([self class]);
  NSValue *boxed = [g_original_imps objectForKey:name];
  IMP orig = boxed ? (IMP)[boxed pointerValue] : NULL;
  if (orig) return ((BOOL (*)(id, SEL))orig)(self, _cmd);
  Class sup = class_getSuperclass([self class]);
  Method m = sup ? class_getInstanceMethod(sup, _cmd) : NULL;
  if (m) {
    IMP imp = method_getImplementation(m);
    if (imp && imp != (IMP)aui_flagged_can_become_main) return ((BOOL (*)(id, SEL))imp)(self, _cmd);
  }
  return YES;
}

// Flags THAT window instance and swizzles its class (once per class) so
// `canBecomeMainWindow` → NO on flagged instances, so the host window keeps
// its coloured traffic lights while the page has focus. Flagged per instance:
// other CEF windows (DevTools, popups) of the same class lack the associated-
// object flag and keep the original behaviour. `canBecomeKey` is untouched,
// so typing into the page keeps working. Never calls `object_setClass`.
void aui_cef_never_main(void *child_root_view) {
  NSWindow *cw = window_of(child_root_view);
  if (!cw) return;
  objc_setAssociatedObject(cw, kNeverMainKey, @YES, OBJC_ASSOCIATION_RETAIN_NONATOMIC);
  Class cls = [cw class];
  NSString *name = NSStringFromClass(cls);
  if (!g_patched_classes) g_patched_classes = [NSMutableSet set];
  if (!g_original_imps) g_original_imps = [NSMutableDictionary dictionary];
  if ([g_patched_classes containsObject:name]) return;
  SEL sel = @selector(canBecomeMainWindow);
  Method m = class_getInstanceMethod(cls, sel);
  const char *types = m ? method_getTypeEncoding(m) : "B@:";
  IMP prev = class_replaceMethod(cls, sel, (IMP)aui_flagged_can_become_main, types);
  [g_original_imps setObject:[NSValue valueWithPointer:prev] forKey:name];
  [g_patched_classes addObject:name];
}

// MARK: - Flat page windows: no shadow, no corner rounding (R1)

static const void *kFlatKey = &kFlatKey;
static const void *kFlatLoggedKey = &kFlatLoggedKey;

static NSMutableSet<NSString *> *g_flat_patched = nil;
static NSMutableDictionary<NSString *, NSValue *> *g_flat_radius_imps = nil;
static NSMutableDictionary<NSString *, NSValue *> *g_flat_mask_imps = nil;

static CGFloat aui_flagged_corner_radius(id self, SEL _cmd) {
  if ([objc_getAssociatedObject(self, kFlatKey) boolValue]) return 0.0;
  NSString *name = NSStringFromClass([self class]);
  NSValue *boxed = [g_flat_radius_imps objectForKey:name];
  IMP orig = boxed ? (IMP)[boxed pointerValue] : NULL;
  if (orig) return ((CGFloat (*)(id, SEL))orig)(self, _cmd);
  return 0.0;
}

static id aui_flagged_corner_mask(id self, SEL _cmd) {
  if ([objc_getAssociatedObject(self, kFlatKey) boolValue]) return nil;
  NSString *key = [NSString stringWithFormat:@"%@:%@", NSStringFromClass([self class]), NSStringFromSelector(_cmd)];
  NSValue *boxed = [g_flat_mask_imps objectForKey:key];
  IMP orig = boxed ? (IMP)[boxed pointerValue] : NULL;
  if (orig) return ((id (*)(id, SEL))orig)(self, _cmd);
  return nil;
}

static NSMutableDictionary<NSString *, NSValue *> *g_flat_key_imps = nil;

// Borderless windows answer NO to `canBecomeKeyWindow` by default; a flat page
// window must still take the keyboard (typing into the page).
static BOOL aui_flagged_can_become_key(id self, SEL _cmd) {
  if ([objc_getAssociatedObject(self, kFlatKey) boolValue]) return YES;
  NSValue *boxed = [g_flat_key_imps objectForKey:NSStringFromClass([self class])];
  IMP orig = boxed ? (IMP)[boxed pointerValue] : NULL;
  if (orig) return ((BOOL (*)(id, SEL))orig)(self, _cmd);
  Class sup = class_getSuperclass([self class]);
  Method m = sup ? class_getInstanceMethod(sup, _cmd) : NULL;
  if (m) {
    IMP imp = method_getImplementation(m);
    if (imp && imp != (IMP)aui_flagged_can_become_key) return ((BOOL (*)(id, SEL))imp)(self, _cmd);
  }
  return NO;
}

static void aui_swizzle_can_become_key_once(Class cls, NSString *name) {
  if (!g_flat_key_imps) g_flat_key_imps = [NSMutableDictionary dictionary];
  if ([g_flat_key_imps objectForKey:name]) return;
  SEL sel = @selector(canBecomeKeyWindow);
  Method m = class_getInstanceMethod(cls, sel);
  const char *types = m ? method_getTypeEncoding(m) : "B@:";
  IMP prev = class_replaceMethod(cls, sel, (IMP)aui_flagged_can_become_key, types);
  [g_flat_key_imps setObject:[NSValue valueWithPointer:prev] forKey:name];
}

// Swizzles one private corner selector on `cls` (once per class+selector),
// guarded so a missing selector is a no-op, never a crash. Never touches the
// style mask (borderless would break `canBecomeKeyWindow` and typing) and
// never calls `object_setClass`.
static BOOL aui_swizzle_corner_once(Class cls, NSString *name, SEL sel, BOOL isRadius) {
  if (![cls instancesRespondToSelector:sel]) return NO;
  Method m = class_getInstanceMethod(cls, sel);
  if (!m) return NO;
  if (!g_flat_patched) g_flat_patched = [NSMutableSet set];
  NSString *key = isRadius ? [@"R:" stringByAppendingString:name] : [@"M:" stringByAppendingString:name];
  key = [key stringByAppendingFormat:@":%@", NSStringFromSelector(sel)];
  if ([g_flat_patched containsObject:key]) return YES;
  const char *types = method_getTypeEncoding(m);
  IMP prev;
  if (isRadius) {
    if (!g_flat_radius_imps) g_flat_radius_imps = [NSMutableDictionary dictionary];
    prev = class_replaceMethod(cls, sel, (IMP)aui_flagged_corner_radius, types ? types : "d@:");
    [g_flat_radius_imps setObject:[NSValue valueWithPointer:prev] forKey:name];
  } else {
    if (!g_flat_mask_imps) g_flat_mask_imps = [NSMutableDictionary dictionary];
    prev = class_replaceMethod(cls, sel, (IMP)aui_flagged_corner_mask, types ? types : "@@:");
    NSString *impKey = [NSString stringWithFormat:@"%@:%@", name, NSStringFromSelector(sel)];
    [g_flat_mask_imps setObject:[NSValue valueWithPointer:prev] forKey:impKey];
  }
  [g_flat_patched addObject:key];
  return YES;
}

// Flattens a page/popup window: no shadow, no system corner rounding, in
// every focus state. Focus/key behaviour is untouched (style mask kept, so
// `canBecomeKeyWindow` and typing keep working). Idempotent per instance.
void aui_cef_flatten_window(void *child_root_view) {
  NSWindow *cw = window_of(child_root_view);
  if (!cw) return;
  cw.hasShadow = NO;
  [cw invalidateShadow];
  objc_setAssociatedObject(cw, kFlatKey, @YES, OBJC_ASSOCIATION_RETAIN_NONATOMIC);
  Class cls = [cw class];
  NSString *name = NSStringFromClass(cls);
  // Titled windows get the system's corner mask (large on macOS 26) whatever
  // `_cornerRadius` says — found live: the swizzles alone left the corners
  // rounded. Borderless windows are plain rectangles; keep key-ability.
  aui_swizzle_can_become_key_once(cls, name);
  if (cw.styleMask & NSWindowStyleMaskTitled) {
    NSRect frame = cw.frame;
    cw.styleMask = NSWindowStyleMaskBorderless;
    [cw setFrame:frame display:YES];
  }
  SEL radiusSel = NSSelectorFromString(@"_cornerRadius");
  SEL getMaskSel = NSSelectorFromString(@"_getCornerMask");
  SEL maskSel = NSSelectorFromString(@"_cornerMask");
  BOOL radiusFound = aui_swizzle_corner_once(cls, name, radiusSel, YES);
  BOOL getMaskFound = aui_swizzle_corner_once(cls, name, getMaskSel, NO);
  BOOL maskFound = aui_swizzle_corner_once(cls, name, maskSel, NO);
  if (![objc_getAssociatedObject(cw, kFlatLoggedKey) boolValue] && getenv("AUI_CEF_TRACE")) {
    objc_setAssociatedObject(cw, kFlatLoggedKey, @YES, OBJC_ASSOCIATION_RETAIN_NONATOMIC);
    NSLog(@"aui-cef flat: class=%s styleMask=0x%lx hasShadow=%d _cornerRadius=%d _getCornerMask=%d _cornerMask=%d",
          class_getName(cls), (unsigned long)cw.styleMask, (int)cw.hasShadow,
          (int)radiusFound, (int)getMaskFound, (int)maskFound);
  }
}

// Probe getters: the page window's `hasShadow` (1/0, -1 for nil) and what its
// `_cornerRadius` now returns (-1 when the selector is absent or nil).
int aui_cef_window_has_shadow(void *window) {
  NSWindow *w = (__bridge NSWindow *)window;
  if (!w) return -1;
  return w.hasShadow ? 1 : 0;
}

double aui_cef_window_corner_radius(void *window) {
  NSWindow *w = (__bridge NSWindow *)window;
  if (!w) return -1;
  SEL sel = NSSelectorFromString(@"_cornerRadius");
  if (![w respondsToSelector:sel]) return -1;
  IMP imp = [w methodForSelector:sel];
  if (!imp) return -1;
  return (double)((CGFloat (*)(id, SEL))imp)(w, sel);
}

// MARK: - Probe helpers (examples/probe.rs drives real key events)
#import <CoreGraphics/CoreGraphics.h>
#include <unistd.h>

// Posts a Command-modified key down/up to this process (USB HID keycode,
// e.g. 40 = k, 8 = c, 17 = t).
void aui_cef_post_cmd_key(unsigned short keycode, int down) {
  CGEventRef e = CGEventCreateKeyboardEvent(NULL, (CGKeyCode)keycode, down ? true : false);
  if (!e) return;
  CGEventSetFlags(e, kCGEventFlagMaskCommand);
  CGEventPostToPid(getpid(), e);
  CFRelease(e);
}

int aui_cef_window_count(void) { return (int)[NSApp windows].count; }

void *aui_cef_main_window(void) { return (__bridge void *)NSApp.mainWindow; }

void *aui_cef_key_window(void) { return (__bridge void *)NSApp.keyWindow; }

// Probe: the page window's `[cw class]` name (static storage, do not free)
// and whether a window can become main (1/0).
const char *aui_cef_window_class_name(void *window) {
  NSWindow *w = (__bridge NSWindow *)window;
  if (!w) return "";
  return class_getName([w class]);
}

int aui_cef_window_can_become_main(void *window) {
  NSWindow *w = (__bridge NSWindow *)window;
  if (!w) return -1;
  return w.canBecomeMainWindow ? 1 : 0;
}

// MARK: - Overlay-spike probes (examples/overlay.rs, S1 spike; additive)

// The NSWindow hosting `view` (NULL when nil).
void *aui_overlay_window(void *view) {
  NSView *v = (__bridge NSView *)view;
  if (!v) return NULL;
  return (__bridge void *)v.window;
}

// The host window's first child window — the CEF page (NULL when none yet).
void *aui_overlay_first_child(void *view) {
  NSView *v = (__bridge NSView *)view;
  NSWindow *w = v ? v.window : nil;
  if (!w || w.childWindows.count == 0) return NULL;
  return (__bridge void *)w.childWindows[0];
}

// `[w level]` (-1 for NULL).
long aui_overlay_level(void *window) {
  NSWindow *w = (__bridge NSWindow *)window;
  if (!w) return -1;
  return (long)w.level;
}

// 1 when `a` sorts before `b` in `[NSWindow windowNumbersWithOptions:0]`
// (earlier = frontmost), 0 when it does not, -1 when either window is
// absent from the list.
int aui_overlay_is_above(void *a, void *b) {
  NSWindow *wa = (__bridge NSWindow *)a;
  NSWindow *wb = (__bridge NSWindow *)b;
  if (!wa || !wb) return -1;
  NSArray<NSNumber *> *order = [NSWindow windowNumbersWithOptions:0];
  NSUInteger ia = [order indexOfObject:@(wa.windowNumber)];
  NSUInteger ib = [order indexOfObject:@(wb.windowNumber)];
  if (ia == NSNotFound || ib == NSNotFound) return -1;
  return ia < ib ? 1 : 0;
}

// 1 when `window` is the key window (0 for NULL or not key).
int aui_overlay_is_key(void *window) {
  NSWindow *w = (__bridge NSWindow *)window;
  if (!w) return 0;
  return w.isKeyWindow ? 1 : 0;
}

// Shifts the host window's frame by (dx, dy) screen points.
void aui_overlay_move_host(void *view, double dx, double dy) {
  NSView *v = (__bridge NSView *)view;
  NSWindow *w = v ? v.window : nil;
  if (!w) return;
  NSRect f = w.frame;
  f.origin.x += dx;
  f.origin.y += dy;
  [w setFrame:f display:YES];
}

// The window's frame in screen coordinates (all zeros for NULL).
void aui_overlay_frame(void *window, double *x, double *y, double *w, double *h) {
  NSWindow *ww = (__bridge NSWindow *)window;
  if (!ww) {
    if (x) *x = 0; if (y) *y = 0; if (w) *w = 0; if (h) *h = 0;
    return;
  }
  NSRect f = ww.frame;
  if (x) *x = f.origin.x; if (y) *y = f.origin.y; if (w) *w = f.size.width; if (h) *h = f.size.height;
}

// `[w windowNumber]` (-1 for NULL): the id `screencapture -l` wants.
long aui_overlay_number(void *window) {
  NSWindow *w = (__bridge NSWindow *)window;
  if (!w) return -1;
  return (long)w.windowNumber;
}

// The pointer router (A-039): the page is its own child window, so when the
// pointer moves from the host's content into a page the host sees no move
// that leaves its element: a tooltip or hover state under the pointer stays
// up until the pointer comes back. One local monitor per process watches
// mouse moves and reports each arrival on a visible page window, once per
// arrival, with the point in the host's content view (top-left origin,
// points). The event always goes on to the page; the host must only queue.
typedef void (*AuiCefPointerFn)(double x, double y);
static AuiCefPointerFn aui_cef_pointer_fn = NULL;
static id aui_cef_pointer_monitor = nil;
static __weak NSWindow *aui_cef_pointer_page = nil;

void aui_cef_set_pointer_router(AuiCefPointerFn f) {
  aui_cef_pointer_fn = f;
  if (aui_cef_pointer_monitor || !f) return;
  NSEventMask mask = NSEventMaskMouseMoved | NSEventMaskMouseEntered;
  aui_cef_pointer_monitor = [NSEvent addLocalMonitorForEventsMatchingMask:mask handler:^NSEvent *(NSEvent *event) {
    AuiCefPointerFn route = aui_cef_pointer_fn;
    NSWindow *cw = event.window;
    // Seen live: a move over a page that is not key carries no window, so
    // the page is found under the pointer instead.
    if (!cw) {
      NSPoint at = [NSEvent mouseLocation];
      for (NSWindow *w in NSApp.orderedWindows) {
        if (w.visible && NSPointInRect(at, w.frame) && [objc_getAssociatedObject(w, kAuiCefPageKey) boolValue]) {
          cw = w;
          break;
        }
      }
    }
    BOOL page = cw && [objc_getAssociatedObject(cw, kAuiCefPageKey) boolValue] && !aui_cef_window_hidden(cw);
    if (!page) {
      aui_cef_pointer_page = nil;
      return event;
    }
    if (aui_cef_pointer_page == cw) return event;
    aui_cef_pointer_page = cw;
    NSWindow *pw = cw.parentWindow;
    NSView *pv = pw.contentView;
    if (!route || !pw || !pv) return event;
    NSPoint onScreen = [NSEvent mouseLocation];
    NSPoint inParent = [pv convertPoint:[pw convertPointFromScreen:onScreen] fromView:nil];
    double y = pv.isFlipped ? inParent.y : NSHeight(pv.bounds) - inParent.y;
    route(inParent.x, y);
    return event;
  }];
}

// The wheel router (owner D6 follow-up, 2026-10-21): the page is its own
// child window, so a wheel over it never reaches the host. A Shift + sideways
// two-finger swipe over the right pane's page is the host's gesture (one
// pane screen per swipe), not the page's. One local monitor per process sees
// scroll-wheel events bound for a page window with Shift held and asks the
// host, synchronously, whether it claims this one — with the point in the
// host's content view (top-left origin, points), the precise deltas and the
// gesture's phase. A claimed event is the host's and is swallowed; anything
// else goes on to the page untouched. The host must answer without
// touching UI state (it only queues the event).
typedef int (*AuiCefWheelFn)(double x, double y, double dx, double dy, int phase, int momentum_phase, int precise);
static AuiCefWheelFn aui_cef_wheel_fn = NULL;
static id aui_cef_wheel_monitor = nil;

void aui_cef_set_wheel_router(AuiCefWheelFn f) {
  aui_cef_wheel_fn = f;
  if (aui_cef_wheel_monitor || !f) return;
  aui_cef_wheel_monitor = [NSEvent addLocalMonitorForEventsMatchingMask:NSEventMaskScrollWheel handler:^NSEvent *(NSEvent *event) {
    AuiCefWheelFn route = aui_cef_wheel_fn;
    NSWindow *cw = event.window;
    if (!route || !cw) return event;
    if (!(event.modifierFlags & NSEventModifierFlagShift)) return event;
    if (![objc_getAssociatedObject(cw, kAuiCefPageKey) boolValue]) return event;
    // A hidden page takes no gesture, and the host's own window already saw it.
    if (aui_cef_window_hidden(cw)) return event;
    NSWindow *pw = cw.parentWindow;
    NSView *pv = pw.contentView;
    if (!pw || !pv) return event;
    NSPoint onScreen = [cw convertPointToScreen:event.locationInWindow];
    NSPoint inParent = [pv convertPoint:[pw convertPointFromScreen:onScreen] fromView:nil];
    double y = pv.isFlipped ? inParent.y : NSHeight(pv.bounds) - inParent.y;
    int claimed = route(inParent.x, y, event.scrollingDeltaX, event.scrollingDeltaY, (int)event.phase, (int)event.momentumPhase, event.hasPreciseScrollingDeltas ? 1 : 0);
    return claimed ? nil : event;
  }];
}

