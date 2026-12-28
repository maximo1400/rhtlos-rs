"""cover.py [NAME...]: which movements of each figure the installed pack leaves to the original, wholly or in part. Run in the worktree"""
import sys,struct;from pathlib import Path
sys.path.insert(0,'tools');from rhsprites import *
have=set()
for p in (Path.home()/'.local/share/robinhood-rs/remade/Characters').glob('*.rhc'):
    b=p.read_bytes()[:2056];have|={int(p.stem)*128+j for j in range(128) if struct.unpack_from('<4I',b,8+16*j)[3]}
for f in sorted((DATA_DIR/'Characters').glob('*.rhs')):
    if sys.argv[1:] and not any(n.lower() in f.stem.lower() for n in sys.argv[1:]):continue
    A={}
    for o in read_rhs(f)[:1]:
        for g in o['groups']:A.setdefault(g['flags'],[]).append([x[0] in have for x in g['frames']])
    if not A or not any(any(g) for G in A.values() for g in G):continue
    print(f.stem,len(A),'original',[a for a,G in A.items() if not any(map(any,G))],'mixed',[a for a,G in A.items() if any(map(any,G)) and not all(map(all,G))])
