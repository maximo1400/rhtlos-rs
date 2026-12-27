"""The drawn sword: sw0 the middle of the fist, sw1 the point. Needs materials steel, scabbard (guard), leather."""
import numpy as np
def add_sword(m,J):
    if 'swF' not in J or 'sw0' not in J: return
    from model import unit,lerp
    a,b=J['sw0'],J['sw1'];d=unit(b-a);f=J['haR']-J['elR'];w=unit(np.cross(np.cross(d,f),d)) if np.linalg.norm(np.cross(d,f))>.5 else unit(np.cross(d,(.3,.5,.8)));sd=np.cross(d,w);old=m.line;m.line=.3
    k=lambda t:a+d*t;n=np.linalg.norm(b-a)
    m.tube('steel',[k(1.5),k(n*.5),k(n*.86),k(n)],[(.72,.3),(.68,.28),(.56,.24),(.12,.1)],4,up=w)          # edge, flat, edge, flat
    m.tube('guard',[k(1.55)-w*2.1,k(1.7),k(1.55)+w*2.1],[.36,.48,.36],6);m.tube('guard',[k(-1.6),k(1.5)],[.5,.5],6);m.oval('guard',k(-2.1),(w,sd,d),(.72,.72,.65),8,4);m.line=old
def fist(m,c,d,arm,q):
    """A gloved hand shut round a grip that runs along d."""
    f=arm-d*np.dot(arm,d);n=np.linalg.norm(f);f=f/n if n>.15 else np.cross(d,(.6,.6,.5));f=f/np.linalg.norm(f);s=np.cross(d,f);old=m.line;m.line=.3
    m.oval('glove',c-f*.35,(d,s,f),(1.7,1.35,1.35),12,6)
    for i in range(4):
        o=c+d*(1.15-.78*i);m.tube('glove',[o+s*q*1.15+f*.1,o+f*1.2+s*q*.55,o+f*1.1-s*q*.65,o-s*q*1.05+f*.2],[.52,.5,.48,.4],6)
    m.tube('glove',[c+d*1.3-f*.6,c+d*1.55+f*.45-s*q*.7],[.62,.5],6);m.line=old
