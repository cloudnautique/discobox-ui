import sys, os
from PIL import Image, ImageChops
b, a, out = sys.argv[1:4]
os.makedirs(out, exist_ok=True)
print("| scene | theme | differing px | % of frame | max channel delta | bbox |")
print("|---|---|---|---|---|---|")
for f in sorted(os.listdir(b)):
    A = Image.open(f"{b}/{f}").convert("RGB"); B = Image.open(f"{a}/{f}").convert("RGB")
    if A.size != B.size: print(f"| {f} | size {A.size} vs {B.size} |"); continue
    d = ImageChops.difference(A, B); bbox = d.getbbox()
    px = sum(1 for p in d.getdata() if p != (0,0,0))
    mx = max((max(p) for p in d.getdata()), default=0)
    scene, theme = f[:-4].rsplit("-", 1)
    print(f"| {scene} | {theme} | {px} | {100*px/(A.size[0]*A.size[1]):.3f}% | {mx} | {bbox} |")
    if bbox:
        # side by side crop (before | after), padded
        x0,y0,x1,y1 = bbox; pad=12
        box=(max(0,x0-pad),max(0,y0-pad),min(A.size[0],x1+pad),min(A.size[1],y1+pad))
        ca,cb = A.crop(box), B.crop(box)
        W=ca.size[0]; H=ca.size[1]
        if W>1400: continue
        im = Image.new("RGB",(W*2+8,H),(255,0,255)); im.paste(ca,(0,0)); im.paste(cb,(W+8,0)); im.save(f"{out}/{f}")
