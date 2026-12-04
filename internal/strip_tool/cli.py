"""The command line: list what goes, ask, remove, report."""

from __future__ import annotations

import argparse
import os
import sys
from collections.abc import Callable
from pathlib import Path
from typing import TextIO

from strip_tool.manifest import Manifest, ManifestError
from strip_tool.plan import Plan
from strip_tool.remover import Remover

MANIFEST = Path("internal") / "strip-manifest.json"
CONFIRMATION = "yes"


class StripCommand:
    def __init__(
        self,
        root: Path,
        ask: Callable[[str], str] = input,
        output: TextIO = sys.stdout,
    ) -> None:
        self._root = root
        self._ask = ask
        self._output = output

    @staticmethod
    def default_root() -> Path:
        return Path(__file__).resolve().parent.parent.parent

    def run(self, arguments: list[str]) -> int:
        options = self._parser().parse_args(arguments)

        try:
            plan = self._plan(include_results=options.results)
        except ManifestError as error:
            self._say(f"error: {error}")
            self._say("Nothing was removed.")
            return 2

        self._show(plan)

        if not plan.present:
            self._say("Nothing to remove.")
            return 0

        if options.dry_run:
            self._say("Dry run: nothing was removed.")
            return 0

        if not self._confirmed():
            self._say("Not confirmed: nothing was removed.")
            return 1

        return self._remove(plan)

    def _plan(self, include_results: bool) -> Plan:
        root = self._root.resolve()

        if not (root / "Cargo.toml").is_file() or not (root / MANIFEST).is_file():
            raise ManifestError(
                f"{root} is not the FacePay POS root (Cargo.toml or {MANIFEST.as_posix()} missing)"
            )

        return Plan.removable(root, Manifest.load(root / MANIFEST), include_results)

    def _show(self, plan: Plan) -> None:
        self._say(f"Repository root: {plan.root}")
        self._say(f"Groups: {', '.join(plan.groups)}")
        self._say("")

        if plan.present:
            self._say("Will be removed:")
            width = max(len(target.label) for target in plan.present)

            for target in plan.present:
                size = self._size(target.size)
                self._say(f"  {target.label:<{width}}  {size:>10}  {target.entry.reason}")

            self._say(f"  {'total':<{width}}  {self._size(plan.total_size):>10}")

            if plan.unmeasured:
                self._say(
                    f"  {plan.unmeasured} files could not be measured; "
                    "the sizes above are a lower bound"
                )

        if plan.absent:
            self._say("Already absent: " + ", ".join(entry.path for entry in plan.absent))

        if plan.unlisted:
            self._say("Not in the manifest, left untouched: " + ", ".join(plan.unlisted))

        self._say("")

    def _confirmed(self) -> bool:
        try:
            answer = self._ask(f"Type `{CONFIRMATION}` to remove everything listed above: ")
        except EOFError:
            answer = ""

        self._say("")

        return answer.strip().lower() == CONFIRMATION

    def _remove(self, plan: Plan) -> int:
        os.chdir(plan.root)
        removed, failures = Remover().remove(plan.present)

        for target in removed:
            self._say(f"removed  {target.label}")

        for failure in failures:
            self._say(f"FAILED   {failure.target.label}: {failure.message}")

        self._say(f"{len(removed)} removed, {len(failures)} failed.")

        return 1 if failures else 0

    def _say(self, line: str) -> None:
        print(line, file=self._output)

    @staticmethod
    def _size(size: int) -> str:
        units = ("B", "KiB", "MiB", "GiB")
        value = float(size)
        index = 0

        while value >= 1024 and index < len(units) - 1:
            value /= 1024
            index += 1

        return f"{size} B" if index == 0 else f"{value:.1f} {units[index]}"

    @staticmethod
    def _parser() -> argparse.ArgumentParser:
        parser = argparse.ArgumentParser(
            prog="python internal/strip.py",
            description=(
                "Remove the service files listed in internal/strip-manifest.json (git, "
                "assistant and IDE folders, internal documents) so only the project itself "
                "remains. Lists everything first and removes only after you type `yes`."
            ),
        )
        parser.add_argument(
            "--dry-run",
            action="store_true",
            help="list what would be removed and stop",
        )
        parser.add_argument(
            "--results",
            action="store_true",
            help="also remove build results (out/, dist/, target/)",
        )

        return parser


def main(arguments: list[str]) -> int:
    return StripCommand(StripCommand.default_root()).run(arguments)
