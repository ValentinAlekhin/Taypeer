"""Explicit builds for the isolated historical research workspaces."""

from pathlib import Path
import shutil

from .android import (
    ANDROID_ABI, ANDROID_TARGET, BUILD_TOOLS_VERSION, MIN_API, NDK_VERSION,
    android_environment, copy_library, host_platform, native_environment,
    require_compiler, verify_packaging,
)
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
    verify_packaging(runner, project, env)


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
