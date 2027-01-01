import numpy as np,kosmo as K,glyph as G
if __name__=='__main__':
    P=K.Pose();l,m=K.render(P);l,m=G.sky(l,m)
    o,c=G.conv(l,m," .`:-=+*oxsXO08%#@","dbPYqpo8/\\()_-'`.,:\"^<>~",1.)
    G.stars(o,c)
    h=P.R@K.V(0,.80,.72)+K.V(0,5.42,0);t=K.rot('x',-9);q=(h-K.V(0,3,0))@t+K.V(0,3,0)
    x,y=G.to_cell(q[0],q[1]);r,k=int(y),int(x)-3
    print('CCCP',r,k);K.stamp(o,c,r,k,' CCCP ',(222,62,52))
    K.png(o,c,'final.png')
    while not ''.join(o[-1]).strip(): o.pop()
    open('kosmonaut.ans','w').write(K.ansi(o,c))
    open('kosmonaut.txt','w').write('\n'.join(''.join(a).rstrip() for a in o)+'\n')
