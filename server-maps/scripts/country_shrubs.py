"""Small shared meshes for the four local shrub species in The Country."""

import random
from math import cos, sin, tau

from kestrel_art import cross, tint, unit


def grow(art, species, seed):
    rng = random.Random(seed)
    # Leaf length, half-width, mature colours, shoot count.
    length, width, colors, count = {
        "hazel": (.134, .057, (0x507433, 0x70913F, 0x405E2E), 14),
        "laurel": (.15, .034, (0x305B35, 0x476634, 0x557A43), 20),
        "meadowsweet": (.12, .024, (0x698537, 0x809940, 0x50772E), 19),
        "diablo": (.15, .064, (0x672C40, 0x84384A, 0x502536), 20),
    }[species]
    profile = {
        "hazel": (.29,.72,.92,1,.985,.91,.80,.65,.49,.28,.13,.018),
        "laurel": (.025,.48,.81,1,.95,.72,.4,.012),
        "meadowsweet": (.02,.61,.98,.85,.42,.015),
        "diablo": (.05,.55,.95,.68,1,.43,.57,.29,.012),
    }[species]
    verts, faces = [], []
    blades, indices = [], []

    def leaf(p, angle, lift, light):
        x, y, z = p
        ca, sa = cos(angle), sin(angle)
        size = rng.uniform(.72, 1.18)
        color = tint(rng.choice(colors), light * rng.uniform(.76, 1.2))

        def at(t, side, fold):
            a, b = length*t*size, width*side*size
            return x+a*ca-b*sa, y+a*lift+fold*size, z+a*sa+b*ca

        # Follow the central vein with curved sections. Twist the edges
        # independently of the droop so the tips do not all catch the same light.
        first = len(blades)
        twist = .21*sin(angle+4*size)
        for row, span in enumerate(profile):
            t = row/(len(profile)-1)
            slope = lift + (.042*cos(t*tau/2) - .046*t)/length
            bend = .013*sin(t*tau/2) - .023*t*t
            for side in (-1, 0, 1):
                roll = side*.24 + twist*(2*t-1)
                normal = unit((-slope*ca-roll*sa, 1, -slope*sa+roll*ca))
                fold = bend-width*span*(.14*abs(side)+twist*side*(2*t-1))
                pos = at(t, side*span, fold)
                shade = .72 + .26*t + (.11 if not side else 0)
                pigment = tuple(round(q*shade) for q in color[:3]) + (255,)
                blades.append((pos, normal, pigment, (.5+.48*side*span, t)))
            if row:
                for k in (0, 1):
                    i = first + (row-1)*3 + k
                    indices.extend((i, i+1, i+3, i+1, i+4, i+3))

    def bloom(p):
        # Narrow ivory plumes by the river, rounded flower heads on the
        # ninebark, and larger pink cups on the evergreen laurel.
        plume = species == "meadowsweet"
        ninebark = species == "diablo"
        if plume:
            art.tube(p, (p[0],p[1]+.135,p[2]), .007, .002, 0xA6A467, 4, False, "foliage", exact=True)
        for j in range(16):
            a = j * 2.4
            r = (.042*(1-j/17) if plume else .071) * rng.uniform(.45, 1)
            u = .016 if plume else .024
            rise = j*.009 if plume else .07-r*.7
            if ninebark:
                r = .073*((j+.5)/16)**.5
                rise = .025 + .066*(1-(r/.077)**2)**.5
                u = .021
            x, y, z = p[0]+r*cos(a), p[1]+rise, p[2]+r*sin(a)
            root = (p[0], y, p[2]) if plume else p
            lean = 1.24-j*.06 if plume else r*13
            axis = (sin(lean)*cos(a), cos(lean), sin(lean)*sin(a))
            tangent = (-sin(a), 0, cos(a))
            across = cross(axis, tangent)
            end = (x,y,z)
            if species == "laurel":
                end = tuple(q+u*.64*n for q,n in zip(end,axis))
            art.tube(root, end, .0025, .0015, 0x998956, 3, False, "foliage", exact=True)
            col = tint(0xFFF3CF if plume else rng.choice([0xF9D8D2, 0xDD909B]), rng.uniform(.7, 1))
            if species == "laurel":
                base = len(verts)
                for radius, rise, pigment in ((.09,.61,0xF5CE7A), (.26,.34,0xA03B58),
                                               (.66,.57,0xF9DCD6), (1,.81,0xFFF1E3)):
                    for k in range(15):
                        theta = tau*k/15
                        lobe = cos(5*theta)
                        ray = tuple(cos(theta)*t + sin(theta)*b for t,b in zip(tangent, across))
                        reach = radius*(1+.12*lobe*radius)
                        height = rise + .12*lobe*radius
                        pos = tuple(q+u*(reach*d+height*n) for q,d,n in zip((x,y,z),ray,axis))
                        normal = unit(tuple(n-.48*d for n,d in zip(axis,ray)))
                        shade = col if radius == 1 else tint(pigment, .92+.08*lobe)
                        verts.append((pos, normal, shade, (0,0)))
                for k in range(15):
                    nxt = (k+1)%15
                    faces.extend((base+60,base+k,base+nxt))
                    for ring in range(3):
                        b = base+ring*15
                        faces.extend((b+k,b+k+15,b+nxt,b+nxt,b+k+15,b+nxt+15))
                verts.append((tuple(q+u*.68*n for q,n in zip((x,y,z),axis)),axis,tint(0xFFE194),(0,0)))
                continue
            # Five curled petals around an amber centre. Shared rim vertices
            # keep the smaller flowers inexpensive across the entire stand.
            base = len(verts)
            verts.append(((x,y,z),axis,tint(0xE2A740),(0,0)))
            if ninebark:
                col = tint(0xFFE7DC, .82+.16*sin(a))
            for k in range(15):
                theta = tau*k/15 + a
                notch = k%3 == 0
                radius = .43 if notch else 1
                height = .08 if notch else .38+.12*sin(2*theta)
                ray = tuple(cos(theta)*t+sin(theta)*b for t,b in zip(tangent,across))
                pos = tuple(q+u*(radius*d+height*n) for q,d,n in zip((x,y,z),ray,axis))
                normal = unit(tuple(n-.32*d for n,d in zip(axis,ray)))
                verts.append((pos,normal,tint(0xD6B08D) if notch else col,(0,0)))
                faces.extend((base,base+1+k,base+1+(k+1)%15))

    for i in range(count):
        a = i*2.4 + rng.uniform(-.25,.25)
        spread = rng.uniform(.12,.62)
        height = rng.uniform(.91,1.12) - spread*(.28 if species == "meadowsweet" else .55)

        def shoot(t):
            r = spread*(.12 + .88*t**1.4)
            return r*cos(a), -.09+(height+.09)*t, r*sin(a)

        for j in range(3):
            art.tube(shoot(j/3), shoot((j+1)/3), .018-j*.005, .013-j*.005,
                     0x705038, 5, False, "foliage", exact=True)
        for j in range(5):
            t = (.45 if species == "hazel" else .29) + j*(.13 if species == "hazel" else .17)
            start = shoot(t)
            angle = a + (-1)**j * rng.uniform(.5,1.5)
            extent = rng.uniform(.11,.23)
            def twig(q):
                return (start[0]+q*extent*cos(angle), start[1]+q*.09, start[2]+q*extent*sin(angle))
            art.tube(start, twig(1), .006, .002, 0x716437, 4, False, "foliage", exact=True)
            for k in range(4):
                t_leaf = k/3
                leaf(twig(t_leaf), angle + (-1)**k * (1.3-t_leaf*1.1), rng.uniform(-.45,.85), .54+.56*t)
        if species == "meadowsweet" or (species == "laurel" and i%4 == 0) or (species == "diablo" and i%5 == 0):
            bloom(shoot(1))
    if blades:
        art.add("hazel" if species == "hazel" else "laurel", blades, indices)
    if verts:
        art.add("foliage", verts, faces)


def plant(art, models, ground, on_path, rocks, trunks, huts):
    rng = random.Random(3312)
    sites = []
    planted = set()

    def place(species, x, z, scale):
        # Limit the more elaborate crowns to one per species per grove.
        cell = (species, int((x+100)//40), int((z+100)//40))
        if species in ("hazel", "laurel") and cell in planted:
            return False
        if on_path(x, z, scale):
            return False
        key = "country-" + species
        if key not in art.instances:
            art.instances[key] = []
            with art.scene_object(key):
                grow(art, species, 710 + len(art.instances))
        angle = rng.uniform(0, tau)
        art.instances[key].append({
            "translation": [x, ground(x, z), z],
            "rotation": [0, sin(angle/2), 0, cos(angle/2)],
            "scale": [scale, scale*rng.uniform(.91, 1.12), scale],
        })
        planted.add(cell)
        sites.append((x, z))
        return True

    place("diablo", -8.5, -52, 1.52)
    for x, z in [(-10,-39), (-9,-39.3), (-8,-39), (7,-35), (8,-34.7), (9,-35)]:
        place("meadowsweet", x, z, rng.uniform(.73, 1.02))

    # Substitute for existing cover. Avoid the doorways and open approaches.
    keep = []
    for model in models:
        x, _, z = model["pos"]
        if (model["name"] == "privet" and abs(x) < 94 and abs(z) < 94
                and all(abs(x-u)>8 or abs(z-v)>8 for u,v in huts)
                and all((x-u)**2+(z-v)**2 > 36 for u,v in sites)):
            if any(1.0 < (x-u)**2+(z-v)**2 < 9 for u,v in trunks):
                if place("hazel", x, z, rng.uniform(1.35, 1.8)):
                    continue
            elif any(r*r < (x-u)**2+(z-v)**2 < (r+2)**2 for u,v,r in rocks):
                if place("laurel", x, z, rng.uniform(.95, 1.32)):
                    continue
        keep.append(model)
    models[:] = keep
