import math, io, os, sys
from fontTools.ttLib import TTFont
from fontTools.varLib import instancer
from fontTools.pens.svgPathPen import SVGPathPen
from fontTools.pens.transformPen import TransformPen
import cairosvg

OUT=os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', 'assets', 'brand') + os.sep
FONTS=os.environ.get('FONTS', '/tmp/fonts/gf/ofl')
ORB=FONTS+'/orbitron/Orbitron[wght].ttf'
EXO=FONTS+'/exo/Exo-Italic[wght].ttf'
fonts={}
def inst(path,w):
    k=(path,w)
    if k not in fonts:
        f=TTFont(path); fonts[k]=instancer.instantiateVariableFont(f,{"wght":w})
    return fonts[k]

def text_path(path, wght, text, size, x0, y0, spacing=0.0, upper=False):
    f=inst(path,wght); gs=f.getGlyphSet(); cmap=f.getBestCmap(); upm=f['head'].unitsPerEm
    s=size/upm; x=x0; d=[]
    for ch in (text.upper() if upper else text):
        g=cmap.get(ord(ch))
        if g is None: x+=size*0.3; continue
        pen=SVGPathPen(gs)
        tp=TransformPen(pen,(s,0,0,-s,x,y0))
        gs[g].draw(tp)
        d.append(pen.getCommands())
        x+=f['hmtx'][g][0]*s+spacing
    return ' '.join(d), x-spacing

MARK=[('M97 50 C72 37, 42 27, 4 26 L26 42 C48 43, 72 46, 97 50 Z','c1'),
      ('M97 50 C74 57, 50 66, 18 80 L36 60 C58 55, 78 52, 97 50 Z','c2')]
def mark(cx, cy, size, c1, c2, c3, rot=-45):
    sc=size/100
    t=f'translate({cx:.1f} {cy:.1f}) rotate({rot}) scale({sc:.4f}) translate(-50 -50)'
    p=''.join(f'<path d="{d}" fill="{c1 if k=="c1" else c2}"/>' for d,k in MARK)
    p+=f'<path d="M62 50 L30 50" stroke="{c1}" stroke-width="2.2" stroke-linecap="round" opacity="0.75" fill="none"/>'
    p+=f'<path d="M50 44.5 L20 44" stroke="{c1}" stroke-width="1.4" stroke-linecap="round" opacity="0.45" fill="none"/>'
    p+=f'<circle cx="97" cy="50" r="2.4" fill="{c3}"/>'
    return f'<g transform="{t}">{p}</g>'

def logo(name, star, screen, c2, c3, bg=None, tag=None, tagc=None):
    size=92; base=size*0.80
    skew=math.tan(math.radians(12))
    d1,x1=text_path(ORB,800,'Star',size,0,base,spacing=size*0.01)
    d2,x2=text_path(ORB,400,'Screen',size,x1+size*0.02,base,spacing=size*0.01)
    gap=size*0.18; ms=size*1.25
    mcx=x2+gap+ms*0.42; mcy=base-size*0.38
    w_word=mcx+ms*0.5
    pad=24
    shift=skew*base
    xt=0
    if tag:
        dt,xt=text_path(EXO,400,tag,20,0,0,spacing=6.0,upper=True)
    inner=max(w_word+shift*0.2, xt)
    H=size*1.05+(52 if tag else 0)+pad*2
    W=inner+pad*2
    off=(inner-(w_word+shift*0.2))/2
    body=f'<g transform="translate({pad+off+shift*0.6:.1f} {pad:.1f})"><g transform="matrix(1 0 {-skew:.4f} 1 0 0) translate({0:.1f} 0)"><path d="{d1}" fill="{star}"/><path d="{d2}" fill="{screen}"/></g>{mark(mcx-skew*mcy, mcy, ms, screen, c2, c3)}'
    if tag:
        tx=(w_word+shift*0.2-xt)/2-shift*0.6
        body+=f'<path transform="translate({tx:.1f} {size*1.05+34:.1f})" d="{dt}" fill="{tagc}"/>'
    body+='</g>'
    bgr=f'<rect width="100%" height="100%" fill="{bg}"/>' if bg else ''
    svg=f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {W:.0f} {H:.0f}" width="{W:.0f}" height="{H:.0f}" role="img" aria-label="StarScreen">{bgr}{body}</svg>'
    open(OUT+name+'.svg','w').write(svg)
    cairosvg.svg2png(bytestring=svg.encode(),write_to=OUT+name+'.png',output_width=int(W*2))
    return W,H

TAG='Physical Cockpit Displays For Star Citizen'
print(logo('starscreen-logo-dark','#F2F6FF','#9FB4D6','#7F96BC','#FFFFFF'))
print(logo('starscreen-logo-light','#0A1630','#3B5378','#2C4166','#0A1630'))
print(logo('starscreen-logo-dark-tagline','#F2F6FF','#9FB4D6','#7F96BC','#FFFFFF',bg='#0A0F1C',tag=TAG,tagc='#7D8FB0'))
print(logo('starscreen-logo-light-tagline','#0A1630','#3B5378','#2C4166','#0A1630',bg='#F4F7FC',tag=TAG,tagc='#5A6B88'))

# App icon
S=512
dS,xS=text_path(ORB,800,'S',96,0,0); dP,xP=text_path(ORB,400,'S',96,xS+2,0)
skew=math.tan(math.radians(12))
icon=f'''<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {S} {S}" width="{S}" height="{S}" role="img" aria-label="StarScreen icon">
<rect x="16" y="16" width="480" height="480" rx="108" fill="#111A2E" stroke="#1E2C48" stroke-width="4"/>
{mark(272,232,350,'#9FB4D6','#7F96BC','#FFFFFF')}
<g transform="translate(74 430) matrix(1 0 {-skew:.4f} 1 0 0)"><path d="{dS}" fill="#F2F6FF"/><path d="{dP}" fill="#9FB4D6"/></g>
</svg>'''
open(OUT+'starscreen-icon.svg','w').write(icon)
for n in (512,256,64):
    cairosvg.svg2png(bytestring=icon.encode(),write_to=OUT+f'starscreen-icon-{n}.png',output_width=n,output_height=n)
print('icon ok')
