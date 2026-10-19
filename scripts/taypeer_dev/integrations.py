"""Load the three existing workflow owners only when their command is selected."""

from functools import lru_cache
import importlib.util
from pathlib import Path
import shlex
import sys

from .runner import TaskError


OWNER_ENTRIES = {
    "design": ("wireframes/scripts/design.py", "run"),
    "android": ("apps/taypeer-android/qa.py", "main"),
    "ui": (".agents/skills/taypeer-ui-testing/scripts/compare-components.py", "main"),
}


@lru_cache(maxsize=len(OWNER_ENTRIES))
def load_owner(root, owner):
    relative, entrypoint = OWNER_ENTRIES[owner]
    path = Path(root) / relative
    name = f"_taypeer_dev_{owner}_owner"
    spec = importlib.util.spec_from_file_location(name, path)
    if spec is None or spec.loader is None:
        raise TaskError(f"cannot load workflow owner: {path}")
    module = importlib.util.module_from_spec(spec)
    previous = sys.modules.get(name)
    sys.modules[name] = module
    try:
        spec.loader.exec_module(module)
    except BaseException:
        if previous is None:
            sys.modules.pop(name, None)
        else:
            sys.modules[name] = previous
        raise
    return getattr(module, entrypoint)


def run_owner(runner, owner, argv):
    if owner not in OWNER_ENTRIES:
        raise TaskError(f"unknown workflow owner: {owner}", exit_code=2)
    arguments = list(argv)
    if arguments[:1] == ["--"]:
        arguments = arguments[1:]
    if owner == "ui" and not arguments:
        arguments = ["--help"]
    runner.note(f"{owner} owner: {shlex.join(arguments)}")
    if runner.dry_run:
        return 0
    suffix = "ui compare" if owner == "ui" else owner
    prog = f"{sys.argv[0]} {suffix}"
    try:
        result = load_owner(runner.root, owner)(arguments, prog=prog)
        return 0 if result is None else int(result)
    except SystemExit as error:
        if error.code is None:
            return 0
        if isinstance(error.code, int):
            return error.code
        print(error.code, file=sys.stderr)
        return 1
