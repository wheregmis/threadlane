// The app around blood/phone.blood. Blood's own UIKit host draws it and passes on touches and the keyboard.
#import <UIKit/UIKit.h>
#import "BloodViewController.h"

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
    self.window = [[UIWindow alloc] initWithWindowScene:(UIWindowScene *)scene];
    self.window.rootViewController = [[BloodViewController alloc] initWithSnapshotURL:[home URLByAppendingPathComponent:@"unused"]];
    [self.window makeKeyAndVisible];
}
// Blood asks for frames only while something moves, so this looks for news from the Mac in between.
- (void)sceneDidBecomeActive:(UIScene *)scene {
    (void)scene;
    [self.beat invalidate];
    BloodSurface *surface = (BloodSurface *)self.window.rootViewController.view.subviews.firstObject;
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
- (void)sceneWillResignActive:(UIScene *)scene { (void)scene; [self.beat invalidate]; }
@end

@interface PhoneApp : UIResponder <UIApplicationDelegate>
@end
@implementation PhoneApp
@end

int main(int argc, char *argv[]) {
    @autoreleasepool { return UIApplicationMain(argc, argv, nil, NSStringFromClass(PhoneApp.class)); }
}
