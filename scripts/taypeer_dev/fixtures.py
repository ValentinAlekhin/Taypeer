"""Explicit PUBLIC-only compatibility corpus generation."""

import hashlib
from pathlib import Path

from .config import ExitCode, HASH_CHUNK_BYTES
from .runner import TaskError


CORPUS_OUTPUT_ENV = "TAYPEER_CORPUS_OUTPUT"
GENERATORS = (
    ("taypeer-services", "managed::tests::corpus::generate_current_corpus"),
    ("taypeer-document", "tests::corpus::generate_extension_corpus"),
)
CORPUS_PATTERNS = ("*.taypeer", "*.draft", "*.json", "*.automerge")
CHECKSUM_FILE = "SHA256SUMS"
OUTPUT_MUST_BE_NEW = "Output must be a new directory; frozen fixtures are never overwritten."


def _require_new_output(output):
    if output.exists() or output.is_symlink():
        raise TaskError(OUTPUT_MUST_BE_NEW, exit_code=ExitCode.USAGE)


def _write_checksums(output):
    lines = []
    for pattern in CORPUS_PATTERNS:
        files = sorted(output.glob(pattern))
        if not files:
            raise TaskError(f"Corpus generator produced no files matching {pattern}")
        for path in files:
            digest = hashlib.sha256()
            with path.open("rb") as stream:
                for chunk in iter(lambda: stream.read(HASH_CHUNK_BYTES), b""):
                    digest.update(chunk)
            lines.append(f"{digest.hexdigest()}  {path.name}\n")
    (output / CHECKSUM_FILE).write_text("".join(lines), encoding="utf-8")


def create_corpus(runner, output):
    output = Path(output)
    if not output.is_absolute():
        output = runner.root / output
    runner.action("Require a new output directory; never overwrite frozen fixtures", _require_new_output, output)
    for package, test in GENERATORS:
        runner.run([
            "cargo", "test", "--locked", "-p", package, "--lib", test, "--", "--ignored", "--exact",
        ], env={CORPUS_OUTPUT_ENV: str(output)})
    runner.action(f"Write {output / CHECKSUM_FILE}", _write_checksums, output)
