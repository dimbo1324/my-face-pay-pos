import io
import json
import os
import stat
import tempfile
import unittest
from pathlib import Path
from unittest import mock

from strip_tool.cli import StripCommand
from strip_tool.manifest import Manifest, ManifestError
from strip_tool.plan import Plan, extended
from strip_tool.remover import Remover


SERVICE_FILES = [".git", ".claude", "AGENTS.md", "internal"]


def entry(path, reason="test", **extra):
    return {"path": path, "reason": reason, **extra}


def manifest(remove=(), results=(), keep=()):
    return {
        "remove": [entry(path) for path in remove],
        "results": [entry(path) for path in results],
        "keep": [entry(path) for path in keep],
    }


def directory_link(target, link):
    """A symbolic link, or a junction where Windows refuses symbolic links; False if neither."""
    try:
        os.symlink(target, link, target_is_directory=True)
    except OSError:
        try:
            import _winapi

            _winapi.CreateJunction(str(target), str(link))
        except (ImportError, OSError):
            return False

    return True


class Repository:
    """A temporary repository root with a manifest and a few files."""

    def __init__(self, document):
        self._directory = tempfile.TemporaryDirectory()
        self.root = Path(self._directory.name)
        (self.root / "Cargo.toml").write_text("[workspace]\n", encoding="utf-8")
        (self.root / "internal").mkdir()
        self.manifest = self.root / "internal" / "strip-manifest.json"
        self.manifest.write_text(json.dumps(document), encoding="utf-8")

    def file(self, relative, content="x"):
        path = self.root / relative
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(content, encoding="utf-8")

        return path

    def run(self, *arguments, answer="yes"):
        output = io.StringIO()
        answers = iter([answer])

        def ask(prompt):
            output.write(prompt)
            value = next(answers)

            if value is None:
                raise EOFError

            return value

        code = StripCommand(self.root, ask=ask, output=output).run(list(arguments))

        return code, output.getvalue()

    def close(self):
        os.chdir(Path(tempfile.gettempdir()))

        for directory, folders, files in os.walk(self.root):
            for name in folders + files:
                os.chmod(os.path.join(directory, name), stat.S_IWRITE | stat.S_IREAD | stat.S_IEXEC)

        self._directory.cleanup()


class ManifestTest(unittest.TestCase):
    def test_a_complete_manifest_is_accepted(self):
        document = manifest(
            remove=[".git", "internal"],
            results=["out"],
            keep=["Cargo.toml", "services"],
        )
        document["keep"].append(entry(".env", optional=True))

        parsed = Manifest.parse(document)

        self.assertEqual(
            [item.path for item in parsed.entries()],
            [".git", "internal", "out", "Cargo.toml", "services", ".env"],
        )
        self.assertEqual(
            parsed.root_names(),
            {".git", "internal", "out", "Cargo.toml", "services", ".env"},
        )

    def test_nested_paths_are_accepted(self):
        parsed = Manifest.parse(manifest(remove=["services/x/.idea"], keep=["services"]))

        self.assertEqual(parsed.entries(("remove",))[0].parts, ("services", "x", ".idea"))

    def test_unsafe_paths_are_rejected(self):
        unsafe = ["/etc", "C:/Windows", "C:", "..", "a/../b", "./a", "a\\b", "a//b", "a/", "."]

        for path in [*unsafe, "\\\\server\\share"]:
            with self.subTest(path=path), self.assertRaises(ManifestError):
                Manifest.parse(manifest(remove=[path]))

    def test_a_path_listed_twice_is_rejected(self):
        with self.assertRaisesRegex(ManifestError, "listed twice"):
            Manifest.parse(manifest(remove=["out"], results=["OUT"]))

    def test_a_missing_reason_or_group_is_rejected(self):
        for document in [
            {"remove": [{"path": "x"}], "results": [], "keep": []},
            {"remove": [{"path": "x", "reason": " "}], "results": [], "keep": []},
            {"remove": [], "keep": []},
            {"remove": ["x"], "results": [], "keep": []},
            {"remove": [entry("x", optional="yes")], "results": [], "keep": []},
            [],
        ]:
            with self.subTest(document=document), self.assertRaises(ManifestError):
                Manifest.parse(document)

    def test_invalid_json_is_rejected(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "strip-manifest.json"
            path.write_text("{ not json", encoding="utf-8")

            with self.assertRaisesRegex(ManifestError, "not valid JSON"):
                Manifest.load(path)


class PlanTest(unittest.TestCase):
    def setUp(self):
        self.repository = Repository(
            manifest(
                remove=[".git", "internal", "gone", "internal/nested"],
                results=["out"],
                keep=["Cargo.toml"],
            )
        )

    def tearDown(self):
        self.repository.close()

    def test_present_targets_have_sizes_and_absent_ones_are_named(self):
        self.repository.file(".git/objects/aa", "1234")
        self.repository.file("out/log.txt", "12")
        self.repository.file("extra.txt")

        loaded = Manifest.load(self.repository.manifest)
        plan = Plan.removable(self.repository.root, loaded, include_results=False)

        self.assertEqual([target.entry.path for target in plan.present], [".git", "internal"])
        self.assertEqual(plan.present[0].size, 4)
        self.assertEqual(plan.present[0].label, ".git/")
        self.assertEqual([item.path for item in plan.absent], ["gone"])
        self.assertEqual(plan.unlisted, ["extra.txt"])

    def test_results_are_planned_only_on_request(self):
        self.repository.file("out/log.txt")
        loaded = Manifest.load(self.repository.manifest)

        without = Plan.removable(self.repository.root, loaded, include_results=False)
        with_results = Plan.removable(self.repository.root, loaded, include_results=True)

        self.assertNotIn("out", [target.entry.path for target in without.present])
        self.assertIn("out", [target.entry.path for target in with_results.present])

    def test_a_file_that_cannot_be_measured_is_counted_not_fatal(self):
        self.repository.file(".git/objects/aa", "1234")
        self.repository.file(".git/objects/unreadable", "123456")
        real_lstat = os.lstat

        def lstat(path, *arguments, **options):
            if str(path).endswith("unreadable"):
                raise FileNotFoundError(3, "The system cannot find the path specified")

            return real_lstat(path, *arguments, **options)

        loaded = Manifest.load(self.repository.manifest)

        with mock.patch("strip_tool.plan.os.lstat", side_effect=lstat):
            plan = Plan.removable(self.repository.root, loaded, include_results=False)

        self.assertEqual(plan.present[0].size, 4)
        self.assertEqual(plan.unmeasured, 1)

    @unittest.skipUnless(os.name == "nt", "the 260-character path limit is Windows only")
    def test_a_folder_deeper_than_the_windows_path_limit_is_measured_and_removed(self):
        deep = self.repository.root / ".git" / ("d" * 60) / ("e" * 60) / ("f" * 60) / ("g" * 60)
        os.makedirs(extended(deep))
        Path(extended(deep / "object.bin")).write_text("12345", encoding="utf-8")
        self.assertGreater(len(str(deep / "object.bin")), 260)

        loaded = Manifest.load(self.repository.manifest)
        plan = Plan.removable(self.repository.root, loaded, include_results=False)
        removed, failures = Remover().remove(plan.present)

        self.assertEqual(plan.present[0].size, 5)
        self.assertEqual(plan.unmeasured, 0)
        self.assertEqual(failures, [])
        self.assertEqual(len(removed), 2)
        self.assertFalse(os.path.lexists(self.repository.root / ".git"))


class StripCommandTest(unittest.TestCase):
    def setUp(self):
        self.repository = Repository(
            manifest(remove=SERVICE_FILES, results=["out"], keep=["Cargo.toml", "services"])
        )
        self.repository.file(".git/HEAD", "ref: refs/heads/main\n")
        self.repository.file(".claude/settings.json", "{}")
        self.repository.file("AGENTS.md", "# rules")
        self.repository.file("internal/ai/rules.md", "# rules")
        self.repository.file("out/logs/run.log", "log")
        self.repository.file("services/gateway/src/lib.rs", "pub fn f() {}")

    def tearDown(self):
        self.repository.close()

    def exists(self, relative):
        return os.path.lexists(self.repository.root / relative)

    def test_dry_run_lists_and_removes_nothing(self):
        code, output = self.repository.run("--dry-run")

        self.assertEqual(code, 0)
        self.assertIn(".git/", output)
        self.assertIn("AGENTS.md", output)
        self.assertIn("total", output)
        self.assertIn("Dry run", output)
        self.assertNotIn("Type `yes`", output)
        self.assertTrue(all(self.exists(path) for path in SERVICE_FILES))

    def test_refused_confirmation_leaves_everything(self):
        for answer in ["no", "", "y", None]:
            with self.subTest(answer=answer):
                code, output = self.repository.run(answer=answer)

                self.assertEqual(code, 1)
                self.assertIn("nothing was removed", output)
                self.assertTrue(all(self.exists(path) for path in SERVICE_FILES))

    def test_confirmed_run_removes_service_files_and_keeps_the_project(self):
        code, output = self.repository.run(answer="yes")

        self.assertEqual(code, 0, output)
        self.assertIn("4 removed, 0 failed", output)
        self.assertFalse(any(self.exists(path) for path in SERVICE_FILES))
        self.assertTrue(self.exists("services/gateway/src/lib.rs"))
        self.assertTrue(self.exists("Cargo.toml"))
        self.assertTrue(self.exists("out/logs/run.log"))

    def test_results_go_only_with_the_flag(self):
        code, _ = self.repository.run("--results", answer="yes")

        self.assertEqual(code, 0)
        self.assertFalse(self.exists("out"))
        self.assertTrue(self.exists("services"))

    def test_read_only_files_are_removed(self):
        objects = self.repository.file(".git/objects/ab/cdef", "blob")
        os.chmod(objects, stat.S_IREAD)
        os.chmod(self.repository.file("AGENTS.md"), stat.S_IREAD)

        code, output = self.repository.run(answer="yes")

        self.assertEqual(code, 0, output)
        self.assertFalse(self.exists(".git"))
        self.assertFalse(self.exists("AGENTS.md"))

    def test_works_without_git_and_when_nothing_is_left(self):
        self.repository.run(answer="yes")
        (self.repository.root / "internal").mkdir()
        (self.repository.root / "internal" / "strip-manifest.json").write_text(
            json.dumps(manifest(remove=[".git", "internal"], keep=["Cargo.toml"])), encoding="utf-8"
        )

        code, output = self.repository.run("--dry-run")

        self.assertEqual(code, 0)
        self.assertIn("Already absent: .git", output)

    def test_a_folder_that_is_not_the_root_is_refused(self):
        (self.repository.root / "Cargo.toml").unlink()

        code, output = self.repository.run(answer="yes")

        self.assertEqual(code, 2)
        self.assertIn("not the FacePay POS root", output)
        self.assertTrue(self.exists(".git"))

    def test_a_link_is_removed_and_its_target_kept(self):
        outside = tempfile.TemporaryDirectory()
        self.addCleanup(outside.cleanup)
        kept = Path(outside.name) / "kept.txt"
        kept.write_text("keep me", encoding="utf-8")
        link = self.repository.root / ".claude"

        for child in link.iterdir():
            child.unlink()

        link.rmdir()

        if not directory_link(outside.name, link):
            self.skipTest("neither a symbolic link nor a junction can be created here")

        code, output = self.repository.run(answer="yes")

        self.assertEqual(code, 0, output)
        self.assertIn(".claude (link)", output)
        self.assertFalse(self.exists(".claude"))
        self.assertTrue(kept.exists())

    def test_a_path_through_a_link_outside_the_root_is_refused(self):
        outside = tempfile.TemporaryDirectory()
        self.addCleanup(outside.cleanup)
        (Path(outside.name) / "victim").write_text("keep me", encoding="utf-8")
        (self.repository.root / "internal" / "strip-manifest.json").write_text(
            json.dumps(manifest(remove=["escape/victim"], keep=["Cargo.toml"])), encoding="utf-8"
        )

        if not directory_link(outside.name, self.repository.root / "escape"):
            self.skipTest("neither a symbolic link nor a junction can be created here")

        code, output = self.repository.run(answer="yes")

        self.assertEqual(code, 2)
        self.assertIn("outside the repository root", output)
        self.assertTrue((Path(outside.name) / "victim").exists())

