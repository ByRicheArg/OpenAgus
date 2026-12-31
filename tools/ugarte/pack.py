#!/usr/bin/env python3
"""Packs the light copies of the Ugarte Europeo IV into assets/ugarte/ugarte.zip.

The copies are made by the test `light_copy::tests::a_real_bus_to_look_at` with the bus
unpacked in REAL_BUS, MADE=<folder> and PAINTS=x,0,1,2,3,4,5,6,7. Usage: pack.py <folder>
"""
import hashlib, io, os, re, sys, zipfile
from PIL import Image

src = os.path.join(sys.argv[1], 'Vehicles', 'OpenAgus_IA')
out = os.path.join(os.path.dirname(__file__), '..', '..', 'assets', 'ugarte', 'ugarte.zip')
BASE = 'MB_Ugarte_Europeo_4_OH1618_2011_Ugarte'
CREDITS = ('Ugarte Europeo IV OH1618 L-SB en version liviana para la IA, sin interior, scripts ni sonidos.\n'
           'Modelo 3D: El Rishe (Riche). Exportado a OMSI, algunas texturas y sistemas: Lucas Aranda.\n'
           'Skins 582 y 110: Lucas Aranda. Skins 126 y Empresa Linea 216: Santino Giupponi. Skin 105: Juan Abramowitz.\n'
           'PROHIBIDA LA CONVERSION A OTROS SIMULADORES (PBSU).')
stems = {}
for f in os.listdir(src):
    if f.endswith('.bus'):
        m = re.search(r'Linea_(\d+)', f)
        stems[m.group(1) if m else '000'] = f[:-4]
MARK = 'UgarteIV_XXX'


def model(stem, part):
    """A model with its pictures' names changed (each has its length before it)."""
    b = open(os.path.join(src, 'model', stem + part), 'rb').read()
    def sub(m):
        name = (MARK + m.group(1).decode() + '.jpg').encode()
        return bytes([len(name)]) + name
    return re.sub(b'.' + re.escape(stem.encode()) + rb'(_\d)\.png', sub, b, flags=re.S)


sets, z = {}, zipfile.ZipFile(out, 'w', zipfile.ZIP_DEFLATED, compresslevel=9)
def put(name, data):
    z.writestr(zipfile.ZipInfo(name, (2026, 12, 31, 0, 0, 0)), data, zipfile.ZIP_DEFLATED, 9)
parts = ['.o3d', '_medio.o3d', '_lejos.o3d', '_r0.o3d', '_r1.o3d', '_r2.o3d', '_r3.o3d']
for code, stem in sorted(stems.items()):
    for p in parts:
        data = model(stem, p)
        key = (p, hashlib.sha1(data).hexdigest())
        sets.setdefault(key, [data, []])[1].append(code)
    cfg = open(os.path.join(src, 'model', stem + '.cfg')).read().replace(stem, MARK)
    put(f'{code}/model/{MARK}.cfg', cfg)
    bus = open(os.path.join(src, stem + '.bus')).read().replace(stem, MARK)
    bus = re.sub(r'\[friendlyname\]\n.*\n.*\n.*\n', f'[friendlyname]\nUgarte\nEuropeo IV OH1618 (IA)\n{"Blanco" if code == "000" else "Linea " + code}\n', bus)
    bus = re.sub(r'\[description\]\n.*\n\[end\]', f'[description]\n{CREDITS}\n[end]', bus)
    assert CREDITS in bus and 'Europeo IV OH1618 (IA)' in bus
    put(f'{code}/{MARK}.bus', bus)
    for i in range(20):
        p = os.path.join(src, 'texture', f'{stem}_{i}.png')
        if not os.path.exists(p): break
        buf = io.BytesIO()
        Image.open(p).convert('RGB').save(buf, 'JPEG', quality=91, subsampling=0, optimize=True)
        put(f'{code}/texture/{MARK}_{i}.jpg', buf.getvalue())
# (a model that several paints share is there once, all their numbers in its folder's name)
for (p, _), (data, codes) in sets.items():
    put(f'{"-".join(codes)}/model/{MARK}{p}', data)
put('LEEME.txt', CREDITS + '\n')
z.close()
print(os.path.getsize(out), len(sets))
