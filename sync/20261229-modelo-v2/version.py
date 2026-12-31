"""Build the second material profile from the verified local mesh."""
from pathlib import Path
import hashlib, json, math, struct
here=Path(__file__).resolve().parent
name='bb455a4fa4b6bf73.glb'
src=(here/'original-v1'/name).read_bytes()
assert hashlib.sha256(src).hexdigest()=='2dc77c680652489be5f6aedfeac8a7545ed3cf30b5a55fdfc0aa2ce92dd0f9d7'
dest=here.parents[1]/'data/mods/pe2dd/models'/name
n=struct.unpack_from('<I',src,12)[0]
g=json.loads(src[20:20+n]); b=src[28+n:]
prim=g['meshes'][0]['primitives'][0]; attrs=prim['attributes']
def rows(key,fmt):
 a=g['accessors'][attrs[key]]; v=g['bufferViews'][a['bufferView']]
 start=v['byteOffset']+a.get('byteOffset',0)
 assert not v.get('byteStride')
 return struct.iter_unpack('<'+fmt,b[start:start+v['byteLength']])
def band(y,c,width):
 return math.exp(-((y-c)/width)**2)
profile=bytearray()
for (x,y,z),j,w in zip(rows('POSITION','3f'),rows('JOINTS_0','4H'),rows('WEIGHTS_0','4f'),strict=True):
 def weight(parts):return sum(a for i,a in zip(j,w) if i in parts)
 leg=weight((13,14,16,17))
 boot=min(1,weight((15,18))+leg*max(0,min(1,(.40-y)/.06)))
 # Cloth, polished leather, skin and hair have separate highlight widths.
 rough=.88-.28*leg-.26*boot-.36*weight((4,))-.22*weight((8,12))
 # Anatomical falloff under hem, around knee, ankle and under the chin.
 shade=leg*(.33*band(y,.795,.069)+.15*band(y,.488,.042)+.18*band(y,.355,.04))
 shade+=.23*band(y,1.395,.037)+boot*.25*band(y,.03,.045)
 profile.extend(struct.pack('<ff',max(.29,min(.94,rough)),min(.6,shade)))
assert len(profile)==9156*8 and len(b)%4==0
attrs['_DAY_SURFACE']=len(g['accessors'])
g['accessors'].append(dict(bufferView=len(g['bufferViews']),componentType=5126,count=9156,type='VEC2'))
g['bufferViews'].append(dict(buffer=0,byteOffset=len(b),byteLength=len(profile),target=34962))
g['materials'][0]['extras']['daySurfaceVersion']=2
g['buffers'][0]['byteLength']=len(b)+len(profile)
js=json.dumps(g,separators=(',',':')).encode(); js+=b' '*(-len(js)%4)
data=struct.pack('<4s4I',b'glTF',2,28+len(js)+len(b)+len(profile),len(js),0x4e4f534a)+js+struct.pack('<II',len(b)+len(profile),0x004e4942)+b+profile
assert dest.read_bytes() in (src,data)
tmp=dest.with_suffix('.glb.v2.tmp')
with tmp.open('xb') as f:f.write(data)
tmp.replace(dest)
h=0xcbf29ce484222325
for x in data:h=((h^x)*0x100000001b3)&0xffffffffffffffff
print(hex(h),hashlib.sha256(data).hexdigest())
