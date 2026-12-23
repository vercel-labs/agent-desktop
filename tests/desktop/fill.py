"""Replace the placeholders in the argv of a row with the refs, ids and points of the app that runs now."""

import re
import zlib

FROM_SNAPSHOT = r"\{(ref[:}]|xy2?[:}]|x\}|y\}|window_xy\}|window2?\}|snapshot\})"


def walk(node, above=()):  # each node, with itself and the nodes above it, the nearest first
    if node:
        yield (node, *above)
        for child in node.get("children", ()):
            yield from walk(child, (node, *above))


def find_node(tree, name):  # `^Scroll:name` is the nearest node from `name` up that offers Scroll, `a|b` is a or b
    action, name = name[1:].split(":", 1) if name.startswith("^") else (None, name)
    paths = [path for path in walk(tree) if path[0].get("name") in name.split("|")]
    path = next((path for path in paths if path[0].get("ref_id")), paths[0] if paths else ({},))  # a label has no ref
    return next((node for node in path if not action or action in node.get("available_actions", ())), {})


def area(window):  # the main window of the gallery is the largest one
    box = window.get("bounds") or {}
    return box.get("width", 0) * box.get("height", 0)


def points(box, frame):  # two points inside `box`, the first also relative to the window
    x, y = round(box["x"] + box["width"] / 4), round(box["y"] + box["height"] / 2)
    return {"{x}": x, "{y}": y, "{xy}": f"{x},{y}", "{xy2}": f"{x + round(box['width'] / 2)},{y}",
            "{window_xy}": f"{x - round(frame['x'])},{y - round(frame['y'])}"}


def put(argv, values):  # str.replace, because the JSON of `batch` has braces
    for name, value in values.items():
        if value is None and any(name in word for word in argv):
            raise LookupError(f"no value for {name}")
        argv = [word.replace(name, str(value)) for word in argv]
    return argv


def fill(row, values, product):  # the argv of `row`; `values` holds what is known already and gets the others
    text = " ".join((*row.argv, *row.then))
    if re.search(FROM_SNAPSHOT, text):
        scope = ("--app", values["{app}"], *(("--surface", row.look) if row.look else ()))
        if "{window2}" in text or any(step.startswith("open") for step in row.setup) and not row.look:
            windows = sorted(product("list-windows", "--app", values["{app}"]), key=area, reverse=True)
            values["{window2}"], scope = windows[-1]["id"], ("--window-id", windows[0]["id"])
        seen = product("snapshot", *scope, "--max-depth", "30", "--include-bounds")
        values["{window}"] = (seen.get("window") or {}).get("id")
        values["{snapshot}"] = seen.get("snapshot_id")
        for name in re.findall(r"\{ref(?::([^}]*))?\}", text):
            values[f"{{ref:{name}}}" if name else "{ref}"] = find_node(seen["tree"], name or row.control).get("ref_id")
        for name in re.findall(r"\{xy:([^}]*)\}", text):
            values[f"{{xy:{name}}}"] = points(find_node(seen["tree"], name)["bounds"], {"x": 0, "y": 0})["{xy}"]
        if re.search(r"\{(x|y|xy2?|window_xy)\}", text):
            listed = {w["id"]: w.get("bounds") for w in product("list-windows", "--app", values["{app}"])}
            values.update(points(find_node(seen.get("tree"), row.control)["bounds"], listed[values["{window}"]]))
    return put(list(row.argv), values)


def picture(path):  # a red PNG of 8 x 8 points, for the clipboard and the cursor
    def chunk(kind, data):
        return len(data).to_bytes(4, "big") + kind + data + zlib.crc32(kind + data).to_bytes(4, "big")
    size = (8).to_bytes(4, "big")
    pixels = zlib.compress((b"\0" + b"\xff\0\0" * 8) * 8)
    with open(path, "wb") as file:
        file.write(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", size * 2 + b"\x08\x02\0\0\0") + chunk(b"IDAT", pixels)
                   + chunk(b"IEND", b""))
    return path
