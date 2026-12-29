"""Draws the Orlithen wallpapers, login picture, GRUB picture and boot logo."""
import numpy as np, subprocess, os, sys
from PIL import Image
O=sys.argv[1]; os.makedirs(O,exist_ok=True)
W,H=2560,1440
rng=np.random.default_rng(7)
y,x=np.mgrid[0:H,0:W].astype(np.float32); u=x/W; v=y/H; a=W/H
C=lambda h:np.array([int(h[i:i+2],16) for i in (1,3,5)],np.float32)
def mix(c1,c2,t): return C(c1)+(C(c2)-C(c1))*t[...,None]
def glow(cx,cy,r,p=2): return np.exp(-(np.hypot((u-cx)*a,v-cy)/r)**p)
def add(im,c,t): return im+(C(c)-im)*np.clip(t,0,1)[...,None]
def stars(im,n,cond):
    for _ in range(n):
        X,Y=int(rng.integers(2,W-2)),int(rng.integers(2,H-2)); b=rng.random()**3
        if cond(X/W,Y/H):
            im[Y,X]+= (255-im[Y,X])*(.25+.7*b)
            if b>.5:
                for d in((0,1),(1,0),(0,-1),(-1,0)): im[Y+d[0],X+d[1]]+=(255-im[Y+d[0],X+d[1]])*.3*b
    return im
def save(im,name,size=None):
    im=np.clip(im+rng.normal(0,1.1,(H,W,1)),0,255).astype(np.uint8)
    p=Image.fromarray(im)
    if size: p=p.resize(size,Image.LANCZOS)
    p.save(f"{O}/{name}",**({'quality':93,'subsampling':0} if name.endswith('jpg') else {}))
# 1 Horizon: the lit edge of a dark world
im=mix('#050912','#0b1730',v**1.4)
cx,cy,R=.5*a,2.32,1.62
d=np.hypot(u*a-cx,v-cy)-R; side=np.exp(-((u-.62)/.3)**2)
im=stars(im,900,lambda X,Y:np.hypot(X*a-cx,Y-cy)>R+.02)
out=d>0
im=add(im,'#2f8fd0',np.where(out,np.exp(-d/.16)*.55*side,0)); im=add(im,'#69d9ff',np.where(out,np.exp(-d/.035)*.8*side,0))
im=np.where(out[...,None],im,mix('#04070e','#0a1a30',np.clip(np.exp(d/.10)*side,0,1)))
im=add(im,'#eafaff',np.exp(-(d/.0028)**2)*np.clip(side*1.15,0,1))
save(im,'1-horizon.jpg')
# 2 Orbit: the arcs of the logo
im=mix('#0a1326','#070c18',v); im=add(im,'#1b4c78',glow(.72,.45,.55)*.55)
dx,dy=(u-.72)*a,v-.5; r=np.hypot(dx,dy); th=np.degrees(np.arctan2(-dy,dx))%360
def arc(R,s,e,w,op,c):
    global im
    span=(e-s)%360; t=((th-s)%360)/span; inside=t<=1
    ww=w*np.clip(np.sin(np.pi*np.clip(t,0,1)),0,1)**.6+1e-5
    m=np.clip((ww-np.abs(r-R))*H/1.5+.5,0,1)*inside
    im=add(im,c,m*op); im=add(im,'#69d9ff',np.where(inside,np.exp(-(np.abs(r-R)/.05)**1.2)*.10*np.sin(np.pi*np.clip(t,0,1)),0))
arc(.34,100,196,.022,1,'#eaf2ff'); arc(.34,208,338,.022,1,'#8fe4ff'); arc(.34,350,84,.007,.8,'#69d9ff')
arc(.52,20,150,.0022,.5,'#69d9ff'); arc(.52,200,300,.0022,.35,'#69d9ff'); arc(.74,120,260,.0016,.35,'#69d9ff')
save(im,'2-orbit.jpg')
# 3 Aurora
im=mix('#060b17','#0c1a2e',v); im=stars(im,700,lambda X,Y:Y<.7)
for k,(b,c,am) in enumerate([(.50,'#2b8fd6',.75),(.60,'#37d0c0',.55),(.43,'#5a6cf0',.45)]):
    base=b+.09*np.sin(u*5+k*1.7)+.04*np.sin(u*11+k*2.3); q=base-v
    ray=.72+.28*np.sin(u*46+6*np.sin(u*7+k))*np.sin(u*17+k)
    im=add(im,c,np.where(q>0,np.exp(-q/.20),np.exp(q/.022))*am*ray*(.35+.65*np.sin(np.pi*np.clip(u*1.05,0,1))))
save(im,'3-aurora.jpg')
# 4 Daylight
im=mix('#dceaf9','#f7faff',v); im=add(im,'#8fe4ff',glow(.8,.2,.7)*.75); im=add(im,'#a9b8ff',glow(.12,.95,.6)*.5); im=add(im,'#ffffff',glow(.45,.5,.45)*.5)
save(im,'4-daylight.jpg')
# login and boot menu
im=mix('#0b1428','#060a14',v); im=add(im,'#1b4c78',glow(.5,.38,.6)*.5); save(im,'login.jpg',(1920,1080)); save(im,'grub.png',(1024,768))
