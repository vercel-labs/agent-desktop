#!/usr/bin/env python3
"""Clicks through the C library with the arguments of the binary, so that `run.py --bin` can test it."""
import argparse, json, os, sys
from ctypes import CDLL, POINTER, Structure, byref, c_bool, c_char_p, c_double, c_int32
from ctypes import c_int64, c_size_t, c_uint8, c_uint32, c_uint64, c_void_p, sizeof

EXT = ".dylib" if sys.platform == "darwin" else ".so"
HERE = os.path.dirname(os.path.abspath(__file__))
DEFAULT = os.path.join(HERE, "..", "..", "target", "release-ffi", "libagent_desktop_ffi" + EXT)
HELP = "Usage: ffi.py click [--headed] [--timeout-ms N] REF\n\nCommands:\n  click  Click an element by ref\n\n"

def struct(name, fields):
    return type(name, (Structure,), {"_fields_": fields})

Scroll = struct("Scroll", [("direction", c_int32), ("amount", c_uint32)])
Key = struct("Key", [("key", c_char_p), ("modifiers", POINTER(c_int32)), ("count", c_uint32)])
Point = struct("Point", [("x", c_double), ("y", c_double)])
Drag = struct("Drag", [("start", Point), ("end", Point), ("duration_ms", c_uint64), ("drop_delay_ms", c_uint64)])
# AdAction. Zeroed, kind 0 is CLICK. The size is checked against the library in library().
Action = struct("Action", [("kind", c_int32), ("text", c_char_p), ("scroll", Scroll), ("key", Key), ("drag", Drag)])

SIGNATURES = {
    "ad_adapter_create_with_session": (c_void_p, [c_char_p]),
    "ad_adapter_destroy": (None, [c_void_p]),
    "ad_free_string": (None, [c_char_p]),
    "ad_action_size": (c_size_t, []),
    "ad_snapshot": (c_int32, [c_void_p, c_char_p, c_int32, c_uint8, c_bool, c_bool, POINTER(c_char_p)]),
    "ad_execute_by_ref_timeout": (c_int32, [c_void_p, c_char_p, POINTER(Action), c_int32, c_int64, POINTER(c_char_p)]),
}

def library():
    lib = CDLL(os.environ.get("AD_FFI_LIBRARY") or DEFAULT)
    for name, (result, args) in SIGNATURES.items():
        getattr(lib, name).restype, getattr(lib, name).argtypes = result, args
    if lib.ad_action_size() != sizeof(Action):
        sys.exit("AdAction layout does not match the loaded library")
    return lib

def fail(code, message):
    print(json.dumps({"ok": False, "error": {"code": code, "message": message}}))
    return 1

def parser():
    top = argparse.ArgumentParser(add_help=False)
    commands = top.add_subparsers(dest="command", required=True)
    snap = commands.add_parser("snapshot")
    snap.add_argument("--app", required=True)
    snap.add_argument("--max-depth", type=int, default=30)
    snap.add_argument("--include-bounds", action="store_true")  # no such library option: ignored
    click = commands.add_parser("click")
    click.add_argument("--headed", action="store_true")
    click.add_argument("--timeout-ms", type=int, default=-1)  # -1: the library default, 5000 ms
    click.add_argument("ref")
    return top

def main(argv):
    if not argv or argv[0] in ("--help", "-h"):
        print(HELP, end="")
        return 0
    if argv[0] == "mouse-move":
        return fail("INVALID_ARGS", "mouse-move is not implemented")
    if not os.environ.get("AGENT_DESKTOP_HOME"):  # a ref of your own session could click in a real app
        return fail("INVALID_ARGS", "run it through run.py, which sets a private AGENT_DESKTOP_HOME")
    args = parser().parse_args(argv)
    lib = library()
    handle = lib.ad_adapter_create_with_session(None)  # the default state root, as the CLI uses
    if not handle:
        return fail("INTERNAL", "the library gave no adapter")
    out = c_char_p()
    if args.command == "snapshot":
        lib.ad_snapshot(handle, args.app.encode(), 0, args.max_depth, False, False, byref(out))
    else:
        policy = 2 if args.headed else 0  # AdPolicyKind: 2 Headed, 0 Headless
        lib.ad_execute_by_ref_timeout(handle, args.ref.encode(), byref(Action()), policy, args.timeout_ms, byref(out))
    lib.ad_adapter_destroy(handle)
    if not out.value:
        return fail("INTERNAL", "the library gave no envelope")
    text = out.value.decode("utf-8")
    lib.ad_free_string(out)
    print(text)
    return 0 if json.loads(text).get("ok") is True else 1

if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
