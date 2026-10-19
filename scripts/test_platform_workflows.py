import contextlib
import hashlib
import io
import os
from pathlib import Path
import shutil
import signal
import stat
import subprocess
import tempfile
import unittest
from unittest.mock import patch

from taypeer_dev import fixtures, linux, macos, power_cut
from taypeer_dev.runner import Runner, TaskError


class RecordingRunner(Runner):
    """Run Python filesystem actions, with every external process replaced."""

    def __init__(self, root, response=None, **kwargs):
        super().__init__(root=root, **kwargs)
        self.calls = []
        self.notes = []
        self.response = response

    def note(self, message):
        self.notes.append(message)

    def run(self, args, **kwargs):
        args = [str(value) for value in args]
        self.calls.append((args, kwargs))
        if self.dry_run:
            return subprocess.CompletedProcess(args, 0, "", "")
        result = self.response(args, kwargs) if self.response else None
        result = result or subprocess.CompletedProcess(args, 0, "", "")
        if result.returncode not in kwargs.get("allowed_codes", (0,)):
            raise TaskError(f"mock command failed: {args[0]}", result.returncode)
        return result


class WorkflowTestCase(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory(prefix="taypeer workflows ")
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name).resolve()

    def write(self, relative, content=b"PUBLIC", executable=False):
        path = self.root / relative
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(content)
        if executable:
            path.chmod(0o755)
        return path


class PlatformWorkflowTests(WorkflowTestCase):
    def test_all_platform_dry_runs_leave_files_and_processes_untouched(self):
        runner = Runner(dry_run=True, root=self.root)
        with patch("subprocess.Popen", side_effect=AssertionError("spawned a native process")), contextlib.redirect_stdout(io.StringIO()):
            macos.build(runner, release=True)
            macos.setup_signing(runner)
            fixtures.create_corpus(runner, "corpus")
            linux.check_package(runner, "result")
            power_cut.check(runner, "helper", "log-writes")
        self.assertEqual(list(self.root.iterdir()), [])

    def test_macos_release_preserves_bundle_metadata_signing_and_archives(self):
        executable = self.write("target/release/taypeer", executable=True)
        helper = self.write("target/release/platform-helper", executable=True)
        for source in (macos.ICON_SOURCE, "apps/taypeer/Info.plist", "resources/lucide/LICENSE", "resources/fonts/inter/LICENSE.txt"):
            self.write(source, source.encode())

        def response(args, _kwargs):
            if args[0] == "/usr/bin/security":
                return subprocess.CompletedProcess(args, 0, f'1) ABC "{macos.SIGNING_IDENTITY}"\n', "")
            if args[0] == "iconutil":
                Path(args[-1]).write_bytes(b"PUBLIC icon")
            if args == [str(executable), "__platform-helper"]:
                return subprocess.CompletedProcess(args, 0, str(helper) + "\n", "")
            if args[:2] == ["git", "rev-parse"]:
                return subprocess.CompletedProcess(args, 0, "abc123\n", "")
            if args[:2] == ["git", "status"]:
                return subprocess.CompletedProcess(args, 0, " M PUBLIC\n", "")
            if args[0] == "/usr/bin/ditto":
                if "-c" in args:
                    Path(args[-1]).write_bytes(b"PUBLIC zip")
                else:
                    shutil.copytree(args[1], args[2])
            if args[0] == "/usr/bin/hdiutil":
                Path(args[-1]).write_bytes(b"PUBLIC dmg")

        runner = RecordingRunner(self.root, response)
        with patch.object(macos.platform, "system", return_value="Darwin"), patch.object(macos.platform, "machine", return_value="arm64"):
            macos.build(runner, release=True)
        bundle = self.root / macos.BUNDLE
        self.assertEqual((bundle / "Contents/MacOS/taypeer").read_bytes(), executable.read_bytes())
        metadata = (bundle / "Contents/Resources/BUILD.txt").read_text()
        self.assertIn("Profile: release\nCommit: abc123\nWorking tree: modified\n", metadata)
        self.assertIn("Signing: local development, not notarized", metadata)
        self.assertEqual((bundle / "Contents/Resources/LICENSE-LUCIDE.txt").read_bytes(), b"resources/lucide/LICENSE")
        signing = [args for args, _ in runner.calls if args[0] == "/usr/bin/codesign"]
        self.assertEqual([args[-1] for args in signing], [str(bundle / "Contents/MacOS/taypeer-platform"), str(bundle), str(bundle)])
        self.assertEqual(signing[-1][1:4], ["--verify", "--deep", "--strict"])
        self.assertEqual(len([args for args, _ in runner.calls if args[0] == "sips"]), 10)
        checksums = (self.root / (macos.RELEASE_PREFIX + ".SHA256SUMS")).read_text()
        self.assertIn(hashlib.sha256(b"PUBLIC dmg").hexdigest() + "  " + macos.RELEASE_PREFIX + ".dmg\n", checksums)
        self.assertEqual(list((self.root / "target/macos").glob("rc.*")), [])

    def test_missing_signing_identity_stops_before_build(self):
        runner = RecordingRunner(self.root)
        with patch.object(macos.platform, "system", return_value="Darwin"), patch.object(macos.platform, "machine", return_value="arm64"):
            with self.assertRaisesRegex(TaskError, "Signing identity not found"):
                macos.build(runner)
        self.assertEqual(len(runner.calls), 1)
        self.assertEqual(runner.calls[0][0][0], "/usr/bin/security")

    def test_existing_signing_certificate_is_retained(self):
        keychain = self.write("user.keychain-db")

        def response(args, _kwargs):
            return subprocess.CompletedProcess(args, 0, f'  "{keychain}"\n' if "default-keychain" in args else "", "")

        runner = RecordingRunner(self.root, response)
        with patch.object(macos.platform, "system", return_value="Darwin"):
            macos.setup_signing(runner)
        self.assertEqual([args[1] for args, _ in runner.calls], ["default-keychain", "find-certificate"])

    def test_temporary_signing_keys_and_process_state_are_restored_after_failure_or_signal(self):
        keychain = self.write("user.keychain-db")
        previous_handlers = {number: signal.getsignal(number) for number in (signal.SIGHUP, signal.SIGINT, signal.SIGTERM)}
        original_umask = os.umask(0o077)
        os.umask(original_umask)
        for interrupted in (False, True):
            with self.subTest(interrupted=interrupted):
                temporary_keys = []

                def response(args, _kwargs):
                    if "default-keychain" in args:
                        return subprocess.CompletedProcess(args, 0, str(keychain), "")
                    if "find-certificate" in args:
                        return subprocess.CompletedProcess(args, 44, "", "")
                    if args[0] == "/usr/bin/openssl":
                        key = Path(args[args.index("-keyout") + 1])
                        key.write_text("PUBLIC fake key")
                        temporary_keys.append(key)
                        self.assertEqual(stat.S_IMODE(key.parent.stat().st_mode), 0o700)
                        self.assertEqual(stat.S_IMODE(key.stat().st_mode), 0o600)
                        if interrupted:
                            signal.getsignal(signal.SIGTERM)(signal.SIGTERM, None)
                    if "import" in args:
                        self.assertIn("-x", args)
                        self.assertEqual(args[-2:], ["-T", "/usr/bin/codesign"])
                        self.assertNotIn("-A", args)
                        raise TaskError("PUBLIC import failure")

                runner = RecordingRunner(self.root, response)
                with patch.object(macos.platform, "system", return_value="Darwin"), patch.object(macos, "SIGNING_TEMP_ROOT", str(self.root)):
                    with self.assertRaises(TaskError):
                        macos.setup_signing(runner)
                self.assertTrue(temporary_keys)
                self.assertTrue(all(not key.parent.exists() for key in temporary_keys))
                self.assertEqual({number: signal.getsignal(number) for number in previous_handlers}, previous_handlers)
                self.assertEqual(os.umask(original_umask), original_umask)

    def test_corpus_requires_new_output_and_never_overwrites_symlinks(self):
        existing = self.root / "existing"
        existing.mkdir()
        link = self.root / "dangling"
        link.symlink_to(self.root / "missing")
        for output in (existing, link):
            runner = RecordingRunner(self.root)
            with self.subTest(output=output), self.assertRaises(TaskError) as raised:
                fixtures.create_corpus(runner, output)
            self.assertEqual(raised.exception.exit_code, 2)
            self.assertEqual(runner.calls, [])

    def test_corpus_runs_only_explicit_generators_and_hashes_generated_files(self):
        output = self.root / "new corpus"

        def response(args, kwargs):
            self.assertEqual(kwargs["env"], {fixtures.CORPUS_OUTPUT_ENV: str(output)})
            if "taypeer-services" in args:
                output.mkdir()
                for name in ("populated.taypeer", "populated.draft", "populated.json"):
                    (output / name).write_bytes(name.encode())
            else:
                (output / "extensions.automerge").write_bytes(b"PUBLIC extension")

        runner = RecordingRunner(self.root, response)
        fixtures.create_corpus(runner, "new corpus")
        self.assertEqual(len(runner.calls), 2)
        for args, _ in runner.calls:
            self.assertEqual(args[-3:], ["--", "--ignored", "--exact"])
        manifest = (output / fixtures.CHECKSUM_FILE).read_text()
        self.assertIn(hashlib.sha256(b"populated.taypeer").hexdigest() + "  populated.taypeer\n", manifest)
        self.assertEqual(len(manifest.splitlines()), 4)

    def test_failed_corpus_generation_retains_partial_output_without_manifest(self):
        output = self.root / "partial"

        def response(_args, _kwargs):
            output.mkdir()
            (output / "PUBLIC").write_bytes(b"PUBLIC partial")
            raise TaskError("PUBLIC generator failure")

        runner = RecordingRunner(self.root, response)
        with self.assertRaisesRegex(TaskError, "generator failure"):
            fixtures.create_corpus(runner, output)
        self.assertTrue((output / "PUBLIC").exists())
        self.assertFalse((output / fixtures.CHECKSUM_FILE).exists())

    def test_linux_package_checks_real_entry_and_exact_rejection_codes(self):
        self.write("result/bin/taypeer", executable=True)
        self.write("result/" + linux.DESKTOP_FILE)

        def response(args, kwargs):
            if args[-1] == "__worker":
                self.assertEqual(kwargs["input"], "PUBLIC malformed worker frame\n")
                return subprocess.CompletedProcess(args, 1, "", "")
            return subprocess.CompletedProcess(args, 2, "", "")

        runner = RecordingRunner(self.root, response)
        linux.check_package(runner, "result")
        self.assertEqual(len(runner.calls), 2)
        self.write("result/bin/taypeer-ui-worker", executable=True)
        with self.assertRaisesRegex(TaskError, "Obsolete executable"):
            linux.check_package(runner, "result")

    def test_linux_package_rejects_worker_acceptance(self):
        self.write("result/bin/taypeer", executable=True)
        self.write("result/" + linux.DESKTOP_FILE)
        runner = RecordingRunner(self.root)
        with self.assertRaises(TaskError):
            linux.check_package(runner, "result")
        self.assertEqual(len(runner.calls), 1)


class PowerCutTests(WorkflowTestCase):
    def test_unsupported_host_refuses_before_allocating_private_resources(self):
        runner = RecordingRunner(self.root)
        with patch.object(power_cut.platform, "system", return_value="Darwin"), patch.object(power_cut.tempfile, "mkdtemp") as temporary:
            with self.assertRaisesRegex(TaskError, "requires Linux") as raised:
                power_cut.check(runner, "/PUBLIC/helper", "/PUBLIC/source")
        self.assertEqual(raised.exception.exit_code, 2)
        temporary.assert_not_called()
        self.assertEqual(runner.calls, [])

    def test_cleanup_continues_after_failure_and_preserves_private_files(self):
        work = self.root / "private"
        (work / "mount").mkdir(parents=True)
        resources = power_cut.Resources(work, "PUBLIC-map", "/PUBLIC/data", "/PUBLIC/log", "/PUBLIC/replay", True)

        def response(args, _kwargs):
            if args[0] == "umount":
                raise subprocess.TimeoutExpired(args, 30)

        runner = RecordingRunner(self.root, response, deadline=1)
        handlers = {number: signal.getsignal(number) for number in (signal.SIGHUP, signal.SIGINT, signal.SIGTERM)}
        with self.assertRaisesRegex(TaskError, "cleanup incomplete") as raised:
            power_cut._cleanup(runner, resources)
        self.assertEqual(raised.exception.exit_code, 2)
        self.assertTrue(work.exists())
        self.assertEqual([args for args, _ in runner.calls][-4:], [
            ["dmsetup", "remove", "PUBLIC-map"], ["losetup", "-d", "/PUBLIC/replay"],
            ["losetup", "-d", "/PUBLIC/log"], ["losetup", "-d", "/PUBLIC/data"],
        ])
        self.assertEqual(runner.deadline, 1)
        self.assertEqual({number: signal.getsignal(number) for number in handlers}, handlers)

    def test_primary_failure_or_signal_cleans_resources_without_false_pass(self):
        for interrupted in (False, True):
            with self.subTest(interrupted=interrupted):
                work = self.root / "private"
                work.mkdir()

                def exercise(_runner, resources, _helper, _source):
                    resources.data = "/PUBLIC/owned-loop"
                    if interrupted:
                        signal.getsignal(signal.SIGHUP)(signal.SIGHUP, None)
                    raise TaskError("PUBLIC primary failure")

                def response(args, _kwargs):
                    return subprocess.CompletedProcess(args, 1 if args[0] == "mountpoint" else 0, "", "")

                runner = RecordingRunner(self.root, response)
                with patch.object(power_cut, "_preflight"), patch.object(power_cut.tempfile, "mkdtemp", return_value=str(work)), patch.object(power_cut, "_exercise", side_effect=exercise):
                    with self.assertRaises(TaskError):
                        power_cut.check(runner, "/PUBLIC/helper", "/PUBLIC/source")
                self.assertFalse(work.exists())
                self.assertIn(["losetup", "-d", "/PUBLIC/owned-loop"], [args for args, _ in runner.calls])
                self.assertNotIn(power_cut.PASS_MESSAGE, runner.notes)

    def test_source_hash_failure_prevents_compiling_or_creating_images(self):
        helper = self.write("helper", executable=True)
        source = self.root / "source"
        for name in power_cut.SOURCE_HASHES:
            self.write("source/" + name, b"PUBLIC tampered source")
        work = self.root / "private"
        work.mkdir()
        runner = RecordingRunner(self.root)
        with self.assertRaisesRegex(TaskError, "source checksum mismatch"):
            power_cut._exercise(runner, power_cut.Resources(work, "PUBLIC-map"), helper, source)
        self.assertEqual(runner.calls, [])
        self.assertFalse((work / "base.img").exists())

    def test_cleanup_failure_prevents_pass_after_successful_exercise(self):
        work = self.root / "private"
        work.mkdir()

        def exercise(_runner, resources, _helper, _source):
            resources.data = "/PUBLIC/owned-loop"

        def response(args, _kwargs):
            if args[0] == "losetup":
                raise TaskError("PUBLIC detach failure")
            return subprocess.CompletedProcess(args, 1, "", "")

        runner = RecordingRunner(self.root, response)
        with patch.object(power_cut, "_preflight"), patch.object(power_cut.tempfile, "mkdtemp", return_value=str(work)), patch.object(power_cut, "_exercise", side_effect=exercise):
            with self.assertRaisesRegex(TaskError, "cleanup incomplete"):
                power_cut.check(runner, "/PUBLIC/helper", "/PUBLIC/source")
        self.assertNotIn(power_cut.PASS_MESSAGE, runner.notes)
        self.assertTrue(work.exists())

    def test_complete_replay_uses_fresh_images_timeouts_and_owned_device_cleanup(self):
        helper = self.write("helper", executable=True)
        source = self.root / "source"
        contents = b"PUBLIC pinned source"
        for name in power_cut.SOURCE_HASHES:
            self.write("source/" + name, contents)
        hashes = {name: hashlib.sha256(contents).hexdigest() for name in power_cut.SOURCE_HASHES}
        work = self.root / "private"
        work.mkdir()
        loops = iter(("/PUBLIC/data", "/PUBLIC/log", "/PUBLIC/replay-create", "/PUBLIC/replay-replace"))

        def response(args, _kwargs):
            if args[:3] == ["losetup", "--find", "--show"]:
                return subprocess.CompletedProcess(args, 0, next(loops) + "\n", "")
            if args[0] == "blockdev":
                return subprocess.CompletedProcess(args, 0, "8\n", "")
            if args[0] == "mount" and args[-2].startswith("/PUBLIC/replay-"):
                (work / "mount/volatile-tail").unlink(missing_ok=True)
            if args[0] == "mountpoint":
                return subprocess.CompletedProcess(args, 1, "", "")

        runner = RecordingRunner(self.root, response)
        with patch.object(power_cut, "_preflight"), patch.object(power_cut.tempfile, "mkdtemp", return_value=str(work)), patch.object(power_cut, "SOURCE_HASHES", hashes), patch.object(power_cut, "IMAGE_BYTES", 4096), patch.object(power_cut, "LOG_BYTES", 8192):
            power_cut.check(runner, helper, source)
        self.assertFalse(work.exists())
        self.assertIn(power_cut.PASS_MESSAGE, runner.notes)
        replay_calls = [args for args, _ in runner.calls if "--replay" in args]
        self.assertEqual([args[args.index("--replay") + 1] for args in replay_calls], ["/PUBLIC/replay-create", "/PUBLIC/replay-replace"])
        timed = [(args, kwargs) for args, kwargs in runner.calls if kwargs.get("timeout") == power_cut.STEP_TIMEOUT]
        self.assertEqual(len(timed), 6)
        detached = [args[-1] for args, _ in runner.calls if args[:2] == ["losetup", "-d"]]
        self.assertEqual(detached, ["/PUBLIC/replay-create", "/PUBLIC/replay-replace", "/PUBLIC/log", "/PUBLIC/data"])

    def test_preflight_process_failure_keeps_unsupported_environment_exit_code(self):
        runner = RecordingRunner(self.root)
        with patch.object(power_cut, "_preflight", side_effect=TaskError("PUBLIC missing capability", 1)), patch.object(power_cut.tempfile, "mkdtemp") as temporary:
            with self.assertRaises(TaskError) as raised:
                power_cut.check(runner, "/PUBLIC/helper", "/PUBLIC/source")
        self.assertEqual(raised.exception.exit_code, 2)
        temporary.assert_not_called()

    def test_sparse_copy_preserves_bytes_and_logical_size(self):
        source = self.write("source", bytes(4096) + b"PUBLIC" + bytes(4096))
        destination = self.root / "copy"
        power_cut._sparse_copy(source, destination)
        self.assertEqual(destination.read_bytes(), source.read_bytes())


if __name__ == "__main__":
    unittest.main()
