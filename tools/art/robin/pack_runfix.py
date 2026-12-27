"""pack_runfix.py OUTDIR [RENDERS] : the corrected run frames in complete bank files; every other frame byte for byte from the installed ones."""
import sys;OUT=sys.argv[1];SRC=sys.argv[2] if len(sys.argv)>2 else 'out2'
from pathlib import Path
D=Path(__file__).parent;code=(D/'pack.py').read_text().split('\nnew_={}')[0].replace('__file__',repr(str(D/'pack.py')));exec(code)
K=[(10,k) for k in range(9,16)]+[(9,0),(12,0)];I=Path.home()/'.local/share/robinhood-rs/remade/Characters'
_new=new
def new(a,k,d,src='out2'): return _new(a,k,d,SRC)
ids={}
for a,k in K:
    for d in range(16): ids.setdefault(byid[a][d]['frames'][k][0],(a,k,d))
use={}
for a,gs in byid.items():
    for d in range(16):
        for k,f in enumerate(gs[d]['frames']):
            if f[0] in ids: use.setdefault((a,k),[]).append(d)
print(len(ids),'bank frames; shown by',{f'{a}_{k}':len(v) for (a,k),v in use.items()})
made={}
for a,k in K: made|=frame((a,k,{i for i,j in ids.items() if j[:2]==(a,k)}))[0]
E=lambda b,j:struct.unpack_from('<4I',b,8+16*j)
M=Path(OUT);M.mkdir(parents=True,exist_ok=True);same=kept=0
for g in sorted({i//128 for i in made}):
    old=(I/f'{g:05}.rhc').read_bytes();b=bytearray(old[:8]+bytes(2048))
    for j in range(128):
        c,t,o,l=E(old,j)
        if not l: assert g*128+j not in made;continue
        q=old[o:o+l]
        if g*128+j in made: n=zlib.compress(made[g*128+j],9);same+=n==q;q=n
        else: kept+=1
        struct.pack_into('<4I',b,8+16*j,c,t,len(b),len(q));b+=q
    (M/f'{g:05}.rhc').write_bytes(b)
print(len(made),'new,',same,'of them equal to the installed;',kept,'others kept; files',[p.name for p in sorted(M.glob('*.rhc'))])
