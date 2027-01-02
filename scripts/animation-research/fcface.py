import json, os, struct, sys, math
import numpy as np
b=open(sys.argv[1] if len(sys.argv) > 1 else os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', '..', 'assets', 'kit', 'torso.glb'),'rb').read()
L=struct.unpack_from('<I',b,12)[0]; doc=json.loads(b[20:20+L]); bin_=b[20+L+8:]
print([n.get('name') for n in doc['nodes'] if 'mesh' in n][:30])
node=next(n for n in doc['nodes'] if n.get('name')=='Veteran head')
p=doc['meshes'][node['mesh']]['primitives'][0]
def acc(i):
    a=doc['accessors'][i]; bv=doc['bufferViews'][a['bufferView']]
    return np.frombuffer(bin_,dtype=np.float32,count=a['count']*3,offset=bv.get('byteOffset',0)+a.get('byteOffset',0)).reshape(-1,3)
v=acc(p['attributes']['POSITION']).astype(float)
print(len(v), v.min(0), v.max(0), 'node', node.get('translation'), node.get('rotation'), node.get('scale'))
print('targets', len(p.get('targets',[])), doc['meshes'][node['mesh']].get('extras',{}).get('targetNames',[])[:80])
eye=np.array([0.0, 0.6514, -0.1151])
m=v[np.abs(v[:,0])<0.004]
print('midline verts',len(m))
prof={}
for y,z in zip(m[:,1],m[:,2]):
    k=round((y-eye[1])*100*2)/2
    prof[k]=max(prof.get(k,-99), -(z-eye[2])*100)
for k in sorted(prof):
    if -16<=k<=12: print('  %+5.1f %+5.1f %s'%(k,prof[k],'#'*max(0,int((prof[k]+8)*3))))
P=sorted(prof.items())
face=[p for p in P if -16<=p[0]<=6]
nose=max((p for p in face if -8<p[0]<0),key=lambda p:p[1])
chin=max((p for p in face if p[0]<nose[0]-6),key=lambda p:p[1])
lips=max((p for p in face if nose[0]-7<p[0]<nose[0]-2),key=lambda p:p[1])
nas=min((p for p in P if -1<=p[0]<=3),key=lambda p:p[1])
brow=max((p for p in P if 2<=p[0]<=7),key=lambda p:p[1])
sub=min((p for p in face if nose[0]-3<p[0]<nose[0]-0.5),key=lambda p:p[1])
for k,p in (('brow',brow),('nasion',nas),('nose',nose),('subnasale',sub),('lips',lips),('chin',chin)): print('  %-9s y %+5.1f z %+5.1f'%(k,p[0],p[1]))
print('  chin behind nose %.1f, behind lips %.1f, chin vs brow %+.1f, nasion->tip %.1f'%(nose[1]-chin[1],lips[1]-chin[1],chin[1]-brow[1],nose[1]-nas[1]))
def ang(a,b,c):
    v1=(a[0]-b[0],a[1]-b[1]);v2=(c[0]-b[0],c[1]-b[1])
    return math.degrees(math.acos((v1[0]*v2[0]+v1[1]*v2[1])/(math.hypot(*v1)*math.hypot(*v2))))
print('  convexity angle %.0f'%ang(brow,sub,chin))
