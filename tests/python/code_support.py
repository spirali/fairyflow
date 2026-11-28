"""Loads project code in this process, with a stand-in for the document (feature 029).

Loading code reads little of a document and may change none of it, so the tests of the loader
need no editor.
"""

import json
import sys
from pathlib import Path

from fairyflow.console import api, components, functions, loader
from fairyflow.console.runtime import Runtime

READ_ONLY = "the document cannot be changed while prologue.py loads"


class FakeDocument:
    def __init__(self):
        self.scene = "scene1"
        self.read_only = False
        self.background = "#000000ff"

    def project_json(self):
        return json.dumps({"constants": [], "background": self.background})

    def set_read_only(self, read_only):
        self.read_only = read_only

    def set_project_background(self, value):
        if self.read_only:
            raise ValueError(READ_ONLY)
        self.background = value

    def current_scene(self):
        return self.scene

    def selection(self):
        return []

    def op_count(self):
        return 0

    def elements_named(self, scene, name):
        return []

    def all_element_ids(self, scene):
        return []


class Project:
    """A project folder and the runtime that loads its code."""

    def __init__(self, root: Path):
        self.root = root
        root.mkdir(parents=True, exist_ok=True)
        self.doc = FakeDocument()
        self.runtime = Runtime(root)

    def write(self, path: str, text: str) -> Path:
        file = self.root / path
        file.parent.mkdir(parents=True, exist_ok=True)
        file.write_text(text)
        return file

    def load(self) -> dict:
        return self.runtime.load_code(False, self.doc)

    def ok(self) -> dict:
        result = self.load()
        assert result["error"] is None, result["error"]
        return result

    def run(self, text: str) -> dict:
        return self.runtime.run(text, self.doc)

    def value(self, expression: str):
        """The value of an expression over the console's names."""
        result = self.run(f"__value = {expression}")
        assert result["status"] == "ok", result.get("error")
        return self.runtime.namespace.pop("__value")


def reset():
    """Forgets every project loaded in this process."""
    loader.forget()
    for registry in (functions.REGISTRY, components.REGISTRY):
        for name in registry.names():
            registry.unregister(name)
    api.project._CURRENT.clear()


def modules_under(root: Path) -> list[str]:
    prefix = str(root.resolve()) + "/"
    return sorted(
        name
        for name, module in sys.modules.items()
        if str(getattr(module, "__file__", "") or "").startswith(prefix)
    )
