"""Mini-Kosmonaut: eigenes, stark vereinfachtes Modell fuer 12-20 Zeilen Hoehe."""
import numpy as np, kosmo as K, glyph as G
from kosmo import V,sph,cap,box,cyl,smin,rot,ln
from PIL import Image
SUIT,VISOR,RED,METAL=K.SUIT,K.VISOR,K.RED,K.METAL
ASP=20/9          # Zellenverhaeltnis der Schrift im Overlay (wie im Terminal)
STAND=dict(yaw=-30,lean=0,drop=0,
  elR=(-1.25,2.35,.15),haR=(-1.3,1.65,.45),elL=(1.25,2.35,.15),haL=(1.3,1.65,.45),
  knR=(-.5,.95,.1),ftR=(-.52,.28,0),knL=(.5,.95,.1),ftL=(.52,.28,0))
def scene(p,P,want=False):
    R=rot('z',P.get('roll',0))@rot('y',P['yaw'])@rot('x',P['lean']);c=V(0,1.6,0)
    q=(p-V(0,-P['drop'],0)-c)@R+c
    J={k:V(*v) for k,v in P.items() if isinstance(v,tuple)}
    hc=V(0,4.1,.05);out=[]
    add=lambda d,m:out.append((d,m))
    add(sph(q,hc,1.32),0)
    add(cyl(q,V(0,2.86,0),V(0,3.06,0),.86,.08),RED)
    d=box(q,V(0,2.2,0),V(.82,.82,.6),.45)
    add(d,SUIT)
    add(box(q,V(0,2.45,-.9),V(.75,.95,.42),.2),METAL)
    add(box(q,V(0,2.25,.62),V(.36,.24,.14),.06),RED)
    for sh,e,h in((V(-.85,2.62,0),'elR','haR'),(V(.85,2.62,0),'elL','haL')):
        add(smin(cap(q,sh,J[e],.36,.33),cap(q,J[e],J[h],.33,.3),.1),SUIT)
        u=(J[h]-J[e])/np.linalg.norm(J[h]-J[e])
        add(sph(q,J[h]+u*.18,.36),METAL)
    for s,k,f in((-1,'knR','ftR'),(1,'knL','ftL')):
        add(smin(cap(q,V(s*.42,1.5,0),J[k],.46,.42),cap(q,J[k],J[f]+V(0,.2,0),.42,.4),.1),SUIT)
        add(cap(q,J[f]+V(0,0,-.1),J[f]+V(0,-.02,.42),.34,.31),METAL)
    D=np.stack([o[0] for o in out])
    if not want:return D.min(0)
    i=D.argmin(0);M=np.array([o[1] for o in out])[i]
    h=(q-hc)/1.32;a=(h[:,0]/.8)**2+((h[:,1]+.05)/.62)**2
    M=np.where(M==0,np.where((h[:,2]>0)&(a<1),VISOR,SUIT),M)
    return D[i,np.arange(len(i))],M,h
def march(o,d,P,n=60,tmax=24):
    t=np.zeros(len(o));act=np.arange(len(o));hit=np.zeros(len(o),bool)
    for _ in range(n):
        s=scene(o[act]+d[act]*t[act,None],P);t[act]+=s*.95
        h=s<.006;hit[act[h]]=True;act=act[~h&(t[act]<tmax)]
        if not len(act):break
    return t,hit
def render(P,cols,rows,scale,cx,cy):
    W,H=cols*K.SX,rows*K.SY
    x=((np.arange(W)+.5)/K.SX-cols/2)*scale+cx;y=-((np.arange(H)+.5)/K.SY-rows/2)*scale*ASP+cy
    X,Y=np.meshgrid(x,y);o=np.stack([X.ravel(),Y.ravel(),np.full(X.size,10.)],-1);d=np.tile(V(0,0,-1.),(len(o),1))
    t,hit=march(o,d,P);I=np.where(hit)[0];p=o[I]+d[I]*t[I,None]
    e=.012;E=np.array([[1,-1,-1],[-1,-1,1],[-1,1,-1],[1,1,1]],float)
    n=sum(k*scene(p+k*e,P)[:,None] for k in E);n/=ln(n)[:,None]
    _,m,h=scene(p,P,True)
    L=V(-.5,.68,.55);L/=np.linalg.norm(L)
    dif=np.clip(n@L*.6+.4,0,1)                    # weich umlaufend, keine Schlagschatten
    l=.34+.74*dif**1.5
    l=np.maximum(l,.75*np.clip(n@V(.95,.1,.1),0,1)**2)   # Gegenlicht haelt den Umriss rechts
    l*=np.array([0,1,.3,1.0,.84])[m]
    r=d[I]-2*(n@d[0])[:,None]*n
    v=m==VISOR
    # Visier: satt gefuellt, unten heller; fester Glanzfleck oben links, in jeder Drehung sichtbar
    gl=((h[:,0]+.30)/.24)**2+((h[:,1]-.20)/.17)**2<1
    l=np.where(v,np.where(gl,1.1,.30+.24*np.clip(.3-h[:,1]*1.4,0,1)),l)
    lum=np.zeros(len(o));mat=np.zeros(len(o),int);dep=np.full(len(o),40.)
    lum[I]=l;mat[I]=m;dep[I]=t[I]
    lum,mat,dep=(a.reshape(H,W) for a in(lum,mat,dep))
    # dunkle Fugen: Tiefensprung oder Visierrand
    ed=np.zeros((H,W),bool)
    for ax,k in((1,1),(1,2),(0,1),(0,2),(0,3)):
        for s in(k,-k):
            b=np.roll(dep,s,ax);ed|=(dep-b>.35)&(mat>0)
            ed|=(mat==SUIT)&(np.roll(mat,s,ax)==VISOR)&(k<2)
    lum[ed]*=.1
    return np.clip(lum,0,1.1),mat
EDGE="dbPYqp/\\()_-'`.,\"^"
def ascii_(l,m,ramp=" .:=+oO8@",thr=.2):
    return G.conv(l,m,ramp,EDGE,1.,thr,.25)
