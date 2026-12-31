# Dibuja el icono y escribe icono.res con él y los datos del programa: python icono.py icono.res 0.3.0 muestra.png
import sys, io, struct, math
from PIL import Image, ImageDraw, ImageFilter
N=1024
K=2; M=N*K
def forma(A,B,C,W1,W2,c1,c2,ini=.17,e=.68,g=.60):
    at=lambda t:tuple((1-t)**2*a+2*t*(1-t)*b+t*t*c for a,b,c in zip(A,B,C))
    def side(t): d=[2*(1-t)*(b-a)+2*t*(c-b) for a,b,c in zip(A,B,C)]; n=math.hypot(*d); return (-d[1]/n,d[0]/n)
    def edge(sg,W,cuts):
        o=[]
        for k in range(301):
            q=k/300; t=ini+(1-ini)*q; w=W*math.sin(math.pi*q**e)**g if 0<q<1 else 0
            for c,a in cuts:
                if c-.08<q<c: w*=1-a*((q-(c-.08))/.08)**1.7
            x,y=at(t); u=side(t); o.append((x+u[0]*w*sg,y+u[1]*w*sg))
        return o
    ca=[at(ini+(1-ini)*k/300) for k in range(301)]; return edge(1,W1,c1),edge(-1,W2,c2),ca,at
def grad(ps,ang):
    g=Image.new('RGB',(96,96)); px=g.load(); u=(math.cos(ang),math.sin(ang)); lo=min(0,u[0])+min(0,u[1]); hi=max(0,u[0])+max(0,u[1])
    for y in range(96):
        for x in range(96):
            k=((x/95)*u[0]+(y/95)*u[1]-lo)/(hi-lo)*(len(ps)-1); i=min(int(k),len(ps)-2); px[x,y]=tuple(round(a+(b-a)*(k-i)) for a,b in zip(ps[i],ps[i+1]))
    return g.resize((M,M),Image.BICUBIC)
h=lambda s:tuple(int(s[i:i+2],16) for i in (0,2,4))
def trazo(d,l,w0,w1,c):
    n=len(l)
    for i in range(n-1):
        (a,b),(x,y)=l[i],l[i+1]; r=(w0+(w1-w0)*i/(n-1))*K/2; m=int(math.hypot(x-a,y-b)*K/3)+1
        for k in range(m+1): u,v=(a+(x-a)*k/m)*K,(b+(y-b)*k/m)*K; d.ellipse((u-r,v-r,u+r,v+r),fill=c)
PAL=(['7a5cff','c44dff','ff5fa8'],['ff4f9a','ff7a6b','ffb14e'])
def dibujo(fina=True):
    """La pluma sola, sin fondo, como la figura de los demás navegadores; llena todo el hueco. `fina`: con sus cortes y la caña clara; en los tamaños pequeños no se distinguen, y va más rellena."""
    a,b=PAL
    cu=([(.34,.40),(.60,.32)],[(.44,.40),(.68,.28)]) if fina else ([],[])
    l,r,ca,at=forma((96,944),(330,430),(912,92),268 if fina else 318,286 if fina else 330,*cu,ini=.15 if fina else .12); sc=lambda q:[(x*K,y*K) for x,y in q]
    im=Image.new('RGBA',(M,M),(0,0,0,0)); mk=lambda pts:(lambda m:(ImageDraw.Draw(m).polygon(sc(pts),fill=255),m)[1])(Image.new('L',(M,M),0))
    tall=Image.new('L',(M,M),0); trazo(ImageDraw.Draw(tall),[at(k/30*.30) for k in range(31)],66 if fina else 118,54 if fina else 100,255)
    G1=grad([h(x) for x in a],-math.pi/4); G2=grad([h(x) for x in b],-math.pi/4)
    im.paste(G2,(0,0),tall)
    im.paste(G2,(0,0),mk(r+ca[::-1])); im.paste(G1,(0,0),mk(l+ca[::-1]))
    if fina: d=ImageDraw.Draw(im); trazo(d,[at(.10+k/60*.76) for k in range(61)],34,12,(255,240,246,255))
    q=im.getbbox(); im=im.crop(q); k=max(im.size); o=Image.new('RGBA',(k,k),(0,0,0,0)); o.paste(im,((k-im.width)//2,(k-im.height)//2)); return o.resize((N,N),Image.BICUBIC)   # que ocupe todo el hueco
im=dibujo(); chico=dibujo(False); sizes=[16,20,24,32,40,48,64,128,256]; imgs=[]
for s in sizes:
    b=io.BytesIO(); (chico if s<32 else im).resize((s,s),Image.HAMMING).save(b,'PNG',optimize=True); imgs.append(b.getvalue())
def res(ty,name,data,lang=0x0C0A):
    h=struct.pack('<IIHHHHIHHII',len(data),32,0xFFFF,ty,0xFFFF,name,0,0x1030,lang,0,0); return h+data+b'\0'*(-len(data)%4)
out=struct.pack('<IIHHHHIHHII',0,32,0xFFFF,0,0xFFFF,0,0,0,0,0,0)
for i,b in enumerate(imgs): out+=res(3,i+1,b)
grp=struct.pack('<HHH',0,1,len(sizes))
for i,(s,b) in enumerate(zip(sizes,imgs)): grp+=struct.pack('<BBBBHHIH',s%256,s%256,0,0,1,32,len(b),i+1)
out+=res(14,1,grp)
# datos de versión
def node(key,val=b'',kids=b'',text=0,vlen=None):
    k=(key+'\0').encode('utf-16le'); h=6+len(k); pad=b'\0'*(-h%4); body=k+pad+val; 
    if kids: body+=b'\0'*(-(6+len(body))%4)+kids
    return struct.pack('<HHH',6+len(body),vlen if vlen is not None else len(val),text)+body
def pad(b): return b+b'\0'*(-len(b)%4)
ver=tuple(int(x) for x in sys.argv[2].split('.'))+(0,); ver=ver[:4]; vs='.'.join(map(str,ver))
fixed=struct.pack('<13I',0xFEEF04BD,0x10000,ver[0]<<16|ver[1],ver[2]<<16|ver[3],ver[0]<<16|ver[1],ver[2]<<16|ver[3],0x3F,0,0x40004,1,0,0,0)
st=b''
for k,v in [('FileDescription','Plume'),('FileVersion',vs),('InternalName','plume'),('OriginalFilename','Plume.exe'),('ProductName','Plume'),('ProductVersion',vs)]:
    w=(v+'\0').encode('utf-16le'); st=pad(st)+node(k,w,b'',1,len(w)//2)
tab=node('0C0A04B0',b'',st,1); sfi=node('StringFileInfo',b'',tab,1); vfi=node('VarFileInfo',b'',node('Translation',struct.pack('<HH',0x0C0A,0x04B0)),1)
out+=res(16,1,node('VS_VERSION_INFO',fixed,pad(sfi)+vfi,0))
open(sys.argv[1],'wb').write(out); im.resize((256,256),Image.HAMMING).save(sys.argv[3])
s=Image.new('RGB',(420,140),(240,240,240)); x=8
for k in (16,24,32,48,128): t=(chico if k<32 else im).resize((k,k),Image.HAMMING); s.paste(t,(x,6),t); x+=k+12
s.save(sys.argv[3].replace('.png','_todos.png')); print(len(out))
