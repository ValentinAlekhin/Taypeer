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

from taypeer_dev import cli as dev, config, runner as execution


class DevTests(unittest.TestCase):
    def invoke(self, *args):
        output = io.StringIO()
        with contextlib.redirect_stdout(output), contextlib.redirect_stderr(output):
            status = dev.main(list(args))
        return status, output.getvalue()

    def test_help_and_dry_run_need_no_tools_or_artifacts(self):
        with patch.object(execution.subprocess, "Popen", side_effect=AssertionError("spawned a process")), patch.object(
            execution.shutil, "which", side_effect=AssertionError("probed tools")
        ):
            for args in ((), ("check",), ("build",), ("run",), ("cache",), ("droplet",), ("setup",), ("fixtures",), ("spike",)):
                with self.subTest(args=args):
                    status, output = self.invoke(*args)
                    self.assertEqual(status, 0)
                    self.assertIn("usage:", output)
            for args in (
                ("check", "full"), ("build", "macos"), ("build", "linux"),
                ("run", "macos"), ("run", "linux"), ("cache", "clean"),
                ("droplet", "begin"), ("droplet", "status"),
                ("build", "macos-icon"), ("setup", "macos-signing"),
                ("fixtures", "create-corpus", "PUBLIC-corpus"),
                ("check", "power-cut", "--helper", "/PUBLIC/helper", "--log-writes-source", "/PUBLIC/source"),
                ("spike", "gpui-android", "build"), ("spike", "android-compose", "build"),
                ("spike", "encrypted-sync", "build-android"),
            ):
                with self.subTest(args=args):
                    status, output = self.invoke("--dry-run", *args)
                    self.assertEqual(status, 0)
                    self.assertIn("Working directory:", output)

    def test_full_checks_docs_tools_rust_and_separate_app_harnesses(self):
        status, output = self.invoke("--dry-run", "check", "full")
        self.assertEqual(status, 0)
        for expected in (
            "pnpm docs:check", "unittest discover",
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
            "cargo build --workspace --release --locked", "--smoke-test", "Report allocated build-cache sizes",
        ):
            with self.subTest(expected=expected):
                self.assertIn(expected, output)
        if sys.platform in ("darwin", "linux"):
            self.assertIn("--features ui-test-support --test ui --locked -- --test-threads=1", output)
        self.assertNotIn(".sh", output)

    def test_macos_release_selects_the_signed_release_bundle(self):
        status, output = self.invoke("--dry-run", "build", "macos", "--release")
        self.assertEqual(status, 0)
        self.assertIn("cargo build --locked -p taypeer --release", output)
        self.assertIn("hdiutil", output)
        status, output = self.invoke("--dry-run", "build", "macos")
        self.assertEqual(status, 0)
        self.assertNotIn("--release", output)

    def test_unknown_owned_options_fail(self):
        with contextlib.redirect_stderr(io.StringIO()), self.assertRaises(SystemExit) as raised:
            dev.main(["check", "docs", "--package", "taypeer"])
        self.assertEqual(raised.exception.code, 2)

    def test_child_failure_signal_and_interrupt_are_reported(self):
        with patch.object(execution.Runner, "run") as run:
            for returncode, expected in ((7, 7), (-15, 143)):
                run.side_effect = execution.TaskError("PUBLIC failed command", execution.exit_status(returncode))
                self.assertEqual(self.invoke("build", "desktop")[0], expected)
            run.side_effect = KeyboardInterrupt
            self.assertEqual(self.invoke("build", "desktop")[0], 130)


class DevProcessTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory(prefix="taypeer dev ")
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)
        (self.root / "scripts").mkdir()
        shutil.copyfile(config.ROOT / "scripts/dev.py", self.root / "scripts/dev.py")
        shutil.copytree(config.ROOT / "scripts/taypeer_dev", self.root / "scripts/taypeer_dev",
                        ignore=shutil.ignore_patterns("__pycache__"))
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
        (self.root / "node_modules/markdown-it").mkdir(parents=True)

    def invoke(self, *args):
        return subprocess.run(
            [sys.executable, str(self.root / "scripts/dev.py"), *args],
            cwd=self.bin, env=self.env, capture_output=True, text=True,
        )

    def calls(self):
        return [json.loads(line) for line in self.log.read_text().splitlines()] if self.log.exists() else []

    def test_docs_runs_without_rust(self):
        (self.bin / "cargo").unlink()
        result = self.invoke("check", "docs")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual([call["args"] for call in self.calls()], [["docs:check"]])
        self.assertEqual(self.calls()[0]["cwd"], str(self.root.resolve()))

    def test_droplet_journal_uses_checkout_from_another_directory(self):
        result = self.invoke("droplet", "begin")
        self.assertEqual(result.returncode, 0, result.stderr)
        run = json.loads(result.stdout)
        self.assertTrue((self.root / "local-data/droplets/active.json").is_file())
        self.assertFalse((self.bin / "local-data").exists())
        self.assertEqual(self.invoke("droplet", "close", run["run_id"]).returncode, 2)
        self.assertEqual(json.loads(self.invoke("droplet", "status").stdout)["run_id"], run["run_id"])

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

    def test_missing_tools_fail_and_full_stops_at_first_gate(self):
        (self.bin / "cargo").unlink()
        result = self.invoke("build", "desktop")
        self.assertEqual(result.returncode, 127)
        self.assertIn("command not found: cargo", result.stderr)
        self.env["DEV_TEST_FAIL"] = "docs:check"
        result = self.invoke("check", "full")
        self.assertEqual(result.returncode, 9, result.stderr)
        self.assertEqual(self.calls()[0]["args"], ["docs:check"])


if __name__ == "__main__":
    unittest.main()
