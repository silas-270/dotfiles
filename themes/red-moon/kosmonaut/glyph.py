import numpy as np
from PIL import Image,ImageDraw,ImageFont
import kosmo as K
SX,SY=K.SX,K.SY
def bank(cs):
    f=ImageFont.truetype(K.FONT,60);G=[]
    for c in cs:
        im=Image.new('L',(36,80));ImageDraw.Draw(im).text((0,60),c,255,font=f,anchor='ls')
        G.append(np.asarray(im.resize((SX,SY),Image.BOX)).astype(float)/255)
    return np.array(G)
def blur(a):   # weich ueber die Zelle, Rand wiederholt
    p=np.pad(a,[(0,0)]*(a.ndim-2)+[(1,1),(1,1)],mode='edge')
    return (p[...,:-2,1:-1]+2*p[...,1:-1,1:-1]+p[...,2:,1:-1]+p[...,1:-1,:-2]+2*p[...,1:-1,1:-1]+p[...,1:-1,2:])/8
def conv(lum,mat,ramp,edge,g=.9,thr=.17,sharp=.5,tone=1.2):
    R,C=lum.shape[0]//SY,lum.shape[1]//SX
    cell=lum.reshape(R,SY,C,SX).transpose(0,2,1,3);mc=mat.reshape(R,SY,C,SX).transpose(0,2,1,3).reshape(R,C,-1)
    x=np.clip(cell,0,1)**g
    mu=x.mean((2,3));
    # lokale Schaerfung zwischen Zellen
    p=np.pad(mu,1,mode='edge');nb=(p[:-2,1:-1]+p[2:,1:-1]+p[1:-1,:-2]+p[1:-1,2:])/4
    obj=(mc>0).mean(-1)>.95
    tgt=np.clip(mu+np.where(obj,sharp*(mu-nb),0),0,1)
    # Rampe nach echter Schriftdichte gleichmaessig belegt
    Rm=list(dict.fromkeys(ramp));lev=np.linspace(0,1,len(Rm))
    ri=np.abs(tgt[...,None]-lev).argmin(-1)
    E=list(dict.fromkeys(edge));GE=bank(E);GE=blur(GE/np.percentile(bank('@%#8').mean((1,2)),50))
    xb=blur(x);std=x.std((2,3))
    # Form: normierte Korrelation + Tonwert
    f=xb.reshape(R*C,1,-1);h=GE.reshape(1,len(E),-1)
    c=((f-h)**2).mean(-1)+tone*(f.mean(-1)-h.mean(-1))**2
    ei=c.argmin(1).reshape(R,C)
    dark=(x<.09).mean((2,3))
    use=(std>thr)&(dark>.2)
    out=[[' ' if mu[r,q]<.035 else (E[ei[r,q]] if use[r,q] else Rm[ri[r,q]]) for q in range(C)] for r in range(R)]
    col=np.zeros((R,C,3))
    for r in range(R):
        for q in range(C):
            v=mc[r,q];w=(cell[r,q].reshape(-1)+.02)*(v>0)
            if w.sum()<=0:continue
            k=np.bincount(v,w,12).argmax();b=np.clip(cell[r,q].reshape(-1)[v==k].mean(),0,1)
            col[r,q]=np.array(K.COL[k])*(.42+.68*b)
    # Stange immer als durchgehender Strich
    for r in range(R):
        n=[(mc[r,q]==K.POLE).sum() for q in range(C)];q=int(np.argmax(n))
        if n[q]>=6:
            out[r][q]='|';col[r,q]=(205,207,212)
            for d in(-1,1):
                if 0<n[q+d]:out[r][q+d]=' '
    return out,np.clip(col,0,255).astype(int)

def to_cell(x,y,cols=K.COLS,rows=K.ROWS):
    return (x-K.CX)/K.SCALE+cols/2,rows/2-(y-K.CY)/K.SCALE/(K.CH/K.CW)
def sky(l,m):
    """Erde als Sichel oben rechts."""
    l=l.copy();m=m.copy();H,W=l.shape
    Y,X=np.mgrid[:H,:W];x=((X+.5)/SX-W/SX/2)*K.SCALE+K.CX;y=-((Y+.5)/SY-H/SY/2)*K.SCALE*K.CH/K.CW+K.CY
    u,v=(x-2.95)/.72,(y-6.0)/.72;r2=u*u+v*v;ok=(r2<1)&(m==0)
    z=np.sqrt(np.clip(1-r2,0,1));d=np.clip(u*-.62+v*.62+z*.3,0,1)
    cl=.72+.28*np.sin(7*v+2.2*np.sin(3.1*u+1))*np.sin(4*u+1.3*v)
    l[ok]=(.03+1.05*d*cl)[ok];m[ok]=K.VISOR
    return l,m
def stars(out,col,seed=7,n=46):
    rng=np.random.default_rng(seed);R,C=len(out),len(out[0])
    for _ in range(n):
        r,c=rng.integers(0,int(R*.8)),rng.integers(1,C-1)
        if all(out[a][b]==' ' for a in range(max(0,r-1),r+2) for b in range(max(0,c-3),min(C,c+4))):
            ch=rng.choice(list("....''*+"));out[r][c]=str(ch);col[r,c]=(200,205,215) if ch in'*+' else (110,114,125)
