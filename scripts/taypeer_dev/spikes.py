"""Explicit builds for the isolated historical research workspaces."""

import os
from pathlib import Path
import shutil
import sys

from .config import RUST_TOOLCHAIN
from .runner import TaskError


GPUI_PROJECT = Path("spikes/gpui-android")
COMPOSE_PROJECT = Path("spikes/android-compose")
SYNC_PROJECT = Path("spikes/encrypted-sync")
GPUI_BUNDLE = Path("target/TaypeerDesktopProbe.app/Contents")
GPUI_EXECUTABLE = "TaypeerDesktopProbe"
COMPOSE_LIBRARY = "libtaypeer_ui_probe"
COMPOSE_GRADLE_TASKS = (
    ":app:assembleDebug", ":app:assembleDebugAndroidTest", ":app:lintDebug",
)
LEGACY_DEFAULT_NDK_HOST = "darwin-x86_64"
SYNC_JAVA_CLASS = "TaypeerNative"
NDK_VERSION = "27.2.12479018"
BUILD_TOOLS_VERSION = "35.0.0"
MIN_API = 31
ANDROID_ABI = "arm64-v8a"
ANDROID_TARGET = "aarch64-linux-android"
ELF_ALIGNMENT = 16384
HOST_PLATFORMS = {
    "darwin": ("darwin-x86_64", "dylib"),
    "linux": ("linux-x86_64", "so"),
}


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


def copy_gpui_bundle(project):
    bundle = project / GPUI_BUNDLE
    executable = bundle / "MacOS" / GPUI_EXECUTABLE
    executable.parent.mkdir(parents=True, exist_ok=True)
    shutil.copy2(project / "target/debug/taypeer-gpui-probe", executable)
    shutil.copy2(project / "Info.plist", bundle / "Info.plist")


def build_gpui(runner):
    project = runner.root / GPUI_PROJECT
    runner.run(["cargo", f"+{RUST_TOOLCHAIN}", "build", "--locked"], cwd=project)
    runner.action("Create isolated GPUI probe app bundle", copy_gpui_bundle, project)


def build_compose(runner, gradle_args=()):
    project = runner.root / COMPOSE_PROJECT
    host, suffix = host_platform()
    env = android_environment(runner.env, project)
    env = native_environment(env, env["ANDROID_HOME"], host)
    runner.action(f"Check NDK {NDK_VERSION} ARM64 compiler", require_compiler, env)
    cargo = ["cargo", f"+{RUST_TOOLCHAIN}"]
    runner.run([*cargo, "test", "--locked"], cwd=project, env=env)
    runner.run([*cargo, "build", "--locked", "--lib"], cwd=project, env=env)
    runner.run([
        *cargo, "run", "--locked", "--features", "bindgen", "--bin", "uniffi-bindgen",
        "--", "generate", "--library", str(project / "target/debug" / f"{COMPOSE_LIBRARY}.{suffix}"),
        "--language", "kotlin", "--config", str(project / "uniffi.toml"),
        "--out-dir", str(project / "app/build/generated/uniffi"), "--no-format",
    ], cwd=project, env=env)
    runner.run([*cargo, "build", "--locked", "--lib", "--target", ANDROID_TARGET],
               cwd=project, env=env)
    source = project / "target" / ANDROID_TARGET / "debug" / f"{COMPOSE_LIBRARY}.so"
    destination = project / "app/src/main/jniLibs" / ANDROID_ABI / source.name
    runner.action("Copy isolated Compose probe ARM64 library", copy_library, source, destination)
    runner.run([str(project / "gradlew"), "--no-daemon", *COMPOSE_GRADLE_TASKS, *gradle_args],
               cwd=project, env=env)
    apk = project / "app/build/outputs/apk/debug/app-debug.apk"
    runner.run([sys.executable, str(project / "verify-apk.py"), str(apk)], cwd=project, env=env)
    zipalign = Path(env["ANDROID_HOME"]) / "build-tools" / BUILD_TOOLS_VERSION / "zipalign"
    runner.run([str(zipalign), "-c", "-P", str(ELF_ALIGNMENT // 1024), "4", str(apk)],
               cwd=project, env=env)


def build_encrypted_sync_android(runner):
    project = runner.root / SYNC_PROJECT
    env = dict(runner.env)
    for name in ("ANDROID_SDK_ROOT", "JAVA_HOME"):
        if not env.get(name) and not runner.dry_run:
            raise TaskError(f"Set {name} to the installed SDK/JDK 17 first")
    sdk = Path(env.get("ANDROID_SDK_ROOT", "<ANDROID_SDK_ROOT>"))
    java = Path(env.get("JAVA_HOME", "<JAVA_HOME>"))
    env = native_environment(
        env, sdk, env.get("TAYPEER_NDK_HOST") or LEGACY_DEFAULT_NDK_HOST,
        ndk_version=env.get("TAYPEER_NDK_VERSION") or NDK_VERSION, align_pages=False,
    )
    env["CARGO_TARGET_DIR"] = str(project / "target")
    harness = project / "target/android-harness"
    runner.action("Create encrypted-sync Android harness directory", harness.mkdir, parents=True, exist_ok=True)
    command = [
        "cargo", "test", "--manifest-path", str(project / "Cargo.toml"), "--target", ANDROID_TARGET,
        "--features", "android-jni", "--release", "--no-run", "--locked", "--message-format=json",
    ]
    capture = harness / "build.json"
    if runner.dry_run:
        runner.run(command, cwd=project, env=env)
        runner.note(f"Write Cargo artifact JSON to {capture}")
    else:
        with capture.open("w", encoding="utf-8") as output:
            runner.run(command, cwd=project, env=env, stdout=output)
    runner.run([str(java / "bin/javac"), "-d", str(harness),
                str(project / "scripts" / f"{SYNC_JAVA_CLASS}.java")], cwd=project, env=env)
    d8 = sdk / "build-tools" / BUILD_TOOLS_VERSION / "d8"
    runner.run([str(d8), "--min-api", str(MIN_API), "--output", str(harness),
                str(harness / f"{SYNC_JAVA_CLASS}.class")], cwd=project, env=env)
    runner.note(f"Android harness built: {harness}")
