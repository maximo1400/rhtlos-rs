"""ids.py PACK_A PACK_B: frames only in one of two packs"""
import sys,struct;from pathlib import Path
def ids(p):
    o=set()
    for f in Path(p,'Characters').glob('*.rhc'):
        b=f.read_bytes()[:2056];o|={int(f.stem)*128+j for j in range(128) if struct.unpack_from('<4I',b,8+16*j)[3]}
    return o
a,b=map(ids,sys.argv[1:3]);print(len(a),len(b),'only first',len(a-b),'only second',len(b-a))
