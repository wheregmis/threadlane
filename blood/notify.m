// System notifications with buttons on macOS. The UI library's own have none, and it reports only which one was pressed.
// alerts.blood decides what a notification says and which buttons it gets.
#import <Foundation/Foundation.h>
#import <UserNotifications/UserNotifications.h>
#include <stdint.h>

static NSMutableArray<NSData *> *presses;

static NSString *text(const uint8_t *at, uint64_t len) {
    return [[NSString alloc] initWithBytes:at length:len encoding:NSUTF8StringEncoding] ?: @"";
}

// Outside an app bundle macOS throws when it is asked for the notification center.
static UNUserNotificationCenter *center(void) {
    NSBundle *b = NSBundle.mainBundle;
    if (!b.bundleIdentifier.length || ![b.bundleURL.pathExtension isEqualToString:@"app"]) return nil;
    return UNUserNotificationCenter.currentNotificationCenter;
}

@interface TLPresses : NSObject <UNUserNotificationCenterDelegate>
@end
@implementation TLPresses
- (void)userNotificationCenter:(UNUserNotificationCenter *)c
    didReceiveNotificationResponse:(UNNotificationResponse *)r
             withCompletionHandler:(void (^)(void))done {
    NSString *act = r.actionIdentifier;
    if (![act isEqualToString:UNNotificationDismissActionIdentifier]) {
        if ([act isEqualToString:UNNotificationDefaultActionIdentifier]) act = @"";
        NSString *said = [r isKindOfClass:UNTextInputNotificationResponse.class] ? ((UNTextInputNotificationResponse *)r).userText : @"";
        NSString *row = [NSString stringWithFormat:@"%@\n%@\n%@", r.notification.request.identifier, act, said];
        @synchronized(TLPresses.class) { [presses addObject:[row dataUsingEncoding:NSUTF8StringEncoding]]; }
    }
    done();
}
@end

// Called before the window opens, because macOS starts the app for a press and then hands it over at once.
void threadlane_notices_start(__unused const uint8_t *dir, __unused uint64_t dir_len, __unused const uint8_t *of, __unused uint64_t of_len) {
    static TLPresses *kept;
    @autoreleasepool {
        presses = [NSMutableArray new];
        kept = [TLPresses new];
        center().delegate = kept;
    }
}

// The oldest press as "id\nbutton\ntext". 0 means none.
uint64_t threadlane_notices_next(uint8_t *out, uint64_t room) {
    @autoreleasepool {
        @synchronized(TLPresses.class) {
            NSData *row = presses.firstObject;
            if (!row) return 0;
            [presses removeObjectAtIndex:0];
            if (row.length > room) return 0;
            [row getBytes:out length:row.length];
            return row.length;
        }
    }
}

void threadlane_notices_remove(const uint8_t *id, uint64_t id_len) {
    @autoreleasepool { [center() removeDeliveredNotificationsWithIdentifiers:@[ text(id, id_len) ]]; }
}

// `acts` has one button a line. Its number is what a press reports. `reply` adds one to write an answer, `view` makes the
// only button open the app, and `may_ask` lets macOS ask the person for permission.
void threadlane_notices_show(const uint8_t *id, uint64_t id_len, const uint8_t *title, uint64_t title_len, const uint8_t *line, uint64_t line_len,
                             const uint8_t *body, uint64_t body_len, const uint8_t *acts, uint64_t acts_len, uint32_t reply, uint32_t view, uint32_t may_ask) {
    @autoreleasepool {
        UNUserNotificationCenter *c = center();
        if (!c) return;
        UNMutableNotificationContent *n = [UNMutableNotificationContent new];
        n.title = text(title, title_len);
        n.subtitle = text(line, line_len);
        n.body = text(body, body_len);
        n.sound = UNNotificationSound.defaultSound;
        NSString *names = text(acts, acts_len);
        NSMutableArray<UNNotificationAction *> *buttons = [NSMutableArray new];
        // An answer needs the person, so none is taken from a locked screen.
        UNNotificationActionOptions how = view ? UNNotificationActionOptionForeground : UNNotificationActionOptionAuthenticationRequired;
        if (names.length) for (NSString *name in [names componentsSeparatedByString:@"\n"])
            [buttons addObject:[UNNotificationAction actionWithIdentifier:[NSString stringWithFormat:@"%lu", (unsigned long)buttons.count] title:name options:how]];
        if (reply) [buttons addObject:[UNTextInputNotificationAction actionWithIdentifier:@"reply" title:@"Write an answer" options:how
                                                                     textInputButtonTitle:@"Send" textInputPlaceholder:@"Your answer"]];
        if (buttons.count) n.categoryIdentifier = [NSString stringWithFormat:@"%u%u\n%@", reply, view, names];
        UNNotificationRequest *r = [UNNotificationRequest requestWithIdentifier:text(id, id_len) content:n trigger:nil];
        void (^show)(void) = ^{
            if (!buttons.count) { [c addNotificationRequest:r withCompletionHandler:nil]; return; }
            // Setting the buttons replaces those of every other notification, so keep the ones still shown.
            [c getDeliveredNotificationsWithCompletionHandler:^(NSArray<UNNotification *> *shown) {
                [c getNotificationCategoriesWithCompletionHandler:^(NSSet<UNNotificationCategory *> *old) {
                    NSMutableSet *used = [NSMutableSet new], *next = [NSMutableSet new];
                    for (UNNotification *s in shown) [used addObject:s.request.content.categoryIdentifier];
                    for (UNNotificationCategory *k in old) if ([used containsObject:k.identifier] && ![k.identifier isEqualToString:n.categoryIdentifier]) [next addObject:k];
                    [next addObject:[UNNotificationCategory categoryWithIdentifier:n.categoryIdentifier actions:buttons intentIdentifiers:@[] options:0]];
                    [c setNotificationCategories:next];
                    [c addNotificationRequest:r withCompletionHandler:nil];
                }];
            }];
        };
        if (may_ask) [c requestAuthorizationWithOptions:UNAuthorizationOptionAlert | UNAuthorizationOptionBadge | UNAuthorizationOptionSound
                                      completionHandler:^(BOOL ok, __unused NSError *e) { if (ok) show(); }];
        else [c getNotificationSettingsWithCompletionHandler:^(UNNotificationSettings *s) {
            if (s.authorizationStatus == UNAuthorizationStatusAuthorized || s.authorizationStatus == UNAuthorizationStatusProvisional) show();
        }];
    }
}
