"""Android QA, host checks and variant-matched Rust/UniFFI builds."""

import importlib
import importlib.util
import io
import os
from pathlib import Path
import shlex
import shutil
import struct
import sys
import zipfile
from contextlib import redirect_stdout

from .config import BuildProfile, ExitCode, PYTHON_EXECUTABLE_ENV
from .runner import TaskError


NDK_VERSION = "27.2.12479018"
BUILD_TOOLS_VERSION = "35.0.0"
MIN_API = 31
ANDROID_ABI = "arm64-v8a"
ANDROID_TARGET = "aarch64-linux-android"
ELF_ALIGNMENT = 16384
ANDROID_PROJECT = Path("apps/taypeer-android")
NATIVE_CRATE = "taypeer-android"
NATIVE_LIBRARY = "libtaypeer_android"
NATIVE_TEST_FEATURE = "android-test-support"
BINDGEN_FEATURE = "bindgen"
BINDGEN_BINARY = "taypeer-android-bindgen"
HOST_PLATFORMS = {
    "darwin": ("darwin-x86_64", "dylib"),
    "linux": ("linux-x86_64", "so"),
}
HOST_GRADLE_TASKS = (
    ":app:testDebugUnitTest", ":app:lintDebug",
    ":app:assembleDebug", ":app:assembleDebugAndroidTest",
)


def host_platform():
    try:
        return HOST_PLATFORMS[sys.platform]
    except KeyError as error:
        raise TaskError("Android builds require macOS or Linux") from error


def android_environment(base_env, project):
    env = dict(base_env)
    for name, directory in (
        ("ANDROID_HOME", "android-sdk"),
        ("ANDROID_AVD_HOME", "avd"),
        ("ANDROID_USER_HOME", "android-user"),
        ("GRADLE_USER_HOME", "gradle-cache"),
    ):
        if not env.get(name):
            env[name] = str(project / ".tools" / directory)
    # Gradle's native task must use the same interpreter as this workflow.
    env[PYTHON_EXECUTABLE_ENV] = sys.executable
    return env


def native_environment(base_env, sdk, host, *, ndk_version=NDK_VERSION, align_pages=True):
    env = dict(base_env)
    tools = Path(sdk) / "ndk" / ndk_version / "toolchains/llvm/prebuilt" / host / "bin"
    compiler = tools / f"aarch64-linux-android{MIN_API}-clang"
    env.update({
        "CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER": str(compiler),
        "CC_aarch64_linux_android": str(compiler),
        "AR_aarch64_linux_android": str(tools / "llvm-ar"),
    })
    if align_pages:
        env["CARGO_TARGET_AARCH64_LINUX_ANDROID_RUSTFLAGS"] = (
            f"-C link-arg=-Wl,-z,max-page-size={ELF_ALIGNMENT}"
        )
    return env


def require_compiler(env):
    compiler = env["CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER"]
    if not os.access(compiler, os.X_OK):
        raise TaskError(f"Install NDK {NDK_VERSION} in ANDROID_HOME first")


def copy_library(source, destination):
    destination.parent.mkdir(parents=True, exist_ok=True)
    shutil.copy2(source, destination)


def _load_script(path):
    specification = importlib.util.spec_from_file_location(f"taypeer_android_{path.stem}", path)
    module = importlib.util.module_from_spec(specification)
    specification.loader.exec_module(module)
    return module


def run_qa(runner, arguments):
    runner.note(f"Android QA: {shlex.join(arguments)}")
    if runner.dry_run:
        return 0
    qa = _load_script(runner.root / ANDROID_PROJECT / "qa.py")
    try:
        return qa.main(arguments, prog=f"{sys.argv[0]} android")
    except SystemExit as error:
        if error.code is None:
            return 0
        if isinstance(error.code, int):
            return error.code
        print(error.code, file=sys.stderr)
        return 1


def verify_apk(project, apk):
    module = _load_script(project / "verify-apk.py")
    try:
        module.verify(apk)
    except (AssertionError, OSError, ValueError, struct.error, zipfile.BadZipFile) as error:
        raise TaskError(f"APK native packaging failed: {error}") from error


def verify_packaging(runner, project, env):
    apk = project / "app/build/outputs/apk/debug/app-debug.apk"

    def verify():
        report = io.StringIO()
        try:
            with redirect_stdout(report):
                verify_apk(project, apk)
        finally:
            if report.getvalue():
                runner.note(report.getvalue().rstrip())

    runner.action("Verify ARM64 ELF libraries and 16-KiB LOAD alignment", verify)
    zipalign = Path(env["ANDROID_HOME"]) / "build-tools" / BUILD_TOOLS_VERSION / "zipalign"
    runner.run([str(zipalign), "-c", "-P", str(ELF_ALIGNMENT // 1024), "4", str(apk)],
               cwd=project, env=env)


def require_pillow():
    try:
        importlib.import_module("PIL")
    except ImportError as error:
        raise TaskError("Android QA needs Pillow: python3 -m pip install -r "
                        "apps/taypeer-android/requirements-qa.txt") from error


def check_host(runner, gradle_args=()):
    project = runner.root / ANDROID_PROJECT
    env = android_environment(runner.env, project)
    runner.action("Check Android QA Pillow dependency", require_pillow)
    runner.run([sys.executable, "-m", "unittest", "discover", "-s", ".", "-p", "test_qa.py"],
               cwd=project, env=env)
    runner.run([str(project / "gradlew"), "--no-daemon", *HOST_GRADLE_TASKS, *gradle_args],
               cwd=project, env=env)
    verify_packaging(runner, project, env)


def build_native(runner, variant):
    try:
        profile = BuildProfile(variant)
    except ValueError as error:
        raise TaskError("Expected native variant debug or release", ExitCode.USAGE) from error
    project = runner.root / ANDROID_PROJECT
    host, suffix = host_platform()
    env = android_environment(runner.env, project)
    env = native_environment(env, env["ANDROID_HOME"], host)
    target = Path(env.get("CARGO_TARGET_DIR") or runner.root / "target")
    if not target.is_absolute():
        target = runner.root / target
    env["CARGO_TARGET_DIR"] = str(target)
    runner.action(f"Check NDK {NDK_VERSION} ARM64 compiler", require_compiler, env)
    options = ["--locked", "-p", NATIVE_CRATE]
    if profile == BuildProfile.RELEASE:
        options.append("--release")
    else:
        options.extend(["--features", NATIVE_TEST_FEATURE])
    runner.run(["cargo", "build", *options, "--lib"], cwd=runner.root, env=env)
    runner.run([
        "cargo", "run", *options, "--features", BINDGEN_FEATURE, "--bin", BINDGEN_BINARY,
        "--", "generate", "--library", str(target / profile.value / f"{NATIVE_LIBRARY}.{suffix}"),
        "--language", "kotlin", "--config", str(project / "native/uniffi.toml"),
        "--out-dir", str(project / "app/build/generated/uniffi" / profile.value), "--no-format",
    ], cwd=runner.root, env=env)
    runner.run(["cargo", "build", *options, "--lib", "--target", ANDROID_TARGET],
               cwd=runner.root, env=env)
    source = target / ANDROID_TARGET / profile.value / f"{NATIVE_LIBRARY}.so"
    destination = project / "app/build/generated/jniLibs" / profile.value / ANDROID_ABI / source.name
    runner.action(f"Copy {profile.value} ARM64 Rust library", copy_library, source, destination)
