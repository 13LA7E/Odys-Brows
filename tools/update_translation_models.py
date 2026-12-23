"""Writes app/shell/src/translate_models.json: which files of Mozilla's offline translation models
the browser may download, with their SHA-256 (Q-09b). Run it to move to newer models:

    python tools/update_translation_models.py            # the list
    python tools/update_translation_models.py --check    # also asks the server whether each file is there

Source: Firefox's public "Remote Settings", collection translations-models. For each direction the
newest finished version is taken; alphas and those meant for Firefox Nightly or Android are not."""
import concurrent.futures, json, os, re, sys, urllib.request

URL = 'https://firefox.settings.services.mozilla.com/v1/buckets/main/collections/translations-models/records'
CDN = 'https://firefox-settings-attachments.cdn.mozilla.net/'
OUT = os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', 'app', 'shell', 'src', 'translate_models.json')

records = json.load(urllib.request.urlopen(URL, timeout=60))['data']
number = lambda x: tuple(int(n) for n in x['version'].split('.'))
directions = {}
for x in records:
    rule = x.get('filter_expression', '')
    if re.fullmatch(r'[12](\.\d+)*', x['version']) and (rule == '' or rule.startswith("env.appinfo.OS != 'Android'")):
        directions.setdefault((x['fromLang'], x['toLang']), []).append(x)
lines = []
for (a, b), all_of in sorted(directions.items()):
    newest = max(number(x) for x in all_of if x['fileType'] == 'model')
    files = sorted((x for x in all_of if number(x) == newest), key=lambda x: x['fileType'])
    kinds = [x['fileType'] for x in files]
    if kinds not in (['lex', 'model', 'vocab'], ['lex', 'model', 'srcvocab', 'trgvocab']):
        raise SystemExit(f'{a} to {b}: unexpected files {kinds}')
    for x in files:
        at = x['attachment']
        if not re.fullmatch(r'[0-9a-f]{64}', at['hash']) or not re.fullmatch(r'main-workspace/translations-models/[\w-]+\.(bin|spm)', at['location']):
            raise SystemExit(f'{a} to {b}: unexpected address or hash {at}')
    lines.append(json.dumps({'from': a, 'to': b, 'files': [[x['fileType'], x['attachment']['hash'], x['attachment']['size'], x['attachment']['location'].split('/')[-1]] for x in files]}, separators=(',', ':')))
if '--check' in sys.argv:
    def there(f):
        r = urllib.request.urlopen(urllib.request.Request(CDN + 'main-workspace/translations-models/' + f[3], method='HEAD'), timeout=60)
        return int(r.headers['Content-Length']) == f[2]
    every = [f for l in lines for f in json.loads(l)['files']]
    with concurrent.futures.ThreadPoolExecutor(8) as pool:
        if not all(pool.map(there, every)):
            raise SystemExit('A file has another size on the server.')
    print(len(every), 'files are there')
open(OUT, 'w', newline='\n').write('[\n' + ',\n'.join(lines) + '\n]\n')
print(len(lines), 'directions')
