"""Compare diffuse skin gains before albedo, gloss and highlight mapping."""
from pathlib import Path
import ast, math, re, statistics
root = Path(__file__).resolve().parent
data = (root.parent/'models.log').read_text(errors='replace')
cases = set(re.findall(r'^\[14:39:.*?bb455a4fa4b6bf73: lights on screen .*?LLM (.*), LCM (.*), BK (.*)$',data,re.M))
assert cases
dot=math.sumprod
def gain(lights, colors, bk, n, modern):
    diffuse, warmth = [], []
    for light in lights:
        length=math.hypot(*light)
        x=dot(light,n)/max(length,1e-5)
        if modern:
            t=min(abs(x)/.48,1)
            diffuse.append(length*(.14+.86*(x+math.hypot(x,.28))/(1+math.hypot(1,.28))))
            warmth.append(.32*length*(1-t*t*(3-2*t)))
        else:
            diffuse.append(length*(.055+.945*max(0,(x+.15)/1.15)))
            warmth.append(length*max(0,1-abs(x)/.45)**2)
    c=[max(0,b+dot(row,diffuse)+w*dot(row,warmth)) for b,row,w in zip(bk,colors,[.12,.035,.01])]
    y=dot(c,[.2126,.7152,.0722])
    if modern:
        return [(.58*v+.42*y)/(1+.42*max(y-1,0)) for v in c]
    return [(.88*v+.12*y)*k for v,k in zip(c,[.98,1,1.035])]
print(len(cases),'configuraciones')
for modern in [False,True]:
    values=[]
    for case in sorted(cases):
        lights,colors,bk=map(ast.literal_eval,case)
        for i in range(1024):
            z=-(i+.5)/1024
            r=math.sqrt(1-z*z)
            n=[r*math.cos(i*2.399963),r*math.sin(i*2.399963),z]
            rgb=gain(lights,colors,bk,n,modern)
            assert all(math.isfinite(x) and x>=0 for x in rgb)
            values.append(dot(rgb,[.2126,.7152,.0722]))
    assert gain([[0]*3]*3,colors,[0]*3,n,modern)==[0]*3
    q=statistics.quantiles(values,n=100)
    print('fase1' if modern else 'anterior',len(values),'P05 P50 P95',*[round(q[k],4) for k in (4,49,94)])
