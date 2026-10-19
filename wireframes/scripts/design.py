#!/usr/bin/env python3
"""Build, inspect, export and safely replace the local Taypeer design artifact."""
import argparse
import hashlib
import importlib.util
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import tomllib
import urllib.request
from functools import lru_cache
from datetime import datetime, timezone

ROOT = Path(__file__).resolve().parents[1]
BUILD = ROOT / 'build'
FIG = ROOT / 'taypeer.fig'
CANDIDATE = BUILD / 'taypeer.fig'
STATE = ROOT / 'source' / 'published.json'
MANIFEST = BUILD / 'candidate.json'
PALETTE = ROOT.parent / 'resources' / 'theme.toml'
DESIGN_ROLES = {
    'bg': 'background', 'panel': 'panel', 'chrome': 'chrome', 'raised': 'raised',
    'selected': 'selection', 'border': 'border', 'fg': 'foreground', 'muted': 'muted',
    'dim': 'disabled', 'primary': 'primary', 'onPrimary': 'on_primary',
    'danger': 'danger', 'warning': 'warning', 'success': 'success', 'focus': 'focus',
}


@lru_cache(maxsize=1)
def verification():
    spec = importlib.util.spec_from_file_location('_taypeer_design_verify', Path(__file__).with_name('verify.py'))
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def design_palettes(path=PALETTE):
    """Map the shared product roles to the established editable FIG variable names."""
    data = tomllib.loads(path.read_text())
    palettes = {}
    for mode in ['dark', 'light']:
        roles = data.get(mode, {})
        if set(roles) != set(DESIGN_ROLES.values()):
            raise ValueError(f'{mode}: shared palette roles differ from the design contract')
        if any(type(value) is not int or not 0 <= value <= 0xffffff for value in roles.values()):
            raise ValueError(f'{mode}: shared palette requires 24-bit RGB values')
        palettes[mode] = {name: f'#{roles[role]:06X}' for name, role in DESIGN_ROLES.items()}
    return palettes


def run_cli(*args, input=None):
    command = ['openpencil', *map(str, args)]
    if shutil.which('rtk'):
        command = ['rtk', 'proxy', *command]
    result = subprocess.run(command, input=input, text=True, capture_output=True, timeout=60)
    if result.returncode:
        raise RuntimeError((result.stderr + result.stdout).strip())
    return result.stdout


def digest(data):
    return hashlib.sha256(data).hexdigest()


def file_hash(path):
    return digest(path.read_bytes())


def json_hash(data):
    return digest(json.dumps(data, ensure_ascii=False, sort_keys=True, separators=(',', ':')).encode())


def write_json(path, data):
    path.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.NamedTemporaryFile(dir=path.parent, mode='w', encoding='utf-8', delete=False) as stream:
        json.dump(data, stream, ensure_ascii=False, indent=2)
        stream.write('\n')
        temporary = stream.name
    os.replace(temporary, path)


def scene(file=None, document_id=None):
    if document_id is not None:
        # App eval in OpenPencil 0.14 omits some lazy instance subtrees.
        # A complete live backup preserves them and any manual changes. Parse it
        # exactly like the saved FIG instead of weakening the scene signature.
        live = BUILD / 'backups' / ('live-' + datetime.now(timezone.utc).strftime('%Y%m%dT%H%M%S%fZ') + '.fig')
        live.parent.mkdir(parents=True, exist_ok=True)
        save_live_copy(document_id, live)
        return scene(live)
    args = ['eval']
    if file is not None:
        args.append(file)
    args.extend(['--stdin', '--json'])
    return json.loads(run_cli(*args, input=(ROOT / 'source/snapshot.js').read_text()))


def save_live_copy(document_id, path):
    """Use the installed MCP's save_file RPC; CLI 0.14 exports FIG only headlessly."""
    if sys.platform == 'darwin':
        directory = Path.home() / 'Library/Application Support/OpenPencil'
    elif os.name == 'nt':
        directory = Path(os.environ.get('LOCALAPPDATA', Path.home()/'AppData/Local')) / 'OpenPencil'
    else:
        directory = Path(os.environ['XDG_RUNTIME_DIR'])/'openpencil' if os.environ.get('XDG_RUNTIME_DIR') else Path.home()/'.openpencil'
    discovery = Path(os.environ.get('OPENPENCIL_MCP_DISCOVERY_PATH', directory/'mcp.json'))
    info = json.loads(discovery.read_text())
    port = info.get('httpPort')
    if not isinstance(port, int) or not 0 < port < 65536:
        raise RuntimeError('OpenPencil live backup requires a local MCP HTTP port.')
    headers = {'Content-Type':'application/json'}
    if info.get('authToken'):
        headers['Authorization'] = 'Bearer ' + info['authToken']
    payload = {'command':'save_file', 'args':{'document_id':document_id, 'path':str(path.resolve())}}
    request = urllib.request.Request(f'http://127.0.0.1:{port}/rpc', data=json.dumps(payload).encode(), headers=headers)
    # The discovery credential is sent only to loopback, never through a proxy.
    with urllib.request.build_opener(urllib.request.ProxyHandler({})).open(request, timeout=30) as response:
        result = json.load(response)
    if result.get('ok') is False or not path.is_file():
        raise RuntimeError('OpenPencil could not save a complete live backup.')


def input_hash():
    paths = ['source/compact.js', 'source/desktop.js', 'source/android.js', 'source/checks.js', 'source/snapshot.js',
             'assets/lucide-base.fig', 'assets/lucide-extra.json',
             'assets/demo-invitation.json',
             'scripts/design.py', 'scripts/verify.py']
    return json_hash({**{name: file_hash(ROOT / name) for name in paths},
                      '../resources/theme.toml': file_hash(PALETTE)})


def build():
    BUILD.mkdir(exist_ok=True)
    # Capture the saved artifact before generation; publish checks it again.
    base_hash = file_hash(FIG)
    inputs = input_hash()
    icons = json.loads((ROOT / 'assets/lucide-extra.json').read_text())
    invitation = json.loads((ROOT / 'assets/demo-invitation.json').read_text())
    code = ('const DESIGN_PALETTES = ' + json.dumps(design_palettes()) + ';\n'
            + 'const EXTRA_ICONS = ' + json.dumps(icons) + ';\n'
            + 'const DEMO_INVITATION = ' + json.dumps(invitation) + ';\n'
            + (ROOT / 'source/compact.js').read_text() + '\n'
            + (ROOT / 'source/desktop.js').read_text() + '\n'
            + (ROOT / 'source/android.js').read_text())
    temporary = BUILD / 'candidate-writing.fig'
    try:
        result = json.loads(run_cli('eval', ROOT / 'assets/lucide-base.fig', '-o', temporary,
                                    '--stdin', '--json', input=code).split('\nWritten to ')[0])
        if input_hash() != inputs:
            raise RuntimeError('Sources changed during build; rebuild before publishing.')
        os.replace(temporary, CANDIDATE)
        write_json(MANIFEST, {'base_file_sha256': base_hash, 'inputs_sha256': inputs,
                             'candidate_sha256': file_hash(CANDIDATE), 'summary': result})
    finally:
        temporary.unlink(missing_ok=True)
    print(json.dumps({'candidate': str(CANDIDATE), **result}, ensure_ascii=False))


def check_candidate():
    if not CANDIDATE.is_file() or not MANIFEST.is_file():
        raise RuntimeError('No build candidate. Run build first.')
    manifest = json.loads(MANIFEST.read_text())
    if manifest['inputs_sha256'] != input_hash() or manifest['candidate_sha256'] != file_hash(CANDIDATE):
        raise RuntimeError('Candidate or sources changed. Run build again.')
    return manifest


def assert_publish_safe(*, current_file, expected_file, current_scene, live_scene,
                        candidate_scene, baseline_scene):
    if current_file != expected_file:
        raise RuntimeError('Saved FIG changed since build. Preserve the changes and rebuild.')
    if live_scene != current_scene:
        raise RuntimeError('OpenPencil contains unsaved changes. Preserve and reconcile them before publish.')
    if baseline_scene is None:
        if candidate_scene != current_scene:
            raise RuntimeError('No baseline: first build must reproduce the saved FIG before publish.')
    elif current_scene != baseline_scene and candidate_scene != current_scene:
        raise RuntimeError('Saved manual edits differ from the last published scene. Port them into the source first.')


def publish(document_id):
    verify = verification().verify
    manifest = check_candidate()
    report = verify(CANDIDATE, BUILD, run_cli)
    if not report['ok']:
        raise RuntimeError('Candidate failed design checks; see build/qa.json.')
    docs = json.loads(run_cli('documents', '--json'))
    docs = docs.get('documents', []) if isinstance(docs, dict) else docs
    doc = next((d for d in docs if d['id'] == document_id), None)
    if not doc or not doc.get('path') or Path(doc['path']).resolve() != FIG.resolve():
        raise RuntimeError('The selected OpenPencil document is not this project\'s taypeer.fig.')
    current_hash = file_hash(FIG)
    current_scene = json_hash(scene(FIG))
    candidate_scene = json_hash(scene(CANDIDATE))
    baseline = json.loads(STATE.read_text()) if STATE.exists() else {}
    live_scene = json_hash(scene(document_id=document_id))
    assert_publish_safe(current_file=current_hash, expected_file=manifest['base_file_sha256'],
                        current_scene=current_scene, live_scene=live_scene,
                        candidate_scene=candidate_scene, baseline_scene=baseline.get('scene_sha256'))
    check_candidate()
    if file_hash(FIG) != current_hash:
        raise RuntimeError('Saved FIG changed during publish checks; stopped.')
    backup = BUILD / 'backups' / (datetime.now(timezone.utc).strftime('%Y%m%dT%H%M%S%fZ') + '.fig')
    backup.parent.mkdir(parents=True, exist_ok=True)
    shutil.copy2(FIG, backup)
    temporary = BUILD / 'publish-writing.fig'
    try:
        shutil.copy2(CANDIDATE, temporary)
        os.replace(temporary, FIG)
    finally:
        temporary.unlink(missing_ok=True)
    write_json(STATE, {'format': 1, 'file_sha256': file_hash(FIG),
                       'scene_sha256': candidate_scene, 'inputs_sha256': input_hash()})
    print(json.dumps({'published': str(FIG), 'backup': str(backup),
                      'next': 'Reload this saved file in OpenPencil before any app save.'}, ensure_ascii=False))


def main(argv=None, *, prog=None):
    parser = argparse.ArgumentParser(description=__doc__, prog=prog)
    sub = parser.add_subparsers(dest='command', required=True)
    sub.add_parser('build', help='Create build/taypeer.fig; leave the delivered FIG untouched')
    for name in ['verify', 'export']:
        item = sub.add_parser(name)
        item.add_argument('--published', action='store_true', help='Use delivered taypeer.fig instead of the candidate')
    item = sub.add_parser('publish', help='Validate and replace the FIG after checking disk and live document')
    item.add_argument('--document-id', required=True, help='Obtain from openpencil documents --json')
    sub.add_parser('status', help='Report saved artifact, baseline and candidate hashes')
    args = parser.parse_args(argv)
    if args.command == 'build':
        build()
    elif args.command in ['verify', 'export']:
        verify, export = verification().verify, verification().export
        if not args.published:
            check_candidate()
        target = FIG if args.published else CANDIDATE
        if args.command == 'verify':
            report = verify(target, BUILD, run_cli)
            print(json.dumps({'ok': report['ok'], 'artboards': report['artboards'],
                              'overflow': len(report['overflow']), 'narrow_text': len(report['narrow_text']),
                              'design_contract_errors': len(report['design_contracts']['errors']),
                              'report': str(BUILD/'qa.json')}, ensure_ascii=False))
            if not report['ok']:
                raise RuntimeError('Design checks failed; see build/qa.json.')
        else:
            print(json.dumps(export(target, BUILD, run_cli), ensure_ascii=False))
    elif args.command == 'publish':
        publish(args.document_id)
    else:
        data = {'saved_sha256': file_hash(FIG), 'saved_scene_sha256': json_hash(scene(FIG)),
                'baseline': json.loads(STATE.read_text()) if STATE.exists() else None,
                'candidate': json.loads(MANIFEST.read_text()) if MANIFEST.exists() else None}
        print(json.dumps(data, ensure_ascii=False, indent=2))
    return 0


def run(argv=None, *, prog=None):
    try:
        return main(argv, prog=prog)
    except (RuntimeError, OSError, ValueError, subprocess.TimeoutExpired) as error:
        print(f'Error: {error}', file=sys.stderr)
        return 1


if __name__ == '__main__':
    sys.exit(run())
