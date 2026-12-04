"""Removes planned targets: links as links, read-only files (git objects on Windows) included."""

from __future__ import annotations

import os
import shutil
import stat
import sys
from dataclasses import dataclass
from pathlib import Path

from strip_tool.plan import Target, extended, is_link


@dataclass(frozen=True)
class Failure:
    target: Target
    message: str


class Remover:
    def remove(self, targets: list[Target]) -> tuple[list[Target], list[Failure]]:
        removed: list[Target] = []
        failures: list[Failure] = []

        for target in targets:
            try:
                self._remove(target.path)
            except OSError as error:
                failures.append(Failure(target=target, message=str(error)))
                continue

            if os.path.lexists(target.path):
                failures.append(Failure(target=target, message="still present after removal"))
            else:
                removed.append(target)

        return removed, failures

    def _remove(self, path: Path) -> None:
        if is_link(path):
            self._unlink(path)
        elif path.is_dir():
            if sys.version_info >= (3, 12):
                shutil.rmtree(extended(path), onexc=self._retry_writable)
            else:
                shutil.rmtree(extended(path), onerror=self._retry_writable)
        else:
            self._remove_file(path)

    @staticmethod
    def _unlink(path: Path) -> None:
        try:
            os.unlink(path)
        except (IsADirectoryError, PermissionError):
            os.rmdir(path)

    @staticmethod
    def _remove_file(path: Path) -> None:
        try:
            os.unlink(path)
        except PermissionError:
            os.chmod(path, stat.S_IWRITE | stat.S_IREAD)
            os.unlink(path)

    @staticmethod
    def _retry_writable(function, path, _error) -> None:
        writable = stat.S_IWRITE | stat.S_IREAD | stat.S_IEXEC

        os.chmod(os.path.dirname(path), writable)
        os.chmod(path, writable)
        function(path)
