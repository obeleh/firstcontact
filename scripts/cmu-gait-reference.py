"""Gait reference numbers from CMU motion capture (subject 16: 16_15 walk,
16_35 jog, 16_55 run), scaled to First Contact's 0.8 m leg: speed, cadence,
stance share, pelvis bob, swing heel height and boot pitch over one cycle. The
heel strike and toe-off in `walking_step` (src/injury.rs) follow these.

Usage: download the clips from https://github.com/una-dinosauria/cmu-mocap
(data/016/16_15.bvh and so on) into a folder, then
    uv run --no-project --with numpy python scripts/cmu-gait-reference.py DIR 16_15 16_35 16_55
"""
import sys

import numpy as np


def euler(order, angles):
    m = np.eye(3)
    for ax, a in zip(order, np.radians(angles)):
        c, s = np.cos(a), np.sin(a)
        r = {"X": [[1,0,0],[0,c,-s],[0,s,c]], "Y": [[c,0,s],[0,1,0],[-s,0,c]], "Z": [[c,-s,0],[s,c,0],[0,0,1]]}[ax]
        m = m @ np.array(r)
    return m

def load(path):
    text = open(path).read()
    head, motion = text.split("MOTION")
    joints, stack, cur = [], [], None
    toks = head.split()
    i = 0
    while i < len(toks):
        t = toks[i]
        if t in ("ROOT", "JOINT"):
            j = dict(name=toks[i+1], parent=stack[-1] if stack else None, ch=[], off=None)
            joints.append(j); cur = len(joints)-1; i += 2
        elif t == "End":
            j = dict(name=joints[stack[-1]]["name"]+"_end", parent=stack[-1], ch=[], off=None)
            joints.append(j); cur = len(joints)-1; i += 2
        elif t == "{":
            stack.append(cur); i += 1
        elif t == "}":
            stack.pop(); i += 1
        elif t == "OFFSET":
            joints[cur]["off"] = np.array(list(map(float, toks[i+1:i+4]))); i += 4
        elif t == "CHANNELS":
            n = int(toks[i+1]); joints[cur]["ch"] = toks[i+2:i+2+n]; i += 2+n
        else:
            i += 1
    lines = motion.strip().splitlines()
    dt = float(lines[1].split(":")[1])
    data = np.array([list(map(float, l.split())) for l in lines[2:] if l.strip()])
    return joints, data, dt

def fk(joints, data):
    n = len(data)
    pos = {j["name"]: np.zeros((n,3)) for j in joints}
    rot = [None]*len(joints)
    col = 0
    cols = []
    for j in joints:
        cols.append(col); col += len(j["ch"])
    for f in range(n):
        for k, j in enumerate(joints):
            vals = data[f, cols[k]:cols[k]+len(j["ch"])]
            t = np.zeros(3); rch=[]; rv=[]
            for c, v in zip(j["ch"], vals):
                if c.endswith("position"): t["XYZ".index(c[0])] = v
                else: rch.append(c[0]); rv.append(v)
            r = euler(rch, rv) if rch else np.eye(3)
            if j["parent"] is None:
                pos[j["name"]][f] = t + j["off"]; rot[k] = r
            else:
                p = j["parent"]
                pos[j["name"]][f] = pos[joints[p]["name"]][f] + rot[p] @ j["off"]
                rot[k] = rot[p] @ r
    return pos

np.set_printoptions(precision=3, suppress=True)
folder = sys.argv[1]
for clip in sys.argv[2:]:
    joints, data, dt = load(f"{folder}/{clip}.bvh")
    P = fk(joints, data)
    leg = np.linalg.norm(P["LeftLeg"][0]-P["LeftUpLeg"][0]) + np.linalg.norm(P["LeftFoot"][0]-P["LeftLeg"][0])
    scale = 0.8 / leg  # to our 0.4+0.4 leg
    hip = P["Hips"] * scale
    # heading from hip travel
    vel = np.gradient(hip, dt, axis=0); vel[:,1] = 0
    speed = np.linalg.norm(vel, axis=1)
    # vertical is Y in CMU BVH
    out = {}
    for s in ("Left","Right"):
        ank = P[f"{s}Foot"]*scale; toe = P[f"{s}ToeBase"]*scale
        floor = min((P["LeftToeBase"]*scale)[:,1].min(), (P["RightToeBase"]*scale)[:,1].min())
        fwd = vel / np.maximum(speed[:,None],1e-6)
        rel = ank - hip
        along = (rel*fwd).sum(1)
        foot = toe - ank
        pitch = np.arctan2(-(foot[:,1]), np.maximum((foot*fwd).sum(1),1e-6))
        out[s] = dict(along=along, up=ank[:,1]-floor, pitch=pitch, toe_up=toe[:,1]-floor)
    mid = slice(len(hip)//6, len(hip)*5//6)
    sp = speed[mid].mean()
    # contact: ankle near its min height and slow
    L = out["Left"]
    a_sp = np.linalg.norm(np.gradient(P["LeftFoot"]*scale, dt, axis=0), axis=1)
    contact = a_sp < 0.25*sp + 0.3
    # cycle via left ankle height peaks
    u = L["up"]
    strikes = [i for i in range(1,len(u)-1) if contact[i] and not contact[i-1]]
    periods = np.diff(strikes)*dt
    per = np.median(periods) if len(periods) else float('nan')
    rest_pitch = np.median(L["pitch"][contact])
    print(f"{clip}: speed {sp:.2f} m/s, cycle {per:.3f}s cadence {2/per:.2f} steps/s, duty {contact[mid].mean():.2f}, stride {sp*per:.2f} m")
    print(f"  pelvis bob {np.ptp(hip[mid,1]):.3f} m, mean pelvis {hip[mid,1].mean():.3f}")
    print(f"  ankle rise max {L['up'][mid].max()-np.percentile(L['up'][mid],5):.3f}, along range {L['along'][mid].min():.2f}..{L['along'][mid].max():.2f}")
    pr = L['pitch'][mid]-rest_pitch
    print(f"  foot pitch (toes down +) min {pr.min():.2f} max {pr.max():.2f}")
    # resample one cycle of 16 points after a strike
    if len(strikes) >= 3:
        a, b = strikes[1], strikes[2]
        idx = np.linspace(a, b, 17)[:-1].astype(int)
        print("  t    along   up    pitch  contact")
        for k,i in enumerate(idx):
            print(f"  {k/16:.2f} {L['along'][i]:+.3f} {L['up'][i]-np.percentile(L['up'][mid],5):.3f} {L['pitch'][i]-rest_pitch:+.2f}  {int(contact[i])}")
