// 独立沙盒实验。发送端不激活自身，接收端只检查本进程事件，不访问剪贴板。
#import <Cocoa/Cocoa.h>
#import <ApplicationServices/ApplicationServices.h>

static NSString *const ReceiverID = @"com.xpaste.masprobe.receiver";
static const uint64_t ProbeMarker = 0x5850415300000000ULL;
static const CGKeyCode KeyV = 9;

static BOOL maySend(BOOL allowed, BOOL samePath, pid_t receiver, pid_t front) {
    return allowed && samePath && receiver > 0 && receiver == front;
}

// 每次点击分配不同序号，不能用上一次残留的按下来匹配新的松开。
static BOOL receive(uint64_t *pending, BOOL down, uint64_t token, CGKeyCode key, BOOL command) {
    BOOL valid = (token & 0xffffffff00000000ULL) == ProbeMarker && key == KeyV && command;
    BOOL complete = valid && !down && *pending == token;
    *pending = valid && down ? token : 0;
    return complete;
}

static int selfTest(void) {
#define CHECK(expr) do { if (!(expr)) { fprintf(stderr, "自测失败：%s\n", #expr); return 1; } } while (0)
    CHECK(maySend(YES, YES, 12, 12));
    CHECK(!maySend(NO, YES, 12, 12));
    CHECK(!maySend(YES, NO, 12, 12));
    CHECK(!maySend(YES, YES, 12, 13));
    CHECK(!maySend(YES, YES, 0, 0));
    uint64_t pending = 0;
    CHECK(!receive(&pending, YES, 0, KeyV, YES));
    CHECK(!receive(&pending, NO, 0, KeyV, YES));
    CHECK(!receive(&pending, YES, ProbeMarker, KeyV, NO) && !pending);
    CHECK(!receive(&pending, YES, ProbeMarker, 8, YES) && !pending);
    CHECK(!receive(&pending, NO, ProbeMarker, KeyV, YES));
    CHECK(!receive(&pending, YES, ProbeMarker, KeyV, YES));
    CHECK(!receive(&pending, NO, ProbeMarker + 1, KeyV, YES));
    CHECK(!receive(&pending, YES, ProbeMarker, KeyV, YES));
    CHECK(receive(&pending, NO, ProbeMarker, KeyV, YES));
    CHECK(!receive(&pending, NO, ProbeMarker, KeyV, YES));
    puts("发送条件与按键配对自测通过");
    return 0;
#undef CHECK
}

@interface Probe : NSObject <NSApplicationDelegate>
@property(strong) NSWindow *window;
@property(strong) NSTextField *status;
@property(strong) NSTextField *permissions;
@end

@implementation Probe
- (void)refresh:(id)sender {
    self.permissions.stringValue = [NSString stringWithFormat:@"AX 信任：%@      事件发送：%@",
        AXIsProcessTrusted() ? @"是" : @"否", CGPreflightPostEventAccess() ? @"允许" : @"未允许"];
}

- (void)request:(id)sender {
    CGRequestPostEventAccess();
    [self refresh:nil];
    self.status.stringValue = @"若权限未更新，请在系统设置中核对授权并重启发送端。";
}

- (NSRunningApplication *)receiver {
    NSArray *apps = [NSRunningApplication runningApplicationsWithBundleIdentifier:ReceiverID];
    NSRunningApplication *receiver = apps.count == 1 ? apps.firstObject : nil;
    NSURL *dir = NSBundle.mainBundle.bundleURL.URLByDeletingLastPathComponent;
    NSURL *expected = [dir URLByAppendingPathComponent:@"Receiver.app" isDirectory:YES];
    BOOL samePath = [expected.URLByResolvingSymlinksInPath.path
                     isEqualToString:receiver.bundleURL.URLByResolvingSymlinksInPath.path];
    return samePath && !receiver.terminated ? receiver : nil;
}

- (void)checkWindow:(id)sender {
    pid_t pid = self.receiver.processIdentifier;
    if (pid <= 0) {
        self.status.stringValue = @"无法查询。请只启动同目录下的一个接收端。";
        return;
    }
    AXUIElementRef app = AXUIElementCreateApplication(pid);
    CFTypeRef window = NULL;
    AXError error = app ? AXUIElementCopyAttributeValue(app, kAXFocusedWindowAttribute, &window)
                        : kAXErrorInvalidUIElement;
    BOOL found = error == kAXErrorSuccess && window && CFGetTypeID(window) == AXUIElementGetTypeID();
    self.status.stringValue = [NSString stringWithFormat:@"AXError = %d，取得接收端焦点窗口：%@",
                               (int)error, found ? @"是" : @"否"];
    if (window) CFRelease(window);
    if (app) CFRelease(app);
}

- (void)sendOnce:(id)sender {
    [self refresh:nil];
    NSRunningApplication *receiver = self.receiver;
    CGEventRef down = CGEventCreateKeyboardEvent(NULL, KeyV, true);
    CGEventRef up = CGEventCreateKeyboardEvent(NULL, KeyV, false);
    if (down && up) {
        uint64_t token = ProbeMarker | arc4random();
        CGEventSetFlags(down, kCGEventFlagMaskCommand);
        CGEventSetFlags(up, kCGEventFlagMaskCommand);
        CGEventSetIntegerValueField(down, kCGEventSourceUserData, token);
        CGEventSetIntegerValueField(up, kCGEventSourceUserData, token);
        // HIDEventTap 按当前焦点投递。检查之后立即成对发送，不排队、不重试。
        BOOL allowed = CGPreflightPostEventAccess();
        pid_t pid = receiver.terminated ? 0 : receiver.processIdentifier;
        pid_t front = NSWorkspace.sharedWorkspace.frontmostApplication.processIdentifier;
        if (maySend(allowed, receiver != nil, pid, front)) {
            CGEventPost(kCGHIDEventTap, down);
            CGEventPost(kCGHIDEventTap, up);
            self.status.stringValue = [NSString stringWithFormat:@"已尝试发送 #%08x，请核对接收端同号结果。", (unsigned)token];
        } else {
            self.status.stringValue = allowed ? @"未发送。请让同目录唯一的接收端位于前台。" : @"未发送。请先授权事件发送。";
        }
    } else {
        self.status.stringValue = @"按键创建失败，未发送。";
    }
    if (down) CFRelease(down);
    if (up) CFRelease(up);
}

- (void)applicationDidFinishLaunching:(NSNotification *)notification {
    NSString *identifier = NSBundle.mainBundle.bundleIdentifier;
    BOOL receiving = [identifier isEqualToString:ReceiverID];
    if (!receiving && ![identifier isEqualToString:@"com.xpaste.masprobe.sender"]) {
        [NSApp terminate:nil];
        return;
    }
    NSWindowStyleMask style = NSWindowStyleMaskTitled | NSWindowStyleMaskClosable;
    NSRect rect = NSMakeRect(0, 0, 560, 150);
    if (receiving) {
        self.window = [[NSWindow alloc] initWithContentRect:rect styleMask:style backing:NSBackingStoreBuffered defer:NO];
    } else {
        NSPanel *panel = [[NSPanel alloc] initWithContentRect:rect styleMask:style | NSWindowStyleMaskNonactivatingPanel
                                                    backing:NSBackingStoreBuffered defer:NO];
        panel.floatingPanel = YES;
        panel.hidesOnDeactivate = NO;
        panel.becomesKeyOnlyIfNeeded = YES;
        self.window = panel;
    }
    self.window.releasedWhenClosed = NO;
    self.window.title = receiving ? @"xPaste 沙盒实验 · 接收端" : @"xPaste 沙盒实验 · 发送端";
    self.status = [NSTextField wrappingLabelWithString:@""];
    self.status.frame = NSMakeRect(20, 58, 520, 44);
    [self.window.contentView addSubview:self.status];
    self.permissions = [NSTextField labelWithString:@""];
    self.permissions.frame = NSMakeRect(20, 112, 520, 20);
    [self.window.contentView addSubview:self.permissions];
    if (receiving) {
        self.permissions.stringValue = @"保持此窗口在前台，点击发送端的发送按钮。";
        self.status.stringValue = @"等待带实验标记的 ⌘V。手动按键不会计入。";
        __block uint64_t pending = 0;
        [NSEvent addLocalMonitorForEventsMatchingMask:NSEventMaskKeyDown | NSEventMaskKeyUp handler:^NSEvent *(NSEvent *event) {
            CGEventRef cg = event.CGEvent;
            uint64_t token = cg ? CGEventGetIntegerValueField(cg, kCGEventSourceUserData) : 0;
            BOOL down = event.type == NSEventTypeKeyDown;
            BOOL command = (event.modifierFlags & NSEventModifierFlagCommand) != 0;
            if (receive(&pending, down, token, event.keyCode, command)) {
                self.status.stringValue = [NSString stringWithFormat:@"收到 #%08x 的 ⌘V 按下与松开。未读取剪贴板。", (unsigned)token];
            } else if (pending) {
                self.status.stringValue = [NSString stringWithFormat:@"收到 #%08x 按下，等待松开。", (unsigned)token];
            }
            return (token & 0xffffffff00000000ULL) == ProbeMarker ? nil : event;
        }];
    } else {
        [self refresh:nil];
        self.status.stringValue = @"先点接收端窗口，再点击下方发送。发送期间请勿切换应用。";
        NSArray *buttons = @[
            [NSButton buttonWithTitle:@"刷新权限" target:self action:@selector(refresh:)],
            [NSButton buttonWithTitle:@"请求授权" target:self action:@selector(request:)],
            [NSButton buttonWithTitle:@"查询 AX 窗口" target:self action:@selector(checkWindow:)],
            [NSButton buttonWithTitle:@"发送一次 ⌘V" target:self action:@selector(sendOnce:)]
        ];
        CGFloat x = 16;
        for (NSButton *button in buttons) {
            button.frame = NSMakeRect(x, 14, 130, 32);
            [self.window.contentView addSubview:button];
            x += 136;
        }
    }
    [self.window center];
    NSPoint origin = self.window.frame.origin;
    origin.y += receiving ? 100 : -100;
    [self.window setFrameOrigin:origin];
    [self.window makeKeyAndOrderFront:nil];
}

- (BOOL)applicationShouldTerminateAfterLastWindowClosed:(NSApplication *)app { return YES; }
@end

int main(int argc, const char *argv[]) {
    @autoreleasepool {
        if (argc == 2 && strcmp(argv[1], "--self-test") == 0) return selfTest();
        if (argc == 2 && strcmp(argv[1], "--status") == 0) {
            NSString *identifier = NSBundle.mainBundle.bundleIdentifier;
            NSString *suffix = [NSString stringWithFormat:@"/Library/Containers/%@/Data", identifier];
            printf("AXIsProcessTrusted=%d CGPreflightPostEventAccess=%d container=%d\n",
                   AXIsProcessTrusted(), CGPreflightPostEventAccess(), [NSHomeDirectory() hasSuffix:suffix]);
            return 0;
        }
        NSApplication *app = NSApplication.sharedApplication;
        __attribute__((objc_precise_lifetime)) Probe *delegate = [Probe new];
        app.delegate = delegate;
        [app run];
    }
    return 0;
}
