"""Argument parsing and dispatch to the workflow that owns each operation."""

import argparse
from contextlib import contextmanager
import os
from pathlib import Path
import signal
import sys

from . import checks, messages
from .config import (BuildProfile, BuildTarget, CheckProfile, CommandGroup,
                     DESKTOP_CRATE, DesktopSuite, ExitCode, HostPlatform,
                     INHERIT_PROCESS_GROUP_ENV)
from .runner import Runner, TaskError

ARCH_ACTIONS = ("dev", "build", "format")
CACHE_ACTIONS = ("report", "check", "clean")
ANDROID_NATIVE = "build-native"
ANDROID_HOST_CHECK = "check-host"
ANDROID_QA_ACTIONS = ("doctor", "host", "test", "visual")
SIGNING_SETUP = "macos-signing"
CREATE_CORPUS = "create-corpus"
COMPARE = "compare"
SPIKE_GPUI = "gpui-android"
SPIKE_COMPOSE = "android-compose"
SPIKE_SYNC = "encrypted-sync"
SPIKE_BUILD = "build"
SPIKE_ANDROID_BUILD = "build-android"
DRY_RUN_FLAG = "--dry-run"
ARGUMENT_SEPARATOR = "--"


def tail_arguments(arguments):
    return arguments[1:] if arguments[:1] == [ARGUMENT_SEPARATOR] else arguments


def make_parser():
    parser = argparse.ArgumentParser(description=messages.DESCRIPTION)
    parser.add_argument(DRY_RUN_FLAG, action="store_true", help=messages.DRY_RUN_HELP)
    parser.set_defaults(help_parser=parser)
    groups = parser.add_subparsers(dest="command")
    group_parsers = {}
    for name in CommandGroup:
        group = groups.add_parser(name.value, help=messages.GROUP_HELP[name.value])
        group.set_defaults(help_parser=group)
        group_parsers[name] = group

    profiles = group_parsers[CommandGroup.CHECK].add_subparsers(dest="profile")
    for name in CheckProfile:
        item = profiles.add_parser(name.value, help=messages.CHECK_HELP[name.value])
        if name == CheckProfile.RUST:
            item.add_argument("--package", action="append", default=[], metavar="NAME", help=messages.PACKAGE_HELP)
        elif name == CheckProfile.DESKTOP:
            item.add_argument("--suite", choices=list(DesktopSuite), default=DesktopSuite.ALL)
        elif name == CheckProfile.LINUX_PACKAGE:
            item.add_argument("path", type=Path, nargs="?", default=Path("result"))
        elif name == CheckProfile.POWER_CUT:
            item.add_argument("--helper", type=Path, required=True, help=messages.POWER_HELP)
            item.add_argument("--log-writes-source", type=Path, required=True, help=messages.REPLAYER_HELP)

    for name in (CommandGroup.BUILD, CommandGroup.RUN):
        targets = group_parsers[name].add_subparsers(dest="target")
        for target in BuildTarget:
            if name == CommandGroup.RUN and target == BuildTarget.MACOS_ICON:
                continue
            item = targets.add_parser(target.value)
            if name == CommandGroup.BUILD and target in (BuildTarget.DESKTOP, BuildTarget.MACOS):
                item.add_argument("--release", action="store_true")
            elif name == CommandGroup.RUN and target != BuildTarget.MACOS:
                item.add_argument("arguments", nargs=argparse.REMAINDER, help=messages.APP_ARGS_HELP)

    for name, choices in ((CommandGroup.ARCH, ARCH_ACTIONS), (CommandGroup.CACHE, CACHE_ACTIONS)):
        actions = group_parsers[name].add_subparsers(dest="action")
        for action in choices:
            actions.add_parser(action)

    actions = group_parsers[CommandGroup.ANDROID].add_subparsers(dest="action")
    native = actions.add_parser(ANDROID_NATIVE)
    native.add_argument("variant", choices=list(BuildProfile))
    host = actions.add_parser(ANDROID_HOST_CHECK)
    host.add_argument("arguments", nargs=argparse.REMAINDER, help=messages.GRADLE_ARGS_HELP)
    for name in ANDROID_QA_ACTIONS:
        actions.add_parser(name, add_help=False)
    group_parsers[CommandGroup.UI].add_subparsers(dest="action").add_parser(COMPARE, add_help=False)
    group_parsers[CommandGroup.SETUP].add_subparsers(dest="action").add_parser(SIGNING_SETUP)
    corpus = group_parsers[CommandGroup.FIXTURES].add_subparsers(dest="action").add_parser(CREATE_CORPUS)
    corpus.add_argument("output", type=Path)
    spikes = group_parsers[CommandGroup.SPIKE].add_subparsers(dest="spike")
    for name in (SPIKE_GPUI, SPIKE_COMPOSE, SPIKE_SYNC):
        group = spikes.add_parser(name)
        group.set_defaults(help_parser=group)
        action = SPIKE_ANDROID_BUILD if name == SPIKE_SYNC else SPIKE_BUILD
        item = group.add_subparsers(dest="action").add_parser(action)
        if name == SPIKE_COMPOSE:
            item.add_argument("arguments", nargs=argparse.REMAINDER, help=messages.GRADLE_ARGS_HELP)
    return parser


def owner_request(argv):
    if len(argv) > 1 and argv[0] == CommandGroup.DESIGN:
        return "design", tail_arguments(argv[1:])
    if len(argv) > 1 and argv[0] == CommandGroup.ANDROID and argv[1] in ANDROID_QA_ACTIONS:
        return "android", tail_arguments(argv[1:])
    if argv[:2] == [CommandGroup.UI, COMPARE]:
        return "ui", tail_arguments(argv[2:]) or ["--help"]
    return None


def dispatch(runner, args):
    command = CommandGroup(args.command)
    if command == CommandGroup.CHECK:
        if args.profile == CheckProfile.LINUX_PACKAGE:
            from . import linux
            return linux.check_package(runner, args.path)
        if args.profile == CheckProfile.POWER_CUT:
            from . import power_cut
            return power_cut.check(runner, args.helper, args.log_writes_source)
        return checks.run(runner, args.profile, getattr(args, "package", ()), getattr(args, "suite", DesktopSuite.ALL))
    if command == CommandGroup.BUILD:
        if args.target == BuildTarget.DESKTOP:
            runner.run(["cargo", "build", "--locked", "-p", DESKTOP_CRATE, *(["--release"] if args.release else [])])
        elif args.target in (BuildTarget.MACOS, BuildTarget.MACOS_ICON):
            from . import macos
            if args.target == BuildTarget.MACOS:
                return macos.build(runner, release=args.release)
            return macos.build_icon(runner)
        else:
            runner.run(["nix", "build", "path:.#taypeer"])
    elif command == CommandGroup.RUN:
        tail = tail_arguments(getattr(args, "arguments", []))
        if args.target == BuildTarget.DESKTOP:
            runner.run(["cargo", "run", "--locked", "-p", DESKTOP_CRATE, "--", *tail])
        elif args.target == BuildTarget.MACOS:
            runner.run(["/usr/bin/open", "-n", "target/Taypeer.app"])
        else:
            runner.run(["nix", "run", "path:.#", "--", *tail])
    elif command == CommandGroup.ARCH:
        checks.run_pnpm(runner, f"arch:{args.action}")
    elif command == CommandGroup.CACHE:
        from . import cache
        return cache.run(runner, args.action)
    elif command == CommandGroup.ANDROID:
        from . import android
        if args.action == ANDROID_NATIVE:
            return android.build_native(runner, args.variant)
        return android.check_host(runner, tail_arguments(args.arguments))
    elif command == CommandGroup.SETUP:
        from . import macos
        return macos.setup_signing(runner)
    elif command == CommandGroup.FIXTURES:
        from . import fixtures
        return fixtures.create_corpus(runner, args.output)
    elif command == CommandGroup.SPIKE:
        from . import spikes
        if args.spike == SPIKE_GPUI:
            return spikes.build_gpui(runner)
        if args.spike == SPIKE_COMPOSE:
            return spikes.build_compose(runner, tail_arguments(args.arguments))
        return spikes.build_encrypted_sync_android(runner)
    return ExitCode.SUCCESS


@contextmanager
def interruption_signals():
    def interrupt(signum, frame):
        raise TaskError(messages.INTERRUPTED, 128 + signum)

    previous = {}
    try:
        for name in ("SIGHUP", "SIGTERM"):
            if hasattr(signal, name):
                signum = getattr(signal, name)
                previous[signum] = signal.signal(signum, interrupt)
        yield
    finally:
        for signum, handler in previous.items():
            signal.signal(signum, handler)


def main(argv=None):
    parser = make_parser()
    argv = list(sys.argv[1:] if argv is None else argv)
    dry_run = argv[:1] == [DRY_RUN_FLAG]
    request = owner_request(argv[1:] if dry_run else argv)
    try:
        with interruption_signals():
            if request:
                from . import integrations
                runner = Runner(dry_run=dry_run)
                if dry_run:
                    runner.note(messages.WORKING_DIRECTORY.format(root=runner.root))
                return integrations.run_owner(runner, *request)
            args = parser.parse_args(argv)
            selected = getattr(args, "profile", getattr(args, "target", getattr(args, "action", None)))
            if args.command is None or selected is None:
                args.help_parser.print_help()
                return ExitCode.SUCCESS
            if not args.dry_run:
                target = getattr(args, "target", None)
                if target in (BuildTarget.MACOS, BuildTarget.MACOS_ICON) and sys.platform != HostPlatform.MACOS:
                    parser.error(messages.MACOS_REQUIRED)
                if (target == BuildTarget.LINUX or getattr(args, "profile", None) == CheckProfile.LINUX_PACKAGE) and sys.platform != HostPlatform.LINUX:
                    parser.error(messages.LINUX_REQUIRED)
            inherit = (args.command == CommandGroup.ANDROID and args.action == ANDROID_NATIVE
                       and os.environ.get(INHERIT_PROCESS_GROUP_ENV) == "1")
            runner = Runner(dry_run=args.dry_run, inherit_process_group=inherit)
            if args.dry_run:
                runner.note(messages.WORKING_DIRECTORY.format(root=runner.root))
            result = dispatch(runner, args)
            return ExitCode.SUCCESS if result is None else int(result)
    except TaskError as error:
        print(messages.ERROR.format(error=error), file=sys.stderr)
        return error.exit_code
    except KeyboardInterrupt:
        print(messages.ERROR.format(error=messages.INTERRUPTED), file=sys.stderr)
        return ExitCode.INTERRUPTED
    except OSError as error:
        print(messages.ERROR.format(error=error), file=sys.stderr)
        return ExitCode.FAILURE
