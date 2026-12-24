/* yuteamd.so: lets DXMT draw into the windows of a normal Wine build.
 *
 * DXMT (DirectX 10/11 on Metal) asks Wine's Mac driver for the window it has
 * to draw into through a table called "macdrv_functions". Only CrossOver-style
 * Wine builds have that table. In others (Wine Staging, Devel, Stable) DXMT
 * stops with "it seems like your Wine has no exported symbols needed by DXMT"
 * and games show nothing.
 *
 * This library provides the table. It finds the Mac window Wine made for a
 * Windows window and puts a Metal layer on top of its content. In YUTEA's
 * private DXMT copy of Wine, winemetal.so loads it in place of winemac.so
 * (which is already loaded by then, and from which it imports nothing).
 *
 * Built without ARC (see build.sh).
 */
#import <AppKit/AppKit.h>
#import <Metal/Metal.h>
#import <QuartzCore/QuartzCore.h>
#import <dlfcn.h>
#import <objc/runtime.h>

typedef void *HWND;

/* Same layouts as DXMT's src/winemetal/unix/winemetal_unix.c. */
struct win_data {
    HWND hwnd;
    void *cocoa_window;
    void *cocoa_view;
    void *client_cocoa_view;
};

/* ---- Finding Wine's window ------------------------------------------------ */

static uint32_t handle(const void *hwnd) { return (uint32_t)(uintptr_t)hwnd; }

/* The top-level window `hwnd` is in (Wine has one Mac window for each). */
static HWND root_of(HWND hwnd)
{
    static HWND (*get_ancestor)(HWND, unsigned int);
    static dispatch_once_t once;
    dispatch_once(&once, ^{ get_ancestor = dlsym(RTLD_DEFAULT, "NtUserGetAncestor"); });
    HWND root = get_ancestor ? get_ancestor(hwnd, 2 /* GA_ROOT */) : NULL;
    return root ? root : hwnd;
}

/* Main thread only. */
static NSWindow *find_window(HWND hwnd)
{
    static Class cls;
    static Ivar ivar;
    if (!cls && (cls = NSClassFromString(@"WineWindow"))) ivar = class_getInstanceVariable(cls, "hwnd");
    if (!ivar) return nil;
    for (NSWindow *w in [NSApp windows]) {
        if (![w isKindOfClass:cls]) continue;
        void *h = *(void **)((char *)(void *)w + ivar_getOffset(ivar));
        if (h && handle(h) == handle(hwnd)) return w;
    }
    return nil;
}

/* ---- The Metal view -------------------------------------------------------- */

@interface YuteaMetalView : NSView
{
@public
    HWND root;
}
@end

@implementation YuteaMetalView
- (instancetype)initWithRoot:(HWND)hwnd device:(id<MTLDevice>)device
{
    if ((self = [super initWithFrame:NSMakeRect(0, 0, 1, 1)])) {
        root = hwnd;
        CAMetalLayer *layer = [CAMetalLayer layer];
        layer.device = device;
        layer.framebufferOnly = YES;
        layer.magnificationFilter = kCAFilterLinear;
        layer.backgroundColor = CGColorGetConstantColor(kCGColorBlack);
        self.layer = layer;
        self.wantsLayer = YES;
        self.autoresizingMask = NSViewWidthSizable | NSViewHeightSizable;
    }
    return self;
}
- (BOOL)isOpaque { return YES; }
/* Mouse and keyboard stay with Wine's own view underneath. */
- (NSView *)hitTest:(NSPoint)point { (void)point; return nil; }
- (BOOL)acceptsFirstResponder { return NO; }

/* Put the view into Wine's window. Wine makes the Mac window only when the
 * Windows window is first shown, and can replace it later (for example when a
 * game goes from windowed to borderless), so this is repeated by a timer. */
- (void)attach
{
    NSView *content = [find_window(root) contentView];
    if (!content) return;
    if (self.superview != content) {
        self.frame = content.bounds;
        [content addSubview:self positioned:NSWindowAbove relativeTo:nil];
    } else if (!NSEqualRects(self.frame, content.bounds)) {
        self.frame = content.bounds;
    }
}
@end

static NSMutableArray<YuteaMetalView *> *views; /* main thread only */
static NSTimer *timer;

static void on_main(dispatch_block_t block)
{
    if ([NSThread isMainThread]) block();
    else dispatch_sync(dispatch_get_main_queue(), block);
}

/* ---- The table ------------------------------------------------------------- */

static void init_display_devices(BOOL force) { (void)force; }

static struct win_data *get_win_data(HWND hwnd)
{
    struct win_data *d = calloc(1, sizeof(*d));
    d->hwnd = hwnd;
    /* DXMT only hands this on to view_create_metal_view. */
    d->cocoa_view = d->client_cocoa_view = root_of(hwnd);
    return d;
}

static void release_win_data(struct win_data *d) { free(d); }

static void *get_cocoa_window(HWND hwnd, BOOL on_screen)
{
    __block NSWindow *w;
    HWND root = root_of(hwnd);
    on_main(^{ w = find_window(root); });
    return on_screen && !w.visible ? NULL : w;
}

static void *create_metal_device(void) { return MTLCreateSystemDefaultDevice(); }
static void release_metal_device(void *d) { [(id)d release]; }

static void *view_create_metal_view(void *root, void *device)
{
    __block YuteaMetalView *v;
    on_main(^{
        v = [[YuteaMetalView alloc] initWithRoot:root device:(id<MTLDevice>)device];
        if (!views) views = [[NSMutableArray alloc] init];
        [views addObject:v];
        [v attach];
        if (!timer) {
            timer = [[NSTimer timerWithTimeInterval:0.1 repeats:YES block:^(NSTimer *t) {
                (void)t;
                for (YuteaMetalView *x in views) [x attach];
            }] retain];
            [[NSRunLoop mainRunLoop] addTimer:timer forMode:NSRunLoopCommonModes];
        }
    });
    return v;
}

static void *view_get_metal_layer(void *view) { return [(YuteaMetalView *)view layer]; }

static void view_release_metal_view(void *view)
{
    /* Not dispatch_sync: a game may release its swap chain while its window
     * is being destroyed, when the main thread can be waiting for it. */
    dispatch_async(dispatch_get_main_queue(), ^{
        YuteaMetalView *v = view;
        [v removeFromSuperview];
        [views removeObjectIdenticalTo:v];
        if (!views.count) {
            [timer invalidate];
            [timer release];
            timer = nil;
        }
        [v release];
    });
}

__attribute__((visibility("default"))) struct {
    void (*init_display_devices)(BOOL);
    struct win_data *(*get_win_data)(HWND);
    void (*release_win_data)(struct win_data *);
    void *(*get_cocoa_window)(HWND, BOOL);
    void *(*create_metal_device)(void);
    void (*release_metal_device)(void *);
    void *(*view_create_metal_view)(void *, void *);
    void *(*view_get_metal_layer)(void *);
    void (*view_release_metal_view)(void *);
    void (*on_main_thread)(dispatch_block_t);
} macdrv_functions = {
    init_display_devices, get_win_data, release_win_data, get_cocoa_window,
    create_metal_device, release_metal_device, view_create_metal_view,
    view_get_metal_layer, view_release_metal_view, on_main,
};
