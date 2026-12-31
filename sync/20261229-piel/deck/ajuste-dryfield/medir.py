"""Dryfield. Isolate the shader's ambient contribution before tone mapping."""
import math
def smooth(t):
    t=max(0,min(t,1))
    return t*t*(3-2*t)
def lit(y,z,ao,level,protected=False,black=False):
    sky=(.63,.84,1.23); floor=(1.42,.97,.56)
    target=(0.,)*3 if black else (.4,)*3
    down=smooth((y+.8)/1.6)
    budget=0 if black else min(1,.45*(1.994*math.hypot(.111,-.861,-.502)+.480*math.hypot(-.740,.673,.043))+.004)
    rim=(1-max(0,min(1,-z)))**3*(1-down)
    amount=0 if protected else level
    result=[]
    for c,s,g in zip(target,sky,floor):
        tint=s+(g-s)*down
        bounced=.4*tint*budget*(.44-.18*down)
        shaded=(c*.72+bounced+s*rim*budget*.115)*(1-.52*ao)
        result.append(c+(shaded-c)*amount)
    return result
for y,z,ao in [(-.8,-.6,0),(.8,-.6,0),(0,-1,.8),(-.3,-.1,.12)]:
    a,b,c=[lit(y,z,ao,t) for t in (0,.5,1)]
    assert lit(y,z,ao,1,True)==a
    assert lit(y,z,ao,1,black=True)==[0.,0.,0.]
    assert all(abs(2*v-u-w)<1e-6 for u,v,w in zip(a,b,c))
    print(y,z,ao,[[round(v*255) for v in rgb] for rgb in (a,b,c)])
for r in [0,.5,.9,1,1.5]:
    old=max(1-r*r,0)**2*(.18+.26*math.exp(-7*r*r))
    q=(r/1.85)**2
    new=max(1-q,0)**2*(.39+.36*math.exp(-10*q))
    print('radius',r,'opacity',round(old,3),round(new,3))
    assert old<new<=.75
