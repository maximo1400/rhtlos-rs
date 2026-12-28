"""like.py PACK REFERENCE: drops from PACK the frames REFERENCE does not have, so the same movements stay with the original"""
import sys,struct;from pathlib import Path
A,B=[Path(p)/'Characters' for p in sys.argv[1:3]];n=0
for p in sorted(A.glob('*.rhc')):
    a=p.read_bytes();q=B/p.name;b=q.read_bytes()[:2056] if q.exists() else None;out=bytearray(b'RHCHAR01'+bytes(2048));k=0
    for j in range(128):
        c,t,o,l=struct.unpack_from('<4I',a,8+16*j)
        if not l:continue
        if b is None or not struct.unpack_from('<4I',b,8+16*j)[3]:n+=1;continue
        struct.pack_into('<4I',out,8+16*j,c,t,len(out),l);out+=a[o:o+l];k+=1
    p.write_bytes(out) if k else p.unlink()
print(n,'frames dropped')
