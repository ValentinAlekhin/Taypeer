import contextlib
import io
import os
from pathlib import Path
import signal
import subprocess
import sys
import tempfile
import time
from types import SimpleNamespace
import unittest
from unittest.mock import Mock, patch

from taypeer_dev import runner as execution
from taypeer_dev.config import ExitCode
from taypeer_dev.runner import Runner, TaskError


class RunnerTests(unittest.TestCase):
    def test_dry_run_neither_probes_tools_nor_creates_files_or_log(self):
        with tempfile.TemporaryDirectory() as directory, contextlib.redirect_stdout(io.StringIO()):
            root = Path(directory)
            runner = Runner(root=root, dry_run=True, log=root / "missing/host.log")
            with patch.object(execution.subprocess, "Popen", side_effect=AssertionError("process")), \
                    patch.object(execution.shutil, "which", side_effect=AssertionError("probe")):
                runner.run(["PUBLIC-missing-tool"])
                runner.action("Create PUBLIC file", (root / "created").write_text, "PUBLIC")
            self.assertEqual(list(root.iterdir()), [])

    def test_expected_failure_status_cannot_accept_accidental_success(self):
        with contextlib.redirect_stdout(io.StringIO()):
            with self.assertRaises(TaskError) as caught:
                Runner().run([sys.executable, "-c", "pass"], allowed_codes=(1,))
        self.assertEqual(caught.exception.exit_code, ExitCode.FAILURE)

    def test_single_log_appends_across_steps_and_explicit_redirect_is_preserved(self):
        with tempfile.TemporaryDirectory() as directory, contextlib.redirect_stdout(io.StringIO()):
            root = Path(directory)
            runner = Runner(root=root, log=root / "host.log")
            runner.run([sys.executable, "-c", "print('PUBLIC first')"])
            runner.run([sys.executable, "-c", "print('PUBLIC second')"])
            with (root / "output.json").open("w") as output:
                runner.run([sys.executable, "-c", "print('{}')"], stdout=output)
            log = (root / "host.log").read_text()
            self.assertLess(log.index("PUBLIC first\n"), log.index("PUBLIC second\n"))
            self.assertEqual((root / "output.json").read_text(), "{}\n")

    def test_expired_deadline_starts_no_process(self):
        with contextlib.redirect_stdout(io.StringIO()), patch.object(execution.subprocess, "Popen") as spawn:
            with self.assertRaises(TaskError):
                Runner(deadline=time.monotonic() - 1).run([sys.executable, "-c", "pass"])
        spawn.assert_not_called()

    def test_timeout_uses_the_remaining_pipeline_deadline(self):
        with contextlib.redirect_stdout(io.StringIO()):
            started = time.monotonic()
            with self.assertRaises(TaskError):
                Runner(deadline=started + 0.15).run(
                    [sys.executable, "-c", "import time; time.sleep(60)"], timeout=30,
                )
            self.assertLess(time.monotonic() - started, 3)

    def test_ungrouped_escalation_uses_process_methods_without_posix_signals(self):
        process = Mock()
        process.poll.return_value = None
        process.communicate.side_effect = [
            subprocess.TimeoutExpired("PUBLIC fixture", execution.TERMINATE_GRACE_SECONDS),
            ("PUBLIC output", "PUBLIC error"),
        ]
        runner = Runner()
        with patch.object(execution, "signal", SimpleNamespace()), patch.object(execution.os, "name", "nt"):
            result = runner._stop(process)
        self.assertEqual(result, ("PUBLIC output", "PUBLIC error"))
        process.terminate.assert_called_once_with()
        process.kill.assert_called_once_with()
        process.send_signal.assert_not_called()

    @unittest.skipUnless(os.name == "posix", "process group cleanup requires POSIX")
    def test_escaped_pipes_cannot_replace_timeout_or_interruption(self):
        command = [sys.executable, "-c", "PUBLIC fixture"]
        for original in (subprocess.TimeoutExpired(command, 1), KeyboardInterrupt()):
            with self.subTest(original=type(original).__name__), tempfile.TemporaryDirectory() as directory:
                root = Path(directory)
                process = Mock(pid=123456)
                process.communicate.side_effect = [
                    original,
                    subprocess.TimeoutExpired(command, execution.TERMINATE_GRACE_SECONDS),
                    subprocess.TimeoutExpired(command, execution.KILL_GRACE_SECONDS,
                                              output=b"PUBLIC partial output\n", stderr=b"PUBLIC partial error\n"),
                ]
                process.wait.side_effect = subprocess.TimeoutExpired(command, execution.KILL_GRACE_SECONDS)
                expected = TaskError if isinstance(original, subprocess.TimeoutExpired) else KeyboardInterrupt
                with contextlib.redirect_stdout(io.StringIO()), \
                        patch.object(execution.subprocess, "Popen", return_value=process), \
                        patch.object(execution.shutil, "which", return_value=sys.executable), \
                        patch.object(execution.os, "killpg"):
                    with self.assertRaises(expected) as caught:
                        Runner(root=root, log=root / "host.log").run(command, timeout=1)
                if isinstance(original, KeyboardInterrupt):
                    self.assertIs(caught.exception, original)
                else:
                    self.assertEqual(caught.exception.exit_code, ExitCode.FAILURE)
                for pipe in (process.stdin, process.stdout, process.stderr):
                    pipe.close.assert_called_once_with()
                process.wait.assert_called_once_with(timeout=execution.KILL_GRACE_SECONDS)
                log = (root / "host.log").read_text()
                self.assertIn("PUBLIC partial output\n", log)
                self.assertIn("PUBLIC partial error\n", log)

    @unittest.skipUnless(os.name == "posix", "process group cleanup requires POSIX")
    def test_timeout_reaps_descendant_even_after_its_group_leader_exits(self):
        with tempfile.TemporaryDirectory() as directory, contextlib.redirect_stdout(io.StringIO()):
            pidfile = Path(directory) / "child.pid"
            child = "import os,signal,time; signal.signal(signal.SIGTERM,signal.SIG_IGN); " \
                    f"open({str(pidfile)!r},'w').write(str(os.getpid())); time.sleep(60)"
            parent = f"import subprocess,sys; subprocess.Popen([sys.executable,'-c',{child!r}])"
            started = time.monotonic()
            try:
                with patch.object(execution, "TERMINATE_GRACE_SECONDS", 0.1):
                    with self.assertRaises(TaskError):
                        Runner().run([sys.executable, "-c", parent], capture_output=True, timeout=0.3)
                self.assertLess(time.monotonic() - started, 3)
            finally:
                if pidfile.exists():
                    try:
                        os.kill(int(pidfile.read_text()), signal.SIGKILL)
                    except ProcessLookupError:
                        pass


if __name__ == "__main__":
    unittest.main()
