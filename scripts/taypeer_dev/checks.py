"""Explicit verification recipes; platform acceptance remains separate."""

import sys

from . import messages
from .config import CheckProfile, DESKTOP_CRATE, DesktopSuite, HostPlatform, PNPM_VERSION
from .runner import TaskError

RUSTDOC_ENV = {"RUSTDOCFLAGS": "-D warnings"}
FUZZ_MANIFEST = "fuzz/Cargo.toml"
ARCH_SCRIPT_PREFIX = "arch:"
SUPPORTED_DESKTOP_HOSTS = (HostPlatform.MACOS, HostPlatform.LINUX)


def run_pnpm(runner, script):
    dependency = "likec4" if script.startswith(ARCH_SCRIPT_PREFIX) else "markdown-it"
    if not runner.dry_run and not (runner.root / "node_modules" / dependency).exists():
        raise TaskError(messages.INSTALL_NODE_TOOLS.format(version=PNPM_VERSION))
    runner.run(["pnpm", script])


def rust_quality(runner, packages):
    selected = [arg for name in packages for arg in ("-p", name)]
    scope = selected or ["--workspace"]
    runner.run(["cargo", "fmt", *(selected or ["--all"]), "--", "--check"])
    runner.run(["cargo", "check", *scope, "--all-targets", "--all-features", "--locked"])
    runner.run(["cargo", "clippy", *scope, "--all-targets", "--all-features", "--locked", "--", "-D", "warnings"])


def rust_tests(runner, packages):
    others = [arg for name in packages if name != DESKTOP_CRATE for arg in ("-p", name)]
    if not packages or others:
        runner.run(["cargo", "test", *(others or ["--workspace", "--exclude", DESKTOP_CRATE]), "--all-features", "--locked"])
    if not packages or DESKTOP_CRATE in packages:
        runner.run(["cargo", "test", "-p", DESKTOP_CRATE, "--lib", "--all-features", "--locked"])


def rustdoc(runner, packages):
    scope = [arg for name in packages for arg in ("-p", name)] or ["--workspace"]
    runner.run(["cargo", "doc", *scope, "--no-deps", "--locked"], env=RUSTDOC_ENV)


def fuzz(runner):
    runner.run(["cargo", "fmt", "--manifest-path", FUZZ_MANIFEST, "--", "--check"])
    runner.run(["cargo", "clippy", "--manifest-path", FUZZ_MANIFEST, "--locked", "--bins", "--", "-D", "warnings"])
    runner.run(["cargo", "run", "--manifest-path", FUZZ_MANIFEST, "--locked", "--quiet", "--bin", "corpus-smoke"])


def desktop(runner, suite):
    if suite in (DesktopSuite.ALL, DesktopSuite.COMPONENTS):
        runner.run(["cargo", "test", "-p", DESKTOP_CRATE, "--features", "component-rendering", "--test", "components", "--locked"])
    if suite in (DesktopSuite.ALL, DesktopSuite.APPVIEW):
        if sys.platform in SUPPORTED_DESKTOP_HOSTS:
            runner.run(["cargo", "test", "-p", DESKTOP_CRATE, "--features", "ui-test-support", "--test", "ui", "--locked", "--", "--test-threads=1"])
        else:
            runner.note(messages.APPVIEW_UNSUPPORTED)
    if suite in (DesktopSuite.ALL, DesktopSuite.SMOKE):
        runner.run(["cargo", "run", "--locked", "--quiet", "-p", DESKTOP_CRATE, "--features", "ui-test-support", "--", "--smoke-test"])


def tools(runner):
    runner.run([sys.executable, "-m", "unittest", "discover", "-s", "scripts", "-p", "test_*.py"])


def run(runner, profile, packages=(), suite=DesktopSuite.ALL):
    profile = CheckProfile(profile)
    if profile == CheckProfile.DOCS:
        run_pnpm(runner, "docs:check")
    elif profile == CheckProfile.ARCH:
        run_pnpm(runner, "arch:check")
    elif profile == CheckProfile.TOOLS:
        tools(runner)
    elif profile == CheckProfile.RUST:
        packages = list(dict.fromkeys(packages))
        rust_quality(runner, packages)
        rust_tests(runner, packages)
        rustdoc(runner, packages)
    elif profile == CheckProfile.DESKTOP:
        desktop(runner, suite)
    elif profile == CheckProfile.FUZZ:
        fuzz(runner)
    elif profile == CheckProfile.FULL:
        from . import cache

        run_pnpm(runner, "arch:check")
        run_pnpm(runner, "docs:check")
        tools(runner)
        rust_quality(runner, ())
        fuzz(runner)
        rust_tests(runner, ())
        desktop(runner, DesktopSuite.COMPONENTS)
        desktop(runner, DesktopSuite.APPVIEW)
        rustdoc(runner, ())
        runner.run(["cargo", "build", "--workspace", "--release", "--locked"])
        desktop(runner, DesktopSuite.SMOKE)
        cache.run(runner, "report")
        runner.note(messages.NATIVE_CHECKS)
    else:
        raise TaskError(f"platform check needs its explicit inputs: {profile}")
