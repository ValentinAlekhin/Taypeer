"""Shared names and settings; platform-specific settings live with their owner."""

from enum import Enum, IntEnum
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
PNPM_VERSION = "10.17.1"
RUST_TOOLCHAIN = "1.97.1"
TERMINATE_GRACE_SECONDS = 5
KILL_GRACE_SECONDS = 1
PYTHON_EXECUTABLE_ENV = "TAYPEER_PYTHON"
INHERIT_PROCESS_GROUP_ENV = "TAYPEER_GRADLE_NATIVE_CALLBACK"
HASH_CHUNK_BYTES = 1024 * 1024
DESKTOP_CRATE = "taypeer"


class ValueEnum(str, Enum):
    def __str__(self):
        return self.value


class BuildProfile(ValueEnum):
    DEBUG = "debug"
    RELEASE = "release"


class HostPlatform(ValueEnum):
    MACOS = "darwin"
    LINUX = "linux"


class CheckProfile(ValueEnum):
    DOCS = "docs"
    ARCH = "arch"
    TOOLS = "tools"
    RUST = "rust"
    DESKTOP = "desktop"
    FUZZ = "fuzz"
    LINUX_PACKAGE = "linux-package"
    POWER_CUT = "power-cut"
    FULL = "full"


class DesktopSuite(ValueEnum):
    ALL = "all"
    COMPONENTS = "components"
    APPVIEW = "appview"
    SMOKE = "smoke"


class CommandGroup(ValueEnum):
    CHECK = "check"
    BUILD = "build"
    RUN = "run"
    ARCH = "arch"
    CACHE = "cache"
    DESIGN = "design"
    ANDROID = "android"
    UI = "ui"
    SETUP = "setup"
    FIXTURES = "fixtures"
    SPIKE = "spike"


class BuildTarget(ValueEnum):
    DESKTOP = "desktop"
    MACOS = "macos"
    LINUX = "linux"
    MACOS_ICON = "macos-icon"


class ExitCode(IntEnum):
    SUCCESS = 0
    FAILURE = 1
    USAGE = 2
    NOT_FOUND = 127
    INTERRUPTED = 130
