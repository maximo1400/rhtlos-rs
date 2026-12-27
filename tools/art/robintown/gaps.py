"""gaps.py FOLDER: which of the character's frames the pack lacks"""
import struct,pathlib,sys,io,contextlib;D=pathlib.Path(__file__).parent;sys.path[:0]=['tools',str(D)]
with contextlib.redirect_stdout(io.StringIO()): from look import *
have=set()
for p in (D/sys.argv[1]/'Characters').glob('*.rhc'):
    b=p.read_bytes();have|={int(p.stem)*128+j for j in range(128) if struct.unpack_from('<4I',b,8+16*j)[3]}
miss={}
for a,gs in byid.items():
    for g in gs:
        for k,f in enumerate(g['frames']):
            if f[0] not in have: miss.setdefault(a,set()).add(k)
print(len(have),'packed; missing',miss)
