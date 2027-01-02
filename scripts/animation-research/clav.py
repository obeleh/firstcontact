import os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from common import *
N=["Bip01 Neck","Bip01 Spine2","Bip01 L Clavicle","Bip01 R Clavicle","Bip01 L UpperArm","Bip01 R UpperArm","Bip01 L Forearm","Bip01 R Forearm","Bip01 L Hand","Bip01 R Hand","Bip01 L Thigh","Bip01 R Thigh"]
for path in sys.argv[1:]:
    s,fr=sample(path,N); n=len(fr); P=lambda i,nm:pos(fr[i][nm])
    for sd in "LR":
        xs=[];ys=[];zs=[]
        for i in range(n):
            ch=sub(P(i,"Bip01 Neck"),P(i,"Bip01 Spine2")); L=math.sqrt(sum(c*c for c in ch)); up=tuple(c/L for c in ch)
            ua=sub(P(i,"Bip01 %s Forearm"%sd),P(i,"Bip01 %s UpperArm"%sd)); La=math.sqrt(sum(c*c for c in ua))
            elev=math.degrees(math.asin(max(-1,min(1,sum(a*b for a,b in zip(ua,up))/La))))+90  # 0 = arm down along trunk
            cl=sub(P(i,"Bip01 %s UpperArm"%sd),P(i,"Bip01 %s Clavicle"%sd)); Lc=math.sqrt(sum(c*c for c in cl))
            cel=math.degrees(math.asin(sum(a*b for a,b in zip(cl,up))/Lc))
            f=facing(P(i,"Bip01 L Thigh"),P(i,"Bip01 R Thigh")); Lf=math.hypot(f[0],f[2])
            fwd=(f[0]/Lf,0,f[2]/Lf)
            pro=math.degrees(math.asin(sum(a*b for a,b in zip(cl,fwd))/Lc))
            xs.append(elev); ys.append(cel); zs.append(pro)
        mx=sum(xs)/n; my=sum(ys)/n
        cov=sum((a-mx)*(b-my) for a,b in zip(xs,ys)); var=sum((a-mx)**2 for a in xs) or 1e-9
        vy=sum((b-my)**2 for b in ys) or 1e-9
        print("%s %s: arm elevation %.0f..%.0f deg; clavicle elevation %.1f..%.1f deg; protraction %.1f..%.1f; slope d(clav)/d(arm) %.2f r=%.2f"%(path.split('/')[-1][:22],sd,min(xs),max(xs),min(ys),max(ys),min(zs),max(zs),cov/var,cov/math.sqrt(var*vy)))
