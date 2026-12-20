#import "../../crates/macos/src/system/cursor_overlay/cursor_overlay_chrome_bridge.m"
#import "../../crates/macos/src/system/cursor_overlay/cursor_overlay_display_bridge.m"
#import "../../crates/macos/src/system/cursor_overlay/cursor_overlay_image_bridge.m"
#import "../../crates/macos/src/system/cursor_overlay/cursor_overlay_bridge.m"
#import <crt_externs.h>
#import <errno.h>
#import <limits.h>
#import <mach-o/dyld.h>
#import <poll.h>
#import <signal.h>
#import <spawn.h>
#import <stdlib.h>
#import <string.h>
#import <sys/wait.h>
#import <unistd.h>

static void require(bool condition, const char *message) {
    if (!condition) {
        fprintf(stderr, "%s\n", message);
        exit(1);
    }
}

static void settle(void) {
    [[NSRunLoop currentRunLoop] runUntilDate:[NSDate dateWithTimeIntervalSinceNow:0.05]];
}

// Pumps the run loop until the window server reports `condition`, for at most two seconds,
// because ordering reaches the window server asynchronously.
static bool eventually(bool (^condition)(void)) {
    for (int attempt = 0; attempt < 40; attempt += 1) {
        if (condition()) {
            return true;
        }
        settle();
    }
    return condition();
}

static NSWindow *plainWindow(NSRect frame) {
    NSWindow *window = [[NSWindow alloc] initWithContentRect:frame
                                                   styleMask:NSWindowStyleMaskBorderless
                                                     backing:NSBackingStoreBuffered
                                                       defer:NO];
    window.releasedWhenClosed = NO;
    window.backgroundColor = NSColor.grayColor;
    [window orderFrontRegardless];
    return window;
}

static NSArray<NSNumber *> *numbers(NSArray<NSWindow *> *windows) {
    NSMutableArray<NSNumber *> *result = [NSMutableArray array];
    for (NSWindow *window in windows) {
        [result addObject:@(window.windowNumber)];
    }
    return result;
}

// The window server's front-to-back order of `windows`, as other apps see it.
static NSArray<NSNumber *> *stacking(NSArray<NSNumber *> *windows) {
    NSMutableSet<NSNumber *> *wanted = [NSMutableSet setWithArray:windows];
    CFArrayRef list = CGWindowListCopyWindowInfo(kCGWindowListOptionOnScreenOnly, kCGNullWindowID);
    NSMutableArray<NSNumber *> *order = [NSMutableArray array];
    for (NSDictionary *info in (__bridge NSArray *)list) {
        NSNumber *number = info[(id)kCGWindowNumber];
        if ([wanted containsObject:number]) {
            [order addObject:number];
        }
    }
    CFRelease(list);
    return order;
}

typedef struct {
    pid_t pid;
    NSInteger windowNumber;
} HelperWindow;

static int runWindowHelper(int argc, char **argv) {
    if (argc != 7) {
        return 2;
    }
    pid_t parent = (pid_t)strtol(argv[2], NULL, 10);
    if (parent <= 0) {
        return 2;
    }
    @autoreleasepool {
        NSRect frame =
            NSMakeRect(atof(argv[3]), atof(argv[4]), atof(argv[5]), atof(argv[6]));
        NSApplication *app = [NSApplication sharedApplication];
        [app setActivationPolicy:NSApplicationActivationPolicyAccessory];
        [app finishLaunching];
        NSWindow *window = plainWindow(frame);
        settle();
        printf("%ld\n", (long)window.windowNumber);
        fflush(stdout);
        while (getppid() == parent) {
            [[NSRunLoop currentRunLoop] runUntilDate:[NSDate dateWithTimeIntervalSinceNow:0.02]];
        }
    }
    return 0;
}

static void stopHelperWindow(HelperWindow helper) {
    if (helper.pid <= 0) {
        return;
    }
    (void)kill(helper.pid, SIGTERM);
    for (int attempt = 0; attempt < 100; attempt += 1) {
        int status = 0;
        pid_t done = waitpid(helper.pid, &status, WNOHANG);
        if (done == helper.pid || (done < 0 && errno == ECHILD)) {
            return;
        }
        usleep(20000);
    }
    (void)kill(helper.pid, SIGKILL);
    (void)waitpid(helper.pid, NULL, 0);
}

static HelperWindow launchHelperWindow(NSRect frame) {
    char executable[PATH_MAX];
    uint32_t size = sizeof(executable);
    require(_NSGetExecutablePath(executable, &size) == 0,
            "helper executable path must resolve");
    int output[2];
    require(pipe(output) == 0, "helper pipe must open");
    char parent[32];
    char x[32];
    char y[32];
    char width[32];
    char height[32];
    snprintf(parent, sizeof(parent), "%d", (int)getpid());
    snprintf(x, sizeof(x), "%.17g", frame.origin.x);
    snprintf(y, sizeof(y), "%.17g", frame.origin.y);
    snprintf(width, sizeof(width), "%.17g", frame.size.width);
    snprintf(height, sizeof(height), "%.17g", frame.size.height);
    char *arguments[] = {executable, "--window-helper", parent, x, y, width, height, NULL};
    posix_spawn_file_actions_t actions;
    require(posix_spawn_file_actions_init(&actions) == 0,
            "helper spawn actions must initialize");
    require(posix_spawn_file_actions_adddup2(&actions, output[1], STDOUT_FILENO) == 0,
            "helper output must redirect");
    (void)posix_spawn_file_actions_addclose(&actions, output[0]);
    (void)posix_spawn_file_actions_addclose(&actions, output[1]);
    pid_t pid = 0;
    int spawned =
        posix_spawn(&pid, executable, &actions, NULL, arguments, *_NSGetEnviron());
    (void)posix_spawn_file_actions_destroy(&actions);
    close(output[1]);
    if (spawned != 0) {
        close(output[0]);
        require(false, "helper process must spawn");
    }
    char line[64] = {0};
    size_t used = 0;
    long number = 0;
    for (;;) {
        struct pollfd ready = {.fd = output[0], .events = POLLIN};
        int polled = poll(&ready, 1, 2000);
        if (polled < 0 && errno == EINTR) {
            continue;
        }
        if (polled <= 0 || !(ready.revents & POLLIN)) {
            break;
        }
        ssize_t bytes = read(output[0], line + used, sizeof(line) - 1 - used);
        if (bytes < 0 && errno == EINTR) {
            continue;
        }
        if (bytes <= 0) {
            break;
        }
        used += (size_t)bytes;
        line[used] = '\0';
        char *end = NULL;
        long parsed = strtol(line, &end, 10);
        if (end > line && *end == '\n') {
            number = parsed;
            break;
        }
        if (used + 1 == sizeof(line)) {
            break;
        }
    }
    close(output[0]);
    if (number <= 0) {
        stopHelperWindow((HelperWindow){.pid = pid, .windowNumber = 0});
        require(false, "helper window must report its window number");
    }
    return (HelperWindow){.pid = pid, .windowNumber = (NSInteger)number};
}

int main(int argc, char **argv) {
    if (argc > 1 && strcmp(argv[1], "--window-helper") == 0) {
        return runWindowHelper(argc, argv);
    }
    @autoreleasepool {
        NSApplication *app = [NSApplication sharedApplication];
        [app setActivationPolicy:NSApplicationActivationPolicyAccessory];
        [app finishLaunching];
        NSRect frame = NSMakeRect(200.0, 200.0, 400.0, 300.0);
        NSWindow *target = plainWindow(frame);
        settle();

        agent_desktop_cursor_overlay_anchor((uint32_t)getpid(), 20.0, 20.0);
        require(ADAnchorWindow == 0 && ADAnchorState == ADOwnerAnchorUnanchored,
                "a point outside the owner's windows must not anchor");
        NSRect topLeft = ADTopLeftRect(frame);
        CGPoint corner = CGPointMake(NSMinX(topLeft) + 10.0, NSMinY(topLeft) + 10.0);
        require(eventually(^bool {
                    agent_desktop_cursor_overlay_anchor((uint32_t)getpid(), corner.x, corner.y);
                    return ADAnchorWindow == target.windowNumber;
                }),
                "the owner's window under the point must anchor");

        NSRect inner = NSMakeRect(NSMaxX(frame) - 180.0, NSMinY(frame) + 10.0, 160.0, 100.0);
        ADCursorWindow = ADWindow(inner);
        ADBubbleWindow = ADBubble();
        [ADBubbleWindow setFrame:NSOffsetRect(inner, 20.0, -20.0) display:NO];
        ADRipple = ADRippleWindow();
        [ADRipple setFrameOrigin:inner.origin];
        ADStackWindows(ADCursorWindow, ADBubbleWindow, ADRipple);
        ADPlace(ADCursorWindow);
        ADRipplePlay(ADRipple);
        ADHighlightShow(inner, 1.0);
        ADPlace(ADBubbleWindow);
        settle();

        NSArray<NSWindow *> *overlay = @[ ADBubbleWindow, ADCursorWindow, ADHighlightWindow, ADRipple ];
        NSArray<NSWindow *> *anchored = [overlay arrayByAddingObject:target];
        NSArray<NSNumber *> *anchoredNumbers = numbers(anchored);
        require(eventually(^bool {
                    return [stacking(anchoredNumbers) isEqualToArray:anchoredNumbers];
                }),
                "anchored overlay must stack label, cursor, highlight, ripple directly above the target");
        for (NSWindow *window in overlay) {
            require(window.level == NSNormalWindowLevel, "anchored overlay must use the normal level");
        }

        HelperWindow cover = launchHelperWindow(frame);
        require(cover.pid > 0 && cover.pid != getpid(),
                "the cover window must belong to a separate helper process");
        NSArray<NSNumber *> *covered =
            [@[ @(cover.windowNumber) ] arrayByAddingObjectsFromArray:anchoredNumbers];
        require(eventually(^bool {
                    return [stacking(covered) isEqualToArray:covered];
                }),
                "an unrelated window in front of the target must cover the overlay");
        require(ADAnchorWindow == target.windowNumber,
                "an unrelated cover window must not replace the target anchor");
        agent_desktop_cursor_overlay_idle();
        require(eventually(^bool {
                    return ADAnchorWindow == target.windowNumber &&
                           [stacking(covered) isEqualToArray:covered];
                }),
                "periodic refresh must keep the overlay below an unrelated window in front");

        [target orderFrontRegardless];
        require(eventually(^bool {
                    return [stacking(@[ @(target.windowNumber), @(cover.windowNumber) ]).firstObject
                        isEqualToNumber:@(target.windowNumber)];
                }),
                "the target must come to the front");
        agent_desktop_cursor_overlay_reanchor();
        NSArray<NSNumber *> *raised = [anchoredNumbers arrayByAddingObject:@(cover.windowNumber)];
        require(eventually(^bool {
                    return [stacking(raised) isEqualToArray:raised];
                }),
                "the overlay must follow the target when it is raised again");
        stopHelperWindow(cover);
        require(eventually(^bool {
                    return stacking(@[ @(cover.windowNumber) ]).count == 0;
                }),
                "the helper window must close cleanly");

        agent_desktop_cursor_overlay_anchor(0, corner.x, corner.y);
        settle();
        require(ADCursorWindow.level == ADCursorLevel && ADBubbleWindow.level == ADCursorLevel,
                "without an owner the cursor and label must return above every window");
        require(ADHighlightWindow.level == ADEffectLevel && ADRipple.level == ADEffectLevel,
                "without an owner the effects must return to their own level");

        require(eventually(^bool {
                    agent_desktop_cursor_overlay_anchor((uint32_t)getpid(), corner.x, corner.y);
                    return ADAnchorWindow == target.windowNumber;
                }),
                "the target must anchor the overlay again after an ownerless anchor");

        NSWindow *away = plainWindow(NSMakeRect(200.0, 40.0, 300.0, 120.0));
        settle();
        NSRect awayTopLeft = ADTopLeftRect(away.frame);
        CGPoint awayCorner =
            CGPointMake(NSMinX(awayTopLeft) + 10.0, NSMinY(awayTopLeft) + 10.0);
        require(eventually(^bool {
                    agent_desktop_cursor_overlay_anchor((uint32_t)getpid(), awayCorner.x,
                                                        awayCorner.y);
                    return ADAnchorWindow == away.windowNumber;
                }),
                "a second window under the point must anchor the overlay");
        [away setFrameOrigin:NSMakePoint(700.0, 40.0)];
        require(eventually(^bool {
                    agent_desktop_cursor_overlay_reanchor();
                    return !ADCursorWindow.isVisible && !ADBubbleWindow.isVisible &&
                           !ADHighlightWindow.isVisible && !ADRipple.isVisible;
                }),
                "a target that moved away must hide the overlay instead of raising it above every window");
        require(ADAnchorWindow == 0 && ADCursorWindow.level == NSNormalWindowLevel,
                "a hidden overlay must drop its window and keep the normal level");

        require(eventually(^bool {
                    agent_desktop_cursor_overlay_anchor((uint32_t)getpid(), corner.x, corner.y);
                    return ADAnchorWindow == target.windowNumber;
                }),
                "the target must anchor the overlay again when the point returns to it");
        agent_desktop_cursor_overlay_show();
        require(eventually(^bool {
                    return ADCursorWindow.isVisible && ADCursorWindow.level == NSNormalWindowLevel;
                }),
                "the overlay must show above the target again after it was hidden");

        [target orderOut:nil];
        require(eventually(^bool {
                    agent_desktop_cursor_overlay_reanchor();
                    return !ADCursorWindow.isVisible && !ADBubbleWindow.isVisible &&
                           !ADHighlightWindow.isVisible && !ADRipple.isVisible;
                }),
                "a target window that closed must hide the overlay instead of raising it above every window");
        require(ADAnchorWindow == 0 && ADCursorWindow.level == NSNormalWindowLevel,
                "a closed target must leave the overlay hidden at the normal level");
        agent_desktop_cursor_overlay_reanchor();
        agent_desktop_cursor_overlay_show();
        settle();
        require(!ADCursorWindow.isVisible,
                "a refresh or show after the target closed must not raise the overlay");

        NSWindow *panel = plainWindow(NSMakeRect(200.0, 520.0, 300.0, 120.0));
        panel.level = NSPopUpMenuWindowLevel;
        settle();
        NSRect panelTopLeft = ADTopLeftRect(panel.frame);
        CGPoint panelCorner =
            CGPointMake(NSMinX(panelTopLeft) + 10.0, NSMinY(panelTopLeft) + 10.0);
        require(eventually(^bool {
                    agent_desktop_cursor_overlay_anchor((uint32_t)getpid(), panelCorner.x,
                                                        panelCorner.y);
                    return ADAnchorState == ADOwnerAnchorElevated && ADAnchorWindow == 0;
                }),
                "a window above the normal layer must leave the overlay unanchored");
        agent_desktop_cursor_overlay_show();
        require(eventually(^bool {
                    return ADCursorWindow.isVisible && ADCursorWindow.level == ADCursorLevel;
                }),
                "the overlay must float above a menu, popover or panel");

        NSWindow *stale = plainWindow(NSMakeRect(200.0, 40.0, 300.0, 120.0));
        settle();
        NSRect staleTopLeft = ADTopLeftRect(stale.frame);
        CGPoint staleCorner =
            CGPointMake(NSMinX(staleTopLeft) + 10.0, NSMinY(staleTopLeft) + 10.0);
        require(eventually(^bool {
                    agent_desktop_cursor_overlay_anchor((uint32_t)getpid(), staleCorner.x,
                                                        staleCorner.y);
                    return ADAnchorWindow == stale.windowNumber;
                }),
                "the target must anchor before an ownerless anchor floats it");
        agent_desktop_cursor_overlay_anchor(0, staleCorner.x, staleCorner.y);
        [stale setFrameOrigin:NSMakePoint(700.0, 250.0)];
        require(eventually(^bool {
                    NSInteger window = 0;
                    bool stacked = true;
                    return ADOwnerWindowAt(getpid(), staleCorner, &window, &stacked) ==
                           ADOwnerAnchorMissing;
                }),
                "the moved target must leave the anchor point");
        agent_desktop_cursor_overlay_anchor((uint32_t)getpid(), staleCorner.x, staleCorner.y);
        require(ADAnchorState == ADOwnerAnchorUnanchored && ADCursorWindow.isVisible,
                "a fresh anchor at a target that moved away must float instead of staying missing");

        agent_desktop_cursor_overlay_stop();
        [stale close];
        [panel close];
        [away close];
        [target close];
    }
    return 0;
}
