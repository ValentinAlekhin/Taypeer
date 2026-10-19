import contextlib
import io
import os
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch


from taypeer_dev import cache


class BuildCacheTests(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory()
        self.addCleanup(self.temporary.cleanup)
        self.root = Path(self.temporary.name).resolve()

    def directory(self, relative):
        path = self.root / relative
        path.mkdir(parents=True)
        (path / "object").write_bytes(b"disposable")
        return path

    def test_only_allowlisted_cache_directories_are_selected(self):
        expected = {
            "target/debug/incremental",
            "target/x86_64-pc-windows-msvc/debug/incremental",
            "fuzz/target/debug/incremental",
            *cache.OLD_BUILDS,
        }
        for relative in expected | {
            "target/debug/deps",
            "target/debug/build/dependency/incremental",
            "artifacts/incremental",
            "apps/taypeer-android/.tools/avd",
        }:
            self.directory(relative)
        self.assertEqual(set(cache.cleanup_paths(self.root)), expected)

    def test_symlink_ancestor_and_descendant_are_refused(self):
        outside = self.directory("preserved")
        (self.root / "target").symlink_to(outside, target_is_directory=True)
        with self.assertRaisesRegex(RuntimeError, "symlink"):
            cache.cleanup_paths(self.root)
        (self.root / "target").unlink()
        path = self.directory("target/debug/incremental")
        (path / "link").symlink_to(outside, target_is_directory=True)
        with self.assertRaisesRegex(RuntimeError, "symlink"):
            cache.validate_cleanup(self.root, ["target/debug/incremental"], [])
        self.assertTrue((outside / "object").exists())

    def test_tracked_files_and_path_traversal_are_refused(self):
        self.directory("target/debug/incremental")
        with self.assertRaisesRegex(RuntimeError, "tracked"):
            cache.validate_cleanup(self.root, ["target/debug/incremental"], ["target/debug/incremental/object"])
        for relative in ("../outside", str(self.root.parent)):
            with self.assertRaises((RuntimeError, ValueError)):
                cache.checked_path(self.root, relative)

    def test_process_guard_does_not_block_idle_java_daemons(self):
        processes = """\
10 /usr/bin/cargo cargo test --workspace
11 /bin/sh /bin/sh scripts/check.sh
12 /usr/bin/python3 python3 apps/taypeer-android/qa.py test --suite network
13 /usr/bin/java java org.gradle.launcher.daemon.bootstrap.GradleDaemon 8.13
14 /usr/bin/sh sh apps/taypeer-android/gradlew assembleDebug
15 /usr/bin/python3 python3 scripts/build-cache.py --clean
16 /usr/bin/rustc rustc --crate-name example
17 /bin/sh sh apps/taypeer-android/build-native.sh debug
18 /bin/sh sh spikes/gpui-android/legacy/build.sh
19 /usr/bin/java gradle assembleDebug
20 /Volumes/Build Tools/bin/rustc rustc --crate-name example
21 /usr/bin/rustdoc
22 /bin/sh sh scripts/check-power-cut.sh /tmp/helper /tmp/log-writes
"""
        self.assertEqual(cache.active_builds(processes), ["10", "11", "12", "14", "16", "17", "18", "19", "20", "21", "22"])

    def test_process_guard_covers_dev_workflows_between_child_processes(self):
        commands = (
            "check full", "check rust --package taypeer", "build desktop", "run desktop -- --help",
            "arch dev", "arch build", "design build", "design verify", "design export", "design publish",
            "android host", "android test --suite network", "android visual", "ui compare",
            "android check-host", "android build-native debug", "setup macos-signing",
            "fixtures create-corpus /tmp/new-public", "check power-cut --helper /tmp/helper --log-writes-source /tmp/source",
            "spike gpui-android build", "spike android-compose build", "spike encrypted-sync build-android",
        )
        for command in commands:
            with self.subTest(command=command):
                processes = f"30 /usr/bin/python3 python3 /Volumes/Build Tools/scripts/dev.py {command}"
                self.assertEqual(cache.active_builds(processes), ["30"])

    def test_dev_cleanup_help_and_read_only_commands_do_not_block_cleanup(self):
        commands = (
            "", "--help", "check", "build", "run", "check rust --help", "android test -h",
            "--dry-run check full", "--dry-run build desktop", "cache clean", "cache report", "cache check",
            "arch format", "design status", "android doctor", "ui compare --list",
            "spike", "spike gpui-android", "spike android-compose build --help",
            "spike encrypted-sync --help", "fixtures create-corpus --help", "android check-host --help",
        )
        for command in commands:
            with self.subTest(command=command):
                processes = f"30 /usr/bin/python3 python3 scripts/dev.py {command}"
                self.assertEqual(cache.active_builds(processes), [])

    def test_size_does_not_follow_links_or_double_count_hard_links(self):
        path = self.directory("cache")
        outside = self.root / "preserved"
        outside.write_bytes(b"outside" * 10000)
        os.link(path / "object", path / "hard-link")
        (path / "symlink").symlink_to(outside)
        expected = sum(entry.lstat().st_blocks * 512 for entry in (path, path / "object", path / "symlink"))
        self.assertEqual(cache.directory_bytes(path), expected)

    def test_size_skips_a_file_removed_between_listing_and_stat(self):
        path = self.directory("cache")
        vanished = path / "temporary-object"
        vanished.write_bytes(b"temporary compiler output")
        original_lstat = Path.lstat
        expected = sum(original_lstat(entry).st_blocks * 512 for entry in (path, path / "object"))

        def concurrent_lstat(entry):
            if entry == vanished:
                entry.unlink()
                raise FileNotFoundError(str(entry))
            return original_lstat(entry)

        with patch.object(Path, "lstat", autospec=True, side_effect=concurrent_lstat):
            self.assertEqual(cache.directory_bytes(path), expected)
        self.assertFalse(vanished.exists())

    def test_size_ignores_a_removed_walk_directory_but_reports_permission_errors(self):
        path = self.directory("cache")
        original_walk = cache.os.walk

        def vanished_walk(*args, onerror, **kwargs):
            onerror(FileNotFoundError("removed compiler directory"))
            return original_walk(*args, onerror=onerror, **kwargs)

        expected = cache.directory_bytes(path)
        with patch.object(cache.os, "walk", side_effect=vanished_walk):
            self.assertEqual(cache.directory_bytes(path), expected)

        def denied_walk(*args, onerror, **kwargs):
            onerror(PermissionError("cannot inspect cache directory"))

        with patch.object(cache.os, "walk", side_effect=denied_walk):
            with self.assertRaisesRegex(PermissionError, "cannot inspect"):
                cache.directory_bytes(path)
        with patch.object(Path, "lstat", side_effect=PermissionError("cannot stat cache entry")):
            with self.assertRaisesRegex(PermissionError, "cannot stat"):
                cache.directory_bytes(path)

    def test_cleanup_checks_every_candidate_before_removing_anything(self):
        first = self.directory("target/debug/incremental")
        self.directory(cache.OLD_BUILDS[0])
        results = [
            subprocess.CompletedProcess([], 0, stdout=""),
            subprocess.CompletedProcess([], 0, stdout=(cache.OLD_BUILDS[0] + "/object\0").encode()),
        ]
        with patch.object(cache.Runner, "run", side_effect=results):
            with self.assertRaisesRegex(RuntimeError, "tracked"):
                cache.remove_caches(self.root, ["target/debug/incremental", cache.OLD_BUILDS[0]])
        self.assertTrue(first.is_dir())

    def test_cleanup_removes_cache_and_preserves_other_build_outputs(self):
        candidate = self.directory("target/debug/incremental")
        preserved = self.directory("target/debug/deps")
        results = [
            subprocess.CompletedProcess([], 0, stdout=""),
            subprocess.CompletedProcess([], 0, stdout=b""),
        ]
        with patch.object(cache.Runner, "run", side_effect=results), contextlib.redirect_stdout(io.StringIO()):
            cache.remove_caches(self.root, ["target/debug/incremental"])
        self.assertFalse(candidate.exists())
        self.assertTrue((preserved / "object").is_file())

    def test_active_build_refuses_cleanup_without_reading_git(self):
        candidate = self.directory("target/debug/incremental")
        with patch.object(cache.Runner, "run", return_value=subprocess.CompletedProcess([], 0, stdout="1 cargo cargo check")) as run:
            with self.assertRaisesRegex(RuntimeError, "active"):
                cache.remove_caches(self.root, ["target/debug/incremental"])
        self.assertEqual(run.call_count, 1)
        self.assertTrue(candidate.is_dir())

    def test_default_report_is_read_only_and_budget_check_is_optional(self):
        candidate = self.directory("target/debug/incremental")
        runner = cache.Runner(root=self.root)
        with patch.object(cache, "remove_caches") as remove:
            with contextlib.redirect_stdout(io.StringIO()):
                self.assertEqual(cache.run(runner, "report"), 0)
            with patch.object(
                cache, "directory_bytes", return_value=cache.CACHE_LIMIT_BYTES
            ), contextlib.redirect_stdout(io.StringIO()):
                self.assertEqual(cache.run(runner, "check"), 1)
            remove.assert_not_called()
        self.assertTrue(candidate.is_dir())

    def test_dry_run_does_not_scan_spawn_or_remove_caches(self):
        candidate = self.directory("target/debug/incremental")
        runner = cache.Runner(dry_run=True, root=self.root)
        with patch.object(cache, "directory_bytes", side_effect=AssertionError("scanned caches")), patch.object(
            cache.Runner, "run", side_effect=AssertionError("spawned process")
        ), patch.object(cache.shutil, "rmtree", side_effect=AssertionError("removed cache")), contextlib.redirect_stdout(io.StringIO()):
            for mode in ("report", "check", "clean"):
                self.assertEqual(cache.run(runner, mode), 0)
            cache.remove_caches(self.root, ["target/debug/incremental"], runner)
        self.assertTrue(candidate.is_dir())


if __name__ == "__main__":
    unittest.main()
