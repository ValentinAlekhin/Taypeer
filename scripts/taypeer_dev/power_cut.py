"""Linux/ext4 durable-ACK replay using only private, fixed-size loopfiles."""

from contextlib import contextmanager
from dataclasses import dataclass
import hashlib
import os
from pathlib import Path
import platform
import shutil
import signal
import stat
import subprocess
import tempfile

from .config import ExitCode
from .runner import TaskError


LOG_WRITES_REVISION = "7b70d8a6863c5de30933d42a7672d35d01d2dc6c"
SOURCE_HASHES = {
    "log-writes.c": "5b26d1a912ba3570057d273f8dc8e63c23e3c6febc2028c383668e1654b61406",
    "log-writes.h": "74deb4e1ea8e243178c375be0aa8468c1a0c70d1014a452b443e67ff0161906b",
    "replay-log.c": "3fa8581788ba60ac3ec1b845c64f000bb9051ebfc5a9fd26d62b6913ae62bd4b",
}
REQUIRED_TOOLS = ("dmsetup", "losetup", "mkfs.ext4", "mount", "umount", "mountpoint", "blockdev", "git", "cc")
CONTROL_DEVICES = ("/dev/mapper/control", "/dev/loop-control")
IMAGE_BYTES = 128 * 1024**2
LOG_BYTES = 256 * 1024**2
STEP_TIMEOUT = 120
CLEANUP_TIMEOUT = 30
COPY_CHUNK_BYTES = 1024 * 1024
PHASES = ("create", "replace")
VOLATILE_TAIL = "PUBLIC discarded tail\n"
PASS_MESSAGE = "PASS: ext4 create/replace ACK replay baseline (2 cuts, fresh image/process each)"
LIMITATIONS = "Not covered: intermediate/no-ACK cuts, anchors, credentials, drafts, platform hardware"


@dataclass
class Resources:
    work: Path
    name: str
    data: str = ""
    log: str = ""
    replay: str = ""
    mapped: bool = False


def _fail(message):
    raise TaskError(f"power-cut: {message}", exit_code=ExitCode.USAGE)


def _sha256(path):
    digest = hashlib.sha256()
    with path.open("rb") as stream:
        for chunk in iter(lambda: stream.read(COPY_CHUNK_BYTES), b""):
            digest.update(chunk)
    return digest.hexdigest()


def _truncate(path, size):
    with path.open("wb") as stream:
        stream.truncate(size)


def _sparse_copy(source, destination):
    with source.open("rb") as original, destination.open("wb") as copied:
        for chunk in iter(lambda: original.read(COPY_CHUNK_BYTES), b""):
            if chunk == bytes(len(chunk)):
                copied.seek(len(chunk), os.SEEK_CUR)
            else:
                copied.write(chunk)
        copied.truncate(original.tell())


def _verify_sources(directory):
    for name, expected in SOURCE_HASHES.items():
        if _sha256(directory / name) != expected:
            _fail(f"source checksum mismatch: {name}")


@contextmanager
def _termination_signals():
    signals = (signal.SIGHUP, signal.SIGINT, signal.SIGTERM)
    previous = {number: signal.getsignal(number) for number in signals}

    def interrupted(number, _frame):
        raise TaskError("power-cut: interrupted", exit_code=128 + number)

    try:
        for number in signals:
            signal.signal(number, interrupted)
        yield
    finally:
        for number, handler in previous.items():
            signal.signal(number, handler)


def _preflight(runner, helper, source, name):
    if platform.system() != "Linux":
        _fail("requires Linux with dm-log-writes")
    if os.geteuid() != 0:
        _fail("requires root for private loop devices and mounts")
    if not helper.is_absolute() or not source.is_absolute():
        _fail("helper and log-writes source paths must be absolute")
    if not helper.is_file() or not os.access(helper, os.X_OK):
        _fail("build the storage power_cut example first")
    for tool in REQUIRED_TOOLS:
        if shutil.which(tool, path=runner.env.get("PATH")) is None:
            _fail(f"missing tool: {tool}")
    for device in CONTROL_DEVICES:
        if not Path(device).exists() or not stat.S_ISCHR(Path(device).stat().st_mode):
            _fail("missing device-mapper/loop control devices")
    targets = runner.run(["dmsetup", "targets"], capture_output=True).stdout
    if not any(row.split()[:1] == ["log-writes"] for row in targets.splitlines()):
        _fail("dm-log-writes target unavailable")
    runner.run(["losetup", "--find"], capture_output=True)
    revision = runner.run([
        "git", "-c", f"safe.directory={source}", "-C", str(source), "rev-parse", "HEAD",
    ], capture_output=True).stdout.strip()
    if revision != LOG_WRITES_REVISION:
        _fail(f"log-writes must be checked out at {LOG_WRITES_REVISION}")
    existing = runner.run(["dmsetup", "info", name], capture_output=True, allowed_codes=(0, 1))
    if existing.returncode == 0:
        _fail(f"mapper already exists: {name}")


def _cleanup(runner, resources):
    """Try every detach before deleting files; an expired run must still clean up."""
    previous_deadline = runner.deadline
    runner.deadline = None
    signals = (signal.SIGHUP, signal.SIGINT, signal.SIGTERM)
    previous_handlers = {number: signal.getsignal(number) for number in signals}
    failures = []

    def attempt(args, **kwargs):
        try:
            return runner.run(args, timeout=CLEANUP_TIMEOUT, **kwargs)
        except (TaskError, OSError, subprocess.SubprocessError) as error:
            failures.append(str(error))
            return None

    try:
        for number in signals:
            signal.signal(number, signal.SIG_IGN)
        mounted = attempt(["mountpoint", "-q", str(resources.work / "mount")], allowed_codes=(0, 1), capture_output=True)
        if mounted is not None and mounted.returncode == 0:
            attempt(["umount", str(resources.work / "mount")])
        if resources.mapped:
            attempt(["dmsetup", "remove", resources.name])
        for device in (resources.replay, resources.log, resources.data):
            if device:
                attempt(["losetup", "-d", device])
        if not failures:
            try:
                shutil.rmtree(resources.work)
            except OSError as error:
                failures.append(str(error))
    finally:
        runner.deadline = previous_deadline
        for number, handler in previous_handlers.items():
            signal.signal(number, handler)
    if failures:
        _fail(f"cleanup incomplete; retained private files at {resources.work}: {'; '.join(failures)}")


def _exercise(runner, resources, helper, source):
    work = resources.work
    mount = work / "mount"
    tool = work / "tool"
    for directory in (mount, work / "oracle", tool):
        runner.action(f"Create {directory}", directory.mkdir)
    runner.action("Copy the built public helper into the private workspace", shutil.copy2, helper, work / "power_cut")
    helper = work / "power_cut"
    if not runner.dry_run:
        kernel = os.uname()
        runner.note(f"Kernel: {kernel.sysname} {kernel.release} {kernel.version} {kernel.machine}")
        runner.note(f"{_sha256(helper)}  {helper}")
    for name in SOURCE_HASHES:
        runner.action(f"Copy pinned replayer source {name}", shutil.copyfile, source / name, tool / name)
    runner.action("Verify all pinned replayer source SHA-256 values", _verify_sources, tool)
    runner.run(["cc", "-D_GNU_SOURCE", "-O2", "-o", str(tool / "replay-log"), str(tool / "replay-log.c"), str(tool / "log-writes.c")])
    base, data, log = (work / name for name in ("base.img", "data.img", "log.img"))
    runner.action(f"Create fixed {IMAGE_BYTES}-byte base image", _truncate, base, IMAGE_BYTES)
    runner.run(["mkfs.ext4", "-q", "-F", "-E", "lazy_itable_init=0,lazy_journal_init=0,nodiscard", str(base)])
    runner.action("Make a sparse copy of the base image", _sparse_copy, base, data)
    runner.action(f"Create fixed {LOG_BYTES}-byte log image", _truncate, log, LOG_BYTES)
    result = runner.run(["losetup", "--find", "--show", str(data)], capture_output=True)
    resources.data = "<private-data-loop>" if runner.dry_run else result.stdout.strip()
    result = runner.run(["losetup", "--find", "--show", str(log)], capture_output=True)
    resources.log = "<private-log-loop>" if runner.dry_run else result.stdout.strip()
    result = runner.run(["blockdev", "--getsz", resources.data], capture_output=True)
    sectors = "<data-sectors>" if runner.dry_run else result.stdout.strip()
    runner.run(["dmsetup", "create", resources.name, "--table", f"0 {sectors} log-writes {resources.data} {resources.log}"])
    resources.mapped = True
    runner.run(["mount", "-t", "ext4", "-o", "nodiscard,noatime", f"/dev/mapper/{resources.name}", str(mount)])
    for phase in PHASES:
        runner.run([str(helper), phase, str(mount), str(work / "oracle" / f"{phase}.json")], timeout=STEP_TIMEOUT)
        runner.run(["dmsetup", "message", resources.name, "0", "mark", f"{phase}-ack"])
    runner.action("Write the post-ACK tail that must not survive replay", (mount / "volatile-tail").write_text, VOLATILE_TAIL, encoding="utf-8")
    runner.run(["umount", str(mount)])
    runner.run(["dmsetup", "remove", resources.name])
    resources.mapped = False
    for phase in PHASES:
        replay = work / "replay.img"
        runner.action("Create a fresh sparse replay image", _sparse_copy, base, replay)
        result = runner.run(["losetup", "--find", "--show", str(replay)], capture_output=True)
        resources.replay = "<private-replay-loop>" if runner.dry_run else result.stdout.strip()
        runner.run([str(tool / "replay-log"), "--log", resources.log, "--find", "--end-mark", f"{phase}-ack"], capture_output=True)
        runner.run([str(tool / "replay-log"), "--log", resources.log, "--replay", resources.replay, "--end-mark", f"{phase}-ack"], timeout=STEP_TIMEOUT)
        runner.run(["mount", "-t", "ext4", "-o", "nodiscard,noatime", resources.replay, str(mount)])
        if not runner.dry_run and (mount / "volatile-tail").exists():
            _fail("post-ACK tail leaked into replay")
        runner.run([str(helper), "verify", str(mount), str(work / "oracle" / f"{phase}.json")], timeout=STEP_TIMEOUT)
        runner.run(["umount", str(mount)])
        runner.run(["losetup", "-d", resources.replay])
        resources.replay = ""


def check(runner, helper, source):
    helper, source = Path(helper), Path(source)
    name = f"taypeer-powercut-{os.getpid()}"
    if runner.dry_run:
        runner.note("Require Linux/root, dm-log-writes, loop allocation, pinned replayer sources and absolute helper/source paths")
        runner.note("Use only private fixed-size loopfiles: 128 MiB base/data/replay + 256 MiB log (640 MiB logical)")
        _exercise(runner, Resources(Path("/tmp/taypeer-powercut.<private>"), name), helper, source)
        runner.note("Always unmount, remove the private mapper and detach owned loops; retain private files if cleanup fails")
        return
    try:
        _preflight(runner, helper, source, name)
    except TaskError as error:
        raise TaskError(str(error), exit_code=ExitCode.USAGE) from error
    with _termination_signals():
        resources = Resources(Path(tempfile.mkdtemp(prefix="taypeer-powercut.", dir="/tmp")), name)
        try:
            _exercise(runner, resources, helper, source)
        finally:
            _cleanup(runner, resources)
    runner.note(PASS_MESSAGE)
    runner.note(LIMITATIONS)
