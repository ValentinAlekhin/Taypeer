#!/usr/bin/env python3
"""Taypeer development commands. Relative paths are resolved from the repository root."""

import argparse
from dataclasses import dataclass, field
import os
from pathlib import Path
import shlex
import shutil
import subprocess
import sys


ROOT = Path(__file__).resolve().parents[1]


@dataclass
class Command:
    args: list[str]
    env: dict[str, str] = field(default_factory=dict)


def python(script, *args):
    return Command([sys.executable, script, *args])


def rust_quality(packages):
    selected = [arg for name in packages for arg in ("-p", name)]
    scope = selected or ["--workspace"]
    return [
        Command(["cargo", "fmt", *(selected or ["--all"]), "--", "--check"]),
        Command(["cargo", "check", *scope, "--all-targets", "--all-features", "--locked"]),
        Command(["cargo", "clippy", *scope, "--all-targets", "--all-features", "--locked", "--", "-D", "warnings"]),
    ]


def rust_tests(packages):
    commands = []
    others = [arg for name in packages if name != "taypeer" for arg in ("-p", name)]
    if not packages or others:
        scope = others or ["--workspace", "--exclude", "taypeer"]
        commands.append(Command(["cargo", "test", *scope, "--all-features", "--locked"]))
    # The app has separate custom component/AppView harnesses; do not run them here.
    if not packages or "taypeer" in packages:
        commands.append(Command(["cargo", "test", "-p", "taypeer", "--lib", "--all-features", "--locked"]))
    return commands


def rustdoc(packages):
    scope = [arg for name in packages for arg in ("-p", name)] or ["--workspace"]
    return Command(["cargo", "doc", *scope, "--no-deps", "--locked"], {"RUSTDOCFLAGS": "-D warnings"})


def fuzz_checks():
    return [
        Command(["cargo", "fmt", "--manifest-path", "fuzz/Cargo.toml", "--", "--check"]),
        Command(["cargo", "clippy", "--manifest-path", "fuzz/Cargo.toml", "--locked", "--bins", "--", "-D", "warnings"]),
        Command(["cargo", "run", "--manifest-path", "fuzz/Cargo.toml", "--locked", "--quiet", "--bin", "corpus-smoke"]),
    ]


def desktop_checks(suite):
    commands = []
    if suite in ("all", "components"):
        commands.append(Command(["cargo", "test", "-p", "taypeer", "--features", "component-rendering", "--test", "components", "--locked"]))
    if suite in ("all", "appview") and sys.platform in ("darwin", "linux"):
        commands.append(Command(["cargo", "test", "-p", "taypeer", "--features", "ui-test-support", "--test", "ui", "--locked", "--", "--test-threads=1"]))
    if suite in ("all", "smoke"):
        commands.append(Command(["cargo", "run", "--locked", "--quiet", "-p", "taypeer", "--features", "ui-test-support", "--", "--smoke-test"]))
    return commands


def check_commands(args):
    docs = Command(["pnpm", "docs:check"])
    arch = Command(["pnpm", "arch:check"])
    tools = python("-m", "unittest", "discover", "-s", "scripts", "-p", "test_*.py")
    profile = args.profile
    if profile in ("docs", "arch", "tools"):
        return [{"docs": docs, "arch": arch, "tools": tools}[profile]]
    if profile == "rust":
        packages = list(dict.fromkeys(args.package))
        return [*rust_quality(packages), *rust_tests(packages), rustdoc(packages)]
    if profile == "desktop":
        return desktop_checks(args.suite)
    if profile == "fuzz":
        return fuzz_checks()
    if profile == "linux-package":
        return [Command(["sh", "scripts/check-linux-package.sh", args.path])]
    if profile == "full":
        # Keep the original check.sh ordering and its distinct app test harnesses.
        return [
            arch, docs, tools, *rust_quality([]), *fuzz_checks(), *rust_tests([]),
            *desktop_checks("components"), *desktop_checks("appview"), rustdoc([]),
            Command(["cargo", "build", "--workspace", "--release", "--locked"]),
            *desktop_checks("smoke"), python("scripts/build-cache.py"),
        ]
    raise ValueError(f"unknown check profile: {profile}")


def command_plan(args):
    if args.command == "check":
        return check_commands(args)
    if args.command == "build":
        if args.target == "desktop":
            return [Command(["cargo", "build", "--locked", "-p", "taypeer", *(["--release"] if args.release else [])])]
        if args.target == "macos":
            return [Command(["sh", "scripts/build-macos.sh"])]
        return [Command(["nix", "build", "path:.#taypeer"])]
    if args.command == "run":
        tail = getattr(args, "arguments", [])
        if tail[:1] == ["--"]:
            tail = tail[1:]
        if args.target == "desktop":
            return [Command(["cargo", "run", "--locked", "-p", "taypeer", "--", *tail])]
        if args.target == "macos":
            return [Command(["/usr/bin/open", "-n", "target/Taypeer.app"])]
        return [Command(["nix", "run", "path:.#", "--", *tail])]
    if args.command == "arch":
        return [Command(["pnpm", f"arch:{args.action}"])]
    if args.command == "cache":
        flag = {"report": [], "check": ["--check"], "clean": ["--clean"]}[args.action]
        return [python("scripts/build-cache.py", *flag)]
    raise ValueError(f"unknown command: {args.command}")


def make_parser():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--dry-run", action="store_true", help="print commands without running them (before the command)")
    parser.set_defaults(help_parser=parser)
    groups = parser.add_subparsers(dest="command")
    check = groups.add_parser("check", help="run an explicit verification profile")
    check.set_defaults(help_parser=check)
    profiles = check.add_subparsers(dest="profile")
    for name, description in {
        "docs": "Markdown links and checker tests; no LikeC4 or Rust",
        "arch": "LikeC4 formatting, complete model and model references",
        "tools": "root Python tooling tests",
        "rust": "Rust fmt/check/Clippy/tests/Rustdoc; no desktop harnesses or fuzz",
        "desktop": "component matrix, AppView scenarios and/or headless smoke",
        "fuzz": "fuzz workspace fmt/Clippy/corpus smoke",
        "linux-package": "production Nix package entry points and worker",
        "full": "common CI gate including release; Android and FIG remain separate",
    }.items():
        item = profiles.add_parser(name, help=description, description=description)
        if name == "rust":
            item.add_argument("--package", action="append", default=[], metavar="NAME", help="restrict to a package; repeatable, default: workspace")
        elif name == "desktop":
            item.add_argument("--suite", choices=("all", "components", "appview", "smoke"), default="all")
        elif name == "linux-package":
            item.add_argument("path", nargs="?", default="result")
    for name in ("build", "run"):
        group = groups.add_parser(name, help=f"{name} the desktop application or platform package")
        group.set_defaults(help_parser=group)
        targets = group.add_subparsers(dest="target")
        for target in ("desktop", "macos", "linux"):
            item = targets.add_parser(target)
            if name == "build" and target == "desktop":
                item.add_argument("--release", action="store_true")
            if name == "run" and target != "macos":
                item.add_argument("arguments", nargs=argparse.REMAINDER, help="application arguments after --")
    for name, choices in (("arch", ("dev", "build", "format")), ("cache", ("report", "check", "clean"))):
        group = groups.add_parser(name, help=f"{name} maintenance commands")
        group.set_defaults(help_parser=group)
        actions = group.add_subparsers(dest="action")
        for action in choices:
            actions.add_parser(action)
    for name, description in (
        ("design", "forward build/verify/export/publish/status to the design owner"),
        ("android", "forward doctor/host/test/visual to Android QA"),
    ):
        group = groups.add_parser(name, description=f"{description}. Arguments and --help are forwarded unchanged.", help=description)
        group.set_defaults(help_parser=group, action=None)
    ui = groups.add_parser("ui", help="visual comparison with FIG")
    ui.set_defaults(help_parser=ui)
    ui.add_subparsers(dest="action").add_parser("compare", help="forward arguments to the component comparison owner")
    return parser


def forwarded_command(argv):
    if argv[:1] in (["design"], ["android"]) and len(argv) > 1:
        script = "wireframes/scripts/design.py" if argv[0] == "design" else "apps/taypeer-android/qa.py"
        tail = argv[1:]
    elif argv[:2] == ["ui", "compare"]:
        script = ".agents/skills/taypeer-ui-testing/scripts/compare-components.py"
        tail = argv[2:] or ["--help"]
    else:
        return None
    if tail[:1] == ["--"]:
        tail = tail[1:]
    return python(script, *tail)


def execute(commands, dry_run):
    if dry_run:
        print(f"Working directory: {ROOT}")
    for command in commands:
        prefix = " ".join(f"{key}={shlex.quote(value)}" for key, value in command.env.items())
        print(f"+ {prefix + ' ' if prefix else ''}{shlex.join(command.args)}", flush=True)
        if dry_run:
            continue
        if shutil.which(command.args[0]) is None:
            print(f"dev: command not found: {command.args[0]}", file=sys.stderr)
            return 127
        if command.args[:1] == ["pnpm"]:
            dependency = "likec4" if command.args[1].startswith("arch:") else "markdown-it"
            if not (ROOT / "node_modules" / dependency).exists():
                print("dev: install pnpm 10.17.1 and run pnpm install --frozen-lockfile first", file=sys.stderr)
                return 1
        result = subprocess.run(command.args, cwd=ROOT, env={**os.environ, **command.env})
        if result.returncode:
            return result.returncode if result.returncode > 0 else 128 - result.returncode
    return 0


def main(argv=None):
    parser = make_parser()
    argv = list(sys.argv[1:] if argv is None else argv)
    # Owner parsers remain authoritative, including their nested --help and flags.
    dry_run = argv[:1] == ["--dry-run"]
    forwarded = forwarded_command(argv[1:] if dry_run else argv)
    try:
        if forwarded:
            return execute([forwarded], dry_run)
        args = parser.parse_args(argv)
        selected = getattr(args, "profile", getattr(args, "target", getattr(args, "action", None)))
        if args.command is None or selected is None:
            args.help_parser.print_help()
            return 0
        if not args.dry_run:
            target = getattr(args, "target", None)
            if target == "macos" and sys.platform != "darwin":
                parser.error("macos build/run requires macOS")
            if (target == "linux" or getattr(args, "profile", None) == "linux-package") and sys.platform != "linux":
                parser.error("Linux package build/run/check requires Linux")
        if args.command == "check" and (
            args.profile == "full" or args.profile == "desktop" and args.suite in ("all", "appview")
        ) and sys.platform not in ("darwin", "linux"):
            print("AppView scenarios are supported only on macOS/Linux; skipped.")
        result = execute(command_plan(args), args.dry_run)
        if not result and args.command == "check" and args.profile == "full":
            print("Native platform checks remain separate from the common project check.")
        return result
    except KeyboardInterrupt:
        print("dev: interrupted", file=sys.stderr)
        return 130
    except OSError as error:
        print(f"dev: {error}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    sys.exit(main())
