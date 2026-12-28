#!/usr/bin/env python3
"""Every source file must be named by code that `fj` reaches.

    python3 scripts/unreferenced_files.py            list the files that are not
    python3 scripts/unreferenced_files.py --check    exit 1 unless that list is the one
                                                     scripts/unreferenced_allow.txt accepts
    python3 scripts/unreferenced_files.py --tokens   list the bindings that are never read
    python3 scripts/unreferenced_files.py --root DIR check another tree (the tests do)

HONEST_AUDIT_V37 (module-honesty-2) found 160 files, 153,000 lines, that
only their own unit tests used: the library exports every module, so the
compiler cannot call any of it dead. This script is what would have said so.

It reads src/ as text and follows names, starting at src/main.rs and
src/cli/: a `use`, a path that begins with `crate::`, `fajar_lang::`,
`super::` or `self::`, a path through a module that was imported, and a
path into a child module. A file is reached when a reached file names it.
What does not count:

- code under `#[cfg(test)]`, and test files;
- a `pub use`: a module that only re-exports a file does not use it. A name
  that is used through the re-export leads to the file that defines it;
- a binding that is never read (`let _fusion = gpu::FusionGraph::new(..);`):
  the audit found eleven calls that existed only to create a reference.

A file that extends a type of another file (`impl Parser { .. }` in
parser/expr.rs) is reached when the file that defines the type is. A file
with `impl` blocks and nothing that can be named is reached when its parent
is. A module file that is not named itself and holds a reached file is
needed as its container, and is not listed.

It is a reading of names, not a proof: a call that is never executed still
counts, and a method call names nothing. `--check` therefore accepts two
kinds of lines in scripts/unreferenced_allow.txt, each with its reason:

    entry <file> <reason>   something outside the Rust code calls into it
    allow <file> <reason>   known to be unreferenced, and accepted for now

and fails when a line is no longer needed.
"""

import argparse
import re
import sys
from collections import defaultdict
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent

TEST_MODULE = re.compile(r"^[ \t]*#\[cfg\(test\)\]\s*\n\s*(?:pub(?:\([^)]*\))?\s+)?mod\s+\w+\s*\{", re.M)
ITEM = re.compile(
    r"^pub(?:\([^)]*\))?\s+(?:async\s+)?(?:unsafe\s+)?(?:const\s+)?(?:extern\s+\"C\"\s+)?"
    r"(?:fn|struct|enum|trait|type|const|static|union)\s+(?:mut\s+)?([A-Za-z_]\w*)",
    re.M,
)
TYPE = re.compile(r"^(?:pub(?:\([^)]*\))?\s+)?(?:struct|enum|union|trait|type)\s+([A-Za-z_]\w*)", re.M)
# `impl Type {`, `impl<T> Type<T> {`: an inherent impl, and the type it is for.
INHERENT = re.compile(r"^(?:unsafe\s+)?impl(?:<[^{;]*?>)?\s+([A-Za-z_]\w*)(?:<[^{;]*?>)?\s*(?:where[^{;]*)?\{", re.M)
ANY_IMPL = re.compile(r"^(?:unsafe\s+)?impl\b", re.M)
USE = re.compile(r"\b(pub(?:\([^)]*\))?\s+)?use\s+([^;]+);", re.S)
ROOTED = re.compile(r"\b((?:crate|fajar_lang|super|self)(?:::[A-Za-z_]\w*)+)")
BARE = re.compile(r"(?<![:\w])([a-z_][a-z_0-9]*)((?:::[A-Za-z_]\w*)+)")
UNREAD = re.compile(r"\blet\s+(_[A-Za-z0-9]\w*)\s*(?::[^=;]+)?=\s*([^;]*);")


def is_test_file(rel):
    parts = rel.split("/")
    return parts[-1] == "tests.rs" or "tests" in parts[:-1] or parts[-1].endswith("_tests.rs")


def module_of(rel):
    parts = rel[:-3].split("/")
    if parts[-1] == "mod":
        parts = parts[:-1]
    return () if parts in (["lib"], ["main"]) else tuple(parts)


def flatten(tree):
    """The paths of a `use` tree, each as (segments, name it gets here)."""
    out = []

    def walk(prefix, text):
        text = text.strip()
        brace = text.find("{")
        if brace < 0:
            alias = None
            if " as " in text:
                text, alias = (part.strip() for part in text.split(" as ", 1))
            segments = [s.strip() for s in text.split("::") if s.strip()]
            if segments and segments[-1] == "self":
                segments = segments[:-1]
            path = prefix + segments
            if path:
                out.append((path, alias or path[-1]))
            return
        head = [s.strip() for s in text[:brace].split("::") if s.strip()]
        depth, end = 0, len(text)
        for i in range(brace, len(text)):
            depth += text[i] == "{"
            depth -= text[i] == "}"
            if depth == 0:
                end = i
                break
        parts, depth, current = [], 0, ""
        for ch in text[brace + 1:end]:
            depth += ch == "{"
            depth -= ch == "}"
            if ch == "," and depth == 0:
                parts.append(current)
                current = ""
            else:
                current += ch
        if current.strip():
            parts.append(current)
        for part in parts:
            walk(prefix + head, part)

    walk([], tree)
    return out


class Tree:
    """The source files under <root>/src and the names that connect them."""

    def __init__(self, root):
        self.src = Path(root) / "src"
        self.text, self.lines, self.module, self.items = {}, {}, {}, {}
        self.unread = []
        for path in sorted(self.src.rglob("*.rs")):
            rel = path.relative_to(self.src).as_posix()
            raw = path.read_text(encoding="utf-8", errors="replace")
            self.lines[rel] = raw.count("\n")
            self.module[rel] = module_of(rel)
            self.text[rel] = "" if is_test_file(rel) else self.production(rel, raw)
            self.items[rel] = set(ITEM.findall(self.text[rel]))
        self.by_module = {m: r for r, m in self.module.items() if r not in ("lib.rs", "main.rs")}
        self.by_module[()] = "lib.rs" if "lib.rs" in self.text else "main.rs"
        self.children = defaultdict(list)
        for rel, module in self.module.items():
            if module and not is_test_file(rel):
                parent = self.by_module.get(module[:-1])
                if parent:
                    self.children[parent].append(rel)
        # The files that extend a type with an inherent impl, by the name of
        # the type; and the types that each file defines.
        self.own_types, self.extenders = {}, defaultdict(list)
        for rel, text in self.text.items():
            self.own_types[rel] = set(TYPE.findall(text))
            for name in set(INHERENT.findall(text)) - self.own_types[rel]:
                self.extenders[name].append(rel)
        self.reexport, self.globs = defaultdict(dict), defaultdict(list)
        self.uses = {rel: self.read_uses(rel) for rel in self.text if self.text[rel]}
        self.edges = {rel: self.read_edges(rel) for rel in self.uses}

    def production(self, rel, raw):
        """The text that is compiled into `fj`: no tests, no comments, and no
        binding that is never read."""
        found = TEST_MODULE.search(raw)
        text = re.sub(r"//[^\n]*", "", raw[:found.start()] if found else raw)

        def drop(match):
            name = re.escape(match.group(1))
            declared = len(re.findall(r"\blet\s+" + name + r"\b", text))
            if len(re.findall(r"\b" + name + r"\b", text)) != declared:
                return match.group(0)
            line = text.count("\n", 0, match.start()) + 1
            self.unread.append((rel, line, " ".join(match.group(0).split())))
            return ";"

        return UNREAD.sub(drop, text)

    def file_of(self, path):
        """The module file that holds `path`, and what is left of the path."""
        for size in range(len(path), -1, -1):
            rel = self.by_module.get(tuple(path[:size]))
            if rel:
                return rel, list(path[size:])
        return None, list(path)

    def absolute(self, rel, segments, aliases=None):
        """`segments` as written in `rel`, from the root of the crate."""
        base = list(self.module[rel])
        head = segments[0]
        if head in ("crate", "fajar_lang"):
            return segments[1:]
        if head == "self":
            return base + segments[1:]
        if head == "super":
            up = 0
            while up < len(segments) and segments[up] == "super":
                up += 1
            return base[:len(base) - up] + segments[up:]
        if aliases and head in aliases:
            return aliases[head] + segments[1:]
        if tuple(base + [head]) in self.by_module:      # a child module
            return base + segments
        return None

    def read_uses(self, rel):
        """The `use` lines of a file: (path from the root, local name, public)."""
        uses = []
        for match in USE.finditer(self.text[rel]):
            public = bool(match.group(1))
            for segments, name in flatten(match.group(2)):
                path = self.absolute(rel, segments)
                if path is None:
                    continue
                uses.append((path, name, public))
                if public and path:
                    if path[-1] == "*":
                        self.globs[rel].append(path[:-1])
                    else:
                        self.reexport[rel][name] = path
        return uses

    def resolve(self, path, depth=0, strict=False):
        """The files that `path` names."""
        rel, rest = self.file_of(path)
        if rel is None:
            return set()
        if not rest or rest[0] in self.items[rel]:
            return {rel}
        found = set()
        if depth < 6:
            target = self.reexport[rel].get(rest[0])
            if target is not None and target != path[:len(target)]:
                found |= self.resolve(target + rest[1:], depth + 1)
            for module in self.globs[rel] if not found else []:
                found |= self.resolve(module + rest, depth + 1, strict=True)
        # Not found by name: a macro, a method, an item that is not public.
        return found or (set() if strict else {rel})

    def through_glob(self, target, words):
        """The files that `use <module of target>::*` brings names from:
        the module itself, and what it imports in turn (a child sees the
        imports of its parent through `use super::*`)."""
        found = set()
        if self.items[target] & words:
            found.add(target)
        for path, name, _public in self.uses.get(target, ()):
            if path and path[-1] == "*":
                inner, rest = self.file_of(path[:-1])
                if inner and not rest and self.items[inner] & words:
                    found.add(inner)
            elif name in words:
                found |= self.resolve(path)
        return found

    def read_edges(self, rel):
        """The files that `rel` names."""
        text = self.text[rel]
        body = USE.sub("", text)
        words = set(re.findall(r"[A-Za-z_]\w*", body))
        edges, aliases = set(), {}
        for path, name, public in self.uses[rel]:
            if path and path[-1] == "*":
                target, rest = self.file_of(path[:-1])
                if target and not rest and not public:
                    edges |= self.through_glob(target, words)
                continue
            if public and name not in words:
                continue                                # a re-export is not a use
            edges |= self.resolve(path)
            target, rest = self.file_of(path)
            if target and not rest:
                aliases[name] = path                    # a module was imported
        for match in ROOTED.finditer(body):
            path = self.absolute(rel, match.group(1).split("::"))
            if path is not None:
                edges |= self.resolve(path)
        for match in BARE.finditer(body):
            segments = [match.group(1)] + match.group(2).split("::")[1:]
            if segments[0] in ("crate", "fajar_lang", "super", "self", "std", "core", "alloc"):
                continue
            path = self.absolute(rel, segments, aliases)
            if path is not None:
                edges |= self.resolve(path)
        edges.discard(rel)
        return edges

    def follows_its_parent(self, rel):
        """Nothing can name this file, and its code is compiled in all the
        same: `impl` blocks of traits, and no item of its own."""
        return not self.items[rel] and bool(ANY_IMPL.search(self.text[rel]))

    def declares_only(self, rel):
        """Module declarations and imports: a container."""
        return not self.items[rel] and not ANY_IMPL.search(self.text[rel])

    def following(self, rel):
        """The files that are reached when `rel` is, without being named:
        those below it that follow their parent, also through containers,
        and those that extend a type which `rel` defines."""
        found = [x for name in self.own_types[rel] for x in self.extenders.get(name, ())]
        for child in self.children.get(rel, []):
            if self.follows_its_parent(child):
                found.append(child)
            elif self.declares_only(child):
                found += [x for x in self.following(child) if x not in found]
        return found

    def reached(self, entries):
        roots = [r for r in self.text if r == "main.rs" or r.startswith("cli/")]
        roots += [r for r in entries if r in self.text]
        seen, todo = set(roots), list(roots)
        while todo:
            rel = todo.pop()
            for target in list(self.edges.get(rel, ())) + self.following(rel):
                if target not in seen and not is_test_file(target):
                    seen.add(target)
                    todo.append(target)
        return seen

    def unreferenced(self, entries=()):
        seen = self.reached(entries)
        holds_reached = set()
        for rel in seen:
            module = self.module[rel]
            for size in range(len(module)):
                holder = self.by_module.get(module[:size])
                if holder:
                    holds_reached.add(holder)
        return sorted(
            rel
            for rel in self.text
            if rel not in seen
            and rel not in holds_reached
            and not is_test_file(rel)
            and rel not in ("lib.rs", "main.rs")
        )


def read_allowlist(path):
    """{file: (kind, reason)} from scripts/unreferenced_allow.txt."""
    listed = {}
    if not path.exists():
        return listed
    for number, line in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
        if not line.strip() or line.startswith("#"):
            continue
        parts = line.split(None, 2)
        if len(parts) < 3 or parts[0] not in ("entry", "allow"):
            sys.exit(f"{path.name}:{number}: expected `entry|allow <file> <reason>`")
        listed[parts[1]] = (parts[0], parts[2])
    return listed


def main():
    parser = argparse.ArgumentParser(description="Source files that no production code names.")
    parser.add_argument("--root", default=str(REPO), help="the tree to read (default: this repository)")
    parser.add_argument("--check", action="store_true", help="exit 1 unless the list is the accepted one")
    parser.add_argument("--tokens", action="store_true", help="list the bindings that are never read")
    arguments = parser.parse_args()

    root = Path(arguments.root)
    tree = Tree(root)
    listed = read_allowlist(root / "scripts" / "unreferenced_allow.txt")
    entries = [rel for rel, (kind, _) in listed.items() if kind == "entry"]
    found = tree.unreferenced(entries)

    if arguments.tokens:
        for rel, line, statement in tree.unread:
            print(f"src/{rel}:{line}: {statement[:120]}")
        print(f"{len(tree.unread)} bindings that are never read")
        return 0

    if not arguments.check:
        for rel in found:
            print(f"{tree.lines[rel]:7d} src/{rel}")
        total = sum(tree.lines[rel] for rel in found)
        print(f"{len(found)} files that no production code names, {total} lines")
        return 0

    problems = []
    for rel in found:
        if listed.get(rel, ("", ""))[0] != "allow":
            problems.append(f"src/{rel}: no production code names it")
    for rel, (kind, _) in listed.items():
        if rel not in tree.text:
            problems.append(f"unreferenced_allow.txt: `{rel}` is not a file of src/: remove the line")
        elif kind == "allow" and rel not in found:
            problems.append(f"unreferenced_allow.txt: `{rel}` is named by production code now: remove the line")
        elif kind == "entry" and rel not in tree.unreferenced(e for e in entries if e != rel):
            problems.append(f"unreferenced_allow.txt: `{rel}` is reached without its `entry` line: remove the line")
    if problems:
        print("\n".join(problems))
        print(
            f"{len(problems)} problems. A file that nothing uses is removed, or used; a file that only\n"
            "code outside Rust calls gets an `entry` line in scripts/unreferenced_allow.txt."
        )
        return 1
    print(
        f"unreferenced files: none ({len(tree.text)} files read, "
        f"{sum(1 for kind, _ in listed.values() if kind == 'allow')} accepted, {len(entries)} entry points)"
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
