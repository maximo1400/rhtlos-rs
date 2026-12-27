#!/bin/bash
# packall.sh : judge c0, pack each colouring (cN/pack), join them in pack/ for the game (env JOBS)
cd ~/.t3/worktrees/RobinHood/remake-map; R=~/.cache/robinhood-rs/remake; S=$R/soldier_a; py=$R/blender/bin/python; export OMP_NUM_THREADS=1 OPENBLAS_NUM_THREADS=1 JOBS=${JOBS:-3} DROP=118,119,120,121,127,178,179
for v in 0 1 2 3 4 5; do echo "A0$v"; nice -n 19 $py $R/people/pack_fig.py $S/c$v; done > $S/pack.log 2>&1
nice -n 19 $py - $S <<'P'
import sys,struct;from pathlib import Path
S=Path(sys.argv[1]);T=S/'pack/Characters';T.mkdir(parents=True,exist_ok=True);[p.unlink() for p in T.glob('*.rhc')];E={}
for v in range(6):
    for p in (S/f'c{v}/pack/Characters').glob('*.rhc'):
        a=p.read_bytes()
        for j in range(128):
            c,t,o,l=struct.unpack_from('<4I',a,8+16*j)
            if l: E.setdefault(p.name,{}).setdefault(j,(c,t,a[o:o+l]))
n=0
for f,d in E.items():
    b=bytearray(b'RHCHAR01'+bytes(2048))
    for j,(c,t,x) in sorted(d.items()): struct.pack_into('<4I',b,8+16*j,c,t,len(b),len(x));b+=x
    (T/f).write_bytes(b);n+=len(b)
print('all six:',sum(map(len,E.values())),'pictures',len(E),'files',n>>20,'MB')
P
