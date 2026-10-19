"""Checks against the installed production Linux package."""

import os
from pathlib import Path

from .runner import TaskError


MALFORMED_FRAME = "PUBLIC malformed worker frame\n"
WORKER_REJECTION = 1
SMOKE_REJECTION = 2
DESKTOP_FILE = "share/applications/io.taypeer.Taypeer.desktop"
OBSOLETE_BINARIES = ("taypeer-cli", "taypeer-ui-worker")


def _validate_package(package):
    executable = package / "bin/taypeer"
    if not executable.is_file() or not os.access(executable, os.X_OK):
        raise TaskError(f"Missing executable: {executable}")
    for name in OBSOLETE_BINARIES:
        if (package / "bin" / name).exists():
            raise TaskError(f"Obsolete executable in production package: {name}")
    if not (package / DESKTOP_FILE).is_file():
        raise TaskError(f"Missing desktop integration: {package / DESKTOP_FILE}")


def check_package(runner, path):
    package = Path(path)
    if not package.is_absolute():
        package = runner.root / package
    runner.action("Validate production package entry points and desktop integration", _validate_package, package)
    executable = str(package / "bin/taypeer")
    worker = runner.run([executable, "__worker"], input=MALFORMED_FRAME, capture_output=True, allowed_codes=(0, WORKER_REJECTION))
    if not runner.dry_run and worker.returncode != WORKER_REJECTION:
        raise TaskError("Packaged worker did not reject malformed IPC through its runtime")
    smoke = runner.run([executable, "--smoke-test"], capture_output=True, allowed_codes=(0, 1, SMOKE_REJECTION))
    if not runner.dry_run and smoke.returncode != SMOKE_REJECTION:
        raise TaskError("Production package did not reject the public demo launch mode")
    if not runner.dry_run:
        runner.note("Linux package: entry points, desktop integration and production worker verified")
