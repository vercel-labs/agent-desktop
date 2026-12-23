"""What the tables of the gallery app share."""

import rules
from commands import Row


def row(name, argv, control=None, event=None, value=None, **more):
    return Row(name, argv, control, event, value, **{"timeout_flag": None, "app": "gallery", **more})


def has(**wanted):  # a node with these attributes is somewhere in the tree
    def look(node):
        return isinstance(node, dict) and (rules.holds(wanted, node) or any(map(look, node.get("children", ()))))
    return look
