// The page is drawn under the window's top bar, so macOS never sees a double-click there. This does what the person chose for
// it in System Settings. A single press goes on as before, so the bar still moves the window.
#import <AppKit/AppKit.h>

static BOOL on_bar(NSEvent *e) {
    NSWindow *w = e.window;
    if (!w || [w isKindOfClass:NSPanel.class] || w.attachedSheet || !(w.styleMask & NSWindowStyleMaskFullSizeContentView)) return NO;
    // In full screen there is no bar, and this is the whole window.
    if (e.locationInWindow.y < NSMaxY(w.contentLayoutRect)) return NO;
    for (NSWindowButton b = NSWindowCloseButton; b <= NSWindowZoomButton; b++) {
        NSButton *light = [w standardWindowButton:b];
        if (light && NSPointInRect([light convertPoint:e.locationInWindow fromView:nil], light.bounds)) return NO;
    }
    return YES;
}

static void watch(void) {
    [NSEvent addLocalMonitorForEventsMatchingMask:NSEventMaskLeftMouseDown handler:^NSEvent *(NSEvent *e) {
        if (e.clickCount != 2 || !on_bar(e)) return e;
        NSString *how = [NSUserDefaults.standardUserDefaults stringForKey:@"AppleActionOnDoubleClick"];
        if ([how isEqualToString:@"Minimize"]) [e.window performMiniaturize:nil];
        // "Maximize", "Fill" or never chosen.
        else if (![how isEqualToString:@"None"]) [e.window performZoom:nil];
        return nil;
    }];
}

// Waits for a window, because the hub and the commands run this program without one.
__attribute__((constructor)) static void start(void) {
    @autoreleasepool {
        __block id once = [NSNotificationCenter.defaultCenter addObserverForName:NSWindowDidBecomeKeyNotification object:nil queue:nil usingBlock:^(__unused NSNotification *n) {
            if (!once) return;
            [NSNotificationCenter.defaultCenter removeObserver:once];
            once = nil;
            watch();
        }];
    }
}
