"""What one run would remove, resolved against the repository root without following links."""

from __future__ import annotations

import os
from dataclasses import dataclass
from pathlib import Path

from strip_tool.manifest import REMOVABLE_GROUPS, Entry, Manifest, ManifestError


def is_link(path: Path) -> bool:
    return path.is_symlink() or (hasattr(path, "is_junction") and path.is_junction())


@dataclass(frozen=True)
class Target:
    entry: Entry
    path: Path
    size: int
    link: bool
    directory: bool

    @property
    def label(self) -> str:
        if self.link:
            return f"{self.entry.path} (link)"

        return f"{self.entry.path}/" if self.directory else self.entry.path


class Plan:
    def __init__(self, root: Path, manifest: Manifest, groups: tuple[str, ...]) -> None:
        self.root = root
        self.groups = groups
        self.present: list[Target] = []
        self.absent: list[Entry] = []
        self.unlisted: list[str] = []

        resolved_root = root.resolve()
        chosen = manifest.entries(groups)

        for entry in chosen:
            if self._covered(entry, chosen):
                continue

            path = self._locate(resolved_root, entry)

            if os.path.lexists(path):
                self.present.append(self._target(entry, path))
            else:
                self.absent.append(entry)

        listed = manifest.root_names()
        self.unlisted = sorted(child.name for child in root.iterdir() if child.name not in listed)

    @classmethod
    def removable(cls, root: Path, manifest: Manifest, include_results: bool) -> Plan:
        groups = REMOVABLE_GROUPS if include_results else REMOVABLE_GROUPS[:1]

        return cls(root, manifest, groups)

    @property
    def total_size(self) -> int:
        return sum(target.size for target in self.present)

    @staticmethod
    def _covered(entry: Entry, chosen: list[Entry]) -> bool:
        return any(
            other is not entry and entry.parts[: len(other.parts)] == other.parts
            for other in chosen
        )

    @staticmethod
    def _locate(resolved_root: Path, entry: Entry) -> Path:
        path = resolved_root.joinpath(*entry.parts)
        parent = path.parent.resolve()

        if parent != resolved_root and resolved_root not in parent.parents:
            raise ManifestError(f"`{entry.path}` resolves outside the repository root")

        return parent / path.name

    @classmethod
    def _target(cls, entry: Entry, path: Path) -> Target:
        link = is_link(path)

        return Target(
            entry=entry,
            path=path,
            size=cls._size(path),
            link=link,
            directory=not link and path.is_dir(),
        )

    @staticmethod
    def _size(path: Path) -> int:
        if is_link(path) or not path.is_dir():
            return path.lstat().st_size

        total = 0

        for directory, _, files in os.walk(path, followlinks=False):
            total += sum(os.lstat(os.path.join(directory, name)).st_size for name in files)

        return total
