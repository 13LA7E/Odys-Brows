"""Write releases/latest.json for a release whose files are in a folder (the release workflow).

    python tools/updater/publish.py --tag v0.1.2 --key key.pem --dist dist --out releases/latest.json

Refuses a key that is not the one whose public half is built into the program (no installed copy
would accept the result), and a release without a Windows setup program."""
import argparse, datetime, glob, json, os, re, sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import sign

UPDATER = os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', '..', 'app', 'shell', 'src', 'updater.rs')


def built_in_key():
    with open(UPDATER, encoding='utf-8') as f:
        return re.search(r'const PUBLIC_KEY_B64: &str = "([^"]+)";', f.read()).group(1)


def short_notes(text):
    """The first paragraph of the release notes: what the About page shows."""
    for block in re.split(r'\n\s*\n', text.strip()):
        if block and not block.startswith('#'):
            return ' '.join(block.split())[:600]
    return ''


def manifest(key, tag, dist, notes, repo):
    version = tag.removeprefix('v')
    wanted = {'windows-x86_64': f'Constellations-Setup-{version}.exe',
              'linux-x86_64': f'Constellations-{version}-x86_64.AppImage'}
    platforms = {}
    for platform, name in wanted.items():
        path = os.path.join(dist, name)
        if os.path.isfile(path):
            url = f'https://github.com/{repo}/releases/download/{tag}/{name}'
            platforms[platform] = sign.entry(key, version, platform, path, url)
    if 'windows-x86_64' not in platforms:
        raise SystemExit(f'{wanted["windows-x86_64"]} is not in {dist}: found {sorted(os.listdir(dist))}')
    now = datetime.datetime.now(datetime.timezone.utc).strftime('%Y-%m-%dT%H:%M:%SZ')
    return {'version': version, 'notes': short_notes(notes), 'pub_date': now, 'platforms': platforms}


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    for name in ('tag', 'key', 'dist', 'out', 'repo'):
        ap.add_argument('--' + name, required=True)
    ap.add_argument('--notes')
    a = ap.parse_args()
    key = sign.load_key(a.key)
    if sign.public_b64(key) != built_in_key():
        raise SystemExit('This is not the update key the program trusts (PUBLIC_KEY_B64 in updater.rs).')
    notes = open(a.notes, encoding='utf-8').read() if a.notes else ''
    result = manifest(key, a.tag, a.dist, notes, a.repo)
    os.makedirs(os.path.dirname(os.path.abspath(a.out)), exist_ok=True)
    with open(a.out, 'w', encoding='utf-8') as f:
        json.dump(result, f, indent=2)
        f.write('\n')
    print('wrote', a.out, 'for', ', '.join(result['platforms']))


if __name__ == '__main__':
    main()
