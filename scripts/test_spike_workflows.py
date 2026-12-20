import io
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from contextlib import redirect_stdout
from unittest.mock import patch

from taypeer_dev import spikes
from taypeer_dev.config import RUST_TOOLCHAIN
from taypeer_dev.runner import Runner, TaskError


class ProbeRunner(Runner):
    def __init__(self, root, env=None):
        super().__init__(root=root, env=env or {})
        self.commands = []

    def run(self, args, **kwargs):
        args = [str(arg) for arg in args]
        self.commands.append((args, kwargs))
        project = Path(kwargs["cwd"])
        if project.name == "android-compose" and args[0] == "cargo":
            if args[2] == "build":
                directory = project / "target"
                if "--target" in args:
                    directory /= spikes.ANDROID_TARGET
                directory /= "debug"
                directory.mkdir(parents=True, exist_ok=True)
                (directory / f"{spikes.COMPOSE_LIBRARY}.so").write_bytes(b"PUBLIC-Compose")
            elif args[2] == "run":
                source = Path(args[args.index("--library") + 1])
                destination = Path(args[args.index("--out-dir") + 1])
                destination.mkdir(parents=True, exist_ok=True)
                (destination / "PUBLIC.kotlin").write_bytes(source.read_bytes())
        if kwargs.get("stdout") is not None:
            kwargs["stdout"].write('{"reason":"build-finished","success":true}\n')
        if args[0].endswith("/javac"):
            destination = Path(args[args.index("-d") + 1])
            (destination / "TaypeerNative.class").write_bytes(b"PUBLIC-bytecode")
        if args[0].endswith("/d8"):
            if not Path(args[-1]).is_file():
                raise TaskError("PUBLIC Java class is missing")
        return subprocess.CompletedProcess(args, 0, "", "")


class SpikeBuildWorkflows(unittest.TestCase):
    def test_gpui_bundle_preserves_built_executable_and_plist(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve()
            project = root / spikes.GPUI_PROJECT
            executable = project / "target/debug/taypeer-gpui-probe"
            executable.parent.mkdir(parents=True)
            executable.write_bytes(b"PUBLIC-GPUI")
            executable.chmod(0o755)
            (project / "Info.plist").write_bytes(b"PUBLIC-plist")
            runner = ProbeRunner(root)
            spikes.build_gpui(runner)
            bundle = project / spikes.GPUI_BUNDLE
            self.assertEqual((bundle / "MacOS" / spikes.GPUI_EXECUTABLE).read_bytes(), b"PUBLIC-GPUI")
            self.assertTrue((bundle / "MacOS" / spikes.GPUI_EXECUTABLE).stat().st_mode & 0o111)
            self.assertEqual((bundle / "Info.plist").read_bytes(), b"PUBLIC-plist")
            self.assertIn(f"+{RUST_TOOLCHAIN}", runner.commands[0][0])

    def test_empty_android_homes_use_the_same_defaults_as_unset_values(self):
        names = ("ANDROID_HOME", "ANDROID_AVD_HOME", "ANDROID_USER_HOME", "GRADLE_USER_HOME")
        project = spikes.COMPOSE_PROJECT
        unset = spikes.android_environment({}, project)
        empty = spikes.android_environment(dict.fromkeys(names, ""), project)
        self.assertEqual({name: empty[name] for name in names}, {name: unset[name] for name in names})
        self.assertTrue(all(empty[name] for name in names))

    @patch.object(sys, "platform", "linux")
    def test_compose_build_retains_isolated_outputs_and_requested_gradle_tasks(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve()
            compiler = root / "sdk/ndk" / spikes.NDK_VERSION
            compiler /= "toolchains/llvm/prebuilt/linux-x86_64/bin/aarch64-linux-android31-clang"
            compiler.parent.mkdir(parents=True)
            compiler.touch(mode=0o755)
            runner = ProbeRunner(root, {"ANDROID_HOME": str(root / "sdk")})
            spikes.build_compose(runner, [":app:connectedDebugAndroidTest"])
            project = root / spikes.COMPOSE_PROJECT
            source = project / "app/src/main/jniLibs" / spikes.ANDROID_ABI / f"{spikes.COMPOSE_LIBRARY}.so"
            self.assertEqual(source.read_bytes(), b"PUBLIC-Compose")
            self.assertEqual((project / "app/build/generated/uniffi/PUBLIC.kotlin").read_bytes(), source.read_bytes())
            gradle, verify, align = [command for command, _ in runner.commands[-3:]]
            self.assertIn(":app:connectedDebugAndroidTest", gradle)
            apk = str(project / "app/build/outputs/apk/debug/app-debug.apk")
            self.assertEqual(verify, [sys.executable, str(project / "verify-apk.py"), apk])
            self.assertEqual(align[-5:], ["-c", "-P", "16", "4", apk])
            self.assertTrue(all(options["cwd"] == project for _, options in runner.commands))

    def test_encrypted_sync_captures_json_and_preserves_ndk_overrides(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve()
            env = {"ANDROID_SDK_ROOT": str(root / "sdk"), "JAVA_HOME": str(root / "jdk"),
                   "TAYPEER_NDK_VERSION": "PUBLIC-ndk", "TAYPEER_NDK_HOST": "linux-x86_64"}
            runner = ProbeRunner(root, env)
            spikes.build_encrypted_sync_android(runner)
            project = root / spikes.SYNC_PROJECT
            harness = project / "target/android-harness"
            self.assertIn('"success":true', (harness / "build.json").read_text())
            self.assertEqual((harness / "TaypeerNative.class").read_bytes(), b"PUBLIC-bytecode")
            for _, options in runner.commands:
                self.assertEqual(options["env"]["CARGO_TARGET_DIR"], str(project / "target"))
                self.assertIn("/PUBLIC-ndk/", options["env"]["CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER"])
                self.assertIn("/linux-x86_64/", options["env"]["CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER"])

    def test_missing_sync_prerequisites_do_not_create_partial_outputs(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve()
            runner = ProbeRunner(root)
            with self.assertRaises(TaskError):
                spikes.build_encrypted_sync_android(runner)
            self.assertEqual(runner.commands, [])
            self.assertEqual(list(root.iterdir()), [])

    def test_empty_sync_ndk_overrides_keep_original_defaults(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve()
            env = {"ANDROID_SDK_ROOT": str(root / "sdk"), "JAVA_HOME": str(root / "jdk"),
                   "TAYPEER_NDK_VERSION": "", "TAYPEER_NDK_HOST": ""}
            runner = ProbeRunner(root, env)
            spikes.build_encrypted_sync_android(runner)
            expected = root / "sdk/ndk" / spikes.NDK_VERSION
            expected /= "toolchains/llvm/prebuilt" / Path(spikes.LEGACY_DEFAULT_NDK_HOST)
            expected /= "bin/aarch64-linux-android31-clang"
            self.assertEqual(runner.commands[0][1]["env"]["CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER"], str(expected))

    def test_dry_run_all_spikes_requires_no_sdk_and_writes_nothing(self):
        with tempfile.TemporaryDirectory() as directory, redirect_stdout(io.StringIO()):
            root = Path(directory).resolve()
            runner = Runner(root=root, env={}, dry_run=True)
            spikes.build_gpui(runner)
            spikes.build_compose(runner)
            spikes.build_encrypted_sync_android(runner)
            self.assertEqual(list(root.iterdir()), [])


if __name__ == "__main__":
    unittest.main()
