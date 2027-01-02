"""Run with a scratch directory argument and the art pipeline Python."""
from multiprocessing import get_context
from pathlib import Path
import os
import shutil
import subprocess
import sys
import numpy as np
from PIL import Image, ImageDraw, ImageFilter

D = Path(sys.argv[1]).resolve()
A = Path(__file__).resolve().parent.parent
N = 72


def stage():
    D.mkdir(parents=True, exist_ok=True)
    for target, source in dict(model='white_hart/mounted', colors='white_hart/mounted_colors',
                               base_knight='soldier_b/model', base_colors='robin2/colors',
                               hart_colors='white_hart/colors', paint='paint').items():
        shutil.copy(A/(source+'.py'), D/(target+'.py'))
    for name in ('knight', 'knight_mh', 'knight_colors', 'north_star', 'mounted_motion'):
        shutil.copy(A/'white_hart'/(name+'.py'), D)
    subprocess.run(['g++','-O3','-fPIC','-shared',A/'gbuf.cpp','-o',D/'gbuf.so'], check=True)
    np.savez(D/'poses.npz', cam=[.6,0,0])
    (D/'rim.txt').write_text('.24')


def frame(i):
    out = Image.new('RGB',(1440,424),'#202436')
    tmp = D/f'sheet{i}.png'
    paint.paint(i/N,tmp,30)
    with Image.open(tmp) as sheet:
        for k in range(3):
            tile = sheet.crop((680*k+100,108,680*k+580,532))
            shadow = Image.new('L',tile.size)
            ImageDraw.Draw(shadow).ellipse((99,314,381,387),145)
            out.paste((6,8,16),(480*k,0,480*k+480,424),shadow.filter(ImageFilter.GaussianBlur(16)))
            out.paste(tile,(480*k,0),tile)
    tmp.unlink()
    out.save(D/f'{i:03}.png')


if __name__ == '__main__':
    stage()
    sys.path.insert(0,str(D))
    import paint
    tones = paint.tones
    paint.tones = lambda key,pad: tones(key,pad,[6,4,11])
    with get_context('fork').Pool(int(os.getenv('JOBS',4))) as pool:
        pool.map(frame,range(N))
