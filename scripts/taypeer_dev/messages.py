"""Messages shared by the CLI and its execution boundary."""

DESCRIPTION = "Taypeer development workflows. Relative paths use the repository root."
DRY_RUN_HELP = "show operations without running tools or changing files (before the command)"
COMMAND_NOT_FOUND = "command not found: {command}"
COMMAND_FAILED = "command failed ({code}): {command}"
COMMAND_TIMEOUT = "command timed out: {command}"
INTERRUPTED = "interrupted"
NATIVE_CHECKS = "Native platform checks remain separate from the common project check."
APPVIEW_UNSUPPORTED = "AppView scenarios are supported only on macOS/Linux; skipped."
INSTALL_NODE_TOOLS = "install pnpm {version} and run pnpm install --frozen-lockfile first"
MACOS_REQUIRED = "macOS build/run requires macOS"
LINUX_REQUIRED = "Linux package build/run/check requires Linux"
ERROR = "dev: {error}"
WORKING_DIRECTORY = "Working directory: {root}"
GROUP_HELP = {
    "check": "run an explicit verification profile",
    "build": "build the desktop application or platform package",
    "run": "run the desktop application or platform package",
    "arch": "architecture viewer and formatting",
    "cache": "report or maintain disposable build caches",
    "design": "design build/verify/export/publish/status via its Python API",
    "android": "Android builds, explicit device QA and visual checks",
    "ui": "component appearance comparison with FIG",
    "setup": "explicit one-time platform setup",
    "fixtures": "explicit PUBLIC fixture generation",
    "spike": "isolated research builds; separate workspaces and evidence",
}
PACKAGE_HELP = "restrict to a package; repeatable, default: workspace"
APP_ARGS_HELP = "application arguments after --"
GRADLE_ARGS_HELP = "additional Gradle arguments after --"
POWER_HELP = "absolute prebuilt power_cut executable"
REPLAYER_HELP = "absolute pinned log-writes source directory"

CHECK_HELP = {
    "docs": "Markdown references and checker tests",
    "arch": "LikeC4 formatting, complete model and model references",
    "tools": "Python development workflow tests",
    "rust": "Rust fmt/check/Clippy/tests/Rustdoc, optionally selected packages",
    "desktop": "component matrix, AppView scenarios and headless smoke",
    "fuzz": "fuzz workspace fmt/Clippy/corpus smoke",
    "linux-package": "production Nix package entry points and worker",
    "power-cut": "explicit Linux/root ext4 ACK replay stand",
    "full": "common CI gate including release; Android/FIG/native QA remain separate",
}
