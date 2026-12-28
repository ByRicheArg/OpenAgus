#!/usr/bin/env python3
"""Makes src/bus_routes.tsv.gz: where each line runs, by branch and way, from the same feeds as
armar.py (for the lines OpenStreetMap lacks, in the list of GPS tracks to trace).

    recorridos.py buenos-aires=FEED_DIR ... > src/bus_routes.tsv.gz

First its stops, `@name` and the place; then a row for each way: city, line, branch, company, from,
to, the way as an encoded polyline (five decimals) and its stops, by their place in the list
(`12-40 7`: from the 12th to the 40th, then the 7th).
"""
import collections, csv, gzip, io, math, re, sys
import armar


def simple(p, off):
    """The points without those nearer than `off` metres to the line through the others."""
    k = math.cos(math.radians(p[0][0])) * 111320
    q = [(x * k, y * 110570) for y, x in p]
    keep, todo = {0, len(p) - 1}, [(0, len(p) - 1)]
    while todo:
        a, b = todo.pop()
        (x0, y0), (x1, y1) = q[a], q[b]
        dx, dy = x1 - x0, y1 - y0
        l = dx * dx + dy * dy
        far, at = off, None
        for i in range(a + 1, b):
            x, y = q[i]
            t = max(0, min(1, ((x - x0) * dx + (y - y0) * dy) / l)) if l else 0
            d = math.hypot(x - x0 - dx * t, y - y0 - dy * t)
            if d > far: far, at = d, i
        if at is not None:
            keep.add(at)
            todo += [(a, at), (at, b)]
    return [p[i] for i in sorted(keep)]


def encoded(p):
    out, last = [], (0, 0)
    for c in ((round(a * 1e5), round(b * 1e5)) for a, b in p):
        for v, w in zip(c, last):
            n = v - w
            n = ~(n << 1) if n < 0 else n << 1
            while n >= 32:
                out.append(chr((32 | n & 31) + 63))
                n >>= 5
            out.append(chr(n + 63))
        last = c
    return ''.join(out)


RANKS = {'DR.': 'Dr.', 'DRA.': 'Dra.', 'GRAL.': 'Gral.', 'PRES.': 'Pres.', 'CNEL.': 'Cnel.', 'ALTE.': 'Alte.', 'ING.': 'Ing.', 'GDOR.': 'Gdor.', 'BRIG.': 'Brig.', 'TTE.': 'Tte.', 'CAP.': 'Cap.', 'CDRO.': 'Cdro.', 'PJE.': 'Pje.', 'INT.': 'Int.', 'PTE.': 'Pte.'}


def called(s):
    """A stop's name as people write it: `1588 RAMOS MEJIA JOSE MARIA DR. AV.` is the city's way
    of saying Av. Dr. Ramos Mejia Jose Maria 1588."""
    s = re.sub(r'\s*_\s*', ' y ', armar.whole(s))
    m = re.match(r'(\d+) (?!DE [A-Z]+( |$)(?!AV))(.*\D)$', s)
    if m or re.match(r'\d{3,} .*\D$', s):
        n, s = s.split(' ', 1)
        front = []
        while ' ' in s and (s.rsplit(' ', 1)[1] == 'AV.' or s.rsplit(' ', 1)[1] in RANKS):
            s, w = s.rsplit(' ', 1)
            front.append('Av.' if w == 'AV.' else RANKS[w])
        s = ' '.join(front + [armar.title(s) if s[:3] != 'DE ' else 'de ' + armar.title(s[3:]), n])
    else:
        s = armar.title(s)
    s = re.sub(r'\bAvenida (?=\S)', 'Av. ', s)
    s = re.sub(r'\bAV\.', 'Av.', s)
    s = re.sub(r'(?<= y )' + r'([a-z])', lambda m: m[0].upper(), s)
    for a, b in RANKS.items(): s = re.sub(r'(?<!\S)' + re.escape(a), b, s)
    return s


def spans(n):
    out = []
    for x in n:
        if out and out[-1][1] + 1 == x: out[-1][1] = x
        else: out.append([x, x])
    return ' '.join(str(a) if a == b else f'{a}-{b}' for a, b in out)


if __name__ == '__main__':
    rows, stops, known = [], [], {}
    for a in sys.argv[1:]:
        city, d = a.split('=', 1)
        shapes = collections.defaultdict(list)
        for r in armar.rows(d, 'shapes'): shapes[r['shape_id']].append((int(r['shape_pt_sequence']), float(r['shape_pt_lat']), float(r['shape_pt_lon'])))
        ways = []
        armar.feed(city, d, ways, shape=True)
        ways = [w.split('\t') for w in ways]
        wanted, calls = {w[-1] for w in ways}, collections.defaultdict(list)
        with open(f'{d}/stop_times.txt', encoding='utf-8-sig', newline='') as h:
            for r in csv.DictReader(h) if city != 'buenos-aires' else ():
                if r['trip_id'] in wanted: calls[r['trip_id']].append((int(r['stop_sequence']), r['stop_id']))
            if city == 'buenos-aires':
                # (a thousand million letters: the quick way through)
                c = {n: i for i, n in enumerate(next(h).strip().split(','))}
                t, q, s = c['trip_id'], c['stop_sequence'], c['stop_id']
                for l in h:
                    r = l.split(',')
                    if r[t].strip('"') in wanted: calls[r[t].strip('"')].append((int(r[q]), r[s].strip('"')))
        S = {r['stop_id']: r for r in armar.rows(d, 'stops')}
        for *w, shape, trip in ways:
            p = [x[1:] for x in sorted(shapes.get(shape, []))]
            if len(p) < 2: continue
            mine = []
            for _, i in sorted(calls[trip]):
                if i not in S: continue
                k = (city, i)
                if k not in known:
                    known[k] = len(stops)
                    name = called(S[i]['stop_name'])
                    stops.append(f"@{name}\t{encoded([(float(S[i]['stop_lat']), float(S[i]['stop_lon']))])}")
                mine.append(known[k])
            rows.append('\t'.join([*w[:6], encoded(simple(p, 4.0)), spans(mine)]))
    raw = ('\n'.join(stops + rows) + '\n').encode()
    b = io.BytesIO()
    with gzip.GzipFile(fileobj=b, mode='wb', compresslevel=9, mtime=0) as z: z.write(raw)
    sys.stdout.buffer.write(b.getvalue())
    print(len(rows), 'ways', len(stops), 'stops', len(raw), 'bytes', len(b.getvalue()), 'packed', file=sys.stderr)
