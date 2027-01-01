#!/usr/bin/env python3
"""ASCII-Kosmonaut: SDF-Modell -> Raymarching -> Zeichenwahl nach Form (JetBrains Mono)."""
import numpy as np, sys, subprocess
from PIL import Image, ImageDraw, ImageFont
FONT=subprocess.run(['fc-match','-f','%{file}','JetBrainsMono Nerd Font:style=Regular'],capture_output=True,text=True).stdout
CW,CH=9,20
SX,SY=4,8            # Abtastpunkte je Zelle
COLS,ROWS=132,52
SCALE=0.0690          # Welt-Einheiten je Spalte
CX,CY=-0.78,3.2     # Bildmitte in der Welt
V=lambda *a:np.array(a,float)
SUIT,VISOR,RED,METAL,DARK,FLAG,POLE,GROUND,RIM,GLOVE=range(1,11)
COL={SUIT:(227,229,232),VISOR:(96,140,190),RED:(214,60,50),METAL:(150,154,163),DARK:(92,96,107),
     FLAG:(200,56,47),POLE:(190,190,190),GROUND:(128,124,119),RIM:(200,56,47),11:(236,232,222),GLOVE:(176,180,188)}
def ln(v): return np.sqrt((v*v).sum(-1))
def rot(ax,deg):
    a=np.radians(deg);c,s=np.cos(a),np.sin(a)
    return {'x':np.array([[1,0,0],[0,c,-s],[0,s,c]]),'y':np.array([[c,0,s],[0,1,0],[-s,0,c]]),'z':np.array([[c,-s,0],[s,c,0],[0,0,1]])}[ax]
def sph(p,c,r): return ln(p-c)-r
def cap(p,a,b,r1,r2=None,ribs=0,amp=.03):
    r2=r1 if r2 is None else r2
    ba=b-a;t=np.clip(((p-a)@ba)/(ba@ba),0,1)
    r=r1+(r2-r1)*t
    if ribs: r=r+amp*np.cos(t*ribs*2*np.pi)
    return ln(p-a-t[:,None]*ba)-r
def box(p,c,h,r,R=None):
    q=p-c
    if R is not None:q=q@R
    q=np.abs(q)-(h-r)
    return ln(np.maximum(q,0))+np.minimum(q.max(-1),0)-r
def cyl(p,a,b,r,rd=.04):
    ba=b-a;L=np.sqrt(ba@ba);u=ba/L;q=p-(a+b)/2;y=q@u;x=ln(q-y[:,None]*u)
    dx,dy=x-r+rd,np.abs(y)-L/2+rd
    return np.hypot(np.maximum(dx,0),np.maximum(dy,0))+np.minimum(np.maximum(dx,dy),0)-rd
def smin(a,b,k):
    h=np.clip(.5+.5*(b-a)/k,0,1);return b+(a-b)*h-k*h*(1-h)

class Pose:
    """Gelenke im Koerpersystem (x: sein links = Bild rechts, z: nach vorn)."""
    def __init__(s,yaw=-24,**k):
        s.R=rot('y',yaw)
        s.lift=0.
        s.elR,s.haR=V(-1.85,3.25,.35),V(-2.15,4.35,.75)      # haelt die Fahne
        s.elL,s.haL=V(2.15,4.1,.2),V(1.5,5.5,.85)         # salutiert
        s.knR,s.ftR=V(-.62,1.3,.12),V(-.72,.32,-.02)
        s.knL,s.ftL=V(.66,1.32,.2),V(.82,.32,.05)
        s.__dict__.update(k)
CR=[(-3.6,1.2,.75),(2.9,1.6,.6),(3.2,-1.8,.8),(-2.3,-2.4,.9),(.9,2.7,.45),(-1.3,2.3,.3),(-5,-1.2,.8),(1.9,.2,.22)]
def ground_h(x,z):
    h=.05*np.sin(1.7*x+.6*z)+.04*np.sin(2.9*z-1.1*x+1)+.02*np.sin(6.1*x+2)*np.sin(5.3*z)
    for a,b,r in CR:
        d=np.hypot(x-a,z-b)/r
        h=h-.28*r*np.exp(-(d*1.5)**4)+.16*r*np.exp(-((d-1)/.22)**2)
    return h
POLE_X,POLE_Z=-2.28,.0
def scene(p,P,want=False,ground=True):
    """p in Weltkoordinaten."""
    q=(p-V(0,P.lift,0))@P.R      # ins Koerpersystem
    out=[]
    add=lambda d,m:out.append((d,m))
    # Helm
    hc=V(0,5.42,.05)
    add(sph(q,hc,1.08),0)        # Material spaeter (Visier/Rand/Schale)
    for s in(-1,1): add(cyl(q,V(s*.98,5.36,0),V(s*1.17,5.36,0),.3),RED)
    add(cyl(q,V(0,4.26,0),V(0,4.44,0),.86,.06),METAL)
    # Rumpf
    d=box(q,V(0,3.45,0),V(.95,.92,.62),.42)
    d=smin(d,box(q,V(0,2.5,0),V(.84,.5,.58),.35),.2)
    P_=P
    sR,sL=V(-1.0,3.98,0),V(1.0,3.98,0)
    d=smin(d,smin(sph(q,sR,.46),sph(q,sL,.46),.1),.12)
    add(d,SUIT)
    add(cyl(q*V(1,1,1.38),V(0,2.62,0),V(0,2.8,0),.93,.05),DARK)
    add(box(q,V(0,3.75,-.98),V(.86,1.1,.42),.16),METAL)
    # Brustgeraet, Schlaeuche
    add(box(q,V(0,3.42,.76),V(.46,.33,.2),.06),METAL)
    for x in(-.22,.0,.22): add(sph(q,V(x,3.52,.97),.075),RED)
    add(box(q,V(0,3.27,.96),V(.3,.06,.05),.02),DARK)
    for s in(-1,1):
        pts=[V(s*.36,3.2,.86),V(s*.62,2.86,.98),V(s*.92,3.05,.72),V(s*1.0,3.4,.4)]
        for a,b in zip(pts,pts[1:]): add(cap(q,a,b,.085),RED if s<0 else DARK)
    # Arme
    for sh,el,ha in((sR,P.elR,P.haR),(sL,P.elL,P.haL)):
        u=(ha-el)/np.linalg.norm(ha-el)
        d=smin(cap(q,sh,el,.43,.37,3,.025),cap(q,el,ha-u*.12,.37,.3,3,.025),.08)
        add(d,SUIT)
        m=sh+(el-sh)*.5;w=(el-sh)/np.linalg.norm(el-sh)
        add(cyl(q,m-w*.09,m+w*.09,.46,.04),RED)
        add(cyl(q,ha-u*.2,ha-u*.04,.35,.04),METAL)
    # Handschuhe: rechts Faust um die Stange, links flache Hand
    add(smin(sph(q,P.haR+V(0,.2,0),.3),sph(q,P.haR+V(-.1,.3,.1),.24),.1),GLOVE)
    u=(P.haL-P.elL)/np.linalg.norm(P.haL-P.elL); pl=P.haL+u*.18
    d=sph(q,pl,.27)
    for k in range(4):
        o=V(0,.12,.03)*(k-1.5)
        d=smin(d,cap(q,pl+o,pl+o*1.1+u*.5,.1,.085),.05)
    add(d,GLOVE)
    # Beine
    for s,kn,ft in((-1,P.knR,P.ftR),(1,P.knL,P.ftL)):
        hp=V(s*.46,2.3,0)
        add(smin(cap(q,hp,kn,.52,.45,3,.025),cap(q,kn,ft+V(0,.35,0),.45,.4,3,.025),.1),SUIT)
        add(box(q,kn+V(0,0,.36),V(.27,.27,.14),.1),METAL)
        add(cyl(q,ft+V(0,.24,0),ft+V(0,.4,0),.46,.05),RED)
        add(smin(cap(q,ft+V(0,.02,-.12),ft+V(s*.06,-.04,.5),.33,.3),sph(q,ft+V(0,.05,0),.38),.1),GLOVE)
        add(box(q,ft+V(s*.03,-.27,.18),V(.36,.07,.66),.05),DARK)
    # Fahne (Weltkoordinaten)
    if getattr(P,'flag',True):
        hw=P.R@(P.haR+V(-.02,.25,.06))+V(0,P.lift,0)
        px,pz=hw[0],hw[2]
        add(cap(p,V(px,-.1,pz),V(px,7.0,pz),.055),POLE)
        add(sph(p,V(px,7.08,pz),.12),METAL)
        ph=getattr(P,'phase',0.)
        x=px-p[:,0]                     # Fahne weht nach Bild links
        z=.26*np.sin(2.1*x-.4*p[:,1]+ph)*np.clip(x/1.2,0,1)
        y=p[:,1]-(5.75+.09*np.sin(1.7*x+ph)-.05*x)
        e=np.stack([np.abs(x-1.5)-1.45,np.abs(y)-.98,np.abs(p[:,2]-pz-z)-.03],-1)
        add((ln(np.maximum(e,0))+np.minimum(e.max(-1),0))*.7,FLAG)
    if ground: add((p[:,1]-ground_h(p[:,0],p[:,2]))*.7,GROUND)
    D=np.stack([o[0] for o in out])
    if not want: return D.min(0)
    i=D.argmin(0);M=np.array([o[1] for o in out])[i]
    h=(q-hc)/1.08
    a=((h[:,0]/.76)**2+((h[:,1]+.12)/.56)**2);fr=h[:,2]>0
    M=np.where(M==0,np.where(fr&(a<1),VISOR,np.where(fr&(a<1.36),RIM,SUIT)),M)
    return D[i,np.arange(len(i))],M,q
def march(o,d,P,tmax=30,n=90):
    t=np.zeros(len(o));act=np.arange(len(o));hit=np.zeros(len(o),bool)
    for _ in range(n):
        s=scene(o[act]+d[act]*t[act,None],P);t[act]+=s*.9
        h=s<.004;hit[act[h]]=True
        act=act[~h&(t[act]<tmax)]
        if not len(act):break
    return t,hit
def normal(p,P):
    e=.012;K=np.array([[1,-1,-1],[-1,-1,1],[-1,1,-1],[1,1,1]],float)
    n=sum(k*scene(p+k*e,P)[:,None] for k in K);return n/ln(n)[:,None]
def strip(a):
    P,cols,rows,y0,y1=a
    W,H=cols*SX,rows*SY;asp=CH/CW
    x=((np.arange(W)+.5)/SX-cols/2)*SCALE+CX
    y=-((np.arange(H)+.5)/SY-rows/2)*SCALE*asp+CY
    y=y[y0:y1];H=len(y)
    X,Y=np.meshgrid(x,y)
    tilt=rot('x',-9)
    o=(np.stack([X.ravel(),Y.ravel()-3,np.full(X.size,14.)],-1))@tilt.T+V(0,3,0)
    d=np.tile(tilt@V(0,0,-1),(len(o),1))
    t,hit=march(o,d,P)
    lum=np.zeros(len(o));mat=np.zeros(len(o),int);dep=np.full(len(o),40.);N=np.zeros((len(o),3))
    I=np.where(hit)[0];p=o[I]+d[I]*t[I,None]
    n=normal(p,P);_,m,q=scene(p,P,True)
    L=V(-.55,.62,.62);L/=np.linalg.norm(L)
    dif=np.clip(n@L,0,1)
    st,sh=march(p+n*.04,np.tile(L,(len(p),1)),P,12,50)
    dif=dif*np.where(sh,.12,1)
    ao=np.clip(scene(p+n*.25,P)/.25,0,1)*.6+.4
    fre=(1+(n@d[0]))**3
    el=np.clip(n@(V(.88,.25,.1)/np.linalg.norm(V(.88,.25,.1))),0,1)
    l=(.17+.95*dif)*ao+.35*fre*(n[:,0]>0)+.42*el**1.5*(m!=GROUND)
    alb=np.array([0,1,.3,.85,.6,.4,.62,.95,.42,.9,.8])[m]
    l=l*alb
    if getattr(P,'flag',True):
        hw=P.R@(P.haR+V(-.02,.25,.06))+V(0,P.lift,0);ph=getattr(P,'phase',0.)
        fx=hw[0]-p[:,0];fy=p[:,1]-(5.75+.09*np.sin(1.7*fx+ph)-.05*fx)
        eh,ew=EMB.shape;S=1.45;W_=S*ew/eh
        iu=((W_/2-(fx-1.0))/W_*ew).astype(int);iv=((S/2-(fy-.08))/S*eh).astype(int)
        ok=(iu>=0)&(iu<ew)&(iv>=0)&(iv<eh)&(m==FLAG)
        e=np.zeros(len(p));e[ok]=EMB[iv[ok],iu[ok]]
        l=np.where((m==FLAG)&(e<=.5),l*.95,l)
        l=np.where(e>.5,1.,l);m=np.where(e>.5,11,m)
    # Visier: Spiegelung von Horizont, Sonne und Fahne
    v=m==VISOR
    r=d[I]-2*(n@d[0])[:,None]*n
    refl=.05+.30*np.clip(-r[:,1]*1.6+.05,0,1)
    hor=np.exp(-((r[:,1]+.02)/.05)**2)*.35
    spec=np.clip(r@L,0,1)**26*1.4
    arc=np.exp(-((ln((q-V(0,5.42,.05))[:,:2]*V(1,1.2))-.6)/.05)**2)*((q[:,0]<-.12)&(q[:,1]>5.5))*.7
    l=np.where(v,refl+hor+spec+arc,l)
    g=m==GROUND
    fade=np.clip(1.25-np.hypot((p[:,0]+.7)/5.0,(p[:,2]+.2)/3.4)**3,0,1)
    l=np.where(g,l*fade,l)
    lum[I]=l;mat[I]=m;dep[I]=t[I];N[I]=n
    lum=lum.reshape(H,W);mat=mat.reshape(H,W);dep=dep.reshape(H,W);N=N.reshape(H,W,3)
    return lum,mat,dep
def render(P,cols=COLS,rows=ROWS,pool=None):
    from multiprocessing import Pool
    H=rows*SY;b=np.linspace(0,H,19).astype(int)
    jobs=[(P,cols,rows,a,c) for a,c in zip(b,b[1:])]
    if pool: R=pool.map(strip,jobs,1)
    else:
        with Pool(6) as q: R=q.map(strip,jobs,1)
    lum,mat,dep=(np.concatenate(x) for x in zip(*R))
    # dunkle Fuge hinter jeder Vorderkante, trennt Arm/Helm/Rumpf
    ed=np.zeros(lum.shape,bool);fig=(mat!=GROUND)&(mat>0)
    for ax,k in((1,1),(1,2),(1,3),(0,1),(0,2),(0,3)):
        for s in(k,-k): ed|=(dep-np.roll(dep,s,ax)>.3)&fig
    lum[ed]*=.12
    return np.clip(lum,0,1.2),mat
EMB=np.asarray(Image.open(__file__.rsplit('/',1)[0]+'/emblem.png')).astype(float)/255
RAMP=" .`',:;-~=+*cozxsnaeXO0#%8&@"
EDGE="/\\|_()<>-^\"'`.,LJ7TVY\u203e".replace("\u203e","")
CH_SET="".join(dict.fromkeys(RAMP+EDGE))
def glyphs():
    f=ImageFont.truetype(FONT,15*1);G=[]
    big=ImageFont.truetype(FONT,60)
    for c in CH_SET:
        im=Image.new('L',(36,80));ImageDraw.Draw(im).text((0,60),c,255,font=big,anchor='ls')
        G.append(np.asarray(im.resize((SX,SY),Image.BOX)).astype(float)/255)
    return np.array(G)
def to_ascii(lum,mat,gamma=.8,contrast=.45):
    R,C=lum.shape[0]//SY,lum.shape[1]//SX
    G=glyphs();den=G.mean((1,2));G=G/np.sort(den)[-3]
    cell=lum.reshape(R,SY,C,SX).transpose(0,2,1,3)
    mc=mat.reshape(R,SY,C,SX).transpose(0,2,1,3).reshape(R,C,-1)
    x=np.clip(cell,0,1)**gamma
    mu=x.mean((2,3),keepdims=True)
    x=np.clip(mu+(x-mu)*(1+contrast),0,1.3)
    # Form (weich) + Helligkeit
    f=x.reshape(R*C,1,-1);g=G.reshape(1,len(G),-1)
    lo=lambda a:a.reshape(*a.shape[:-1],SY,SX).reshape(*a.shape[:-1],SY//2,2,SX//2,2).mean((-1,-3))
    a,b=lo(f),lo(g)
    cost=((a-b)**2).mean((-1,-2))+1.6*(f.mean(-1)-g.mean(-1))**2
    var=np.sqrt(((a-a.mean((-1,-2),keepdims=True))**2).mean((-1,-2)))[:,0]
    isr=np.array([c in RAMP for c in CH_SET])
    # flache Zellen: nur nach Helligkeit aus der Rampe; Kanten: nach Form aus allen
    gb=lo(g)[0];aniso=np.sqrt(((gb-gb.mean((-1,-2),keepdims=True))**2).mean((-1,-2)))
    flat=(f.mean(-1)-g.mean(-1))**2*4+.12*aniso[None]**2
    flat[:,~isr]=9
    idx=np.where(var<.13,flat.argmin(1),cost.argmin(1)).reshape(R,C)
    idx[mu[...,0,0]<.05]=0
    out=[[CH_SET[i] for i in r] for r in idx]
    col=np.zeros((R,C,3))
    for r in range(R):
        for c in range(C):
            v=mc[r,c];w=cell[r,c].reshape(-1)+.02;w=w*(v>0)
            if w.sum()<=0:continue
            k=np.bincount(v,w,12).argmax()
            sel=v==k;b=np.clip(cell[r,c].reshape(-1)[sel].mean()*1.0,0,1)
            col[r,c]=np.array(COL[k])*(.5+.6*b)
    return out,np.clip(col,0,255).astype(int)
def stamp(out,col,r,c,s,rgb):
    for i,ch in enumerate(s):
        out[r][c+i]=ch;col[r,c+i]=rgb
def png(out,col,path,bg=(10,11,14)):
    f=ImageFont.truetype(FONT,15);im=Image.new('RGB',(len(out[0])*CW,len(out)*CH),bg);d=ImageDraw.Draw(im)
    for r,l in enumerate(out):
        for c,ch in enumerate(l):
            if ch!=' ':d.text((c*CW,r*CH+15),ch,tuple(int(v) for v in col[r,c]),font=f,anchor='ls')
    im.save(path)
def ansi(out,col):
    res=[]
    for r,l in enumerate(out):
        s='';last=None;end=max([i+1 for i,ch in enumerate(l) if ch!=' '],default=0)
        for c in range(end):
            if l[c]!=' ' and tuple(col[r,c])!=last:
                last=tuple(col[r,c]);s+='\x1b[38;2;%d;%d;%dm'%last
            s+=l[c]
        res.append(s+('\x1b[0m' if last else ''))
    return '\n'.join(res)+'\n'
if __name__=='__main__':
    lum,mat=render(Pose())
    Image.fromarray((np.clip(lum,0,1)*255).astype('uint8')).resize((COLS*CW,ROWS*CH)).save('lum.png')
    out,col=to_ascii(lum,mat);png(out,col,'out.png')
    open('out.txt','w').write('\n'.join(''.join(l).rstrip() for l in out)+'\n')
