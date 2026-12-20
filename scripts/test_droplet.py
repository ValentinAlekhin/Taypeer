from concurrent.futures import ThreadPoolExecutor
from datetime import datetime, timedelta, timezone
import json
from pathlib import Path
import tempfile
from threading import Barrier
import unittest
from unittest.mock import patch

from taypeer_dev import cli, droplet
from taypeer_dev.runner import Runner, TaskError


class DropletTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)
        self.active = self.root / "local-data/droplets/active.json"

    def invoke(self, *args, dry_run=False):
        runner = Runner(root=self.root, dry_run=dry_run)
        output = []
        runner.note = output.append
        droplet.run(runner, cli.make_parser().parse_args(["droplet", *args]))
        if not dry_run and args[0] in ("begin", "status"):
            return json.loads("".join(output))

    def test_invalid_duration_or_droplet_id_leaves_recovery_state_intact(self):
        for minutes in ("0", "61"):
            with self.assertRaises(TaskError):
                self.invoke("begin", "--minutes", minutes)
        self.assertEqual(self.invoke("status"), {})
        run = self.invoke("begin")["run_id"]
        for identifier in ("0", "-1"):
            with self.assertRaises(TaskError):
                self.invoke("bind", run, identifier)
        self.assertIsNone(self.invoke("status")["droplet_id"])

    def test_expiry_preserves_pending_create_until_reconciled(self):
        start = datetime(2026, 1, 1, tzinfo=timezone.utc)
        with patch.object(droplet, "now", return_value=start) as clock:
            pending = self.invoke("begin", "--minutes", "10")
            run = pending["run_id"]
            self.assertEqual(pending["name"], "taypeer-qa-" + run)
            self.assertIsNone(pending["droplet_id"])
            self.assertEqual(pending["remaining_seconds"], 600)
            clock.return_value += timedelta(minutes=11)
            self.assertEqual(self.invoke("status")["remaining_seconds"], 0)
            with self.assertRaises(TaskError):
                self.invoke("begin")
            self.invoke("bind", run, "123")
            self.assertEqual(self.invoke("status")["droplet_id"], 123)

    def test_close_requires_confirmation_for_the_exact_bound_droplet(self):
        old = self.invoke("begin")["run_id"]
        self.invoke("close", old, "--not-created")
        run = self.invoke("begin")["run_id"]
        self.assertNotEqual(run, old)
        self.invoke("bind", run, "123")
        self.invoke("bind", run, "123")
        for args in (("bind", old, "123"), ("bind", run, "456"), ("close", old, "--absent", "123"),
                     ("close", run, "--absent", "456"), ("close", run, "--not-created")):
            with self.subTest(args=args), self.assertRaises(TaskError):
                self.invoke(*args)
        self.assertEqual(self.invoke("status")["droplet_id"], 123)
        self.invoke("close", run, "--absent", "123")
        self.assertEqual(self.invoke("status"), {})

    def test_pending_cleanup_survives_recovery_and_failed_delete(self):
        run = self.invoke("begin")["run_id"]
        self.assertFalse(self.invoke("status")["cleanup_pending"])
        self.invoke("close", run, "--pending")
        self.invoke("bind", run, "432")
        with self.assertRaises(TaskError):
            self.invoke("begin")
        self.invoke("close", run, "--pending")
        status = self.invoke("status")
        self.assertTrue(status["cleanup_pending"])
        self.assertEqual(status["droplet_id"], 432)
        self.invoke("close", run, "--absent", "432")
        self.assertEqual(self.invoke("status"), {})

    def test_simultaneous_begins_have_one_owner(self):
        ready = Barrier(2)

        def begin():
            ready.wait(timeout=5)
            try:
                return self.invoke("begin")["run_id"]
            except TaskError:
                return None

        with ThreadPoolExecutor(max_workers=2) as pool:
            attempts = [pool.submit(begin) for _ in range(2)]
            results = [attempt.result() for attempt in attempts]
        self.assertCountEqual(results, [None, self.invoke("status")["run_id"]])

    def test_failed_publication_preserves_pending_identity(self):
        pending = self.invoke("begin")
        with patch.object(droplet.os, "replace", side_effect=OSError("PUBLIC failure")), self.assertRaises(OSError):
            self.invoke("bind", pending["run_id"], "123")
        state = self.invoke("status")
        self.assertEqual(state["name"], pending["name"])
        self.assertIsNone(state["droplet_id"])
        self.assertEqual(list(self.active.parent.iterdir()), [self.active])

    def test_journal_does_not_follow_a_symlink(self):
        other = self.root / "other"
        other.mkdir()
        (self.root / "local-data").symlink_to(other, target_is_directory=True)
        with self.assertRaises(TaskError):
            self.invoke("begin")
        self.assertEqual(list(other.iterdir()), [])

    def test_corrupt_journal_is_never_replaced_or_echoed(self):
        self.invoke("begin")
        record = json.loads(self.active.read_text())
        for invalid in ("PUBLIC-truncated", json.dumps(dict(record, droplet_id=True))):
            self.active.write_text(invalid)
            for action in ("status", "begin"):
                with self.assertRaises(TaskError) as error:
                    self.invoke(action)
                self.assertNotIn("PUBLIC-truncated", str(error.exception))
            self.assertEqual(self.active.read_text(), invalid)

    def test_dry_run_never_changes_journal(self):
        self.invoke("begin", dry_run=True)
        self.assertFalse(self.active.parent.exists())
        run = self.invoke("begin")["run_id"]
        self.invoke("bind", run, "123", dry_run=True)
        self.assertIsNone(self.invoke("status")["droplet_id"])
        self.invoke("bind", run, "123")
        self.invoke("close", run, "--absent", "123", dry_run=True)
        self.assertEqual(self.invoke("status")["droplet_id"], 123)
