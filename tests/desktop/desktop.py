"""Read the foreground pid, pointer, clipboard change counter, held keys and window manager. Changes nothing."""
import ctypes, ctypes.util, json, os, re, subprocess, sys
from ctypes import CDLL, POINTER as P, Structure, byref, c_char_p, c_double, c_int, c_long, c_uint, c_ulong, c_void_p

EMPTY = {"front": None, "pointer": None, "clipboard": None, "held": None, "manager": None}
_ERR_FN = ctypes.CFUNCTYPE(c_int, c_void_p, c_void_p)
_ERR_CB = _ERR_FN(lambda display, event: 0)  # Xlib keeps no reference, so this stays global

class _Pt(Structure):
    _fields_ = [("x", c_double), ("y", c_double)]

def _try(fn):
    try:
        return fn()
    except Exception:
        return None

def _ls(*args):
    return subprocess.run(["lsappinfo", *args], capture_output=True, text=True, timeout=0.12).stdout.strip()

def _mac_front():  # lsappinfo, because NSWorkspace can be stale without a run loop
    asn = _ls("front")
    match = re.search(r"=(\d+)", _ls("info", "-only", "pid", asn)) if asn.startswith("ASN") else None
    return int(match.group(1)) if match else None

def _mac_pointer():
    cg = CDLL("/System/Library/Frameworks/ApplicationServices.framework/ApplicationServices")
    cf = CDLL("/System/Library/Frameworks/CoreFoundation.framework/CoreFoundation")
    cg.CGEventCreate.restype, cg.CGEventCreate.argtypes = c_void_p, [c_void_p]
    cg.CGEventGetLocation.restype, cg.CGEventGetLocation.argtypes = _Pt, [c_void_p]
    cf.CFRelease.argtypes = [c_void_p]
    event = cg.CGEventCreate(None)
    if not event:
        return None
    try:
        point = cg.CGEventGetLocation(event)
        return [point.x, point.y]
    finally:
        cf.CFRelease(event)

def _mac_clipboard():
    objc = CDLL("/usr/lib/libobjc.A.dylib")
    CDLL("/System/Library/Frameworks/AppKit.framework/AppKit")  # makes NSPasteboard visible
    objc.objc_getClass.restype, objc.objc_getClass.argtypes = c_void_p, [c_char_p]
    objc.sel_registerName.restype, objc.sel_registerName.argtypes = c_void_p, [c_char_p]
    send = objc.objc_msgSend
    send.restype, send.argtypes = c_void_p, [c_void_p, c_void_p]
    board = send(objc.objc_getClass(b"NSPasteboard"), objc.sel_registerName(b"generalPasteboard"))
    if not board:
        return None
    send.restype = c_long  # NSInteger changeCount
    return send(board, objc.sel_registerName(b"changeCount"))

def _mac_held():  # shift, control, option, command, and the mouse buttons
    cg = CDLL("/System/Library/Frameworks/ApplicationServices.framework/ApplicationServices")
    cg.CGEventSourceFlagsState.restype = ctypes.c_uint64
    cg.CGEventSourceButtonState.restype = ctypes.c_bool
    keys = cg.CGEventSourceFlagsState(0) >> 17 & 15
    return [name for bit, name in enumerate(("shift", "control", "option", "command")) if keys >> bit & 1] + [
        f"button {button}" for button in range(3) if cg.CGEventSourceButtonState(0, button)]

def _mac():
    return {"front": _try(_mac_front), "pointer": _try(_mac_pointer), "clipboard": _try(_mac_clipboard),
            "held": _try(_mac_held)}

# name: (restype, argtypes). Pointers and handles are declared so ctypes does not truncate them.
_X_SIGS = {
    "XOpenDisplay": (c_void_p, [c_char_p]),
    "XDefaultRootWindow": (c_ulong, [c_void_p]),
    "XInternAtom": (c_ulong, [c_void_p, c_char_p, c_int]),
    "XGetSelectionOwner": (c_ulong, [c_void_p, c_ulong]),
    "XQueryPointer": (c_int, [c_void_p, c_ulong] + [P(c_ulong)] * 2 + [P(c_int)] * 4 + [P(c_uint)]),
    "XQueryKeymap": (c_int, [c_void_p, ctypes.c_char * 32]),
    "XGetWindowProperty": (c_int, [c_void_p, c_ulong, c_ulong, c_long, c_long, c_int, c_ulong,
                                   P(c_ulong), P(c_int), P(c_ulong), P(c_ulong), P(c_void_p)]),
    "XFree": (None, [c_void_p]),
    "XCloseDisplay": (None, [c_void_p]),
    "XSetErrorHandler": (c_void_p, [_ERR_FN]),
}

def _first_item(X, dpy, win, atom, prop_type):  # first 32-bit item of a property, or None
    actual_type, actual_format, count, after, data = c_ulong(), c_int(), c_ulong(), c_ulong(), c_void_p()
    status = X.XGetWindowProperty(dpy, win, atom, 0, 1, 0, prop_type,
                                  byref(actual_type), byref(actual_format), byref(count), byref(after), byref(data))
    if status != 0 or not data.value:
        return None
    try:
        return ctypes.cast(data, P(c_ulong))[0] if count.value else None
    finally:
        X.XFree(data)

def _x_pointer(X, dpy, root):
    rt, ch, mask = c_ulong(), c_ulong(), c_uint()
    rx, ry, wx, wy = c_int(), c_int(), c_int(), c_int()
    found = X.XQueryPointer(dpy, root, byref(rt), byref(ch), byref(rx), byref(ry), byref(wx), byref(wy), byref(mask))
    return ([rx.value, ry.value], mask.value) if found else (None, 0)

def _x_held(X, dpy, mask):
    keys = (ctypes.c_char * 32)()
    X.XQueryKeymap(dpy, keys)
    buttons = [f"button-{button}" for button in range(1, 6) if mask & (1 << (button + 7))]
    return [code for code in range(256) if keys.raw[code // 8] >> code % 8 & 1] + buttons

def _x_front(X, dpy, root):
    win = _first_item(X, dpy, root, X.XInternAtom(dpy, b"_NET_ACTIVE_WINDOW", 0), 33)  # XA_WINDOW
    return _first_item(X, dpy, win, X.XInternAtom(dpy, b"_NET_WM_PID", 0), 6) if win else None  # XA_CARDINAL

def _x_manager(X, dpy, root):  # changes when the window manager ends, also if `session.sh` starts it again
    atom = X.XInternAtom(dpy, b"_NET_SUPPORTING_WM_CHECK", 0)
    win = _first_item(X, dpy, root, atom, 33)
    alive = win and _first_item(X, dpy, win, atom, 33)
    return [alive, _first_item(X, dpy, root, X.XInternAtom(dpy, b"WM_START", 0), 6)] if alive else None

def _x11():
    if not os.environ.get("DISPLAY"):
        return dict(EMPTY)
    X = CDLL(ctypes.util.find_library("X11") or "libX11.so.6")
    for name, (restype, argtypes) in _X_SIGS.items():
        getattr(X, name).restype, getattr(X, name).argtypes = restype, argtypes
    X.XSetErrorHandler(_ERR_CB)  # the default handler ends the whole process
    dpy = X.XOpenDisplay(None)
    if not dpy:
        return dict(EMPTY)
    try:
        root = X.XDefaultRootWindow(dpy)
        pointer, mask = _try(lambda: _x_pointer(X, dpy, root)) or (None, 0)
        return {
            "front": _try(lambda: _x_front(X, dpy, root)),
            "pointer": pointer,
            "clipboard": _try(lambda: X.XGetSelectionOwner(dpy, X.XInternAtom(dpy, b"CLIPBOARD", 0))),
            "held": _try(lambda: _x_held(X, dpy, mask)),
            "manager": _try(lambda: _x_manager(X, dpy, root)),
        }
    finally:
        X.XCloseDisplay(dpy)

def read():
    platforms = {"darwin": _mac, "linux": _x11}
    try:
        return platforms.get(sys.platform, lambda: dict(EMPTY))()
    except Exception:
        return dict(EMPTY)

if __name__ == "__main__":
    print(json.dumps(read()))
