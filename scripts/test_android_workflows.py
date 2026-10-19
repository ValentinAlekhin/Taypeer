import importlib.util
import io
from pathlib import Path
import struct
import subprocess
import tempfile
import unittest
from contextlib import redirect_stdout
from unittest.mock import Mock, patch
import zipfile

from taypeer_dev import android
from taypeer_dev.config import BuildProfile, ExitCode, ROOT
from taypeer_dev.runner import Runner, TaskError


class NativeBuildRunner(Runner):
    """Synthetic compiler records capabilities in its library and bindings."""

    def __init__(self, root):
        super().__init__(root=root, env={"ANDROID_HOME": str(root / "sdk")})
        self.commands = []
        self.fail_target = False
        compiler = root / "sdk/ndk" / android.NDK_VERSION
        compiler /= "toolchains/llvm/prebuilt/linux-x86_64/bin/aarch64-linux-android31-clang"
        compiler.parent.mkdir(parents=True)
        compiler.touch(mode=0o755)

    def run(self, args, **kwargs):
        args = [str(arg) for arg in args]
        self.commands.append((args, kwargs))
        if args[:2] == ["cargo", "build"]:
            profile = "release" if "--release" in args else "debug"
            marker = b"PUBLIC-test-capability" if android.NATIVE_TEST_FEATURE in args else b"PUBLIC-production"
            target = Path(kwargs["env"]["CARGO_TARGET_DIR"])
            if "--target" in args:
                if self.fail_target:
                    raise TaskError("PUBLIC compiler failed")
                destination = target / android.ANDROID_TARGET / profile / "libtaypeer_android.so"
            else:
                destination = target / profile / "libtaypeer_android.so"
            destination.parent.mkdir(parents=True, exist_ok=True)
            destination.write_bytes(marker)
        elif args[:2] == ["cargo", "run"]:
            library = Path(args[args.index("--library") + 1])
            output = Path(args[args.index("--out-dir") + 1])
            output.mkdir(parents=True, exist_ok=True)
            (output / "capabilities.kotlin").write_bytes(library.read_bytes())
        return subprocess.CompletedProcess(args, 0, "", "")


def public_elf(*, machine=183, alignment=android.ELF_ALIGNMENT):
    binary = bytearray(128)
    binary[:6] = b"\x7fELF\x02\x01"
    struct.pack_into("<H", binary, 18, machine)
    struct.pack_into("<Q", binary, 32, 64)
    struct.pack_into("<HH", binary, 54, 56, 1)
    struct.pack_into("<IIQQQQQQ", binary, 64, 1, 5, 0, 0, 0, 128, 128, alignment)
    return bytes(binary)


class AndroidNativeWorkflow(unittest.TestCase):
    def test_empty_android_homes_use_the_same_defaults_as_unset_values(self):
        names = ("ANDROID_HOME", "ANDROID_AVD_HOME", "ANDROID_USER_HOME", "GRADLE_USER_HOME")
        project = ROOT / android.ANDROID_PROJECT
        unset = android.android_environment({}, project)
        empty = android.android_environment(dict.fromkeys(names, ""), project)
        self.assertEqual({name: empty[name] for name in names}, {name: unset[name] for name in names})
        self.assertTrue(all(empty[name] for name in names))

    @patch.object(android.sys, "platform", "linux")
    def test_empty_cargo_target_uses_shared_checkout_target(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve()
            runner = NativeBuildRunner(root)
            runner.env["CARGO_TARGET_DIR"] = ""
            android.build_native(runner, BuildProfile.DEBUG)
            self.assertTrue(all(options["env"]["CARGO_TARGET_DIR"] == str(root / "target")
                                for _, options in runner.commands))
            self.assertTrue((root / "target" / android.ANDROID_TARGET / "debug/libtaypeer_android.so").is_file())

    @patch.object(android.sys, "platform", "linux")
    def test_variant_artifacts_keep_matching_bindings_and_release_excludes_test_capability(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve()
            runner = NativeBuildRunner(root)
            for variant in BuildProfile:
                android.build_native(runner, variant)
            generated = root / android.ANDROID_PROJECT / "app/build/generated"
            for profile, expected in (("debug", b"PUBLIC-test-capability"), ("release", b"PUBLIC-production")):
                library = generated / "jniLibs" / profile / android.ANDROID_ABI / "libtaypeer_android.so"
                bindings = generated / "uniffi" / profile / "capabilities.kotlin"
                self.assertEqual(library.read_bytes(), expected)
                self.assertEqual(bindings.read_bytes(), expected)
            for _, options in runner.commands:
                self.assertEqual(options["env"]["CARGO_TARGET_DIR"], str(root / "target"))

    def test_invalid_variant_does_no_work(self):
        runner = Mock()
        with self.assertRaises(TaskError) as caught:
            android.build_native(runner, "unknown")
        self.assertEqual(caught.exception.exit_code, ExitCode.USAGE)
        runner.run.assert_not_called()
        runner.action.assert_not_called()

    @patch.object(android.sys, "platform", "linux")
    def test_missing_compiler_fails_before_build_or_copy(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve()
            runner = Runner(root=root, env={"ANDROID_HOME": str(root / "missing-sdk")})
            with patch.object(runner, "run") as run:
                with self.assertRaises(TaskError):
                    android.build_native(runner, BuildProfile.DEBUG)
            run.assert_not_called()
            self.assertFalse((root / android.ANDROID_PROJECT).exists())

    @patch.object(android.sys, "platform", "linux")
    def test_failed_compiler_preserves_previous_packaged_library(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve()
            runner = NativeBuildRunner(root)
            android.build_native(runner, BuildProfile.DEBUG)
            library = root / android.ANDROID_PROJECT / "app/build/generated/jniLibs/debug"
            library /= android.ANDROID_ABI + "/libtaypeer_android.so"
            library.write_bytes(b"PUBLIC-previous-build")
            runner.fail_target = True
            with self.assertRaises(TaskError):
                android.build_native(runner, BuildProfile.DEBUG)
            self.assertEqual(library.read_bytes(), b"PUBLIC-previous-build")

    def test_dry_run_requires_no_sdk_and_creates_no_artifacts(self):
        with tempfile.TemporaryDirectory() as directory, redirect_stdout(io.StringIO()):
            root = Path(directory).resolve()
            runner = Runner(root=root, env={}, dry_run=True)
            android.build_native(runner, BuildProfile.RELEASE)
            android.check_host(runner)
            self.assertEqual(list(root.iterdir()), [])


class AndroidHostWorkflow(unittest.TestCase):
    def test_callable_apk_verifier_keeps_its_evidence_in_host_log(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            log = root / "host.log"
            runner = Runner(root=root, env={}, log=log)
            with patch.object(runner, "run"), \
                    patch.object(android, "verify_apk", side_effect=lambda *args: print("PUBLIC ELF evidence")):
                android.verify_packaging(runner, root, {"ANDROID_HOME": str(root / "sdk")})
            self.assertIn("PUBLIC ELF evidence", log.read_text())

    def test_gradle_failure_stops_before_packaging_verification(self):
        runner = Mock(root=ROOT, env={})
        runner.run.side_effect = [subprocess.CompletedProcess([], 0), TaskError("PUBLIC Gradle failed")]
        with patch.object(android, "verify_packaging") as verify:
            with self.assertRaises(TaskError):
                android.check_host(runner, ["-PqaCoverage=true"])
        verify.assert_not_called()
        command = runner.run.call_args_list[-1]
        self.assertIn("-PqaCoverage=true", command.args[0])
        self.assertEqual(command.kwargs["env"]["TAYPEER_PYTHON"], android.sys.executable)

    def test_qa_api_uses_one_host_deadline_and_direct_backend(self):
        specification = importlib.util.spec_from_file_location(
            "taypeer_android_qa_workflow_test", ROOT / "apps/taypeer-android/qa.py"
        )
        qa = importlib.util.module_from_spec(specification)
        specification.loader.exec_module(qa)
        with tempfile.TemporaryDirectory() as directory:
            output = Path(directory)
            with patch.object(qa.time, "monotonic", return_value=100), \
                    patch("taypeer_dev.runner.Runner") as runner_type, \
                    patch.object(android, "check_host") as host:
                qa.build({"PUBLIC": "fixture"}, output, 25, coverage=True)
            runner_type.assert_called_once_with(root=qa.REPOSITORY, env={"PUBLIC": "fixture"},
                                                deadline=125, log=output / "host.log")
            host.assert_called_once_with(runner_type.return_value, ["-PqaCoverage=true"])

    def test_apk_verifier_rejects_each_invalid_native_library(self):
        project = ROOT / android.ANDROID_PROJECT
        with tempfile.TemporaryDirectory() as directory, redirect_stdout(io.StringIO()):
            apk = Path(directory) / "PUBLIC.apk"
            for label, library in (
                ("machine", public_elf(machine=62)),
                ("alignment", public_elf(alignment=4096)),
            ):
                with self.subTest(label=label):
                    with zipfile.ZipFile(apk, "w") as archive:
                        archive.writestr("lib/arm64-v8a/libtaypeer_android.so", public_elf())
                        archive.writestr("lib/arm64-v8a/libjnidispatch.so", public_elf())
                        archive.writestr("lib/arm64-v8a/libPUBLIC_extra.so", library)
                    with self.assertRaises(TaskError):
                        android.verify_apk(project, apk)
            with zipfile.ZipFile(apk, "w") as archive:
                archive.writestr("lib/arm64-v8a/libtaypeer_android.so", public_elf())
                archive.writestr("lib/arm64-v8a/libjnidispatch.so", public_elf())
            android.verify_apk(project, apk)


if __name__ == "__main__":
    unittest.main()
