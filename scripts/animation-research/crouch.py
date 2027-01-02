import os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from common import *
N=["Bip01 Pelvis","Bip01 Spine","Bip01 Spine2","Bip01 Neck","Bip01 Head","Bip01 L Thigh","Bip01 R Thigh","Bip01 L Calf","Bip01 R Calf","Bip01 L Foot","Bip01 R Foot","Bip01 L Toe0","Bip01 R Toe0","Bip01 L Toe0Nub","Bip01 R Toe0Nub","Bip01 L Hand","Bip01 R Hand","Bip01 L UpperArm","Bip01 R UpperArm","Bip01 L Forearm","Bip01 R Forearm"]
def ang(v,w):
    d=sum(a*b for a,b in zip(v,w))/(math.sqrt(sum(a*a for a in v))*math.sqrt(sum(b*b for b in w))); return math.degrees(math.acos(max(-1,min(1,d))))
s,fr=sample(sys.argv[1],N); n=len(fr); P=lambda i,nm:pos(fr[i][nm])
fwdv=facing(P(0,"Bip01 L Thigh"),P(0,"Bip01 R Thigh")); Lf=math.hypot(fwdv[0],fwdv[2]); f=(fwdv[0]/Lf,0,fwdv[2]/Lf)
ground=min(min(P(i,"Bip01 L Toe0")[1],P(i,"Bip01 R Toe0")[1]) for i in range(n))
for i in (0,n//2):
    print("t=%.1f of %.1fs"%(i/FPS,(n-1)/FPS))
    print("  pelvis height above ball %.1f cm"%(P(i,"Bip01 Pelvis")[1]-ground))
    tr=sub(P(i,"Bip01 Neck"),P(i,"Bip01 Pelvis")); print("  trunk lean fwd %.0f deg"%math.degrees(math.atan2(tr[0]*f[0]+tr[2]*f[2],tr[1])))
    for sd in "LR":
        th=sub(P(i,"Bip01 %s Calf"%sd),P(i,"Bip01 %s Thigh"%sd)); sh=sub(P(i,"Bip01 %s Foot"%sd),P(i,"Bip01 %s Calf"%sd)); ft=sub(P(i,"Bip01 %s Toe0"%sd),P(i,"Bip01 %s Foot"%sd))
        hipflex=ang(th,tr) ; knee=180-ang(sub(P(i,"Bip01 %s Thigh"%sd),P(i,"Bip01 %s Calf"%sd)),sh)
        shin_fwd=math.degrees(math.atan2(-(sh[0]*f[0]+sh[2]*f[2]),-sh[1]))
        heel=P(i,"Bip01 %s Foot"%sd)[1]-ground; toe=P(i,"Bip01 %s Toe0Nub"%sd)[1]-ground
        kneeh=P(i,"Bip01 %s Calf"%sd)[1]-ground
        fl=P(i,"Bip01 %s Foot"%sd); print("  %s: trunk-thigh angle %.0f (180=straight), knee flex %.0f, shin fwd tilt %.0f, ankle h %.1f, toe tip h %.1f, knee h %.1f, ankle fwd %.1f"%(sd,180-hipflex,knee,shin_fwd,heel,toe,kneeh,(fl[0]*f[0]+fl[2]*f[2])-(P(i,"Bip01 Pelvis")[0]*f[0]+P(i,"Bip01 Pelvis")[2]*f[2])))
