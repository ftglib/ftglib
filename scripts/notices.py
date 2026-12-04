#!/usr/bin/env python3
import json
from pathlib import Path
import subprocess
import sys

metadata = json.loads(subprocess.check_output(['cargo', 'metadata', '--locked', '--format-version', '1', '--manifest-path', sys.argv[1]]))
sections = []
for package in sorted(metadata['packages'], key=lambda value: value['name']):
    if package.get('source') is None:
        continue
    root = Path(package['manifest_path']).parent
    sections.append(f"{package['name']} {package['version']}\nLicense expression: {package.get('license') or 'see attached license'}\n")
    licenses = []
    for pattern in ['LICENSE*', 'LICENCE*', 'COPYING*', 'UNLICENSE*', 'COPYRIGHT*', 'license*', 'licenses/*']:
        licenses.extend(p for p in root.glob(pattern) if p.is_file())
    if package.get('license_file'):
        licenses.append(root / package['license_file'])
    if not licenses:
        raise SystemExit('A dependency license file is missing: ' + package['name'])
    for file in sorted(set(licenses)):
        sections.append(file.name + '\n' + file.read_text(errors='replace') + '\n')
toolchain = Path(subprocess.check_output(['rustc', '--print', 'sysroot'], text=True).strip()) / 'share/doc/rust'
sections.append('Rust standard library and runtime\n')
for file in [toolchain / 'COPYRIGHT-library.html', *sorted((toolchain / 'licenses').glob('*.txt'))]:
    if file.is_file():
        sections.append(file.name + '\n' + file.read_text(errors='replace') + '\n')
Path(sys.argv[2]).write_text('\n'.join(sections))
