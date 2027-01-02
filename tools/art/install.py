"""install.py FOLDER: puts FOLDER/pack/Characters into the game's folder; a file two characters share keeps the other's frames."""
import os,sys,struct;from pathlib import Path
def _people_dir():
    if os.environ.get('RH_PEOPLE_DIR'):return Path(os.environ['RH_PEOPLE_DIR'])
    if sys.platform=='darwin':
        base=Path(os.environ['XDG_DATA_HOME']) if os.environ.get('XDG_DATA_HOME') else Path.home()/'Library/Application Support'
    elif sys.platform=='win32':
        base=Path(os.environ.get('LOCALAPPDATA') or os.environ.get('APPDATA') or Path.home())
    else:
        base=Path(os.environ['XDG_DATA_HOME']) if os.environ.get('XDG_DATA_HOME') else Path.home()/'.local/share'
    return base/'robinhood-rs/remade'
S=Path(sys.argv[1])/'pack/Characters';T=_people_dir()/'Characters';T.mkdir(parents=True,exist_ok=True);new=shared=0
for p in sorted(S.glob('*.rhc')):
    a=p.read_bytes();q=T/p.name;b=q.read_bytes() if q.exists() else None;out=bytearray(b'RHCHAR01'+bytes(2048));n=0
    for j in range(128):
        for src in (a,b):
            if src is None:continue
            c,t,o,l=struct.unpack_from('<4I',src,8+16*j)
            if l:struct.pack_into('<4I',out,8+16*j,c,t,len(out),l);out+=src[o:o+l];n+=src is b;break
    tmp=T/('.'+p.name);tmp.write_bytes(out);tmp.replace(q);new+=1;shared+=n
print(new,'files installed;',shared,'frames of others kept')
