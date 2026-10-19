import contextlib
import io
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

import dev


class DevTests(unittest.TestCase):
    def invoke(self, *args):
        output = io.StringIO()
        with contextlib.redirect_stdout(output), contextlib.redirect_stderr(output):
            status = dev.main(list(args))
        return status, output.getvalue()

    def test_help_and_dry_run_need_no_tools_or_artifacts(self):
        with patch.object(dev.subprocess, "run", side_effect=AssertionError("spawned a process")), patch.object(
            dev.shutil, "which", side_effect=AssertionError("probed tools")
        ):
            for args in ((), ("check",), ("build",), ("run",), ("arch",), ("cache",), ("design",), ("android",), ("ui",)):
                with self.subTest(args=args):
                    status, output = self.invoke(*args)
                    self.assertEqual(status, 0)
                    self.assertIn("usage:", output)
            for args in (
                ("check", "full"), ("build", "macos"), ("build", "linux"),
                ("run", "macos"), ("run", "linux"), ("cache", "clean"),
                ("design", "publish", "--document-id", "PUBLIC"),
                ("android", "test", "--serial", "emulator-5554"),
            ):
                with self.subTest(args=args):
                    status, output = self.invoke("--dry-run", *args)
                    self.assertEqual(status, 0)
                    self.assertIn("Working directory:", output)

    def test_full_retains_old_gate_and_separate_app_harnesses(self):
        status, output = self.invoke("--dry-run", "check", "full")
        self.assertEqual(status, 0)
        for expected in (
            "pnpm arch:check", "pnpm docs:check", "unittest discover",
            "cargo fmt --all -- --check",
            "cargo check --workspace --all-targets --all-features --locked",
            "cargo clippy --workspace --all-targets --all-features --locked -- -D warnings",
            "cargo fmt --manifest-path fuzz/Cargo.toml -- --check",
            "cargo clippy --manifest-path fuzz/Cargo.toml --locked --bins -- -D warnings",
            "--bin corpus-smoke",
            "cargo test --workspace --exclude taypeer --all-features --locked",
            "cargo test -p taypeer --lib --all-features --locked",
            "--features component-rendering --test components --locked",
            "RUSTDOCFLAGS='-D warnings' cargo doc --workspace --no-deps --locked",
            "cargo build --workspace --release --locked", "--smoke-test", "scripts/build-cache.py",
        ):
            with self.subTest(expected=expected):
                self.assertIn(expected, output)
        if sys.platform in ("darwin", "linux"):
            self.assertIn("--features ui-test-support --test ui --locked -- --test-threads=1", output)
        self.assertNotIn("qa.py", output)
        self.assertNotIn("design.py", output)

    def test_unknown_owned_options_fail(self):
        with contextlib.redirect_stderr(io.StringIO()), self.assertRaises(SystemExit) as raised:
            dev.main(["check", "docs", "--package", "taypeer"])
        self.assertEqual(raised.exception.code, 2)

    def test_forwarding_preserves_owner_help_options_and_arguments(self):
        with patch.object(dev.shutil, "which", return_value=sys.executable), patch.object(
            dev.subprocess, "run", return_value=subprocess.CompletedProcess([], 0)
        ) as run:
            for args, script, tail in (
                (["design", "verify", "--help"], "wireframes/scripts/design.py", ["verify", "--help"]),
                (["android", "test", "--serial", "emulator-5554", "--suite", "network"], "apps/taypeer-android/qa.py", ["test", "--serial", "emulator-5554", "--suite", "network"]),
                (["ui", "compare", "--case", "entry-row-title-rest"], ".agents/skills/taypeer-ui-testing/scripts/compare-components.py", ["--case", "entry-row-title-rest"]),
            ):
                with self.subTest(args=args):
                    self.assertEqual(self.invoke(*args)[0], 0)
                    self.assertEqual(run.call_args.args[0], [sys.executable, script, *tail])
                    self.assertEqual(run.call_args.kwargs["cwd"], dev.ROOT)

    def test_child_failure_signal_and_interrupt_are_reported(self):
        with patch.object(dev.shutil, "which", return_value="cargo"), patch.object(dev.subprocess, "run") as run:
            for returncode, expected in ((7, 7), (-15, 143)):
                run.return_value = subprocess.CompletedProcess([], returncode)
                self.assertEqual(self.invoke("build", "desktop")[0], expected)
            run.side_effect = KeyboardInterrupt
            self.assertEqual(self.invoke("build", "desktop")[0], 130)


class DevProcessTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory(prefix="taypeer dev ")
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)
        (self.root / "scripts").mkdir()
        for script in ("dev.py", "check.sh"):
            shutil.copyfile(dev.ROOT / "scripts" / script, self.root / "scripts" / script)
        self.bin = self.root / "bin"
        self.bin.mkdir()
        self.log = self.root / "calls.jsonl"
        stub = f"#!{sys.executable}\n" + """import json, os, pathlib, sys
with open(os.environ['DEV_TEST_LOG'], 'a') as stream:
    stream.write(json.dumps({'tool': pathlib.Path(sys.argv[0]).name, 'args': sys.argv[1:], 'cwd': os.getcwd(), 'rustdoc': os.environ.get('RUSTDOCFLAGS')}) + '\\n')
sys.exit(9 if os.environ.get('DEV_TEST_FAIL') == sys.argv[1] else 0)
"""
        for tool in ("cargo", "pnpm"):
            executable = self.bin / tool
            executable.write_text(stub)
            executable.chmod(0o755)
        self.env = {**os.environ, "PATH": str(self.bin), "DEV_TEST_LOG": str(self.log)}
        for dependency in ("likec4", "markdown-it"):
            (self.root / "node_modules" / dependency).mkdir(parents=True)

    def invoke(self, *args):
        return subprocess.run(
            [sys.executable, str(self.root / "scripts/dev.py"), *args],
            cwd=self.bin, env=self.env, capture_output=True, text=True,
        )

    def calls(self):
        return [json.loads(line) for line in self.log.read_text().splitlines()] if self.log.exists() else []

    def test_docs_runs_without_rust_or_likec4(self):
        (self.bin / "cargo").unlink()
        (self.root / "node_modules/likec4").rmdir()
        result = self.invoke("check", "docs")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual([call["args"] for call in self.calls()], [["docs:check"]])
        self.assertEqual(self.calls()[0]["cwd"], str(self.root.resolve()))

    def test_package_checks_are_scoped_and_stop_at_first_failure(self):
        self.env["DEV_TEST_FAIL"] = "clippy"
        result = self.invoke("check", "rust", "--package", "taypeer-storage")
        self.assertEqual(result.returncode, 9, result.stderr)
        self.assertEqual([call["args"][0] for call in self.calls()], ["fmt", "check", "clippy"])
        for call in self.calls():
            self.assertIn("taypeer-storage", call["args"])
            self.assertNotIn("--workspace", call["args"])

    def test_app_and_other_package_tests_keep_separate_harnesses(self):
        result = self.invoke("check", "rust", "--package", "taypeer", "--package", "taypeer-core")
        self.assertEqual(result.returncode, 0, result.stderr)
        tests = [call["args"] for call in self.calls() if call["args"][0] == "test"]
        self.assertEqual(tests, [
            ["test", "-p", "taypeer-core", "--all-features", "--locked"],
            ["test", "-p", "taypeer", "--lib", "--all-features", "--locked"],
        ])
        self.assertEqual(self.calls()[-1]["rustdoc"], "-D warnings")

    def test_application_paths_and_shell_metacharacters_stay_literal(self):
        profile = "PUBLIC profile;$(touch SHOULD_NOT_EXIST)"
        result = self.invoke("run", "desktop", "--", "--profile", profile)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(self.calls()[0]["args"], ["run", "--locked", "-p", "taypeer", "--", "--profile", profile])
        self.assertFalse((self.root / "SHOULD_NOT_EXIST").exists())

    def test_missing_tools_fail_and_legacy_wrapper_preserves_usage(self):
        (self.bin / "cargo").unlink()
        result = self.invoke("build", "desktop")
        self.assertEqual(result.returncode, 127)
        self.assertIn("command not found: cargo", result.stderr)
        result = subprocess.run(
            ["/bin/sh", str(self.root / "scripts/check.sh"), "docs"],
            cwd=self.bin, env=self.env, capture_output=True, text=True,
        )
        self.assertEqual(result.returncode, 2)
        # Stop the compatibility entry at its first external step, without a real build.
        (self.bin / "python3").symlink_to(sys.executable)
        (self.bin / "dirname").symlink_to(shutil.which("dirname"))
        self.env["DEV_TEST_FAIL"] = "arch:check"
        result = subprocess.run(
            ["/bin/sh", str(self.root / "scripts/check.sh")],
            cwd=self.bin, env=self.env, capture_output=True, text=True,
        )
        self.assertEqual(result.returncode, 9, result.stderr)
        self.assertEqual(self.calls()[0]["args"], ["arch:check"])


if __name__ == "__main__":
    unittest.main()
