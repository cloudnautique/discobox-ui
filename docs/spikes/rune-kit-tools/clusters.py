import sys
from PIL import Image, ImageChops
from collections import defaultdict
b,a = sys.argv[1:3]
A=Image.open(b).convert("RGB"); B=Image.open(a).convert("RGB")
d=ImageChops.difference(A,B).convert("L").point(lambda v:255 if v else 0)
W,H=d.size; px=d.load(); seen=set(); out=[]
# dilate by bucketing into 24px cells then flood-fill cells
cells=defaultdict(int)
for y in range(H):
    for x in range(W):
        if px[x,y]: cells[(x//24,y//24)]+=1
todo=set(cells)
while todo:
    c=todo.pop(); st=[c]; comp=[c]
    while st:
        cx,cy=st.pop()
        for dx in (-1,0,1):
            for dy in (-1,0,1):
                n=(cx+dx,cy+dy)
                if n in todo: todo.remove(n); st.append(n); comp.append(n)
    xs=[k[0] for k in comp]; ys=[k[1] for k in comp]
    out.append((sum(cells[k] for k in comp),(min(xs)*24,min(ys)*24,(max(xs)+1)*24,(max(ys)+1)*24)))
for n,bb in sorted(out,reverse=True): print(n,bb)
