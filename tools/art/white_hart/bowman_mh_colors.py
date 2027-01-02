"""Dark stubble and a warm complexion under the russet hood."""
import numpy as np
from forester_colors import C, KIND, palette, shade

palette('portrait throat','602833','bd6741','ffca80')
palette('mouth','602d2b','803e32','a95740')
palette('iris','161621','283e34','718758')
palette('sclera','8a5143','e4b883','ffe1b5')
KIND.update(portrait='face',iris='print',sclera='print',mouth='print',brow='print')


def surface(tone,light,reflection,normal,uv,kind,noise):
    mask=kind=='face'
    x,y,z=uv[mask].T
    cheek=np.exp(-((abs(x)-1.65)/.86)**2-((z+.89)/.52)**2)
    beard=np.clip((-z-2.52+.53*abs(x))/.57,0,1)*np.clip(y-.5,0,1)
    shade_hood=np.clip((z+.64-.19*x)/1.52,0,1)*np.clip(y-1.,0,1)
    # Keep the beard and eye sockets legible when the whole face spans a few pixels.
    tone[mask]=.30+.54*light[mask]+.028*reflection[mask]**10-.034*cheek-.19*beard-.11*shade_hood
    muzzle=np.exp(-((z+2.42)/.46)**2-(x/1.32)**4)*np.clip(y-1,0,1)
    tone[mask]+=muzzle*(.37-tone[mask])*.86
    return tone
