"""Material detail in model space so marks follow the limb through a turn."""
import numpy as np


def surface(tone, light, reflection, normal, uv, kind, noise):
    t = .87*tone+.035
    mail = kind == 'rings'
    g = uv[mail]/.78
    row = np.floor(g[:,2])
    link = np.cos(np.pi*(g[:,0]+row))*np.cos(np.pi*g[:,1])
    t[mail] = .14+.37*light[mail]+(.14+.23*light[mail])*link+.13*noise(g*1.4)
    steel = np.isin(kind,['metal','metal2'])
    t[steel] = .16+.39*light[steel]+.53*reflection[steel]**15+.12*noise(uv[steel]*1.3)
    leather = kind == 'leather'
    t[leather] += .15*noise(uv[leather]*[.8,.8,1.6])
    cloth = kind == 'cloth'
    p = uv[cloth]
    t[cloth] += .13*noise(p*[.8,.8,.19])+.07*noise(p*2.1)
    return t+.15*np.maximum(-normal[:,0],0)**4
