"""Minimal binary FBX reader + scene evaluator (skeleton transforms, anim curves, skin, blend shapes).

Untrusted input: only parses bytes, never executes anything. Run with python3 -I.
"""
import struct, zlib, math

TICKS = 46186158000.0


class Node:
    __slots__ = ("name", "props", "children")

    def __init__(self, name, props, children):
        self.name, self.props, self.children = name, props, children

    def find(self, name):
        for c in self.children:
            if c.name == name:
                return c
        return None

    def findall(self, name):
        return [c for c in self.children if c.name == name]


def _read_props(buf, off, n):
    props = []
    for _ in range(n):
        t = chr(buf[off]); off += 1
        if t == "Y":
            props.append(struct.unpack_from("<h", buf, off)[0]); off += 2
        elif t == "C":
            props.append(bool(buf[off])); off += 1
        elif t == "I":
            props.append(struct.unpack_from("<i", buf, off)[0]); off += 4
        elif t == "F":
            props.append(struct.unpack_from("<f", buf, off)[0]); off += 4
        elif t == "D":
            props.append(struct.unpack_from("<d", buf, off)[0]); off += 8
        elif t == "L":
            props.append(struct.unpack_from("<q", buf, off)[0]); off += 8
        elif t in "fdlib":
            alen, enc, clen = struct.unpack_from("<III", buf, off); off += 12
            data = buf[off:off + clen]; off += clen
            if enc == 1:
                data = zlib.decompress(data)
            fmt = {"f": "f", "d": "d", "l": "q", "i": "i", "b": "B"}[t]
            props.append(list(struct.unpack("<%d%s" % (alen, fmt), data[: alen * struct.calcsize(fmt)])))
        elif t in "SR":
            ln = struct.unpack_from("<I", buf, off)[0]; off += 4
            raw = bytes(buf[off:off + ln]); off += ln
            props.append(raw.decode("utf-8", "replace") if t == "S" else raw)
        else:
            raise ValueError("bad prop type %r" % t)
    return props, off


def _read_node(buf, off, v64):
    if v64:
        end, nprops, plen = struct.unpack_from("<QQQ", buf, off); off += 24
    else:
        end, nprops, plen = struct.unpack_from("<III", buf, off); off += 12
    nlen = buf[off]; off += 1
    if end == 0:
        return None, off
    name = bytes(buf[off:off + nlen]).decode("ascii", "replace"); off += nlen
    props, off = _read_props(buf, off, nprops)
    children = []
    sentinel = 25 if v64 else 13
    while off < end:
        if end - off == sentinel and all(b == 0 for b in buf[off:end]):
            off = end
            break
        ch, off = _read_node(buf, off, v64)
        if ch is None:
            break
        children.append(ch)
    return Node(name, props, children), end


def parse(path):
    buf = memoryview(open(path, "rb").read())
    assert bytes(buf[:20]) == b"Kaydara FBX Binary  ", "not binary FBX"
    ver = struct.unpack_from("<I", buf, 23)[0]
    v64 = ver >= 7500
    off = 27
    top = []
    while off < len(buf) - 200:
        n, off = _read_node(buf, off, v64)
        if n is None:
            break
        top.append(n)
    return Node("root", [ver], top)


def props70(node):
    out = {}
    p = node.find("Properties70")
    if p:
        for c in p.children:
            out[c.props[0]] = c.props[4:] if len(c.props) > 4 else []
    return out


# ---------- math ----------
def mat_mul(a, b):
    return [[sum(a[i][k] * b[k][j] for k in range(4)) for j in range(4)] for i in range(4)]


def ident():
    return [[1.0 if i == j else 0.0 for j in range(4)] for i in range(4)]


def trans(v):
    m = ident(); m[0][3], m[1][3], m[2][3] = v; return m


def rot_axis(ax, deg):
    r = math.radians(deg); c, s = math.cos(r), math.sin(r); m = ident()
    if ax == 0:
        m[1][1], m[1][2], m[2][1], m[2][2] = c, -s, s, c
    elif ax == 1:
        m[0][0], m[0][2], m[2][0], m[2][2] = c, s, -s, c
    else:
        m[0][0], m[0][1], m[1][0], m[1][1] = c, -s, s, c
    return m


ORDERS = {0: "XYZ", 1: "XZY", 2: "YZX", 3: "YXZ", 4: "ZXY", 5: "ZYX"}


def euler(v, order=0):
    # FBX eEulerXYZ: R = Rz * Ry * Rx (X applied first)
    m = ident()
    for ch in ORDERS[order]:
        ax = "XYZ".index(ch)
        m = mat_mul(rot_axis(ax, v[ax]), m)
    return m


def scale(v):
    m = ident(); m[0][0], m[1][1], m[2][2] = v; return m


def inv_rigid(m):
    r = [[m[j][i] for j in range(3)] for i in range(3)]
    t = [-sum(r[i][k] * m[k][3] for k in range(3)) for i in range(3)]
    o = ident()
    for i in range(3):
        for j in range(3):
            o[i][j] = r[i][j]
        o[i][3] = t[i]
    return o


def apply(m, p):
    return [sum(m[i][k] * p[k] for k in range(3)) + m[i][3] for i in range(3)]


# ---------- scene ----------
class Scene:
    def __init__(self, path):
        self.root = parse(path)
        objs = self.root.find("Objects")
        self.objs = {}
        for o in objs.children:
            self.objs[o.props[0]] = o
        self.parent = {}
        self.children = {}
        self.conns = []
        for c in self.root.find("Connections").children:
            kind, a, b = c.props[0], c.props[1], c.props[2]
            prop = c.props[3] if len(c.props) > 3 else None
            self.conns.append((kind, a, b, prop))
            self.children.setdefault(b, []).append((a, prop))
        gs = self.root.find("GlobalSettings")
        self.global_settings = props70(gs) if gs else {}
        self.models = {}
        for oid, o in self.objs.items():
            if o.name == "Model":
                self.models[oid] = o
        self.model_parent = {}
        for kind, a, b, prop in self.conns:
            if kind == "OO" and a in self.models and b in self.models:
                self.model_parent[a] = b
        self.name = {oid: self.objs[oid].props[1].split("\x00")[0] for oid in self.objs}
        self.by_name = {self.name[i]: i for i in self.models}
        self._curves()

    def _curves(self):
        # model id -> {"Lcl Rotation": {axis: (times, values)}, ...}
        self.anim = {}
        for kind, a, b, prop in self.conns:
            if kind == "OP" and a in self.objs and self.objs[a].name == "AnimationCurveNode" and b in self.models:
                chans = {}
                for cid, cprop in self.children.get(a, []):
                    if cid in self.objs and self.objs[cid].name == "AnimationCurve":
                        cn = self.objs[cid]
                        t = [x / TICKS for x in cn.find("KeyTime").props[0]]
                        v = cn.find("KeyValueFloat").props[0]
                        chans[cprop] = (t, v)
                self.anim.setdefault(b, {})[prop] = chans

    def time_range(self):
        lo, hi = 1e9, -1e9
        for m in self.anim.values():
            for ch in m.values():
                for t, v in ch.values():
                    if t:
                        lo, hi = min(lo, t[0]), max(hi, t[-1])
        return lo, hi

    @staticmethod
    def _sample(tv, t):
        ts, vs = tv
        if t <= ts[0]:
            return vs[0]
        if t >= ts[-1]:
            return vs[-1]
        lo, hi = 0, len(ts) - 1
        while hi - lo > 1:
            mid = (lo + hi) // 2
            if ts[mid] <= t:
                lo = mid
            else:
                hi = mid
        f = (t - ts[lo]) / (ts[hi] - ts[lo]) if ts[hi] > ts[lo] else 0
        return vs[lo] + (vs[hi] - vs[lo]) * f

    def local(self, mid, t=None):
        m = self.models[mid]
        p = props70(m)
        T = list(p.get("Lcl Translation", [0, 0, 0]))
        R = list(p.get("Lcl Rotation", [0, 0, 0]))
        S = list(p.get("Lcl Scaling", [1, 1, 1]))
        if t is not None and mid in self.anim:
            for prop, arr in (("Lcl Translation", T), ("Lcl Rotation", R), ("Lcl Scaling", S)):
                ch = self.anim[mid].get(prop)
                if ch:
                    for i, ax in enumerate(("d|X", "d|Y", "d|Z")):
                        if ax in ch:
                            arr[i] = self._sample(ch[ax], t)
        pre = p.get("PreRotation", [0, 0, 0])
        post = p.get("PostRotation", [0, 0, 0])
        order = int(p.get("RotationOrder", [0])[0]) if "RotationOrder" in p else 0
        M = trans(T)
        M = mat_mul(M, euler(pre, 0))
        M = mat_mul(M, euler(R, order))
        M = mat_mul(M, inv_rigid(euler(post, 0)))
        M = mat_mul(M, scale(S))
        return M

    def world(self, mid, t=None, cache=None):
        if cache is not None and mid in cache:
            return cache[mid]
        L = self.local(mid, t)
        par = self.model_parent.get(mid)
        W = mat_mul(self.world(par, t, cache), L) if par is not None else L
        if cache is not None:
            cache[mid] = W
        return W

    def pose(self, t=None):
        cache = {}
        return {self.name[m]: self.world(m, t, cache) for m in self.models}
