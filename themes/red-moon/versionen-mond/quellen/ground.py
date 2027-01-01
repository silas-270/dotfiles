from lib import *; from pal import *
def q(s): # 1600er-Ansicht -> Foto
    return [(x*1.6,y*1.6,c) for x,y,c in pts(s)]
out=[P([(-20,880,True),(600,881,False),(1300,877,False),(2000,884,False),(2600,890,True),(2600,1700,True),(-20,1700,True)],FAR)]
out.append(P(q('-10,612! 200,600 420,622 640,606 850,628 1000,640 1210,655 1400,628 1620,596! 1620,760! -10,860!'),NEAR2))
out.append(P(q('1180,690! 1260,676 1400,658 1500,636 1620,612! 1620,760! 1180,760!'),NEAR))
out.append(P(q('-10,800! 300,800 800,760 1100,740 1620,735! 1620,1060! -10,1060!'),NEAR))
SHADOW=P(q('-10,772! 60,764 150,764 225,753 250,745 310,742 345,737 390,726 440,714 480,722 560,727 640,722 700,724 760,714 800,712 850,718 1000,716 1120,700! 1150,693 1230,690 1280,686 1340,690 1420,692 1500,690 1560,680 1620,672! 1620,748! 1500,757 1400,768 1280,772 1140,780 1000,806 940,808 820,800 700,794 620,800 500,803 420,812 300,822 160,836 60,850 -10,858!'),SHD)
random.seed(11)
def ell(x,y,w,h,j=.1,n=10):
    return [(x+w*random.uniform(1-j,1+j)*math.cos(2*math.pi*i/n),y+h*random.uniform(1-j,1+j)*math.sin(2*math.pi*i/n),False) for i in range(n)]
def crater(x,y,w,h):
    # Licht von links: Rand rechts hell, Schatten links innen
    return P(ell(x+w*.05,y+h*.12,w*1.12,h*1.25,.04),RIM)+P(ell(x,y,w,h,.025),K)+P(ell(x+w*.24,y+h*.2,w*.72,h*.74,.03),NEAR2)
def rock(x,y,s):
    return P([(x-s*.2,y,True),(x+s*2.6,y+s*.12,True),(x+s*.9,y+s*.38,False),(x-s*.7,y+s*.3,True)],SHD)+P([(x-s,y+s*.2,True),(x-s*.8,y-s*.45,False),(x-s*.1,y-s*.8,True),(x+s*.6,y-s*.45,True),(x+s*.9,y+s*.25,True),(x,y+s*.36,False)],NEAR2)+P([(x-s,y+s*.2,True),(x-s*.8,y-s*.45,False),(x-s*.1,y-s*.8,True),(x+s*.1,y-s*.2,True),(x-s*.15,y+s*.34,True)],W2 if s>13 else M)
far=[];near=[];used=[(640,1442,90),(968,1412,80),(880,1605,80),(262,1608,80),(1200,1462,110),(1545,1436,70),(1400,1400,110),(1098,1447,60),(1700,1540,190)]
def free(x,y,w):
    if x<1620 and 1492<y<1592 or x>1600 and y>1508: return False
    if any(abs(x-a)<w+c and abs(y-b)*3<w+c for a,b,c in used): return False
    used.append((x,y,w)); return True
while len(far)<30:
    y=random.uniform(900,1080); s=(y-870)/210; x=random.uniform(0,2560); w=random.uniform(14,42)*(.4+s)
    if free(x,y,w+14): far.append(P([(x-w,y,False),(x-w*.1,y-w*.17,False),(x+w,y,False),(x,y+w*.13,False)],SHD if random.random()<.3 else '#302f30'))
big=[]
for c in [(440,1405,66,16),(1330,1614,60,13),(770,1492,72,17),(2240,1375,48,11),(2040,1480,70,17),(150,1470,58,13),(2420,1450,54,12),(1090,1612,70,15),(520,1600,66,15)]:
    free(*c[:3]); big.append(crater(*c))
t=0
while len(near)<26 and t<4000:
    t+=1; y=random.uniform(1300,1620); s=(y-1250)/380; x=random.uniform(0,2560)
    if y<1385-x*.07+25: continue
    w=random.uniform(12,26)*(.5+s)
    if free(x,y,w+16): near.append(crater(x,y,w,w*.24) if random.random()<.6 else rock(x,y,w*.75))
strip=P(q('-10,962! 120,950 240,944 340,942 430,950 520,954 620,957 720,961 820,964 900,973 975,984! 880,986 760,981 640,984 540,988 440,978 340,968 200,974 90,982 -10,987!'),SHD)
aSh=P(q('1012,1003! 1100,996! 1130,952! 1220,958 1320,972 1450,978 1620,996! 1620,1060! 1330,1030 1180,1018 1040,1011!'),SHD)
def foot(x,y,w,a):
    h=w*.3; bars=''.join(f'<path d="M{-w*.78+i*w*.2:.1f} {-h*.62:.1f} L{-w*.78+i*w*.2+w*.03:.1f} {h*.62:.1f}"/>' for i in range(9) if i!=5)
    return f'<g transform="translate({x},{y}) rotate({a})"><path fill="{NEAR2}" d="{sm([(-w,0,False),(-w*.8,-h*.85,False),(-w*.2,-h*.95,False),(w*.25,-h*.7,False),(w*.8,-h*.85,False),(w,0,False),(w*.8,h*.85,False),(w*.25,h*.7,False),(-w*.2,h*.95,False),(-w*.8,h*.85,False)])}"/><g stroke="{RIM}" stroke-width="{w*.07:.1f}" stroke-linecap="round">{bars}</g></g>'
feet=[foot(*f) for f in [(590,1455,46,-6),(700,1428,42,-4),(968,1412,44,8),(880,1605,50,5),(262,1608,46,-5),(1545,1436,42,6)]]
mound=P('1046,1452! 1066,1440 1098,1436 1130,1441 1152,1452 1135,1460 1100,1463 1064,1460!',RIM)+P('1100,1446! 1150,1450 1290,1462 1440,1478! 1290,1474 1100,1458!',SHD)
GROUND=G('boden','',*out)+G('boden-fern','',*far)+G('schatten','',SHADOW)+G('krater','',*big,*near)+G('fussspuren','',*feet)+G('mastfuss','',mound)+G('schatten-vorn','',strip,aSh)
