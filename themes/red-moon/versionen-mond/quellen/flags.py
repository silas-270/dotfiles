from lib import *; from pal import *
def star(cx,cy,r,rot=0,q=.42):
    return [(cx+(r if i%2==0 else r*q)*math.sin(math.radians(rot+36*i)),cy-(r if i%2==0 else r*q)*math.cos(math.radians(rot+36*i)),True) for i in range(10)]
k=480/1400
SU=G('sowjetflagge',f'translate(640,490) scale({k:.5f})',
 P('90,285! 360,245 640,203 1225,112! 1242,400 1252,700 1266,1097! 1000,1105 800,1118 620,1135 440,1155 310,1180 200,1164 120,1167! 82,1080 122,980 116,800 88,600 116,430!',RED),
 P('1185,135! 1000,235 850,325 650,430 520,490 430,600 330,725 245,790 205,905! 160,830 118,740! 128,900 122,1000 90,1085! 200,1150 305,1168! 265,1050 275,960 330,865 420,780 500,680 600,592 760,522 900,440 1040,310!',RED2),
 P('1000,405! 880,500 760,620 600,760 480,870 440,960 452,1060 435,1155! 620,1135! 625,1060 605,970 650,890 760,810 880,720 930,610!',RED2),
 P('195,385! 260,420 302,490 312,610 260,690 220,742! 180,675! 166,760 120,735! 98,610 145,500!',RED2),
 P('505,245! 515,300 450,385 370,485! 355,400 420,290!',RED2),
 P('90,290! 180,362! 120,435!',RED2),
 P('770,1010! 800,950 880,945 952,895! 945,945 900,985 892,1114! 790,1120!',RED2),
 P('1075,1100! 1120,1055 1185,1028! 1165,1070 1130,1100!',RED2),
 P(star(1040,212,48),EMB),
 P('1085,288! 1150,345 1172,425 1145,492 1080,514 1028,492! 1000,530! 980,518! 1012,458! 1060,480 1110,470 1138,420 1128,350!',EMB),
 P('1046,335! 1084,337! 1024,418! 996,398!',EMB),
 P('1050,372! 1066,356! 1166,462! 1146,486!',EMB))
POLE=G('mast','',
 f'<path d="M1071 522 L1098 1447" stroke="{M}" stroke-width="13"/><path d="M1068.5 522 L1095 1447" stroke="{W2}" stroke-width="6"/>',
 f'<path d="M663 581 L1070 517" stroke="{M}" stroke-width="9" stroke-linecap="round"/><path d="M663 579 L1070 515" stroke="{W2}" stroke-width="4" stroke-linecap="round"/>',
 *[f'<path d="M{x} {y} v{h}" stroke="{W2}" stroke-width="4" stroke-linecap="round"/>' for x,y,h in [(672,580,11),(765,565,11),(860,550,12),(955,535,12),(1052,520,12)]],
 *[f'<path d="M{x} {y} h9" stroke="{W2}" stroke-width="4" stroke-linecap="round"/>' for x,y in [(1062,545),(1068,700),(1073,860)]])
# US-Flagge als Coons-Flaeche, 13 Streifen
def curve(p):
    p=np.array(p,float); t=np.r_[0,np.cumsum(np.hypot(*np.diff(p,axis=0).T))]; t/=t[-1]
    from scipy.interpolate import PchipInterpolator as C
    return C(t,p)
L=curve([(165,122),(135,420),(105,700),(78,950),(95,1022)]);R=curve([(600,382),(560,520),(485,750),(430,930),(360,1210)])
T=curve([(165,122),(385,240),(600,382)]);B=curve([(95,1022),(160,1058),(232,1108),(256,1165),(290,1192),(360,1210)])
def F(u,v):
    a=(1-v)*T(u)+v*B(u)+(1-u)*L(v)+u*R(v)
    b=(1-u)*(1-v)*T(0)+u*(1-v)*T(1)+(1-u)*v*B(0)+u*v*B(1)
    r=a-b; r[0]+=9*math.sin(v*11+u*5)*math.sin(math.pi*u)*v; return r
def band(u0,u1,v0,v1,n=12):
    vs=np.linspace(v0,v1,n); us=np.linspace(u0,u1,4)
    q=[(*F(u0,v),i in(0,n-1)) for i,v in enumerate(vs)]+[(*F(u,v1),False) for u in us[1:-1]]+[(*F(u1,v),i in(0,n-1)) for i,v in enumerate(vs[::-1])]+[(*F(u,v0),False) for u in us[::-1][1:-1]]
    return q
cu,cv=7/13,.43
us=[P(band(i/13,(i+1)/13,0 if i>6 else cv-.02,1),W if i%2 else RED).replace('<path',f'<path stroke="{W if i%2 else RED}" stroke-width="1.5"') for i in [*range(1,13,2),*range(0,13,2)]]+[P(band(0,cu,0,cv),BLUE)]
stars=''
for r in range(6):
    for c in range(4):
        x,y=F(cu*(c+.75+(.5 if r%2 else 0)-.25)/4.3,cv*(r+.9)/6.6); stars+=f'<circle cx="{x:.1f}" cy="{y:.1f}" r="8.5" fill="{W}"/>'
fold=P('178,160! 225,300 320,515 352,690 395,950! 360,1060 290,1170! 262,950 250,760 225,600 196,330!','#0e0f14')
US=G('us-flagge',f'translate(1310,970) scale({k:.5f})',*us,stars,f'<g opacity=".42">{fold}</g>')
