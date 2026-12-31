"""Repair the fitted reload in the staging directory. Preserve frame IDs and timing."""
import json
import sys
from pathlib import Path
import numpy as np
from model import joints, unit, lerp


def repair(data, aliases):
    names = list(data['names'])
    reload = [joints(data, f'87_{i}') for i in range(16)]
    fixed = {}
    for i, pose in enumerate(reload):
        # The fitted grips flip through the torso between the pull and the lift.
        # Interpolate the rigid stock first, then place the hands along its axis.
        if 8 < i < 13:
            a,b = reload[8],reload[13]
            t = (i-8)/5
            axis = unit(lerp(a['axis'],b['axis'],t))
            side = lerp(a['cross'],b['cross'],t)
            origin = lerp(a['origin'],b['origin'],t)
            pose.update(origin=origin,axis=axis,cross=unit(side-axis*side.dot(axis)))
            for s,sign in [('L',1),('R',-1)]:
                hand = origin+sign*axis*lerp(1.15,4.7,t)
                wrist = lerp(a['wr'+s]-a['ha'+s],b['wr'+s]-b['ha'+s],t)
                pose['ha'+s] = hand
                pose['wr'+s] = hand+wrist
                pose['el'+s] = lerp(a['el'+s],b['el'+s],t)

    for i,pose in enumerate(reload):
        out = pose.copy()
        # Suppress isolated fit errors without delaying the crouch or the raise.
        for name in ('shL','shR','hiL','hiR','face','elL','elR'):
            out[name] = sum(w*reload[min(15,max(0,i+j))][name]
                            for j,w in zip(range(-2,3),(.08,.24,.36,.24,.08)))
        out['face'] = unit(out['face'])
        # Filter the shoulder direction without shrinking the torso on turns.
        center = (out['shR']+out['shL'])/2
        spine = unit(center-(out['hiR']+out['hiL'])/2)
        span = out['shR']-out['shL']
        side = unit(span-spine*span.dot(spine))
        radius = np.linalg.norm(pose['shR']-pose['shL'])/2
        out['shR'],out['shL'] = center+radius*side,center-radius*side
        fixed[f'87_{i}'] = out

    # The recoil fit swaps the shoulder direction. Follow the aiming pose
    # through release, with a small backwards kick to the upper body.
    recoil = joints(data,'93_2')
    aim = fixed['87_15']
    for name in ('shL','shR','hiL','hiR','elL','elR','face'):
        recoil[name] = aim[name].copy()
    for s in 'LR':
        recoil['sh'+s] -= .55*aim['axis']
    fixed['93_2'] = recoil
    for key, source in aliases.items():
        if source in fixed and key in data:
            for name,value in fixed[source].items():
                data[key][names.index(name)] = value


if __name__ == '__main__':
    folder = Path(sys.argv[1])
    data = dict(np.load(folder/'poses.npz'))
    repair(data,json.loads((folder/'aliases.json').read_text()))
    np.savez(folder/'poses.npz',**data)
