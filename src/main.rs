use std::cell::RefCell;
use std::ffi::c_void;
use std::ptr::null_mut;

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{define_class, msg_send, sel, MainThreadMarker, MainThreadOnly, Message};
use objc2_app_kit::{
    NSAppearance, NSAppearanceCustomization, NSAppearanceNameDarkAqua, NSApplication,
    NSApplicationActivationPolicy, NSBackingStoreType, NSBezierPath, NSButton, NSColor, NSCursor, NSCursorFrameResizeDirections, NSCursorFrameResizePosition, NSEvent, NSEventType, NSFont, NSImage, NSPanel,
    NSResponder,
    NSScreen, NSSlider, NSStackView, NSStatusBar, NSStatusItem, NSTextField, NSView, NSAutoresizingMaskOptions,
    NSVisualEffectBlendingMode, NSVisualEffectMaterial, NSVisualEffectState, NSVisualEffectView, NSWindow,
    NSWindowAnimationBehavior, NSWindowCollectionBehavior, NSWindowStyleMask,
};
use objc2_foundation::{NSEdgeInsets, NSNumber, NSObject, NSPoint, NSRect, NSSize, NSString, NSValue};
use objc2_quartz_core::{
    kCAGravityResizeAspect, CABasicAnimation, CALayer, CAMediaTiming, CAMediaTimingFunction,
    CAShapeLayer, CATransaction,
};

const HELP: &str = "focusmask: dim the screen except one area.

Options:
  -o, --opacity <0.5-1.0>  mask opacity (default 0.75)
  -w, --width <px>         visible area width (default 1200)
  -h, --height <px>        visible area height (default 160)
      --no-follow          do not follow the cursor at start
      --follow             follow every cursor movement (default: up and down only)
      --all-displays       dim the other displays too
      --quiet              Do Not Disturb while the mask is on (see below)
      --show               show the mask at start
      --mode               open focus mode at start

Ctrl+Option+Z steps through: off, on, settings, off.
A click on the menu bar icon opens or closes settings.
Keys and clicks reach focusmask while the mouse is outside the area, and the app
below while it is inside. When on, outside the area:
  click              open settings
  drag               select a new area
When on, the menu bar shows which of mask, follow, vertical, quiet and zen are on;
settings shows the full toolbar at the bottom. In settings, outside the area:
  drag               select a new area
  click              close settings
In both, just outside an edge or corner of the area:
  drag               resize the area
On the round handle at the area's bottom right corner (shown when the mouse is near):
  drag               move the area
  click              full follow on / off (light grey while on; it keeps the cursor on the handle)
Keys, when on or in settings, with the mouse outside the area:
  F                  mask and area on / off (a new area turns them on)
  V                  vertical follow on / off: follow the cursor up and down only (default)
  C                  follow every cursor movement on / off
  D                  dim all displays on / off
  N                  Do Not Disturb while the mask is on, on / off
  Z                  zen: show a copy of the area in the middle of the display.
                     Esc or a click leaves zen. Needs the Screen Recording permission:
                     focusmask asks for it at start, and Z without it turns the mask off
                     and opens that page of System Settings.
  Right/Left         more / less opacity
  Up/Down            taller / shorter area
  Esc                open or close settings, keep the mask
C and V turn each other off. The area always stays inside its display.

Do Not Disturb runs two Shortcuts you create once in the Shortcuts app:
\"focusmask on\" (Set Focus: turn Do Not Disturb on) and
\"focusmask off\" (Set Focus: turn Do Not Disturb off).";

// Action ids, shared by focus mode keys, toolbar buttons and the menu bar icon.
const MASK: u32 = 1;
const FOLLOW: u32 = 2;
const LOCK: u32 = 3;
const MORE_OPACITY: u32 = 4;
const LESS_OPACITY: u32 = 5;
const TALLER: u32 = 6;
const SHORTER: u32 = 7;
const QUIT: u32 = 8;
const MODE: u32 = 9;
const CYCLE: u32 = 10;
const ALL: u32 = 11;
const QUIET: u32 = 12;
const ZEN: u32 = 13;

// Focus mode keys: (key code, action id).
const KEYS: [(u16, u32); 11] = [
    (3, MASK),
    (8, FOLLOW),
    (9, LOCK),
    (2, ALL),    // D
    (45, QUIET), // N
    (6, ZEN),    // Z
    (124, MORE_OPACITY),
    (123, LESS_OPACITY),
    (126, TALLER),
    (125, SHORTER),
    (53, MODE), // Esc
];

const MIN_SIZE: f64 = 20.0;
const MIN_OPACITY: f32 = 0.5;
// Seconds the zen copy takes to slide to the middle and back.
const ZEN_SLIDE: f64 = 0.15;
// Corner radius of the hole in the mask and of the zen copy.
const RADIUS: f64 = 10.0;
// Diameter of the round handle at the area's bottom right corner.
const HANDLE: f64 = 18.0;
// The handle shows while the mouse is this close to it.
const HANDLE_NEAR: f64 = 60.0;
// Width of the band just outside the area's edges that resizes it.
const EDGE: f64 = 8.0;

struct Drag {
    start: NSPoint,
    // Some(area center at start): the drag started on the handle and moves the area. None: it selects a new area.
    moving: Option<NSPoint>,
    // Some(edges, area at start): the drag started on an edge band and resizes the area.
    resize: Option<((f64, f64), NSRect)>,
    // Follow state before the drag, restored after a plain click.
    follow: bool,
    changed: bool,
}

struct App {
    // Dims the screen. Takes clicks outside the area; clicks inside reach the app below.
    mask: Retained<FmPanel>,
    // The dim layer covers the display except a rounded hole over the area. Its shadow falls
    // into the hole, so the hole looks punched through. The glow layer adds light around it.
    dim: Retained<CAShapeLayer>,
    glow: Retained<CALayer>,
    // Holds the glow, clipped to the dimmed part. A mask on the glow layer itself does not clip its shadow.
    glow_box: Retained<CALayer>,
    glow_clip: Retained<CAShapeLayer>,
    // A 1 pt line just outside the hole, between the area and the glow.
    edge: Retained<CAShapeLayer>,
    // One fully dimmed panel per other display, when dimming all displays.
    others: Vec<Retained<FmPanel>>,
    // Settings only: a full screen window that takes drags everywhere except inside the area.
    select: Retained<FmPanel>,
    // Nearly clear fill of the select window, with a hole over the area and the handle filled in.
    catch: Retained<CAShapeLayer>,
    handle: Retained<CAShapeLayer>,
    // Zen only: a dark window with a copy of the area in its middle.
    zen_win: Retained<FmPanel>,
    zen_bg: Retained<CALayer>,
    zen_img: Retained<CALayer>,
    // Hides the zen window once the copy has slid back.
    zen_timer: *mut c_void,
    // Settings only: toolbar at the bottom of the screen.
    toolbar: Retained<FmPanel>,
    // Buttons for: mask, follow, lock, all displays, quiet, zen.
    toggles: Vec<Retained<NSButton>>,
    slider: Retained<NSSlider>,
    // Toolbar background, and the views shown in settings only (close, all displays, opacity, hint, quit).
    bar_bg: Retained<NSVisualEffectView>,
    bar_stack: Retained<NSStackView>,
    bar_extras: Vec<Retained<NSView>>,
    status: Retained<NSStatusItem>,
    _target: Retained<Target>,
    // Visible area: center and size, in global screen coordinates.
    cx: f64,
    cy: f64,
    w: f64,
    h: f64,
    opacity: f32,
    // Follow the cursor. With lock_x set, only up and down (vertical follow).
    follow: bool,
    lock_x: Option<f64>,
    all: bool,
    quiet: bool,
    // Whether the "focusmask on" Shortcut ran last.
    dnd_on: bool,
    visible: bool,
    mode: bool,
    zen: bool,
    drag: Option<Drag>,
    // Frame and menu bar height of the display whose menu bar is under the mouse.
    menu_hover: Option<(NSRect, f64)>,
    // The mouse is on the handle or an edge, which show their own cursor.
    grip_hover: bool,
    handle_near: bool,
    // Black notch-shaped background of the menu bar indicators, on a display with a notch.
    bar_notch: Retained<CAShapeLayer>,
    last_mouse: NSPoint,
    timer: *mut c_void,
}

thread_local! { static APP: RefCell<Option<App>> = const { RefCell::new(None) }; }

fn with_app(f: impl FnOnce(&mut App)) {
    APP.with(|c| f(c.borrow_mut().as_mut().unwrap()));
}

// Receives actions from toolbar buttons, the opacity slider and the menu bar icon.
define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "FocusMaskTarget"]
    struct Target;

    impl Target {
        #[unsafe(method(act:))]
        fn act(&self, sender: &AnyObject) {
            let tag: isize = unsafe { msg_send![sender, tag] };
            dispatch(tag as u32);
        }

        #[unsafe(method(slide:))]
        fn slide(&self, slider: &NSSlider) {
            with_app(|a| {
                a.opacity = slider.doubleValue() as f32;
                layout(a);
                sync(a);
            });
        }
    }
);

// Borderless panel that takes keys and clicks without activating focusmask, so the app you
// read in stays active. Used for every window.
define_class!(
    #[unsafe(super(NSPanel, NSWindow, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "FocusMaskPanel"]
    struct FmPanel;

    impl FmPanel {
        #[unsafe(method(canBecomeKeyWindow))]
        fn can_become_key(&self) -> bool {
            true
        }

        #[unsafe(method(keyDown:))]
        fn key_down(&self, e: &NSEvent) {
            if let Some(&(_, id)) = KEYS.iter().find(|(k, _)| *k == e.keyCode()) {
                dispatch(id);
            }
        }

        // Mouse events are handled here, so the first click works while another app is active.
        #[unsafe(method(sendEvent:))]
        fn send_event(&self, e: &NSEvent) {
            // 1: a window that selects or moves the area, 2: the zen window.
            let role = APP.with(|c| {
                c.borrow().as_ref().map_or(0, |a| {
                    let is = |w: &FmPanel| std::ptr::eq(self, w);
                    if is(&a.zen_win) {
                        2
                    } else if is(&a.mask) || is(&a.select) || a.others.iter().any(|o| is(o)) {
                        1
                    } else {
                        0
                    }
                })
            });
            match (e.r#type(), role) {
                (NSEventType::LeftMouseDown, 1) => with_app(start_drag),
                (NSEventType::LeftMouseDragged, 1) => with_app(drag_to),
                (NSEventType::LeftMouseUp, 1) => with_app(end_drag),
                (NSEventType::LeftMouseDown, 2) => with_app(|a| {
                    set_zen(a, false);
                    sync(a);
                }),
                _ => unsafe { msg_send![super(self), sendEvent: e] },
            }
        }
    }
);

// ---- Carbon global hotkey (no Accessibility permission needed) ----
#[repr(C)]
struct EventHotKeyID {
    signature: u32,
    id: u32,
}
#[repr(C)]
struct EventTypeSpec {
    class: u32,
    kind: u32,
}
type HotkeyFn = extern "C" fn(*mut c_void, *mut c_void, *mut c_void) -> i32;

#[link(name = "Carbon", kind = "framework")]
extern "C" {
    fn GetApplicationEventTarget() -> *mut c_void;
    fn InstallEventHandler(t: *mut c_void, h: HotkeyFn, n: usize, l: *const EventTypeSpec, u: *mut c_void, r: *mut *mut c_void) -> i32;
    fn RegisterEventHotKey(code: u32, mods: u32, id: EventHotKeyID, t: *mut c_void, opts: u32, r: *mut *mut c_void) -> i32;
}

// ---- CoreFoundation timer, used only while following the cursor ----
type TimerCb = extern "C" fn(*mut c_void, *mut c_void);
#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn CFRunLoopGetMain() -> *mut c_void;
    fn CFRunLoopTimerCreate(a: *const c_void, fire: f64, interval: f64, flags: usize, order: isize, cb: TimerCb, ctx: *mut c_void) -> *mut c_void;
    fn CFRunLoopAddTimer(rl: *mut c_void, t: *mut c_void, mode: *const c_void);
    fn CFRunLoopTimerSetNextFireDate(t: *mut c_void, date: f64);
    fn CFAbsoluteTimeGetCurrent() -> f64;
    static kCFRunLoopCommonModes: *const c_void;
    static kCFBooleanTrue: *const c_void;
}

// ---- Screen Recording permission, needed by zen ----
#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGPreflightScreenCaptureAccess() -> bool;
    fn CGRequestScreenCaptureAccess() -> bool;
    // Private: lets this app set the cursor while another app is in front.
    fn _CGSDefaultConnection() -> i32;
    fn CGSSetConnectionProperty(cid: i32, target: i32, key: *const c_void, value: *const c_void) -> i32;
}

const fn fourcc(s: &[u8; 4]) -> u32 {
    u32::from_be_bytes(*s)
}

fn mtm() -> MainThreadMarker {
    MainThreadMarker::new().unwrap()
}

fn rect(x: f64, y: f64, w: f64, h: f64) -> NSRect {
    NSRect::new(NSPoint::new(x, y), NSSize::new(w.max(0.0), h.max(0.0)))
}

fn contains(r: NSRect, p: NSPoint) -> bool {
    p.x >= r.origin.x && p.x < r.origin.x + r.size.width && p.y >= r.origin.y && p.y < r.origin.y + r.size.height
}

fn area(a: &App) -> NSRect {
    rect(a.cx - a.w / 2.0, a.cy - a.h / 2.0, a.w, a.h)
}

// The area on whole points, so the zen copy keeps one image pixel per screen pixel and stays sharp.
fn zen_rect(a: &App) -> NSRect {
    let r = area(a);
    rect(r.origin.x.round(), r.origin.y.round(), r.size.width.round(), r.size.height.round())
}

// Moves the visible area to the cursor when following.
fn update(a: &mut App, force: bool) {
    let m = NSEvent::mouseLocation();
    if !force && m.x == a.last_mouse.x && m.y == a.last_mouse.y {
        return;
    }
    a.last_mouse = m;
    if a.follow {
        (a.cx, a.cy) = match a.lock_x {
            Some(x) => (x, m.y),
            // Full follow keeps the cursor on the handle, at the area's bottom right corner.
            None => (m.x - a.w / 2.0, m.y + a.h / 2.0),
        };
    }
    if a.follow || force {
        layout(a);
    }
    focus(a);
}

// Keys go to focusmask while the mouse is outside the area, and to the app below while it is inside.
// Height of the menu bar at the top of a display.
fn menu_bar(s: &NSScreen) -> f64 {
    let (f, v) = (s.frame(), s.visibleFrame());
    (f.origin.y + f.size.height - v.origin.y - v.size.height).max(24.0)
}

fn focus(a: &mut App) {
    if a.zen || a.drag.is_some() {
        return;
    }
    // The menu bar stays clickable: while the mouse is on it, the mask leaves it clear, and macOS
    // passes clicks on clear pixels to the menu bar. Setting ignoresMouseEvents back to false would
    // also catch clicks inside the area, so it is only used on the other displays, which have no hole.
    let m = NSEvent::mouseLocation();
    let hover = NSScreen::screens(mtm()).iter().find_map(|s| {
        let f = s.frame();
        let (top, bar) = (f.origin.y + f.size.height, menu_bar(&s));
        (m.x >= f.origin.x && m.x < f.origin.x + f.size.width && m.y >= top - bar && m.y <= top).then_some((f, bar))
    });
    if hover != a.menu_hover {
        a.menu_hover = hover;
        layout(a);
        for o in &a.others {
            o.setIgnoresMouseEvents(hover.is_some());
        }
    }
    // The app in front sets its own cursor on each mouse move, so the cursor is set again on each move.
    // Full follow holds the area by the handle, so it shows the closed hand.
    let edge = edges(a, m);
    let grip = if on_handle(a, m) {
        Some(if a.follow && a.lock_x.is_none() { NSCursor::closedHandCursor() } else { NSCursor::openHandCursor() })
    } else {
        (edge != (0.0, 0.0)).then(|| resize_cursor(edge))
    };
    match &grip {
        Some(c) => c.set(),
        None if a.grip_hover => if a.mode { NSCursor::crosshairCursor() } else { NSCursor::arrowCursor() }.set(),
        None => {}
    }
    a.grip_hover = grip.is_some();
    let r = area(a);
    let near = (m.x - r.origin.x - r.size.width).hypot(m.y - r.origin.y) < HANDLE_NEAR;
    if near != a.handle_near {
        // Outside a disabled transaction, so the handle fades in and out.
        a.handle_near = near;
        a.handle.setOpacity(if near { 1.0 } else { 0.0 });
    }
    // Full follow keeps the cursor on the area's corner, so it counts as inside.
    let inside = a.visible && (contains(area(a), m) || (a.follow && a.lock_x.is_none()));
    let win = match (a.mode, a.visible) {
        (true, _) => Some(&a.select),
        (false, true) => Some(&a.mask),
        _ => None,
    };
    match win.filter(|_| !inside) {
        Some(w) if !w.isKeyWindow() => w.makeKeyWindow(),
        Some(_) => {}
        // Deactivating gives the keys back to the app in front.
        None => {
            let app = NSApplication::sharedApplication(mtm());
            if app.isActive() {
                app.deactivate();
            }
        }
    }
}

fn layout(a: &mut App) {
    let p = NSPoint::new(a.cx, a.cy);
    let mut f = a.mask.frame();
    // Match the mask to the display under the area. Its frame changes when the area moves
    // to another display, or when a display is plugged in or changes resolution.
    if let Some(s) = NSScreen::screens(mtm()).iter().map(|s| s.frame()).find(|s| contains(*s, p)) {
        if s != f {
            f = s;
            a.mask.setFrame_display(f, true);
            place_others(a);
        }
    }
    let (sw, sh) = (f.size.width, f.size.height);
    // Keep the area inside its display.
    (a.w, a.h) = (a.w.min(sw), a.h.min(sh));
    a.cx = a.cx.clamp(f.origin.x + a.w / 2.0, f.origin.x + sw - a.w / 2.0);
    a.cy = a.cy.clamp(f.origin.y + a.h / 2.0, f.origin.y + sh - a.h / 2.0);
    let x = a.cx - f.origin.x - a.w / 2.0;
    let y = a.cy - f.origin.y - a.h / 2.0;
    let hole = NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(rect(x, y, a.w, a.h), RADIUS, RADIUS);
    // Menu bar height to leave clear on a display, while the mouse is on that menu bar.
    let clear = |frame: NSRect| a.menu_hover.filter(|(h, _)| *h == frame).map_or(0.0, |(_, bar)| bar);
    let dimmed = NSBezierPath::bezierPathWithRect(rect(0.0, 0.0, sw, sh - clear(f)));
    // Reversed so the hole stays empty with the non-zero rule that shadow paths use.
    dimmed.appendBezierPath(&hole.bezierPathByReversingPath());
    let dimmed = dimmed.CGPath();
    CATransaction::begin();
    CATransaction::setDisableActions(true);
    for l in [&**a.dim, &**a.glow_clip, &*a.glow_box, &*a.glow, &**a.edge] {
        l.setFrame(rect(0.0, 0.0, sw, sh));
    }
    a.dim.setPath(Some(&dimmed));
    a.dim.setShadowPath(Some(&dimmed));
    // Layer opacity also scales each layer's shadow. The shadow follows the mask opacity;
    // the glow starts at opacity 0.7 and is full at 1.0.
    a.dim.setOpacity(a.opacity);
    a.glow_box.setOpacity(((a.opacity - 0.7) / 0.3).clamp(0.0, 1.0));
    a.glow_clip.setPath(Some(&dimmed));
    a.glow.setShadowPath(Some(&hole.CGPath()));
    // A 1 pt stroke is centered on its path, so the path sits 0.5 pt outside the hole.
    let edge = NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(
        rect(x - 0.5, y - 0.5, a.w + 1.0, a.h + 1.0),
        RADIUS + 0.5,
        RADIUS + 0.5,
    );
    a.edge.setPath(Some(&edge.CGPath()));
    a.edge.setOpacity(a.opacity);
    let oval = |x: f64, y: f64| NSBezierPath::bezierPathWithOvalInRect(rect(x - HANDLE / 2.0, y - HANDLE / 2.0, HANDLE, HANDLE));
    a.handle.setPath(Some(&oval(x + a.w, y).CGPath()));
    a.handle.setHidden(!a.visible);
    // The select window takes clicks everywhere except inside the area, where they reach the app below.
    let sf = a.select.frame();
    let r = area(a);
    let catch = NSBezierPath::bezierPathWithRect(rect(0.0, 0.0, sf.size.width, sf.size.height - clear(sf)));
    if a.visible {
        let hole = rect(r.origin.x - sf.origin.x, r.origin.y - sf.origin.y, r.size.width, r.size.height);
        catch.appendBezierPath(&NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(hole, RADIUS, RADIUS).bezierPathByReversingPath());
        catch.appendBezierPath(&oval(r.origin.x + r.size.width - sf.origin.x, r.origin.y - sf.origin.y));
    }
    a.catch.setPath(Some(&catch.CGPath()));
    CATransaction::commit();
}

// Drag inside the area moves it; drag outside selects a new area, like Cmd+Shift+5.
fn on_handle(a: &App, p: NSPoint) -> bool {
    let r = area(a);
    a.visible && (p.x - r.origin.x - r.size.width).hypot(p.y - r.origin.y) <= HANDLE / 2.0 + 2.0
}

// Which edges of the area the point is just outside of: x -1 left, 1 right; y -1 bottom, 1 top; 0 none.
fn edges(a: &App, p: NSPoint) -> (f64, f64) {
    let r = area(a);
    let (l, b, rt, t) = (r.origin.x, r.origin.y, r.origin.x + r.size.width, r.origin.y + r.size.height);
    if !a.visible || contains(r, p) || p.x < l - EDGE || p.x >= rt + EDGE || p.y < b - EDGE || p.y >= t + EDGE {
        return (0.0, 0.0);
    }
    let side = |v: f64, lo: f64, hi: f64| if v < lo { -1.0 } else if v >= hi { 1.0 } else { 0.0 };
    (side(p.x, l, rt), side(p.y, b, t))
}

fn resize_cursor((x, y): (f64, f64)) -> Retained<NSCursor> {
    use NSCursorFrameResizePosition as P;
    let pos = match (x as i8, y as i8) {
        (-1, 1) => P::TopLeft,
        (1, 1) => P::TopRight,
        (-1, -1) => P::BottomLeft,
        (1, -1) => P::BottomRight,
        (-1, _) => P::Left,
        (1, _) => P::Right,
        (_, 1) => P::Top,
        _ => P::Bottom,
    };
    // Frame resize cursors exist from macOS 15; macOS 14 gets the older edge cursors.
    if <NSCursor as objc2::ClassType>::class().responds_to(sel!(frameResizeCursorFromPosition:inDirections:)) {
        NSCursor::frameResizeCursorFromPosition_inDirections(pos, NSCursorFrameResizeDirections::All)
    } else if y == 0.0 {
        #[allow(deprecated)]
        NSCursor::resizeLeftRightCursor()
    } else {
        #[allow(deprecated)]
        NSCursor::resizeUpDownCursor()
    }
}

fn start_drag(a: &mut App) {
    let start = NSEvent::mouseLocation();
    // Only the handle moves the area. With the mask off there is no area, so every drag selects a new one.
    let moving = on_handle(a, start).then(|| NSPoint::new(a.cx, a.cy));
    let edge = edges(a, start);
    let resize = (moving.is_none() && edge != (0.0, 0.0)).then(|| (edge, area(a)));
    match (moving, resize) {
        (Some(_), _) => NSCursor::closedHandCursor(),
        (_, Some((e, _))) => resize_cursor(e),
        _ => NSCursor::crosshairCursor(),
    }
    .set();
    a.drag = Some(Drag { start, moving, resize, follow: a.follow, changed: false });
    a.follow = false;
    sync(a);
}

fn end_drag(a: &mut App) {
    let Some(d) = a.drag.take() else { return };
    // focus() sets the hand or resize cursor again when the mouse is still on the handle or an edge.
    a.grip_hover = false;
    if d.changed && d.resize.is_some() {
        // A resize keeps following on; vertical follow keeps the area's new center.
        a.follow = d.follow;
        a.lock_x = a.lock_x.map(|_| a.cx);
    } else if d.changed {
        a.lock_x = None;
    } else {
        a.follow = d.follow;
    }
    if d.moving.is_some() && !d.changed {
        // A click on the handle turns full follow on or off.
        (a.follow, a.lock_x) = (!(a.follow && a.lock_x.is_none()), None);
        if a.mode { NSCursor::crosshairCursor() } else { NSCursor::arrowCursor() }.set();
        sync(a);
        update(a, true);
        return;
    }
    match (a.mode, d.changed) {
        (false, false) => set_mode(a, true), // click outside the area while on: open settings
        (true, false) if d.moving.is_none() => set_mode(a, false), // click outside in settings: close settings
        (true, _) => NSCursor::crosshairCursor().set(),
        (false, true) => NSCursor::arrowCursor().set(),
    }
    sync(a);
}

fn drag_to(a: &mut App) {
    let Some(d) = a.drag.as_mut() else { return };
    let m = NSEvent::mouseLocation();
    if let Some(c) = d.moving {
        NSCursor::closedHandCursor().set();
        (a.cx, a.cy) = (c.x + m.x - d.start.x, c.y + m.y - d.start.y);
    } else if let Some(((ex, ey), r)) = d.resize {
        resize_cursor((ex, ey)).set();
        // Each dragged edge follows the mouse, and the opposite edge stays.
        let (dx, dy) = (m.x - d.start.x, m.y - d.start.y);
        let (mut l, mut b, mut rt, mut t) = (r.origin.x, r.origin.y, r.origin.x + r.size.width, r.origin.y + r.size.height);
        match ex as i8 {
            -1 => l = (l + dx).min(rt - MIN_SIZE),
            1 => rt = (rt + dx).max(l + MIN_SIZE),
            _ => {}
        }
        match ey as i8 {
            -1 => b = (b + dy).min(t - MIN_SIZE),
            1 => t = (t + dy).max(b + MIN_SIZE),
            _ => {}
        }
        (a.cx, a.cy, a.w, a.h) = ((l + rt) / 2.0, (b + t) / 2.0, rt - l, t - b);
    } else {
        let (w, h) = ((m.x - d.start.x).abs(), (m.y - d.start.y).abs());
        // A plain click keeps the current area.
        if w < MIN_SIZE || h < MIN_SIZE {
            return;
        }
        (a.cx, a.cy, a.w, a.h) = ((m.x + d.start.x) / 2.0, (m.y + d.start.y) / 2.0, w, h);
    }
    d.changed = true;
    if !a.visible {
        // A new area turns the mask back on.
        a.visible = true;
        sync(a);
    }
    layout(a);
}

// Windows, timer, toolbar buttons and menu bar icon follow the current state.
fn sync(a: &mut App) {
    let next = if (a.visible || a.mode) && a.drag.is_none() && !a.zen { 0.0 } else { f64::MAX };
    unsafe { CFRunLoopTimerSetNextFireDate(a.timer, next) };
    let (light, dark) = (NSColor::colorWithWhite_alpha(0.8, 1.0), NSColor::colorWithWhite_alpha(0.45, 1.0));
    for (b, on) in a.toggles.iter().zip([a.visible, a.follow && a.lock_x.is_none(), a.lock_x.is_some(), a.all, a.quiet, a.zen]) {
        // Settings uses the accent color; when on, the toolbar is light grey (active) and dark grey.
        let color = match (on, a.mode) {
            (true, true) => NSColor::controlAccentColor(),
            (false, true) => NSColor::secondaryLabelColor(),
            (true, false) => light.clone(),
            (false, false) => dark.clone(),
        };
        b.setContentTintColor(Some(&color));
    }
    a.slider.setDoubleValue(a.opacity as f64);
    // The handle is light grey while full follow is on. A click keeps the state from before it.
    let full = a.drag.as_ref().map_or(a.follow, |d| d.follow) && a.lock_x.is_none();
    a.handle.setFillColor(Some(&NSColor::colorWithWhite_alpha(if full { 0.8 } else { 0.0 }, 1.0).CGColor()));
    // When on, the toolbar only shows the mode toggles, with no background.
    a.bar_bg.setHidden(!a.mode);
    a.toolbar.setHasShadow(a.mode);
    for v in &a.bar_extras {
        v.setHidden(!a.mode);
    }
    place_toolbar(a);
    let edit = a.mode && !a.zen;
    let bar = (a.mode || a.visible) && !a.zen;
    let wins: [(&NSWindow, bool); 3] = [(&a.mask, a.visible), (&a.select, edit), (&a.toolbar, bar)];
    for (win, show) in wins {
        if show {
            win.orderFrontRegardless();
        } else {
            win.orderOut(None);
        }
    }
    place_others(a);
    if a.quiet && a.visible != a.dnd_on {
        a.dnd_on = a.visible;
        dnd(a.dnd_on, false);
    } else if !a.quiet && a.dnd_on {
        a.dnd_on = false;
        dnd(false, false);
    }
    let button = a.status.button(mtm()).unwrap();
    button.setImage(Some(&symbol(if a.visible { "eye.fill" } else { "eye" })));
    button.highlight(a.mode);
    focus(a);
}

// Settings: toolbar at the bottom of the display under the cursor. On: at the top of the display with the area.
fn place_toolbar(a: &App) {
    let s = if a.mode { a.select.frame() } else { a.mask.frame() };
    let screen = NSScreen::screens(mtm()).iter().find(|x| x.frame() == s);
    // On the menu bar of a display with a notch, the bar splits around the notch:
    // Mask, Follow and Vertical on the left, Quiet and Zen on the right.
    // Only the widths of the side areas are used, whatever their coordinate space.
    let notch = screen.as_ref().filter(|x| !a.mode && x.safeAreaInsets().top > 0.0).map(|x| {
        let left = s.origin.x + x.auxiliaryTopLeftArea().size.width;
        (left, s.origin.x + s.size.width - x.auxiliaryTopRightArea().size.width - left)
    });
    let (split, pad) = (&a.toggles[2], 12.0);
    // f32::MAX is NSStackViewSpacingUseDefault.
    a.bar_stack.setCustomSpacing_afterView(notch.map_or(f32::MAX as f64, |(_, w)| w + 2.0 * pad), split);
    a.toolbar.setContentSize(a.bar_stack.fittingSize());
    a.bar_notch.setHidden(notch.is_none());
    let size = a.toolbar.frame().size;
    let centered = s.origin.x + (s.size.width - size.width) / 2.0;
    if a.mode {
        a.toolbar.setFrameOrigin(NSPoint::new(centered, s.origin.y + 80.0));
        return;
    }
    let Some(screen) = screen else { return };
    let (top, v) = (s.origin.y + s.size.height, screen.visibleFrame());
    let bar = top - v.origin.y - v.size.height;
    let x = match notch {
        Some((left, _)) => {
            a.bar_stack.layoutSubtreeIfNeeded();
            let r = split.convertRect_toView(split.bounds(), None);
            left - pad - (r.origin.x + r.size.width)
        }
        None => centered,
    };
    let y = top - bar / 2.0 - size.height / 2.0;
    a.toolbar.setFrameOrigin(NSPoint::new(x, y));
    if notch.is_some() {
        // Black hides the menu bar items below. Like the notch, it is as tall as the menu bar,
        // with round bottom corners and top corners that curve out into the top edge.
        let (w, yb, f, r) = (size.width, top - bar - y, 6.0, 10.0);
        let yt = yb + bar;
        let p = NSPoint::new;
        let path = NSBezierPath::bezierPath();
        // Quarter-circle-like curve from the current point to `to`, bending at `corner`.
        let curve = |from: NSPoint, corner: NSPoint, to: NSPoint| {
            let k = 0.55;
            let c1 = p(from.x + k * (corner.x - from.x), from.y + k * (corner.y - from.y));
            let c2 = p(to.x + k * (corner.x - to.x), to.y + k * (corner.y - to.y));
            path.curveToPoint_controlPoint1_controlPoint2(to, c1, c2);
        };
        path.moveToPoint(p(0.0, yt));
        curve(p(0.0, yt), p(f, yt), p(f, yt - f));
        path.lineToPoint(p(f, yb + r));
        curve(p(f, yb + r), p(f, yb), p(f + r, yb));
        path.lineToPoint(p(w - f - r, yb));
        curve(p(w - f - r, yb), p(w - f, yb), p(w - f, yb + r));
        path.lineToPoint(p(w - f, yt - f));
        curve(p(w - f, yt - f), p(w - f, yt), p(w, yt));
        path.closePath();
        CATransaction::begin();
        CATransaction::setDisableActions(true);
        a.bar_notch.setPath(Some(&path.CGPath()));
        CATransaction::commit();
    }
}

// Dims every display except the one with the area, when that option is on.
fn place_others(a: &mut App) {
    let f = a.mask.frame();
    let frames: Vec<NSRect> = match a.all && a.visible {
        true => NSScreen::screens(mtm()).iter().map(|s| s.frame()).filter(|s| *s != f).collect(),
        false => Vec::new(),
    };
    while a.others.len() < frames.len() {
        a.others.push(new_panel(f, 25));
    }
    let dim = NSColor::colorWithWhite_alpha(0.0, a.opacity as f64);
    for (i, o) in a.others.iter().enumerate() {
        match frames.get(i) {
            Some(fr) => {
                o.setFrame_display(*fr, false);
                o.setBackgroundColor(Some(&dim));
                o.orderFrontRegardless();
            }
            None => o.orderOut(None),
        }
    }
}

// Runs the user's "focusmask on" or "focusmask off" Shortcut. macOS has no public API to set a Focus.
fn dnd(on: bool, wait: bool) {
    let name = if on { "focusmask on" } else { "focusmask off" };
    let run = move || {
        let _ = std::process::Command::new("/usr/bin/shortcuts").args(["run", name]).status();
    };
    if wait {
        run();
    } else {
        std::thread::spawn(run);
    }
}

// Animates one layer property between explicit values. Implicit animations started from the
// value the layer had at the end of the previous zen, not from the area.
fn animate(layer: &CALayer, key: &str, from: &AnyObject, to: &AnyObject) {
    let key = NSString::from_str(key);
    let anim = CABasicAnimation::animationWithKeyPath(Some(&key));
    unsafe {
        anim.setFromValue(Some(from));
        anim.setToValue(Some(to));
    }
    anim.setDuration(ZEN_SLIDE);
    // Starts slow, speeds up, then slows into the end without going past it.
    anim.setTimingFunction(Some(&CAMediaTimingFunction::functionWithControlPoints(0.7, 0.0, 0.3, 1.0)));
    layer.addAnimation_forKey(&anim, Some(&key));
}

// Slides the zen copy from the area to the middle of the display (or back) and fades the dark background.
fn zen_slide(a: &App, to_middle: bool) {
    let f = a.zen_win.frame();
    // The layer's anchor is its bottom-left corner, so these points are whole-point corners.
    let r = zen_rect(a);
    let over_area = NSPoint::new(r.origin.x - f.origin.x, r.origin.y - f.origin.y);
    let middle = NSPoint::new(((f.size.width - r.size.width) / 2.0).round(), ((f.size.height - r.size.height) / 2.0).round());
    let (from, to, dark_from, dark_to) = match to_middle {
        true => (over_area, middle, 0.0, 0.95),
        false => (middle, over_area, 0.95, 0.0),
    };
    CATransaction::begin();
    CATransaction::setDisableActions(true);
    a.zen_bg.setFrame(rect(0.0, 0.0, f.size.width, f.size.height));
    a.zen_bg.setOpacity(dark_to);
    a.zen_img.setBounds(rect(0.0, 0.0, r.size.width, r.size.height));
    a.zen_img.setPosition(to);
    let (from, to) = unsafe { (NSValue::valueWithPoint(from), NSValue::valueWithPoint(to)) };
    animate(&a.zen_img, "position", &from, &to);
    animate(&a.zen_bg, "opacity", &NSNumber::numberWithFloat(dark_from), &NSNumber::numberWithFloat(dark_to));
    CATransaction::commit();
}

extern "C" fn on_zen_done(_: *mut c_void, _: *mut c_void) {
    with_app(|a| {
        if !a.zen {
            a.zen_win.orderOut(None);
        }
    });
}

// Zen: screenshot the area and slide it to the middle of its display.
fn set_zen(a: &mut App, on: bool) {
    let was_on = a.zen;
    a.zen = false;
    if !on {
        if was_on {
            zen_slide(a, false);
            unsafe { CFRunLoopTimerSetNextFireDate(a.zen_timer, CFAbsoluteTimeGetCurrent() + ZEN_SLIDE) };
        }
        return;
    }
    if !unsafe { CGPreflightScreenCaptureAccess() } {
        // Without the permission the copy is empty. Turn the mask off so it does not cover System Settings.
        set_mode(a, false);
        a.visible = false;
        let pane = "x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture";
        let _ = std::process::Command::new("/usr/bin/open").arg(pane).spawn();
        return;
    }
    // Hide the toolbar so it is not in the screenshot.
    a.select.orderOut(None);
    a.toolbar.orderOut(None);
    let r = zen_rect(a);
    // screencapture uses top-left coordinates from the main display.
    let top = NSScreen::screens(mtm()).firstObject().map_or(0.0, |s| s.frame().size.height);
    let region = format!("{},{},{},{}", r.origin.x, top - r.origin.y - r.size.height, r.size.width, r.size.height);
    let file = std::env::temp_dir().join("focusmask-zen.png");
    let ok = std::process::Command::new("/usr/sbin/screencapture")
        .args(["-x", "-R", &region])
        .arg(&file)
        .status()
        .is_ok_and(|s| s.success());
    let path = NSString::from_str(&file.to_string_lossy());
    let Some(img) = ok.then(|| NSImage::initWithContentsOfFile(mtm().alloc(), &path)).flatten() else { return };
    let f = a.mask.frame();
    a.zen_win.setFrame_display(f, false);
    unsafe { a.zen_img.setContents(Some(&img)) };
    a.zen_img.setContentsScale(a.zen_win.backingScaleFactor());
    a.zen = true;
    zen_slide(a, true);
    a.zen_win.orderFrontRegardless();
    a.zen_win.makeKeyWindow();
}

fn set_mode(a: &mut App, on: bool) {
    a.mode = on;
    if on {
        a.visible = true;
        // Select window and toolbar go on the display under the cursor.
        let m = NSEvent::mouseLocation();
        let s = NSScreen::screens(mtm()).iter().map(|s| s.frame()).find(|f| contains(*f, m)).unwrap_or(a.mask.frame());
        a.select.setFrame_display(s, true);
        layout(a);
        sync(a);
        NSCursor::crosshairCursor().set();
    } else {
        a.drag = None;
        NSCursor::arrowCursor().set();
    }
}

extern "C" fn on_tick(_: *mut c_void, _: *mut c_void) {
    with_app(|a| update(a, false));
}

extern "C" fn on_hotkey(_: *mut c_void, _: *mut c_void, _: *mut c_void) -> i32 {
    dispatch(CYCLE);
    0
}

fn dispatch(id: u32) {
    with_app(|a| {
        match id {
            MASK => a.visible = !a.visible,
            // No follow, follow, or vertical follow: never both.
            FOLLOW => (a.follow, a.lock_x) = (!(a.follow && a.lock_x.is_none()), None),
            LOCK if a.lock_x.is_some() => (a.follow, a.lock_x) = (false, None),
            LOCK => (a.follow, a.lock_x) = (true, Some(a.cx)),
            MORE_OPACITY => a.opacity = (a.opacity + 0.05).min(1.0),
            LESS_OPACITY => a.opacity = (a.opacity - 0.05).max(MIN_OPACITY),
            TALLER => a.h += 20.0,
            SHORTER => a.h = (a.h - 20.0).max(MIN_SIZE),
            ALL => a.all = !a.all,
            QUIET => a.quiet = !a.quiet,
            QUIT => {
                if a.dnd_on {
                    dnd(false, true);
                }
                std::process::exit(0)
            }
            ZEN | MODE if a.zen => set_zen(a, false),
            ZEN => set_zen(a, true),
            MODE => set_mode(a, !a.mode),
            // off -> on -> settings -> off
            CYCLE if a.mode => {
                set_mode(a, false);
                a.visible = false;
            }
            CYCLE if a.visible => set_mode(a, true),
            CYCLE => a.visible = true,
            _ => {}
        }
        update(a, true);
        sync(a);
    });
}

fn symbol(name: &str) -> Retained<NSImage> {
    NSImage::imageWithSystemSymbolName_accessibilityDescription(&NSString::from_str(name), None).unwrap()
}

// Shared setup: transparent, borderless, on every Space, above the Dock and the menu bar.
fn setup(win: &NSWindow, level: isize) {
    unsafe { win.setReleasedWhenClosed(false) };
    win.setHidesOnDeactivate(false);
    // No zoom when a window appears.
    win.setAnimationBehavior(NSWindowAnimationBehavior::None);
    win.setOpaque(false);
    win.setHasShadow(false);
    win.setBackgroundColor(Some(&NSColor::clearColor()));
    win.setLevel(level);
    win.setCollectionBehavior(
        NSWindowCollectionBehavior::CanJoinAllSpaces
            | NSWindowCollectionBehavior::Stationary
            | NSWindowCollectionBehavior::FullScreenAuxiliary
            | NSWindowCollectionBehavior::IgnoresCycle,
    );
    win.contentView().unwrap().setWantsLayer(true);
}

fn new_panel(frame: NSRect, level: isize) -> Retained<FmPanel> {
    let win: Retained<FmPanel> = unsafe {
        msg_send![
            FmPanel::alloc(mtm()),
            initWithContentRect: frame,
            styleMask: NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel,
            backing: NSBackingStoreType::Buffered,
            defer: false
        ]
    };
    setup(&win, level);
    win
}

struct Toolbar {
    win: Retained<FmPanel>,
    toggles: Vec<Retained<NSButton>>,
    slider: Retained<NSSlider>,
    bg: Retained<NSVisualEffectView>,
    stack: Retained<NSStackView>,
    extras: Vec<Retained<NSView>>,
    notch: Retained<CAShapeLayer>,
}

// Dark rounded bar, like the Cmd+Shift+5 screenshot bar.
fn build_toolbar(target: &Target, opacity: f32) -> Toolbar {
    let mtm = mtm();
    let stack = NSStackView::new(mtm);
    stack.setSpacing(18.0);
    stack.setEdgeInsets(NSEdgeInsets { top: 12.0, left: 16.0, bottom: 12.0, right: 16.0 });

    let icon_button = |icon: &str, id: u32| {
        let b = unsafe { NSButton::buttonWithImage_target_action(&symbol(icon), Some(target), Some(sel!(act:)), mtm) };
        b.setBordered(false);
        b.setTag(id as isize);
        // No focus ring, and keys reach the window instead of the button.
        b.setRefusesFirstResponder(true);
        b.setContentTintColor(Some(&NSColor::secondaryLabelColor()));
        b
    };
    let close = icon_button("xmark.circle.fill", MODE);
    stack.addArrangedSubview(&close);

    let mut toggles = Vec::new();
    for (id, title, icon) in [
        (MASK, "Mask  F", "eye"),
        (FOLLOW, "Follow  C", "cursorarrow.motionlines"),
        (LOCK, "Vertical  V", "arrow.up.and.down"),
        (ALL, "All displays  D", "display.2"),
        (QUIET, "Quiet  N", "moon.fill"),
        (ZEN, "Zen  Z", "text.viewfinder"),
    ] {
        let b = unsafe {
            NSButton::buttonWithTitle_image_target_action(&NSString::from_str(title), &symbol(icon), Some(target), Some(sel!(act:)), mtm)
        };
        b.setBordered(false);
        b.setTag(id as isize);
        // No focus ring, and keys reach the window instead of the button.
        b.setRefusesFirstResponder(true);
        stack.addArrangedSubview(&b);
        toggles.push(b);
    }

    let slider = unsafe { NSSlider::sliderWithValue_minValue_maxValue_target_action(opacity as f64, MIN_OPACITY as f64, 1.0, Some(target), Some(sel!(slide:)), mtm) };
    slider.widthAnchor().constraintEqualToConstant(110.0).setActive(true);
    let opacity_label = NSTextField::labelWithString(&NSString::from_str("Opacity  \u{2190} \u{2192}"), mtm);
    stack.addArrangedSubview(&opacity_label);
    stack.addArrangedSubview(&slider);

    let hint = NSTextField::labelWithString(&NSString::from_str("Drag to select  \u{00b7}  drag the handle to move  \u{00b7}  \u{2191} \u{2193} height  \u{00b7}  Esc"), mtm);
    hint.setTextColor(Some(&NSColor::secondaryLabelColor()));
    hint.setFont(Some(&NSFont::systemFontOfSize(11.0)));
    stack.addArrangedSubview(&hint);
    let quit = icon_button("power", QUIT);
    stack.addArrangedSubview(&quit);
    let extras: Vec<Retained<NSView>> = vec![
        (*close).retain().into_super().into_super(),
        (*toggles[3]).retain().into_super().into_super(),
        (*opacity_label).retain().into_super().into_super(),
        (*slider).retain().into_super().into_super(),
        (*hint).retain().into_super().into_super(),
        (*quit).retain().into_super().into_super(),
    ];

    let size = stack.fittingSize();
    let frame = rect(0.0, 0.0, size.width, size.height);
    let win = new_panel(frame, 27);
    let bar = NSVisualEffectView::initWithFrame(mtm.alloc(), frame);
    bar.setMaterial(NSVisualEffectMaterial::HUDWindow);
    bar.setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
    bar.setState(NSVisualEffectState::Active);
    bar.setAppearance(NSAppearance::appearanceNamed(unsafe { NSAppearanceNameDarkAqua }).as_deref());
    bar.setWantsLayer(true);
    let layer = bar.layer().unwrap();
    layer.setCornerRadius(12.0);
    layer.setMasksToBounds(true);
    stack.setFrame(frame);
    // The background is a sibling of the buttons, so it can be hidden on its own.
    let root = NSView::initWithFrame(mtm.alloc(), frame);
    root.setAppearance(NSAppearance::appearanceNamed(unsafe { NSAppearanceNameDarkAqua }).as_deref());
    // The background and buttons follow the window size, which changes between on and settings.
    let fill = NSAutoresizingMaskOptions::ViewWidthSizable | NSAutoresizingMaskOptions::ViewHeightSizable;
    bar.setAutoresizingMask(fill);
    stack.setAutoresizingMask(fill);
    root.addSubview(&bar);
    root.addSubview(&stack);
    root.layoutSubtreeIfNeeded();
    win.setContentView(Some(&root));
    // Under the buttons: the black notch-shaped background, shown on a display with a notch.
    root.setWantsLayer(true);
    let notch = CAShapeLayer::new();
    notch.setFillColor(Some(&NSColor::blackColor().CGColor()));
    notch.setHidden(true);
    root.layer().unwrap().insertSublayer_atIndex(&notch, 0);
    Toolbar { win, toggles, slider, bg: bar, stack, extras, notch }
}

fn arg<T: std::str::FromStr>(v: Option<String>, name: &str) -> T {
    v.and_then(|s| s.parse().ok()).unwrap_or_else(|| {
        eprintln!("bad value for {name}\n\n{HELP}");
        std::process::exit(2)
    })
}

fn main() {
    let (mut opacity, mut w, mut h, mut follow, mut lock, mut show) = (0.75f32, 1200.0, 160.0, true, true, false);
    let (mut mode, mut all, mut quiet) = (false, false, false);
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "-o" | "--opacity" => opacity = arg::<f32>(args.next(), &a).clamp(MIN_OPACITY, 1.0),
            "-w" | "--width" => w = arg(args.next(), &a),
            "-h" | "--height" => h = arg(args.next(), &a),
            "--no-follow" => (follow, lock) = (false, false),
            "--follow" => (follow, lock) = (true, false),
            "--all-displays" => all = true,
            "--quiet" => quiet = true,
            "--show" => show = true,
            "--mode" => mode = true,
            s if s.starts_with("-psn") => {} // added by Finder on some launches
            _ => {
                println!("{HELP}");
                std::process::exit(if a == "--help" { 0 } else { 2 });
            }
        }
    }

    // Ask for Screen Recording at start, before the mask can cover the system prompt.
    unsafe { CGRequestScreenCaptureAccess() };
    let mtm = mtm();
    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);

    // Levels: 25 is NSStatusWindowLevel, above the Dock and the menu bar.
    // macOS passes clicks on the clear area to the app below; the dimmed bars take them.
    let mask = new_panel(NSScreen::mainScreen(mtm).unwrap().frame(), 25);
    let mask_layer = mask.contentView().unwrap().layer().unwrap();
    let dim = CAShapeLayer::new();
    dim.setFillColor(Some(&NSColor::blackColor().CGColor()));
    dim.setShadowColor(Some(&NSColor::blackColor().CGColor()));
    dim.setShadowOpacity(0.8);
    dim.setShadowRadius(6.0);
    dim.setShadowOffset(NSSize::new(0.0, -2.0));
    mask_layer.addSublayer(&dim);
    // White shadow of the hole, clipped to the dimmed part: a soft glow around the hole.
    let glow = CALayer::new();
    glow.setShadowColor(Some(&NSColor::whiteColor().CGColor()));
    glow.setShadowOpacity(0.25);
    glow.setShadowRadius(28.0);
    glow.setShadowOffset(NSSize::new(0.0, 0.0));
    let glow_clip = CAShapeLayer::new();
    let glow_box = CALayer::new();
    unsafe { glow_box.setMask(Some(&glow_clip)) };
    glow_box.addSublayer(&glow);
    mask_layer.addSublayer(&glow_box);
    let edge = CAShapeLayer::new();
    edge.setFillColor(None);
    edge.setStrokeColor(Some(&NSColor::colorWithWhite_alpha(1.0, 0.35).CGColor()));
    edge.setLineWidth(1.0);
    mask_layer.addSublayer(&edge);
    let handle = CAShapeLayer::new();
    handle.setFillColor(Some(&NSColor::blackColor().CGColor()));
    handle.setStrokeColor(Some(&NSColor::colorWithWhite_alpha(1.0, 0.8).CGColor()));
    handle.setLineWidth(1.5);
    mask_layer.addSublayer(&handle);

    let select = new_panel(rect(0.0, 0.0, 100.0, 100.0), 26);
    let select_layer = select.contentView().unwrap().layer().unwrap();
    // macOS passes clicks on fully clear pixels to the app below; a nearly clear fill keeps them here.
    let catch = CAShapeLayer::new();
    catch.setFillColor(Some(&NSColor::colorWithWhite_alpha(0.0, 0.01).CGColor()));
    select_layer.addSublayer(&catch);

    let zen_win = new_panel(rect(0.0, 0.0, 100.0, 100.0), 28);
    // Nearly clear, so the window still takes clicks while the dark background fades.
    zen_win.setBackgroundColor(Some(&NSColor::colorWithWhite_alpha(0.0, 0.01)));
    let zen_layer = zen_win.contentView().unwrap().layer().unwrap();
    let zen_bg = CALayer::new();
    zen_bg.setBackgroundColor(Some(&NSColor::blackColor().CGColor()));
    zen_layer.addSublayer(&zen_bg);
    let zen_img = CALayer::new();
    zen_img.setContentsGravity(unsafe { kCAGravityResizeAspect });
    zen_img.setAnchorPoint(NSPoint::new(0.0, 0.0));
    zen_img.setCornerRadius(RADIUS);
    zen_img.setMasksToBounds(true);
    zen_layer.addSublayer(&zen_img);

    let target: Retained<Target> = unsafe { msg_send![Target::alloc(mtm), init] };
    let tb = build_toolbar(&target, opacity);

    // Menu bar icon: a click opens or closes focus mode.
    let status = NSStatusBar::systemStatusBar().statusItemWithLength(-1.0); // NSVariableStatusItemLength
    let button = status.button(mtm).unwrap();
    button.setTag(MODE as isize);
    unsafe {
        button.setTarget(Some(&target));
        button.setAction(Some(sel!(act:)));
    }

    // Without this, the app in front resets the cursor that the handle and settings set.
    unsafe {
        let cid = _CGSDefaultConnection();
        let key = NSString::from_str("SetsCursorInBackground");
        CGSSetConnectionProperty(cid, cid, Retained::as_ptr(&key).cast(), kCFBooleanTrue);
    }

    let timer = unsafe {
        let t = CFRunLoopTimerCreate(null_mut(), f64::MAX, 1.0 / 120.0, 0, 0, on_tick, null_mut());
        CFRunLoopAddTimer(CFRunLoopGetMain(), t, kCFRunLoopCommonModes);
        t
    };

    let zen_timer = unsafe {
        let t = CFRunLoopTimerCreate(null_mut(), f64::MAX, 1e9, 0, 0, on_zen_done, null_mut());
        CFRunLoopAddTimer(CFRunLoopGetMain(), t, kCFRunLoopCommonModes);
        t
    };

    let m = NSEvent::mouseLocation();
    let mut a = App {
        mask,
        dim,
        glow,
        glow_box,
        glow_clip,
        edge,
        others: Vec::new(),
        select,
        catch,
        handle,
        zen_win,
        zen_bg,
        zen_img,
        zen_timer,
        toolbar: tb.win,
        toggles: tb.toggles,
        slider: tb.slider,
        bar_bg: tb.bg,
        bar_stack: tb.stack,
        bar_extras: tb.extras,
        status,
        _target: target,
        cx: m.x,
        cy: m.y,
        w,
        h,
        opacity,
        follow,
        lock_x: if lock { Some(m.x) } else { None },
        all,
        quiet,
        dnd_on: false,
        visible: show,
        mode: false,
        zen: false,
        drag: None,
        menu_hover: None,
        grip_hover: false,
        handle_near: true,
        bar_notch: tb.notch,
        last_mouse: NSPoint::new(f64::NAN, f64::NAN),
        timer,
    };
    update(&mut a, true);
    sync(&mut a);
    APP.with(|c| *c.borrow_mut() = Some(a));
    if mode {
        dispatch(MODE);
    }

    unsafe {
        let target = GetApplicationEventTarget();
        let spec = EventTypeSpec { class: fourcc(b"keyb"), kind: 5 }; // kEventHotKeyPressed
        InstallEventHandler(target, on_hotkey, 1, &spec, null_mut(), null_mut());
        let hk = EventHotKeyID { signature: fourcc(b"fmsk"), id: CYCLE };
        // Ctrl+Option+Z: key code 6, controlKey | optionKey
        if RegisterEventHotKey(6, 4096 | 2048, hk, target, 0, &mut null_mut()) != 0 {
            eprintln!("could not register Ctrl+Option+Z (taken by another app?)");
        }
    }
    app.run();
}
