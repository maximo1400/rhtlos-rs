# crowd.sh PACK OUT [rhshots options]: the same place with the original people and with PACK, side by side in OUT/c.png.
# M=MISSION@X,Y  C="x0 y0 x1 y1" crop  Z zoom  T seconds
P=$1;O=$2;shift 2;R=~/.cache/robinhood-rs/remake;mkdir -p $O/a $O/b;rm -f $O/a/*.png $O/b/*.png;cd ~/Projects/RobinHood
export SDL_VIDEODRIVER=offscreen SDL_AUDIODRIVER=dummy
for v in a b;do [ $v = a ]&&D=/nonexistent||D=$P
RH_PEOPLE_DIR=$D nice $R/bin/rhshots $O/$v "$M" --data game --zoom ${Z:-3} --size 1600x1000 --time ${T:-1} --remade "$@" >$O/$v.log 2>&1||tail -3 $O/$v.log;done
$R/blender/bin/python - "$O" "${C:-0 0 1600 1000}" <<'P'
import sys,glob
from PIL import Image
o=sys.argv[1];c=tuple(map(int,sys.argv[2].split()))
a,b=[Image.open(sorted(glob.glob(f'{o}/{v}/*_remade.png'))[0]).convert('RGB').crop(c) for v in 'ab']
w,h=a.size;m=Image.new('RGB',(2*w+8,h));m.paste(a,(0,0));m.paste(b,(w+8,0));m.save(o+'/c.png');print(m.size)
P
