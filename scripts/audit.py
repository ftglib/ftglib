#!/usr/bin/env python3
import argparse
import json
from pathlib import Path
import re
import subprocess
import sys

parser = argparse.ArgumentParser()
parser.add_argument('directory', type=Path)
parser.add_argument('--deny-file', type=Path)
arguments = parser.parse_args()
patterns = [('home_path', rb'/(?:Users|home)/[^/\s]+/'), ('temporary_build_path', rb'/(?:private/)?tmp/'), ('developer_team', rb'TeamIdentifier=[A-Z0-9]{10}'), ('debug_bundle', rb'\.dSYM(?:/|$)')]
if arguments.deny_file:
    for index, value in enumerate(json.loads(arguments.deny_file.read_text())):
        if value:
            patterns.append((f'deny_{index}', re.escape(value.encode())))
failures = []
files = sorted(p for p in arguments.directory.rglob('*') if p.is_file())
for file in files:
    data = file.read_bytes()
    for label, pattern in patterns:
        if re.search(pattern, data, re.IGNORECASE):
            failures.append({'file': str(file.relative_to(arguments.directory)), 'rule': label})
    if file.suffix in ('.a', '.dylib') or file.parent.name == 'bin':
        result = subprocess.run(['codesign', '-dvv', str(file)], capture_output=True, text=True)
        signature = result.stdout + result.stderr
        if 'Authority=' in signature or re.search(r'TeamIdentifier=(?!not set|none|\n)', signature):
            failures.append({'file': str(file.relative_to(arguments.directory)), 'rule': 'identity_signature'})
        if file.suffix == '.a' and 'not signed at all' not in signature:
            failures.append({'file': str(file.relative_to(arguments.directory)), 'rule': 'archive_must_be_unsigned'})
print(json.dumps({'files': len(files), 'failures': failures}, indent=2))
sys.exit(bool(failures))
