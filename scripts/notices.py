"""Collect notices for the reviewed Cargo graph; stop on new license choices."""
import json
import sys
from pathlib import Path

mit = ('LICENSE-MIT',)
texts = {
    'MIT': ('LICENSE',),
    'Zlib': ('LICENSE',),
    'MIT/Apache-2.0': mit,
    'MIT OR Apache-2.0': mit,
    'Apache-2.0 OR MIT': mit,
    'Unlicense OR MIT': mit,
    'Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT': mit,
    '(MIT OR Apache-2.0) AND Unicode-3.0': (*mit, 'LICENSE-UNICODE'),
}
graph = json.load(sys.stdin)
root = graph['resolve']['root']
for pkg in sorted(graph['packages'], key=lambda p: (p['name'], p['version'])):
    if pkg['id'] == root:
        continue
    name = pkg['name']
    license_id = pkg['license']
    if license_id not in texts or not pkg['source']:
        sys.exit(f'Review license for {name}: {license_id}')
    print(f"=== {name} {pkg['version']} ({license_id}) ===")
    directory = Path(pkg['manifest_path']).parent
    files = mit if license_id == 'MIT' and (directory / 'LICENSE-MIT').exists() else texts[license_id]
    for filename in files:
        path = directory / filename
        if path.is_symlink() or not path.is_file():
            sys.exit(f'Missing regular {filename} for {name}')
        text = path.read_text(encoding='utf-8')
        if not text.strip():
            sys.exit(f'Empty {filename} for {name}')
        print(text)