"""Local macOS signing, icon generation and application packaging."""

from contextlib import contextmanager
import hashlib
import os
from pathlib import Path
import platform
import shutil
import signal
import tempfile

from .config import BuildProfile, HASH_CHUNK_BYTES
from .runner import TaskError


SIGNING_IDENTITY = "Taypeer Local Development"
SIGNING_IDENTITY_ENV = "TAYPEER_SIGNING_IDENTITY"
SIGNING_CONFIG = "scripts/macos-signing.cnf"
SIGNING_TEMP_ROOT = "/private/tmp"
SIGNING_KEY_BITS = 3072
SIGNING_VALIDITY_DAYS = 3650
BUNDLE = "target/Taypeer.app"
ICON_SOURCE = "wireframes/assets/taypeer-app-icon-v1.png"
ICONSET = "target/macos/Taypeer.iconset"
ICON_OUTPUT = "target/macos/Taypeer.icns"
ICON_SIZES = (16, 32, 128, 256, 512)
BUNDLE_IDENTIFIER = "dev.taypeer.demo"
RELEASE_PREFIX = "target/Taypeer-macos-arm64-rc"
MACOS_REQUIRED = "The macOS application requires an Apple Silicon Mac."
SIGNING_MACOS_REQUIRED = "Local signing requires macOS."


@contextmanager
def _cleanup_signals():
    """Turn process termination into an exception so private temporary files close."""
    signals = (signal.SIGHUP, signal.SIGINT, signal.SIGTERM)
    previous = {number: signal.getsignal(number) for number in signals}

    def interrupted(number, _frame):
        raise TaskError("macos: interrupted", exit_code=128 + number)

    try:
        for number in signals:
            signal.signal(number, interrupted)
        yield
    finally:
        for number, handler in previous.items():
            signal.signal(number, handler)


@contextmanager
def _private_directory(prefix, parent):
    with _cleanup_signals():
        temporary = tempfile.TemporaryDirectory(prefix=prefix, dir=parent)
        try:
            yield Path(temporary.name)
        finally:
            for number in (signal.SIGHUP, signal.SIGINT, signal.SIGTERM):
                signal.signal(number, signal.SIG_IGN)
            temporary.cleanup()


def _copy(runner, source, destination):
    runner.action(f"Copy {source} to {destination}", shutil.copy2, source, destination)


def _write_checksums(paths, output, root):
    lines = []
    for path in paths:
        digest = hashlib.sha256()
        with path.open("rb") as stream:
            for chunk in iter(lambda: stream.read(HASH_CHUNK_BYTES), b""):
                digest.update(chunk)
        lines.append(f"{digest.hexdigest()}  {path.relative_to(root)}\n")
    output.write_text("".join(lines), encoding="utf-8")


def build_icon(runner):
    iconset = runner.root / ICONSET
    source = runner.root / ICON_SOURCE
    runner.action(f"Create {ICONSET}", iconset.mkdir, parents=True, exist_ok=True)
    for size in ICON_SIZES:
        for scale, suffix in ((1, ""), (2, "@2x")):
            pixels = str(size * scale)
            runner.run([
                "sips", "-z", pixels, pixels, str(source), "--out",
                str(iconset / f"icon_{size}x{size}{suffix}.png"),
            ], capture_output=True)
    runner.run(["iconutil", "-c", "icns", str(iconset), "-o", str(runner.root / ICON_OUTPUT)])


def _write_build_metadata(runner, profile, destination):
    commit = runner.run(["git", "rev-parse", "HEAD"], capture_output=True).stdout.strip()
    dirty = bool(runner.run(["git", "status", "--porcelain"], capture_output=True).stdout.strip())
    destination.write_text(
        f"Profile: {profile}\nCommit: {commit}\nWorking tree: {'modified' if dirty else 'clean'}\n"
        "Signing: local development, not notarized\n",
        encoding="utf-8",
    )


def _release_artifacts(runner, bundle, staging):
    runner.run(["/usr/bin/ditto", str(bundle), str(staging / "Taypeer.app")])
    applications = staging / "Applications"
    runner.action("Link Applications in release image", applications.symlink_to, "/Applications")
    prefix = runner.root / RELEASE_PREFIX
    dmg, archive = Path(str(prefix) + ".dmg"), Path(str(prefix) + ".zip")
    runner.run([
        "/usr/bin/hdiutil", "create", "-ov", "-volname", "Taypeer", "-srcfolder", str(staging),
        "-format", "UDZO", str(dmg),
    ])
    runner.run(["/usr/bin/ditto", "-c", "-k", "--sequesterRsrc", "--keepParent", str(bundle), str(archive)])
    runner.action("Write release SHA256SUMS", _write_checksums, (dmg, archive), Path(str(prefix) + ".SHA256SUMS"), runner.root)


def build(runner, release=False):
    profile = BuildProfile.RELEASE.value if release else BuildProfile.DEBUG.value
    identity = runner.env.get(SIGNING_IDENTITY_ENV) or SIGNING_IDENTITY
    if runner.dry_run:
        runner.note(f"Require Apple Silicon macOS and existing signing identity: {identity}")
    else:
        if platform.system() != "Darwin" or platform.machine() != "arm64":
            raise TaskError(MACOS_REQUIRED)
        identities = runner.run(["/usr/bin/security", "find-identity", "-v", "-p", "codesigning"], capture_output=True)
        if f'"{identity}"' not in identities.stdout:
            raise TaskError(
                f"Signing identity not found: {identity}. Run python3 scripts/dev.py setup macos-signing once, "
                f"or set {SIGNING_IDENTITY_ENV} to a certificate name."
            )
    runner.run(["cargo", "build", "--locked", "-p", "taypeer", *(["--release"] if release else [])])
    build_icon(runner)
    bundle = runner.root / BUNDLE
    executable = runner.root / "target" / profile / "taypeer"
    macos = bundle / "Contents/MacOS"
    resources = bundle / "Contents/Resources"
    for directory in (macos, resources):
        runner.action(f"Create {directory}", directory.mkdir, parents=True, exist_ok=True)
    _copy(runner, executable, macos / "taypeer")
    helper_result = runner.run([str(executable), "__platform-helper"], capture_output=True)
    if runner.dry_run:
        runner.note("Copy the resolved platform helper to Contents/MacOS/taypeer-platform")
    else:
        helper = Path(helper_result.stdout.strip())
        _copy(runner, helper if helper.is_absolute() else runner.root / helper, macos / "taypeer-platform")
    for source, destination in (
        ("apps/taypeer/Info.plist", bundle / "Contents/Info.plist"),
        (ICON_OUTPUT, resources / "Taypeer.icns"),
        ("resources/lucide/LICENSE", resources / "LICENSE-LUCIDE.txt"),
        ("resources/fonts/inter/LICENSE.txt", resources / "LICENSE-INTER.txt"),
    ):
        _copy(runner, runner.root / source, destination)
    runner.action("Record profile, commit, working tree and signing in BUILD.txt", _write_build_metadata, runner, profile, resources / "BUILD.txt")
    for identifier, path in ((BUNDLE_IDENTIFIER + ".platform", macos / "taypeer-platform"), (BUNDLE_IDENTIFIER, bundle)):
        runner.run(["/usr/bin/codesign", "--force", "--sign", identity, "--timestamp=none", "--identifier", identifier, str(path)])
    runner.run(["/usr/bin/codesign", "--verify", "--deep", "--strict", str(bundle)])
    if release:
        if runner.dry_run:
            _release_artifacts(runner, bundle, runner.root / "target/macos/rc.<private>")
        else:
            with _private_directory("rc.", runner.root / "target/macos") as staging:
                _release_artifacts(runner, bundle, staging)
        if not runner.dry_run:
            runner.note(f"Packaged {RELEASE_PREFIX}.dmg and .zip")
    if not runner.dry_run:
        runner.note(f"Built {BUNDLE} ({profile}, local development signature)")


def setup_signing(runner):
    if runner.dry_run:
        runner.note("Require macOS and a user default keychain; retain any existing signing certificate")
        runner.note("Create a private temporary RSA-3072 code-signing certificate; import only for codesign; remove temporary PEM files")
        return
    if platform.system() != "Darwin":
        raise TaskError(SIGNING_MACOS_REQUIRED)
    keychain_result = runner.run(["/usr/bin/security", "default-keychain", "-d", "user"], capture_output=True)
    keychain = Path(keychain_result.stdout.strip().strip('"'))
    if not keychain.is_file():
        raise TaskError("A user default keychain is required.")
    existing = runner.run([
        "/usr/bin/security", "find-certificate", "-c", SIGNING_IDENTITY, str(keychain),
    ], capture_output=True, allowed_codes=(0, 1, 44))
    if existing.returncode == 0:
        runner.note("Certificate already exists; retaining it. Check with security find-identity -v -p codesigning.")
        return
    previous_umask = os.umask(0o077)
    try:
        with _private_directory("taypeer-signing.", SIGNING_TEMP_ROOT) as directory:
            key, certificate = directory / "key.pem", directory / "cert.pem"
            runner.run([
                "/usr/bin/openssl", "req", "-new", "-x509", "-newkey", f"rsa:{SIGNING_KEY_BITS}",
                "-nodes", "-sha256", "-days", str(SIGNING_VALIDITY_DAYS),
                "-config", str(runner.root / SIGNING_CONFIG), "-keyout", str(key), "-out", str(certificate),
            ])
            runner.run(["/usr/bin/security", "import", str(key), "-k", str(keychain), "-t", "priv", "-x", "-T", "/usr/bin/codesign"])
            runner.run(["/usr/bin/security", "add-trusted-cert", "-r", "trustRoot", "-p", "codeSign", "-k", str(keychain), str(certificate)])
            runner.run(["/usr/bin/security", "find-identity", "-v", "-p", "codesigning", str(keychain)])
    finally:
        os.umask(previous_umask)
    runner.note("Local signing identity installed. Its private key remains only in the user keychain.")
