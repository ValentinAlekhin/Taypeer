"""Execution boundary for processes and filesystem actions."""

import os
from pathlib import Path
import shlex
import shutil
import signal
import subprocess
import sys
import time

from .config import ExitCode, KILL_GRACE_SECONDS, ROOT, TERMINATE_GRACE_SECONDS
from . import messages


class TaskError(RuntimeError):
    def __init__(self, message, exit_code=ExitCode.FAILURE):
        super().__init__(message)
        self.exit_code = int(exit_code)


def exit_status(returncode):
    return returncode if returncode >= 0 else 128 - returncode


class Runner:
    def __init__(self, dry_run=False, root=ROOT, env=None, deadline=None, log=None,
                 inherit_process_group=False):
        self.dry_run = dry_run
        self.root = Path(root).resolve()
        self.env = dict(os.environ if env is None else env)
        self.deadline = deadline
        self.log = Path(log) if log is not None else None
        self.inherit_process_group = inherit_process_group

    def note(self, message):
        print(message, flush=True)
        if self.log is not None and not self.dry_run:
            with self.log.open("a", encoding="utf-8") as stream:
                stream.write(message + "\n")

    def action(self, description, operation, *args, **kwargs):
        self.note(f"+ {description}")
        if not self.dry_run:
            return operation(*args, **kwargs)
        return None

    def _stop(self, process):
        grouped = os.name == "posix" and not self.inherit_process_group

        def send(force=False):
            try:
                if grouped:
                    os.killpg(process.pid, signal.SIGKILL if force else signal.SIGTERM)
                elif process.poll() is None:
                    process.kill() if force else process.terminate()
            except ProcessLookupError:
                pass

        send()
        try:
            return process.communicate(timeout=TERMINATE_GRACE_SECONDS)
        except subprocess.TimeoutExpired:
            send(force=True)
            try:
                return process.communicate(timeout=KILL_GRACE_SECONDS)
            except subprocess.TimeoutExpired as error:
                # A daemon outside the owned group may keep inherited pipes open.
                for pipe in (process.stdin, process.stdout, process.stderr):
                    if pipe is not None:
                        try:
                            pipe.close()
                        except OSError:
                            pass
                try:
                    process.wait(timeout=KILL_GRACE_SECONDS)
                except subprocess.TimeoutExpired:
                    pass
                return error.output, error.stderr
        finally:
            # The leader may exit before descendants that inherited its pipes.
            if grouped:
                send(force=True)

    def run(self, args, *, cwd=None, env=None, input=None, capture_output=False,
            allowed_codes=(0,), text=True, stdout=None, timeout=None):
        args = [os.fspath(value) for value in args]
        overrides = env or {}
        environment = {**self.env, **overrides}
        shown_env = " ".join(f"{key}={shlex.quote(value)}" for key, value in overrides.items()
                             if key == "RUSTDOCFLAGS")
        self.note(f"+ {shown_env + ' ' if shown_env else ''}{shlex.join(args)}")
        if self.dry_run:
            empty = "" if text else b""
            return subprocess.CompletedProcess(args, ExitCode.SUCCESS, empty, empty)
        if shutil.which(args[0], path=environment.get("PATH")) is None:
            raise TaskError(messages.COMMAND_NOT_FOUND.format(command=args[0]), ExitCode.NOT_FOUND)
        if self.deadline is not None:
            remaining = self.deadline - time.monotonic()
            timeout = remaining if timeout is None else min(timeout, remaining)
        if timeout is not None and timeout <= 0:
            raise TaskError(messages.COMMAND_TIMEOUT.format(command=args[0]))
        captured = capture_output or self.log is not None
        process = subprocess.Popen(
            args, cwd=self.root if cwd is None else cwd, env=environment,
            stdin=subprocess.PIPE if input is not None else None,
            stdout=subprocess.PIPE if captured and stdout is None else stdout,
            stderr=subprocess.PIPE if captured else None,
            text=text, start_new_session=os.name == "posix" and not self.inherit_process_group,
        )
        try:
            output, errors = process.communicate(input=input, timeout=timeout)
        except subprocess.TimeoutExpired:
            output, errors = self._stop(process)
            self._append_output(output, errors)
            raise TaskError(messages.COMMAND_TIMEOUT.format(command=args[0])) from None
        except BaseException:
            output, errors = self._stop(process)
            self._append_output(output, errors)
            raise
        self._append_output(output, errors)
        result = subprocess.CompletedProcess(args, process.returncode, output, errors)
        if process.returncode not in allowed_codes:
            if captured and self.log is None:
                for content, stream in ((output, sys.stdout), (errors, sys.stderr)):
                    if content:
                        stream.write(content if isinstance(content, str) else content.decode(errors="replace"))
            raise TaskError(messages.COMMAND_FAILED.format(code=process.returncode, command=args[0]),
                            exit_status(process.returncode) or ExitCode.FAILURE)
        return result

    def _append_output(self, output, errors):
        if self.log is not None:
            with self.log.open("a", encoding="utf-8") as stream:
                for content in (output, errors):
                    if content:
                        stream.write(content if isinstance(content, str) else content.decode(errors="replace"))
