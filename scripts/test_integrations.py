"""Owner integration checks that do not render designs or use devices."""

import builtins
import contextlib
import io
import os
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import patch

from taypeer_dev import integrations
from taypeer_dev.config import ROOT
from taypeer_dev.runner import Runner


class IntegrationTests(unittest.TestCase):
    def test_dry_run_does_not_import_or_execute_owner(self):
        runner = Runner(dry_run=True)
        with patch.object(integrations, "load_owner", side_effect=AssertionError("imported owner")), contextlib.redirect_stdout(io.StringIO()):
            for owner, argv in (("design", ["publish", "--document-id", "PUBLIC"]), ("android", ["test", "--serial", "PUBLIC"]), ("ui", [])):
                self.assertEqual(integrations.run_owner(runner, owner, argv), 0)

    def test_arguments_and_status_are_preserved_without_global_mutations(self):
        original_argv = sys.argv
        original_directory = Path.cwd()
        with patch.object(integrations, "load_owner") as load, contextlib.redirect_stdout(io.StringIO()):
            entry = load.return_value
            entry.return_value = 7
            arguments = ["--", "test", "--serial", "PUBLIC profile;$(literal)"]
            self.assertEqual(integrations.run_owner(Runner(), "android", arguments), 7)
            entry.assert_called_once_with(arguments[1:], prog=f"{sys.argv[0]} android")
            self.assertEqual(arguments[0], "--")
            self.assertIs(sys.argv, original_argv)
            self.assertEqual(Path.cwd(), original_directory)

    def test_owner_parser_exit_codes_and_message_are_preserved(self):
        with patch.object(integrations, "load_owner") as load, contextlib.redirect_stdout(io.StringIO()):
            for code, expected in ((None, 0), (0, 0), (2, 2), ("PUBLIC owner error", 1)):
                with self.subTest(code=code), contextlib.redirect_stderr(io.StringIO()) as errors:
                    load.return_value.side_effect = SystemExit(code)
                    self.assertEqual(integrations.run_owner(Runner(), "design", ["--help"]), expected)
                    if isinstance(code, str):
                        self.assertIn(code, errors.getvalue())

    def test_real_owner_help_includes_the_complete_cli_namespace(self):
        original_argv = sys.argv
        for owner, arguments, namespace in (("design", ["verify", "--help"], "design verify"),
                                             ("android", ["test", "--help"], "android test"),
                                             ("ui", ["--help"], "ui compare")):
            with self.subTest(owner=owner), contextlib.redirect_stdout(io.StringIO()) as output:
                self.assertEqual(integrations.run_owner(Runner(), owner, arguments), 0)
                self.assertIn(f"usage: {sys.argv[0]} {namespace}", output.getvalue())
                self.assertIs(sys.argv, original_argv)

    def test_design_and_comparison_help_are_importable_without_pillow(self):
        original_import = builtins.__import__

        def without_pillow(name, *args, **kwargs):
            if name == "PIL" or name.startswith("PIL."):
                raise ModuleNotFoundError("Pillow deliberately unavailable")
            return original_import(name, *args, **kwargs)

        integrations.load_owner.cache_clear()
        with patch.object(builtins, "__import__", side_effect=without_pillow), contextlib.redirect_stdout(io.StringIO()):
            for owner, args in (("design", ["verify", "--help"]), ("ui", ["--help"]), ("ui", ["--list"])):
                with self.subTest(owner=owner, args=args):
                    self.assertEqual(integrations.run_owner(Runner(), owner, args), 0)

    def test_design_sibling_verifier_loads_from_unrelated_working_directory(self):
        with tempfile.TemporaryDirectory() as temporary:
            # Loading is path based; no sys.path insertion or chdir is needed.
            original = Path.cwd()
            try:
                os.chdir(temporary)
                entry = integrations.load_owner(ROOT, "design")
                module = sys.modules[entry.__module__]
                verification = module.verification()
                self.assertTrue(callable(verification.verify))
                self.assertTrue(callable(verification.export))
            finally:
                os.chdir(original)

    def test_design_and_ui_runtime_errors_keep_their_existing_exit_codes(self):
        design = integrations.load_owner(ROOT, "design")
        module = sys.modules[design.__module__]
        with patch.object(module, "build", side_effect=RuntimeError("PUBLIC failure")), contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
            self.assertEqual(integrations.run_owner(Runner(), "design", ["build"]), 1)
        ui = integrations.load_owner(ROOT, "ui")
        module = sys.modules[ui.__module__]
        with patch.object(module, "run", side_effect=RuntimeError("PUBLIC failure")), contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
            self.assertEqual(integrations.run_owner(Runner(), "ui", ["--case", "PUBLIC"]), 2)


if __name__ == "__main__":
    unittest.main()
