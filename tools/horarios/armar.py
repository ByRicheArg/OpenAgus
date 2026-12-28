#!/usr/bin/env python3
"""Makes src/real_times/lines.tsv.gz: when the buses of each line leave, by branch, way and kind
of day, from published GTFS timetables.

    armar.py buenos-aires=FEED_DIR mar-del-plata=FEED_DIR ... > lines.tsv.gz

FEED_DIR holds a feed unpacked. Buenos Aires' (its open data, CC-BY 2.5 AR: Colectivos GTFS,
published 22/4/2024) has Paraná, Junín, La Plata and Bariloche in it too.

A row: city, line, branch, company, from, to, minutes, weekdays, Saturdays, Sundays, source; the
departures as runs `h:mm+every*times`, one after the other. And 0, or 1 for the way back of the
row before.
"""
import csv, collections, gzip, io, re, statistics, sys

CITIES = {'JNAMBA': '', 'JPBSAS': '', 'JMSMIG': 'San Miguel', 'JMLPLA': 'La Plata', 'JMLPLAOESTE': 'La Plata', 'JMLPLANORTE': 'La Plata', 'JMLPLAESTE': 'La Plata', 'JMLPLASUR': 'La Plata', 'JMQUIL': 'Quilmes', 'JMFVAR': 'Florencio Varela', 'JMLMTZ': 'La Matanza', 'JMLANU': 'Lanús', 'JMTIGR': 'Tigre', 'JMMERL': 'Merlo', 'JMMORN': 'Morón', 'JMAVEL': 'Avellaneda', 'JMLDZM': 'Lomas de Zamora', 'JMSIDR': 'San Isidro', 'JMGNSM': 'San Martín', 'JMITUZ': 'Ituzaingó', 'JMALBR': 'Almirante Brown', 'JMJUNIVERDE': 'Junín', 'JMJUNIROJA': 'Junín', 'JMJUNIAZUL': 'Junín', 'JMSCDB': 'Bariloche', 'JMPARA': 'Paraná'}
SOURCES = {'buenos-aires': 'datos abiertos oficiales, verano-otoño 2024', 'mar-del-plata': 'GTFS de Bondi MDP, 2026'}


def rows(d, f):
    try:
        with open(f'{d}/{f}.txt', encoding='utf-8-sig', newline='') as h:
            yield from csv.DictReader(h)
    except FileNotFoundError:
        return


def whole(s):
    """Letters written twice over in UTF-8 made whole."""
    for _ in range(2):
        try:
            t = s.encode('cp1252').decode('utf-8')
        except (UnicodeEncodeError, UnicodeDecodeError):
            break
        s = t
    return re.sub(r'\s+', ' ', s.replace('\u00a0', ' ')).strip()


SMALL = {'de', 'del', 'la', 'las', 'los', 'y', 'e', 'x', 'por', 'a', 'el'}


def title(s):
    out = []
    for i, w in enumerate(s.split(' ')):
        letters = re.sub(r'[^A-Za-zÁÉÍÓÚÑÜáéíóúñü]', '', w)
        if w.lower() in SMALL and len(w) > 1:
            w = w.lower() if i else w.capitalize()
        elif '.' in w[:-1]:
            pass
        elif len(letters) > 3 and letters.isupper() or len(letters) > 2 and letters[:-1].isupper() and letters not in ('SRL', 'UTE', 'RP'):
            w = w.lower() if i and w.lower() in SMALL else w[:1].upper() + w[1:].lower()
        out.append(w)
    return ' '.join(out)


def minutes(t):
    h, m, s = t.split(':')
    return int(h) * 60 + int(m) + int(s) / 60


def runs(t):
    t = sorted({int(x + 1e-6) for x in t})
    out, i = [], 0
    while i < len(t):
        n = 1
        if i + 1 < len(t):
            step = t[i + 1] - t[i]
            while i + n < len(t) and t[i + n] - t[i + n - 1] == step: n += 1
        a = f'{t[i] // 60}:{t[i] % 60:02d}'
        if n >= 3 or n == 2 and i + 2 == len(t):
            out.append(f'{a}+{step}*{n}')
            i += n
        else:
            out.append(a)
            i += 1
    return ' '.join(out)


def kinds(d):
    """What kind of day each service is of: 0 weekdays, 1 Saturdays, 2 Sundays."""
    import datetime
    on = collections.defaultdict(collections.Counter)
    for r in rows(d, 'calendar'):
        for i, w in enumerate(['monday', 'tuesday', 'wednesday', 'thursday', 'friday', 'saturday', 'sunday']):
            if r[w] == '1': on[r['service_id']][i] += 20
    for r in rows(d, 'calendar_dates'):
        if r['exception_type'] == '1' and r['service_id'] not in {x['service_id'] for x in rows(d, 'calendar')}:
            x = r['date']
            on[r['service_id']][datetime.date(int(x[:4]), int(x[4:6]), int(x[6:])).weekday()] += 1
    out = {}
    for s, c in on.items():
        # (a holiday's service runs on a few days only)
        if sum(c.values()) < 7: continue
        k = set()
        if sum(c[i] for i in range(5)) >= 5: k.add(0)
        if c[5]: k.add(1)
        if c[6]: k.add(2)
        out[s] = k
    return out


def feed(city, d, out, shape=False):
    R = {r['route_id']: r for r in rows(d, 'routes')}
    A = {r['agency_id']: whole(r['agency_name']) for r in rows(d, 'agency')}
    S = {r['stop_id']: whole(r['stop_name']) for r in rows(d, 'stops')}
    K = kinds(d)
    first, last = {}, {}
    with open(f'{d}/stop_times.txt', encoding='utf-8-sig', newline='') as h:
        rd = csv.reader(h)
        c = {n: i for i, n in enumerate(next(rd))}
        t, a, p, s, q = (c[n] for n in ('trip_id', 'arrival_time', 'departure_time', 'stop_id', 'stop_sequence'))
        for r in rd:
            n = int(r[q])
            if r[t] not in first or n < first[r[t]][0]: first[r[t]] = (n, r[p], r[s])
            if r[t] not in last or n > last[r[t]][0]: last[r[t]] = (n, r[a], r[s])
    often = collections.defaultdict(list)
    for r in rows(d, 'frequencies'): often[r['trip_id']].append((minutes(r['start_time']), minutes(r['end_time']), int(r['headway_secs']) / 60))
    ways = {}
    for r in rows(d, 'trips'):
        i = r['trip_id']
        if i not in first or not K.get(r['service_id']): continue
        way = r.get('direction_id') or ''
        w = ways.setdefault((r['route_id'], way if city == 'buenos-aires' else r['trip_headsign']), {'days': [[], [], []], 'long': [], 'ends': collections.Counter(), 'shapes': collections.Counter(), 'sign': r['trip_headsign']})
        w['shapes'][r.get('shape_id') or ''] += 1
        w.setdefault('trips', {}).setdefault(r.get('shape_id') or '', i)
        if not first[i][1] or not last[i][1]: continue
        a, b = minutes(first[i][1]), minutes(last[i][1])
        leave = [a]
        if often[i]:
            leave = []
            for x, y, e in sorted(often[i]):
                while x < y - .01: leave.append(x); x += max(e, 1)
        for k in K[r['service_id']]: w['days'][k] += leave
        if b > a: w['long'].append(b - a)
        w['ends'][(S.get(first[i][2], ''), S.get(last[i][2], ''))] += 1
    # each branch's two ways together (one that has two in all: those, whatever they are called)
    pairs = collections.defaultdict(list)
    named = collections.Counter((R[i]['route_long_name'], R[i]['route_short_name'], R[i]['agency_id']) for i, _ in ways)
    for (rid, way), w in ways.items():
        r = R[rid]
        desc = whole(r.get('route_desc') or '')
        head, _, to = desc.rpartition(': ')
        full = (r['route_long_name'], r['route_short_name'], r['agency_id'])
        key = (*full, '' if named[full] == 2 else head) if city == 'buenos-aires' else (rid,)
        w['to'] = to if city == 'buenos-aires' else w['sign']
        pairs[key].append((way, w))
    for key, v in pairs.items():
        v.sort(key=lambda x: x[0])
        r = R[key[0]] if city != 'buenos-aires' else None
        if r:
            line, branch, company, where = r['route_short_name'], '', title(A.get(r['agency_id'], '')), 'Mar del Plata'
        else:
            pre, num = re.match(r'(J[A-Z]+?)(\d.*|)$', key[0]).groups()
            where = CITIES.get(pre, pre)
            line = num.lstrip('0') or key[1]
            branch = key[1][len(line):] if key[1].startswith(line) else key[1]
            company = title(A.get(key[2], ''))
        def place(w):
            t = re.sub(r'^\s*(Ramal|RAMAL)\s+\S+\s*(-\s*)?', '', w['to'])
            t = re.sub(r'^(\S{1,3}\s*-\s*)?[aA]\s+', '', t).strip(' -:')
            t = re.sub(r'(?i)\s*-?\s*\b(ida|vuelta)$', '', re.sub(r'^[A-ZÑ0-9]{1,2}\s*-\s+', '', t)).strip(' -:')
            if re.fullmatch(r'(?i)(ida|vuelta|)', t) or re.fullmatch(r'\d*', t): return ''
            return title(t)
        for i, (_, w) in enumerate(v):
            (s0, s1), _ = w['ends'].most_common(1)[0]
            to = place(w) or title(s1)
            other = next((place(x[1]) for j, x in enumerate(v) if j != i and len(v) == 2), '')
            days = [runs(x) for x in w['days']]
            if not any(days): continue
            out.append('\t'.join([where, line, branch, company, other or title(s0), to, str(round(statistics.median(w['long']))) if w['long'] else '', *days, city, str(i % 2)] + ([w['shapes'].most_common(1)[0][0], w['trips'][w['shapes'].most_common(1)[0][0]]] if shape else [])))


if __name__ == '__main__':
    out = []
    for a in sys.argv[1:]:
        city, d = a.split('=', 1)
        feed(city, d, out)
    def order(r):
        c = r.split('\t')
        n = re.match(r'\d+', c[1])
        return (int(n.group()) if n else 9999, c[1], c[0], len(c[2]), c[2])  # (a sort leaves pairs together)
    out.sort(key=order)
    head = [f'#{k}\t{v}' for k, v in SOURCES.items()]
    raw = ('\n'.join(head + out) + '\n').encode()
    b = io.BytesIO()
    with gzip.GzipFile(fileobj=b, mode='wb', compresslevel=9, mtime=0) as z: z.write(raw)
    sys.stdout.buffer.write(b.getvalue())
    print(len(out), 'ways', len(raw), 'bytes', len(b.getvalue()), 'packed', file=sys.stderr)
