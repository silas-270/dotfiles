"""Rechnet alle Animationsbilder des Mini-Kosmonauten vor -> kosmonaut-frames.json.gz"""
import gzip,json,sys,numpy as np,mini as M,kosmo as K
from multiprocessing import Pool
ROWS,COLS=16,34
SC=5.75/(ROWS*M.ASP)
def pose(b=M.STAND,**k): return dict(b,**k)
ST=M.STAND
def crouch(d,**k):
    return pose(drop=d,knR=(-.56,.95+d*.35,.25+d*.8),knL=(.56,.95+d*.35,.25+d*.8),ftR=(-.52,.28+d,0),ftL=(.52,.28+d,0),**k)
back=dict(elR=(-1.3,2.35,-.25),haR=(-1.5,1.75,-.55),elL=(1.3,2.35,-.25),haL=(1.5,1.75,-.55))
wide=dict(elR=(-1.5,2.8,.2),haR=(-1.95,3.2,.5),elL=(1.5,2.8,.2),haL=(1.95,3.2,.5))
mid=dict(elR=(-1.45,2.5,.2),haR=(-1.95,2.45,.5),elL=(1.45,2.5,.2),haL=(1.95,2.45,.5))
Y=-38
C0=crouch(.12,yaw=Y,**mid)
HOP=[(0,C0),(.10,crouch(.5,yaw=Y,**back)),(.194,pose(yaw=Y,lean=9,knR=(-.5,.92,-.05),ftR=(-.52,.24,-.2),knL=(.5,.92,-.05),ftL=(.52,.24,-.2))),
 (.42,pose(yaw=Y,lean=4,knR=(-.55,1.2,.65),ftR=(-.55,.6,.4),knL=(.5,.85,-.2),ftL=(.52,.3,-.6),**wide)),
 (.66,pose(yaw=Y,lean=0,knR=(-.55,1.15,.5),ftR=(-.55,.5,.5),knL=(.5,1.0,.1),ftL=(.52,.38,-.2),**wide)),
 (.9,pose(yaw=Y,lean=-4,knR=(-.55,1.0,.35),ftR=(-.55,.3,.5),knL=(.52,.98,.3),ftL=(.54,.3,.4),**mid)),(1,C0)]
S0=pose(yaw=-20)
up=lambda x:pose(yaw=-20,elL=(1.75,2.75,.35),haL=(1.75+x,3.75,.7))
def lerp(a,b,u):
    u=u*u*(3-2*u);return {k:tuple(np.array(a[k])*(1-u)+np.array(b[k])*u) if isinstance(a[k],tuple) else a[k]*(1-u)+b[k]*u for k in a}
def at(keys,t):
    for (a,p),(b,q) in zip(keys,keys[1:]):
        if t<=b: return lerp(p,q,(t-a)/(b-a))
    return keys[-1][1]
# Reinlehnen vom rechten Bildrand (nur die linke Bildhaelfte ist zu sehen, daher cx)
G0=pose(yaw=-18,roll=13,cx=-.9)
gup=lambda x:dict(G0,elR=(-1.75,2.75,.35),haR=(-1.75-x,3.7,.7))
GS=dict(G0,elR=(-1.95,3.1,.5),haR=(-1.2,4.3,1.15))
def right(p): return dict(p,yaw=-p['yaw'])
def lin(n,end=True): return np.linspace(0,1,n,endpoint=end)
SEQ=dict(hopL=[at(HOP,t) for t in lin(30,False)],
 hopR=[right(at(HOP,t)) for t in lin(30,False)],
 settle=[at([(0,C0),(.35,crouch(.42,yaw=Y+5,**mid)),(1,S0)],t) for t in lin(10)],
 stand=[S0],
 raise_=[lerp(S0,up(.3),t) for t in lin(5)],
 wave=[up(.3+.36*np.sin(2*np.pi*t)) for t in lin(8,False)],
 greet_up=[lerp(G0,gup(.25),t) for t in lin(6)],
 greet_wave=[gup(.25+.36*np.sin(2*np.pi*t)) for t in lin(8,False)],
 salute=[lerp(G0,GS,t) for t in lin(6)],
 turn=[at([(0,S0),(.5,crouch(.18,yaw=0,**mid)),(1,right(C0))],t) for t in lin(12)])
def one(P):
    P=dict(P)
    l,m=M.render(P,COLS,ROWS,SC,P.pop('cx',0),2.75);o,_=M.ascii_(l,m)
    R=[];
    for r in range(ROWS):
        tx=''.join(o[r]);ms='';bs=''
        for c in range(COLS):
            a=m[r*8:r*8+8,c*4:c*4+4].ravel();b=l[r*8:r*8+8,c*4:c*4+4].ravel()
            w=(b+.02)*(a>0)
            if tx[c]==' ' or w.sum()<=0: ms+=' ';bs+=' ';continue
            k=np.bincount(a,w,12).argmax();ms+=' svrm'[k] if k<5 else 's'
            bs+=str(int(np.clip(b[a==k].mean()*9.99,0,9)))
        R.append([tx.rstrip(),ms.rstrip(),bs.rstrip()])
    return R
if __name__=='__main__':
    names=list(SEQ);flat=[p for n in names for p in SEQ[n]]
    with Pool(6) as q:R=q.map(one,flat,2)
    out={};i=0
    for n in names: out[n.rstrip('_')]=R[i:i+len(SEQ[n])];i+=len(SEQ[n])
    with gzip.GzipFile(sys.argv[1] if len(sys.argv)>1 else 'kosmonaut-frames.json.gz','wb',mtime=0) as f:
        f.write(json.dumps(dict(cols=COLS,rows=ROWS,cell=[9,20,11*96/72,15],seq=out)   # cell: Breite, Hoehe, Schriftgroesse, Grundlinie
               ).encode())
    print({n:len(v) for n,v in out.items()})
