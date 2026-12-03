from __future__ import annotations

import ast
import io
import tokenize
import unittest
from pathlib import Path

import nex_rcord
from nex_rcord.cogs import COG_ORDER

PACKAGE = Path(nex_rcord.__file__).resolve().parent
TESTS = Path(__file__).resolve().parent
OUTBOX = PACKAGE / "core" / "outbox.py"
TEXT_SENDERS = frozenset({"send_message", "send_dm", "edit_message", "edit_reply", "follow_up", "reply"})


def sources(root: Path) -> list[Path]:
    return sorted(path for path in root.rglob("*.py") if "__pycache__" not in path.parts)


def tree_of(path: Path) -> ast.Module:
    return ast.parse(path.read_text(encoding="utf-8"), filename=str(path))


def module_name(path: Path) -> str:
    relative = path.relative_to(PACKAGE.parent).with_suffix("")
    parts = list(relative.parts)
    if parts[-1] == "__init__":
        parts.pop()
    return ".".join(parts)


def imported_modules(path: Path, known: frozenset[str] = frozenset()) -> set[str]:
    current = module_name(path)
    package = current if path.name == "__init__.py" else current.rsplit(".", 1)[0]
    found: set[str] = set()
    for node in ast.walk(tree_of(path)):
        if isinstance(node, ast.Import):
            found.update(alias.name for alias in node.names)
        elif isinstance(node, ast.ImportFrom):
            if node.level:
                base = package.split(".")
                base = base[: len(base) - node.level + 1]
                parent = ".".join(base)
                target = f"{parent}.{node.module}" if node.module else parent
            else:
                target = node.module or ""
            submodules = {f"{target}.{alias.name}" for alias in node.names}
            if known and submodules <= known:
                found.update(submodules)
            else:
                found.add(target)
                found.update(submodules)
    return found


class CodeInvariants(unittest.TestCase):
    def test_no_print_calls(self) -> None:
        offenders: list[str] = []
        for path in sources(PACKAGE):
            for node in ast.walk(tree_of(path)):
                if isinstance(node, ast.Call) and isinstance(node.func, ast.Name) and node.func.id == "print":
                    offenders.append(f"{path.name}:{node.lineno}")
        self.assertEqual(offenders, [])

    def test_no_star_imports(self) -> None:
        offenders: list[str] = []
        for path in sources(PACKAGE) + sources(TESTS):
            for node in ast.walk(tree_of(path)):
                if isinstance(node, ast.ImportFrom) and any(alias.name == "*" for alias in node.names):
                    offenders.append(f"{path.name}:{node.lineno}")
        self.assertEqual(offenders, [])

    def test_no_comments(self) -> None:
        offenders: list[str] = []
        for path in sources(PACKAGE) + sources(TESTS):
            stream = io.StringIO(path.read_text(encoding="utf-8"))
            for token in tokenize.generate_tokens(stream.readline):
                if token.type == tokenize.COMMENT:
                    offenders.append(f"{path.name}:{token.start[0]}")
        self.assertEqual(offenders, [])

    def test_i18n_depends_on_no_other_module_of_nex(self) -> None:
        imports = imported_modules(PACKAGE / "core" / "i18n.py")
        self.assertEqual(sorted(name for name in imports if name.startswith("nex_rcord")), [])

    def test_the_presentation_kit_stays_independent(self) -> None:
        for path in sources(PACKAGE / "ui"):
            imports = imported_modules(path)
            leaking = sorted(name for name in imports if name.startswith("nex_rcord") and not name.startswith("nex_rcord.ui"))
            self.assertEqual(leaking, [], path.name)

    def test_core_never_imports_cogs_or_the_runtime(self) -> None:
        for path in sources(PACKAGE / "core"):
            imports = imported_modules(path)
            leaking = sorted(name for name in imports if name.startswith(("nex_rcord.cogs", "nex_rcord.app", "nex_rcord.__main__")))
            self.assertEqual(leaking, [], path.name)

    def test_core_import_graph_has_no_cycle(self) -> None:
        modules = {module_name(path): path for path in sources(PACKAGE / "core")}
        known = frozenset(modules)
        graph = {name: sorted(target for target in imported_modules(path, known) if target in modules and target != name) for name, path in modules.items()}
        state: dict[str, int] = {}
        cycle: list[str] = []

        def visit(name: str, trail: list[str]) -> bool:
            state[name] = 1
            for target in graph[name]:
                if state.get(target) == 1:
                    cycle.extend(trail + [name, target])
                    return True
                if state.get(target) is None and visit(target, trail + [name]):
                    return True
            state[name] = 2
            return False

        for name in sorted(graph):
            if state.get(name) is None and visit(name, []):
                break
        self.assertEqual(cycle, [])

    def test_cog_order_is_explicit_and_complete(self) -> None:
        on_disk = sorted(path.stem for path in (PACKAGE / "cogs").glob("*.py") if path.stem != "__init__")
        self.assertEqual(sorted(COG_ORDER), on_disk)
        self.assertEqual(COG_ORDER[0], "general")
        self.assertLess(COG_ORDER.index("moderation"), COG_ORDER.index("menus"))

    def test_text_leaves_only_through_the_outbox(self) -> None:
        offenders: list[str] = []
        for path in sources(PACKAGE):
            if path == OUTBOX:
                continue
            for node in ast.walk(tree_of(path)):
                if not isinstance(node, ast.Call) or not isinstance(node.func, ast.Attribute):
                    continue
                owner = ast.unparse(node.func.value)
                attribute = node.func.attr
                if attribute in TEXT_SENDERS:
                    offenders.append(f"{path.name}:{node.lineno}:{attribute}")
                elif attribute in ("respond", "update") and owner.endswith("interaction"):
                    offenders.append(f"{path.name}:{node.lineno}:{attribute}")
        self.assertEqual(offenders, [])

    def test_locale_files_are_utf8_json_with_lf(self) -> None:
        for path in sorted((PACKAGE / "locales").glob("*.json")):
            raw = path.read_bytes()
            self.assertNotIn(b"\r\n", raw, path.name)
            raw.decode("utf-8")


if __name__ == "__main__":
    unittest.main()
