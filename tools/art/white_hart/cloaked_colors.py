"""Amber wool, russet lining, fur mantle and oak-leaf embroidery."""
import os
import numpy as np
from officer_colors import C,KIND,palette,shade,surface as armour

palette('cloak','2c1011','984014','ed9c37')
palette('lining sleeve cuff collar','200c18','72211a','cb5032')
palette('scab','140c18','4c2317','ac5d2c')
palette('fur','200f16','79482d','f2c687')
palette('vine edge','471704','dc8118','ffeb90')
KIND.update(fur='fur',vine='vine',edge='metal')


def surface(tone,light,reflection,normal,uv,kind,noise):
    v=armour(tone,light,reflection,normal,uv,kind,noise)
    mask=kind=='fur'
    p=uv[mask].copy()
    p[:,0]+=.64*p[:,2]+.25*noise(p*.75)
    v[mask]=.11+.46*light[mask]+.38*noise(p*[3,.4,1.85])+.17*noise(p*[5,.8,2.3])
    # Two gilt rails and a winding stem, with alternating lobed leaves.
    mask=kind=='vine'
    x,_,h=uv[mask].T
    u=x*2.1
    z=(h+47)/4.41
    mid=.5+.09*np.sin(u)
    leaf=np.abs((u+np.pi)%(2*np.pi)-np.pi)/np.pi
    ornament=(abs(z-mid)<.045)|(z<.1)|(z>.91)
    for side in (-1,1):
        along=(z-mid)*side
        across=leaf-.47-side*(along-.15)*1.42
        ornament|=((across/.33)**2+((along-.18)/.17)**2<1+.21*np.sin(62*along))
    v[mask]=np.where(ornament,.44+.33*light[mask],.035+.125*light[mask])
    return v


_amber = C.copy()


def uniform(character):
    """Preserve the faction colour on the back, sleeves and lining."""
    C.update(_amber)
    if character == 'Officer03.rhs':
        palette('cloak','210b18','881932','f2594b')
        palette('lining sleeve cuff collar','170d21','48152a','aa3541')
        palette('fur','1d1019','895536','ffd996')
        palette('hem scab','170d21','591527','b64836')
        palette('vine edge','410f1a','e88c28','fff2aa')
    elif character == 'Officer04.rhs':
        palette('cloak','080812','262638','686983')
        palette('lining sleeve cuff collar','140c16','471827','9c3440')
        palette('fur','100e1b','50464a','d4c6ac')
        palette('hem scab','090917','262432','666278')
        palette('skirt mail','0a0a11','453f44','c2afa1')
        palette('vine edge','171321','b19764','ffebae')
    elif character == 'Officer05.rhs':
        palette('cloak','08171b','165243','66a96a')
        palette('lining sleeve cuff collar','0b161a','203d33','588364')
        palette('fur','21151a','705037','eac486')
        palette('hem scab','0c1b20','155646','5f9864')
        palette('vine edge','162617','d89a39','fff4ae')


uniform(os.environ.get("CHARACTER", "Officer02.rhs"))
