"""The strip manifest: which root entries are service files, results or the project itself."""

from __future__ import annotations

import json
from dataclasses import dataclass
from pathlib import Path, PurePosixPath, PureWindowsPath

GROUPS = ("remove", "results", "keep")
REMOVABLE_GROUPS = ("remove", "results")


class ManifestError(ValueError):
    """The manifest cannot be trusted; nothing may be removed."""


@dataclass(frozen=True)
class Entry:
    path: str
    reason: str
    group: str
    optional: bool = False

    @property
    def parts(self) -> tuple[str, ...]:
        return PurePosixPath(self.path).parts


class Manifest:
    def __init__(self, entries: list[Entry]) -> None:
        self._entries = entries

    @classmethod
    def load(cls, path: Path) -> Manifest:
        try:
            document = json.loads(path.read_text(encoding="utf-8"))
        except OSError as error:
            raise ManifestError(f"cannot read {path}: {error}") from error
        except json.JSONDecodeError as error:
            raise ManifestError(f"{path} is not valid JSON: {error}") from error

        return cls.parse(document)

    @classmethod
    def parse(cls, document: object) -> Manifest:
        if not isinstance(document, dict):
            raise ManifestError("the manifest must be a JSON object")

        entries: list[Entry] = []

        for group in GROUPS:
            items = document.get(group)

            if not isinstance(items, list):
                raise ManifestError(f"the manifest needs a list named `{group}`")

            entries.extend(cls._entry(group, item) for item in items)

        cls._reject_duplicates(entries)

        return cls(entries)

    def entries(self, groups: tuple[str, ...] = GROUPS) -> list[Entry]:
        return [entry for entry in self._entries if entry.group in groups]

    def root_names(self) -> set[str]:
        return {entry.parts[0] for entry in self._entries}

    @classmethod
    def _entry(cls, group: str, item: object) -> Entry:
        if not isinstance(item, dict):
            raise ManifestError(f"every `{group}` item must be an object with `path` and `reason`")

        path = item.get("path")
        reason = item.get("reason")
        optional = item.get("optional", False)

        if not isinstance(path, str) or not path:
            raise ManifestError(f"a `{group}` item has no `path`")

        if not isinstance(reason, str) or not reason.strip():
            raise ManifestError(f"`{path}` has no `reason`")

        if not isinstance(optional, bool):
            raise ManifestError(f"`{path}`: `optional` must be true or false")

        cls._check_path(path)

        return Entry(path=path, reason=reason, group=group, optional=optional)

    @staticmethod
    def _check_path(path: str) -> None:
        windows = PureWindowsPath(path)
        posix = PurePosixPath(path)

        if "\\" in path or windows.drive or windows.root or posix.is_absolute():
            raise ManifestError(f"`{path}` must be a relative path with `/` separators")

        if path.endswith("/") or any(part in ("", ".", "..") for part in path.split("/")):
            raise ManifestError(
                f"`{path}` must not contain `.`, `..`, empty parts or a trailing `/`"
            )

    @staticmethod
    def _reject_duplicates(entries: list[Entry]) -> None:
        seen: dict[str, str] = {}

        for entry in entries:
            key = entry.path.casefold()

            if key in seen:
                raise ManifestError(
                    f"`{entry.path}` is listed twice (`{seen[key]}` and `{entry.group}`)"
                )

            seen[key] = entry.group
