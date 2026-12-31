// The app around blood/phone.blood. Blood's own UIKit host draws it and passes on touches and the keyboard.
#import <UIKit/UIKit.h>
#import "BloodViewController.h"
#import "ScrollVelocity.h"

// Pairing.swift
@interface PhoneRelay : NSObject
@property(class, readonly) PhoneRelay *shared;
- (void)start;
- (void)stop;
- (void)forget;
- (void)pair:(UIViewController *)screen;
- (void)scan:(UIViewController *)screen;
@end

// The view inside Blood's controller. It takes the same events there.
@interface BloodSurface : UIView
- (BOOL)send:(uint32_t)kind mods:(uint32_t)mods a:(int32_t)a b:(int32_t)b text:(NSData *)text;
@end

// Observe the real touch lifecycle while leaving BloodSurface's own touch,
// keyboard, accessibility and hit-test handling intact. Its pinned host sends
// no Up after a scroll drag, so use app-owned end/cancel events after super.
static const uint32_t TLTouchEnd = 0x544c0001u;
static const uint32_t TLTouchCancel = 0x544c0002u;
@interface ThreadlaneWindow : UIWindow {
    TLScrollVelocity _velocity;
}
@property(nonatomic, weak) BloodSurface *surface;
@property(nonatomic, weak) UITouch *scrollTouch;
@property(nonatomic) BOOL multipleTouches;
- (void)cancelScroll;
@end
@implementation ThreadlaneWindow
- (void)sendEvent:(UIEvent *)event {
    BOOL ended = NO, cancelled = NO;
    double releaseVelocity = 0.0;
    if (event.type == UIEventTypeTouches && self.surface) {
        NSSet<UITouch *> *touches = [event touchesForView:self.surface];
        for (UITouch *touch in touches) {
            if (touch.phase == UITouchPhaseBegan) {
                if (self.scrollTouch && self.scrollTouch != touch) self.multipleTouches = YES;
                if (!self.scrollTouch) { self.scrollTouch = touch; _velocity = (TLScrollVelocity){0}; }
            }
            if (touch == self.scrollTouch) {
                // UIKit owns the gesture. Observe its actual coalesced input
                // history without delivering a second drag or using predictions.
                for (UITouch *sample in [event coalescedTouchesForTouch:touch])
                    TLScrollRecord(&_velocity, sample.timestamp, [sample locationInView:self.surface].y);
                TLScrollRecord(&_velocity, touch.timestamp, [touch locationInView:self.surface].y);
                if (touch.phase == UITouchPhaseEnded || touch.phase == UITouchPhaseCancelled) {
                    ended = YES;
                    cancelled = self.multipleTouches || touch.phase == UITouchPhaseCancelled;
                    releaseVelocity = TLScrollReleaseVelocity(&_velocity);
                }
            }
        }
    }
    [super sendEvent:event];
    if (ended) {
        self.scrollTouch = nil;
        self.multipleTouches = NO;
        // Match the pinned host's fixed-point convention (16 units/point).
        // A nonzero rate marks Apple-sampled velocity, even when it is zero.
        int32_t velocity = (int32_t)llround(releaseVelocity * 16.0);
        int32_t rate = (int32_t)llround(UIScrollViewDecelerationRateNormal * 1000000.0);
        [self.surface send:cancelled ? TLTouchCancel : TLTouchEnd mods:0 a:velocity b:rate text:nil];
    }
}
- (void)cancelScroll {
    self.scrollTouch = nil;
    self.multipleTouches = NO;
    _velocity = (TLScrollVelocity){0};
    [self.surface send:TLTouchCancel mods:0 a:0 b:0 text:nil];
}
@end

@interface PhoneScene : UIResponder <UIWindowSceneDelegate>
@property(nonatomic) UIWindow *window;
@property(nonatomic) NSTimer *beat;
@property(nonatomic) NSURL *link;
@end

@implementation PhoneScene
- (void)scene:(UIScene *)scene willConnectToSession:(UISceneSession *)session options:(UISceneConnectionOptions *)options {
    (void)session; (void)options;
    NSURL *home = [NSFileManager.defaultManager URLForDirectory:NSApplicationSupportDirectory inDomain:NSUserDomainMask
                                              appropriateForURL:nil create:YES error:nil];
    home = [home URLByAppendingPathComponent:@"Threadlane"];
    setenv("THREADLANE_BLOOD_HOME", home.fileSystemRepresentation, 1);
    self.link = [home URLByAppendingPathComponent:@"open"];
    self.window = [[ThreadlaneWindow alloc] initWithWindowScene:(UIWindowScene *)scene];
    self.window.rootViewController = [[BloodViewController alloc] initWithSnapshotURL:[home URLByAppendingPathComponent:@"unused"]];
    [self.window makeKeyAndVisible];
}
// Blood asks for frames only while something moves, so this looks for news from the Mac in between.
- (void)sceneDidBecomeActive:(UIScene *)scene {
    (void)scene;
    [self.beat invalidate];
    BloodSurface *surface = (BloodSurface *)self.window.rootViewController.view.subviews.firstObject;
    ((ThreadlaneWindow *)self.window).surface = surface;
    self.beat = [NSTimer scheduledTimerWithTimeInterval:0.1 repeats:YES block:^(NSTimer *timer) {
        (void)timer;
        [surface send:1 mods:0 a:0 b:0 text:nil];
        [self openLink];
    }];
}
- (void)sceneWillEnterForeground:(UIScene *)scene { (void)scene; [PhoneRelay.shared start]; }
- (void)sceneDidEnterBackground:(UIScene *)scene { (void)scene; [PhoneRelay.shared stop]; }
// phone.blood leaves the address of a pressed link in a file, or what the relay part has to do.
- (void)openLink {
    NSString *text = [NSString stringWithContentsOfURL:self.link encoding:NSUTF8StringEncoding error:nil];
    if (!text) return;
    [NSFileManager.defaultManager removeItemAtURL:self.link error:nil];
    if ([text isEqualToString:@"threadlane:pair"]) { [PhoneRelay.shared pair:self.window.rootViewController]; return; }
    if ([text isEqualToString:@"threadlane:scan"]) { [PhoneRelay.shared scan:self.window.rootViewController]; return; }
    if ([text isEqualToString:@"threadlane:forget"]) { [PhoneRelay.shared forget]; return; }
    NSURL *url = [NSURL URLWithString:text];
    if ([@[@"https", @"http"] containsObject:url.scheme.lowercaseString ?: @""]) [UIApplication.sharedApplication openURL:url options:@{} completionHandler:nil];
}
- (void)sceneWillResignActive:(UIScene *)scene { (void)scene; [self.beat invalidate]; [(ThreadlaneWindow *)self.window cancelScroll]; }
@end

@interface PhoneApp : UIResponder <UIApplicationDelegate>
@end
@implementation PhoneApp
@end

int main(int argc, char *argv[]) {
    @autoreleasepool { return UIApplicationMain(argc, argv, nil, NSStringFromClass(PhoneApp.class)); }
}
