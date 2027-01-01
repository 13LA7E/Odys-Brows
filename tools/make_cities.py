"""Makes ui/cities.js, the list for Settings > Location > Fixed place, so that no search has to leave the
computer. From Natural Earth's populated places (public domain, names from Wikidata, CC0):
https://github.com/nvkelso/natural-earth-vector/blob/master/geojson/ne_10m_populated_places.geojson

    python tools/make_cities.py ne_10m_populated_places.geojson"""
import json, os, sys

rows = []
for f in json.load(open(sys.argv[1], encoding='utf-8'))['features']:
    p = f['properties']
    name = (p['NAME_EN'] or p['NAME']).strip()
    others = []
    for other in (p['NAME'], p['NAMEASCII'], *(p['NAMEALT'] or '').split('|'), p['NAME_DE'], p['NAME_FR'], p['NAME_ES'], p['NAME_IT'], p['NAME_TR']):
        other = (other or '').strip()
        if other and other.lower() not in [n.lower() for n in [name, *others]]: others.append(other)
    fields = [name, (p['ADM1NAME'] or '').strip(), p['ADM0NAME'].strip(), f'{p["LATITUDE"]:.2f}', f'{p["LONGITUDE"]:.2f}', '|'.join(others)]
    assert not any(c in x for x in fields for c in '\t\n\\$'), fields
    rows.append((-p['POP_MAX'], '\t'.join(fields).rstrip()))
rows.sort()
out = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), 'ui', 'cities.js')
with open(out, 'w', encoding='utf-8', newline='\n') as f:
    f.write('// Cities for a fixed location, the largest first: name, region, country, latitude, longitude, other names.\n'
            '// Made by tools/make_cities.py from Natural Earth (public domain). Loaded only when it is searched.\n'
            'export default `' + '\n'.join(r for _, r in rows).replace('`', '\\`') + '`;\n')
print(len(rows), 'cities,', os.path.getsize(out), 'bytes')
