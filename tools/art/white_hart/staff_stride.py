"""Render a one-second loop from a staged staff_mh build.

Run python tools/art/white_hart/staff_stride.py BUILD_DIR from the project root.
The 60 images in BUILD_DIR/stride are a turntable study with fixed views.
The game uses the original sprite timing.
"""
import sys
from pathlib import Path
sys.path.insert(0, str(Path(sys.argv[1]).resolve()))
import paint as p
from model import stride

from PIL import Image
from multiprocessing import get_context

p.joints=lambda z,i: stride(z,i/60)
tones=p.tones
p.tones=lambda key,pad:tones(key,pad,[8,10,12])
def frame(i):
    f=p.D/'stride'/f'{i:02}.png'
    p.paint(i,f)
    im=Image.open(f)
    out=Image.new('RGB',(960,380),'#202436')
    for k in range(3):
        tile=im.crop((k*440+60,30,k*440+380,410))
        out.paste(tile,(320*k,0),tile)
    out.save(f)
if __name__=='__main__':
    (p.D/'stride').mkdir(exist_ok=True)
    with get_context('fork').Pool(6) as pool:pool.map(frame,range(60))
