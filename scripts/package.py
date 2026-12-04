#!/usr/bin/env python3
from pathlib import Path
import sys
import zipfile

source = Path(sys.argv[1])
destination = Path(sys.argv[2])
if destination.exists():
    raise SystemExit('Choose a new archive destination.')
with zipfile.ZipFile(destination, 'x', compression=zipfile.ZIP_DEFLATED) as archive:
    for file in sorted(p for p in source.rglob('*') if p.is_file()):
        name = str(Path('ftg-sdk') / file.relative_to(source))
        entry = zipfile.ZipInfo(name, date_time=(2000, 1, 1, 0, 0, 0))
        entry.create_system = 3
        entry.external_attr = (0o100755 if file.parent.name == 'bin' else 0o100644) << 16
        entry.compress_type = zipfile.ZIP_DEFLATED
        archive.writestr(entry, file.read_bytes())
