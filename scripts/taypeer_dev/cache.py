"""Report build caches and clean only allowlisted outputs while builds are idle."""

import os
from pathlib import Path
import re
import shutil
import sys

from .config import BuildProfile, ExitCode
from .runner import Runner


CACHE_LIMIT_BYTES = 25 * 1024**3
OLD_CARGO_BUILDS = (
    "spikes/gpui-android/legacy/target",
    "spikes/encrypted-sync/fuzz/target",
    "spikes/android-biometric-pipe/rust-wrap/target",
)
OLD_BUILDS = (*OLD_CARGO_BUILDS,
    "spikes/android-biometric-pipe/app/build",
    "spikes/android-compose/app/build",
)
CARGO_REPORT_PATHS = ("target", "fuzz/target", *OLD_CARGO_BUILDS)
REPORT_PATHS = (
    "target", "fuzz/target", *OLD_BUILDS,
    "apps/taypeer-android/.tools/android-sdk",
    "apps/taypeer-android/.tools/avd",
    "apps/taypeer-android/.tools/gradle-cache",
    "apps/taypeer-android/app/build", "artifacts",
)
CACHE_PROFILES = tuple(profile.value for profile in BuildProfile)
BUILD_COMMAND = re.compile(
    r"(?:^|[/\s])(?:cargo|rustc|rustdoc|qa\.py|check\.sh|build(?:-macos|-native)?\.sh|check-(?:linux-package|power-cut)\.sh|"
    r"gradlew?)(?:\s|$)|org\.gradle\.(?:wrapper\.GradleWrapperMain|launcher\.GradleMain)"
)
DEV_COMMAND = re.compile(r"(?:^|[/\s])dev\.py(?:\s|$)")
ACTIVE_DEV_ACTIONS = {
    "arch": ("dev", "build"),
    "design": ("build", "verify", "export", "publish"),
    "android": ("host", "test", "visual", "check-host", "build-native"),
    "ui": ("compare",),
    "setup": ("macos-signing",),
    "fixtures": ("create-corpus",),
}
ACTIVE_SPIKE_ACTIONS = {
    "gpui-android": "build",
    "android-compose": "build",
    "encrypted-sync": "build-android",
}


def active_dev_command(command_line):
    match = DEV_COMMAND.search(command_line)
    if not match:
        return False
    arguments = command_line[match.end():].split()
    options = arguments[:arguments.index("--")] if "--" in arguments else arguments
    if not arguments or arguments[0] == "--dry-run" or any(option in options for option in ("-h", "--help")):
        return False
    if len(arguments) < 2:
        return False
    group, command = arguments[:2]
    if group == "spike":
        return len(arguments) > 2 and arguments[2] == ACTIVE_SPIKE_ACTIONS.get(command)
    if group in ("check", "build", "run"):
        return not command.startswith("-")
    return command in ACTIVE_DEV_ACTIONS.get(group, ()) and not (group == "ui" and "--list" in options)


def checked_path(root, relative):
    path = root / relative
    path.relative_to(root)
    if ".." in Path(relative).parts or Path(relative).is_absolute():
        raise RuntimeError(f"invalid cache path: {relative}")
    current = root
    for part in Path(relative).parts:
        current /= part
        if current.is_symlink():
            raise RuntimeError(f"refusing symlink: {current.relative_to(root)}")
    return path


def directory_bytes(path):
    """Allocated bytes, approximate during builds; skip entries removed while walking."""
    if not path.exists():
        return 0

    def walk_error(error):
        if not isinstance(error, FileNotFoundError):
            raise error

    total = 0
    seen = set()
    for parent, directories, files in os.walk(path, followlinks=False, onerror=walk_error):
        directories[:] = [name for name in directories if not (Path(parent) / name).is_symlink()]
        for name in [".", *files]:
            try:
                entry = (Path(parent) / name).lstat()
            except FileNotFoundError:
                continue
            identity = (entry.st_dev, entry.st_ino)
            if identity in seen:
                continue
            seen.add(identity)
            total += getattr(entry, "st_blocks", (entry.st_size + 511) // 512) * 512
    return total


def cleanup_paths(root):
    candidates = list(OLD_BUILDS)
    target = checked_path(root, "target")
    profiles = list(CACHE_PROFILES)
    if target.is_dir():
        for entry in sorted(target.iterdir()):
            if re.fullmatch(r"[\w]+(?:-[\w]+){2,}", entry.name):
                checked_path(root, entry.relative_to(root))
                profiles.extend(f"{entry.name}/{profile}" for profile in CACHE_PROFILES)
    candidates.extend(f"target/{profile}/incremental" for profile in profiles)
    candidates.append("fuzz/target/debug/incremental")
    return [relative for relative in candidates if checked_path(root, relative).exists()]


def validate_cleanup(root, candidates, tracked):
    for relative in candidates:
        path = checked_path(root, relative)
        if not path.is_dir():
            raise RuntimeError(f"refusing non-directory: {relative}")
        if any(name == relative or name.startswith(relative + "/") for name in tracked):
            raise RuntimeError(f"refusing cache containing tracked files: {relative}")
        for parent, directories, files in os.walk(path, followlinks=False):
            for name in directories + files:
                child = Path(parent) / name
                if child.is_symlink():
                    raise RuntimeError(f"refusing symlink: {child.relative_to(root)}")


def active_builds(processes):
    active = []
    for line in processes.splitlines():
        fields = line.strip().split(None, 1)
        if len(fields) != 2:
            continue
        pid, command_line = fields
        if BUILD_COMMAND.search(command_line) or active_dev_command(command_line):
            active.append(pid)
    return active


def remove_caches(root, candidates, runner=None):
    runner = runner or Runner(root=root)
    if runner.dry_run:
        runner.note("Validate idle builds, tracked files and cache paths before removal")
        for relative in candidates:
            runner.action(f"Remove cache {root / relative}", shutil.rmtree, root / relative)
        return
    processes = runner.run(["ps", "-axo", "pid=,comm=,args="], capture_output=True).stdout
    active = active_builds(processes)
    if active:
        raise RuntimeError(f"build or QA processes are active (PIDs: {', '.join(active)}); retry when idle")
    tracked = runner.run(["git", "-C", str(root), "ls-files", "-z"], capture_output=True, text=False).stdout
    tracked = [os.fsdecode(name) for name in tracked.split(b"\0") if name]
    validate_cleanup(root, candidates, tracked)
    for relative in candidates:
        validate_cleanup(root, [relative], tracked)
        runner.action(f"Remove cache {relative}", shutil.rmtree, checked_path(root, relative))


def gib(size):
    return f"{size / 1024**3:.2f} GiB"


def run(runner, mode):
    if mode not in ("report", "check", "clean"):
        raise ValueError(f"unknown cache mode: {mode}")
    if runner.dry_run:
        runner.note("Report allocated build-cache sizes; no directories are scanned in dry-run")
        if mode == "check":
            runner.note(f"Check the advisory Cargo cache limit: {gib(CACHE_LIMIT_BYTES)}")
        elif mode == "clean":
            runner.note("Validate idle builds, tracked files and allowlisted paths, then remove disposable caches")
        return 0
    try:
        root = runner.root
        sizes = {}
        for relative in REPORT_PATHS:
            sizes[relative] = directory_bytes(checked_path(root, relative))
            print(f"{gib(sizes[relative]):>12}  {relative}")
        cargo_total = sum(sizes[name] for name in CARGO_REPORT_PATHS)
        print(f"Known Cargo targets: {gib(cargo_total)}; advisory limit: {gib(CACHE_LIMIT_BYTES)}")
        if cargo_total > CACHE_LIMIT_BYTES:
            print("Above advisory limit; review cache growth before the next full build.")
        candidates = cleanup_paths(root)
        clean_bytes = sum(directory_bytes(root / relative) for relative in candidates)
        print(f"Disposable caches: {gib(clean_bytes)}")
        for relative in candidates:
            print(f"  {relative}")
        if mode == "clean":
            remove_caches(root, candidates, runner)
        else:
            print("Preview only. Use cache clean while builds and QA are idle to remove these caches.")
        return int(mode == "check" and cargo_total > CACHE_LIMIT_BYTES)
    except (OSError, RuntimeError) as error:
        print(f"cache: {error}", file=sys.stderr)
        return ExitCode.USAGE
