import math,random
import numpy as np
def pts(s):
    o=[]
    for t in s.split():
        c=t.endswith('!'); x,y=t.rstrip('!').split(','); o.append((float(x),float(y),c))
    return o
def sm(s,close=True,k=.17):
    """weiche Kurve durch Punkte; '!' = harte Ecke"""
    p=pts(s) if isinstance(s,str) else s; n=len(p)
    def tan(i):
        if p[i][2] or (not close and i in(0,n-1)): return 0,0
        a,b=p[(i-1)%n],p[(i+1)%n]; return b[0]-a[0],b[1]-a[1]
    d='M%.1f %.1f'%p[0][:2]
    for i in range(n if close else n-1):
        a,b=p[i],p[(i+1)%n]; L=math.hypot(b[0]-a[0],b[1]-a[1])
        def h(t):
            m=math.hypot(*t); 
            return (0,0) if m==0 else (t[0]/m*min(m*k,L*.4),t[1]/m*min(m*k,L*.4))
        ta,tb=h(tan(i)),h(tan((i+1)%n))
        d+=' C%.1f %.1f %.1f %.1f %.1f %.1f'%(a[0]+ta[0],a[1]+ta[1],b[0]-tb[0],b[1]-tb[1],b[0],b[1])
    return d+('Z' if close else '')
def P(s,fill,**k): return f'<path fill="{fill}" d="{sm(s,**k)}"/>'
def S(s,col,w,cap='round'): return f'<path fill="none" stroke="{col}" stroke-width="{w}" stroke-linecap="{cap}" stroke-linejoin="round" d="{sm(s,False)}"/>'
def G(id,tr,*c): return f'<g id="{id}"'+(f' transform="{tr}"' if tr else '')+'>\n'+'\n'.join(c)+'\n</g>\n'
