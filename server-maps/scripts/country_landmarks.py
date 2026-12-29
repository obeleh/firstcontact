"""One-off working tools and structures around the Country cabins."""

from math import cos, pi, sin, tau

from kestrel_art import tint

OAK, ASH, IRON = 0x996A42, 0xC19563, 0x494541


def build(art, ground, solid):
    # Local metres above the centre of each site. Bed the feet independently
    # because the bank and yard both fall away from the crown of the path.
    def point(p):
        return x + p[0], y + p[1], z + p[2]

    def rod(a, b, r, color=OAK, sides=8, mat=None, caps=True):
        art.tube(point(a), point(b), r, r, color, sides, caps, mat, exact=True)

    def hit(p, size, name="wood"):
        solid(name, *point(p), *size, hide=True)

    def board(p, size, color=OAK, collide=False):
        art.timber(*point(p), *size, color)
        if collide:
            hit(p, size)

    def foot(u, v, top, width):
        bottom = ground(x + u, z + v) - y - 0.18
        board((u, (bottom + top) / 2, v), (width, top - bottom, width), OAK, True)

    # The tow shafts rest in the grass. Both wheels have continuous tyres.
    x, z = -55, 5
    y = ground(x, z)
    rod((-0.99, 0.63, 0), (0.99, 0.63, 0), 0.076, IRON)
    for s in (-1, 1):
        u = 0.79 * s
        rod((u - 0.15, 0.63, 0), (u + 0.15, 0.63, 0), 0.14, OAK, 12)
        # Revolve a square ash rim with a thin iron tyre. Adjacent sections
        # share their end coordinates, including the seam at the top.
        def rim(t, r, offset=0):
            return u + offset, .63 + r*sin(t), r*cos(t)

        section = [(-.055,.524), (.055,.524), (.055,.624),
                   (.059,.624), (.059,.641), (-.059,.641), (-.059,.624), (-.055,.624)]
        for i in range(48):
            a, b = tau*i/48, tau*((i+1)%48)/48
            for k, (offset, r) in enumerate(section):
                end, radius = section[(k+1)%len(section)]
                iron = 2 <= k <= 6
                art.panel("foliage" if iron else "board",
                          [point(rim(a,r,offset)), point(rim(b,r,offset)),
                           point(rim(b,radius,end)), point(rim(a,radius,end))],
                          tint(IRON if iron else ASH),
                          [(i/8,0), ((i+1)/8,0), ((i+1)/8,.16), (i/8,.16)])
            if i%2 == 0:
                hit(rim(a+tau/48,.58), (.118,.126,.126))
            if i%4 == 0:
                rod(rim(a,.11), rim(a,.54), .034)
        hit((u, 0.63, 0), (0.28, 0.24, 0.24))
        rod((s * 0.46, 1.06, 1), (s * 0.46, 0.46, -1), 0.08)
        tip = ground(x + s * 0.46, z - 2.95) - y - 0.04
        rod((s * 0.46, 0.46, -1), (s * 0.46, tip, -2.95), 0.08)
        for v in (-0.92, 0, 0.92):
            rod((s * 0.59, 0.78 + 0.3 * v, v), (s * 0.59, 1.49 + 0.3 * v, v), 0.05)
        for j in range(3):
            h = 1.04 + j * 0.18
            end = 0.26 if j == 2 and s < 0 else 1
            rod((s * 0.59, h - 0.3, -1), (s * 0.59, h + 0.3 * end, end), 0.074, ASH)
    for i in range(-4, 5):
        rod((0.13 * i, 0.56, -1), (0.13 * i, 1.16, 1), 0.073)
    for v in (-0.75, -0.25, 0.25, 0.75):
        hit((0, 0.84 + 0.3 * v, v), (1.17, 0.17, 0.5))
        for s in (-1, 1):
            broken = s < 0 and v > 0.25
            hit(
                (s * 0.59, (1.12 if broken else 1.21) + 0.3 * v, v),
                (0.12, 0.36 if broken else 0.53, 0.5),
            )

    # Hive supers, recessed handholds, flight boards and folded lid lips.
    x, z = 55, -5
    y = ground(x, z)
    for u in (-0.95, 0.95):
        for v in (-0.28, 0.28):
            foot(u, v, 0.44, 0.13)
    board((0, 0.46, 0), (2.65, 0.13, 0.82), OAK, True)
    for u, count, paint in [
        (-0.88, 2, 0x709CA9),
        (0, 4, 0xD6AE52),
        (0.88, 3, 0x568395),
    ]:
        for i in range(count):
            h = 0.67 + i * 0.29
            board((u, h, 0), (0.68, 0.286, 0.69), (0xDFBE88, 0xCAAA79)[i % 2])
            for s in (-1, 1):
                board((u, h, s * 0.348), (0.26, 0.048, 0.012), 0x4C3625)
                board((u, h + 0.045, s * 0.365), (0.31, 0.045, 0.06), ASH)
        h = 0.525 + count * 0.29
        board((u, h + 0.05, 0), (0.76, 0.11, 0.78), paint)
        board((u, h + 0.115, 0), (0.8, 0.03, 0.82), 0xB6ADA0)
        board((u, 0.55, 0.43), (0.6, 0.045, 0.22), ASH)
        board((u, 0.59, 0.35), (0.48, 0.04, 0.02), 0x271C13)
        hit((u, (h + 0.65) / 2, 0), (0.69, h - 0.4, 0.7))

    # Banked stone kiln. The closed soot-black firebox faces down the slope.
    x, z = -46, -37
    y = ground(x, z)
    for lo, hi, base, top, col in [
        (-0.75, 0.81, 1.42, 1.28, 0x807566),
        (0.81, 1.36, 1.28, 0.94, 0x938776),
        (1.36, 1.61, 0.94, 0.48, 0x786D5E),
    ]:
        art.tube(point((0, lo, 0)), point((0, hi, 0)), base, top, col, 16, mat="stone")
    for j in range(5):
        w = 0.67 if j in (0, 4) else 0.54
        art.timber(
            *point((0, 1.61 + j * 0.18, 0)),
            w,
            0.18,
            w,
            0x897D6F - j * 0x0B0B0B,
            "stone",
        )
    rod((0, 2.41, 0), (0, 2.43, 0), 0.23, 0x241F19, 10)
    art.timber(*point((0, 0.21, 1.32)), 0.96, 0.78, 0.29, 0x211C19, "stone")
    rod((0, 0.59, 1.02), (0, 0.59, 1.46), 0.48, 0x201A17, 20, "stone")
    for i in range(11):
        a = i * pi / 10
        u, h = 0.57 * cos(a), 0.59 + 0.57 * sin(a)
        rod(
            (u, h, 0.68),
            (u, h, 1.55 + 0.025 * cos(i * 4)),
            0.155,
            0x998675 if i % 2 else 0x766859,
            7,
            "stone",
        )
    for s in (-1, 1):
        for i in range(3):
            art.timber(
                *point((s * 0.56, 0.08 + 0.19 * i, 1.32)),
                0.29,
                0.19,
                0.49,
                0x716352,
                "stone",
            )
        hit((s * 1.04, 0.16, 0), (0.5, 1.96, 1.29), "stone")
    hit((0, 0.2, 0), (1.68, 1.96, 2.18), "stone")
    hit((0, 0.44, 1.29), (1.32, 1.17, 0.49), "stone")
    hit((0, 1.33, 0), (1.33, 0.44, 1.34), "stone")
    hit((0, 1.98, 0), (0.56, 0.86, 0.56), "stone")

    # Drying net parallel to the creek. Keep the open mesh permeable to shots.
    x, z = -11, 36
    y = ground(x, z)
    for v in (-1.75, 1.75):
        bottom = ground(x, z + v) - y - 0.18
        rod((0, bottom, v), (0, 2.39, v), 0.094, OAK, 9, "bark")
        rod((0, 1.84, v), (0.37, 2.36, v), 0.066)
        hit((0, (bottom + 2.39) / 2, v), (0.18, 2.39 - bottom, 0.18))
    rod((0.16, 2.22, -2.02), (0.16, 2.22, 2.02), 0.076)
    hit((0.16, 2.22, 0), (0.15, 0.15, 4))

    def knot(i, j):
        t = i / 10 - 1
        return (
            0.16 + 0.08 * sin(i * 0.81) * j / 9,
            2.22 - 0.43 * (1 - t * t) - j * 0.144,
            1.67 * t,
        )

    for i in range(20):
        for j in range(10):
            if j in (0, 9):
                rod(knot(i, j), knot(i + 1, j), 0.021, 0xA58355, 5, caps=False)
            if j < 9:
                k = (i + j) % 2
                rod(
                    knot(i, j + k),
                    knot(i + 1, j + 1 - k),
                    0.011,
                    0x67583E,
                    4,
                    caps=False,
                )
        if i % 2 == 0:
            rod(knot(i, 0), knot(i + 0.66, 0), 0.06, 0xDA9A50, 8)
    for i in (0, 20):
        rod(knot(i, 0), knot(i, 9), 0.016, ASH)

    # Fieldstone cook fire with blackened split wood and a hand-forged grid.
    x, z = -25, -20
    y = ground(x,z)
    state = art.r.getstate()
    for i in range(13):
        a = tau*i/13
        u, v = .59*cos(a), .59*sin(a)
        h = ground(x+u,z+v)
        art.crag(x+u,h-.045,z+v,.185+.02*sin(i*7),.29+.045*cos(i*3),True)
        hit((u,h-y+.105,v),(.27,.26,.27),"stone")
    art.r.setstate(state)
    rod((0,-.045,0),(0,.055,0),.52,0x423930,20,"stone")
    for i in range(5):
        u = (i-2)*.14
        rod((u,.11,-.31),(u+.06,.12,.32),.072,0x39271E,8,"bark")
    for side in (-1,1):
        for end in (-1,1):
            rod((side*.35,.05,end*.32),(side*.35,.48,end*.32),.022,IRON)
        rod((side*.35,.45,-.37),(side*.35,.45,.37),.02,IRON)
    for i in range(-5,6):
        rod((-.38,.474,i*.064),(.38,.474,i*.064),.011,IRON,6)
    hit((0,.455,0),(.76,.06,.69),"metal")

    # Kitchen garden. Keep the aisle between the two low beds walkable.
    x, z = 63, 63
    y = ground(x, z)
    for bed in (-.99, .99):
        for s in (-1, 1):
            board((bed+s*.47, .08, 0), (.06, .36, 2.2), OAK)
            board((bed, .08, s*1.07), (.88, .36, .06), ASH)
        art.timber(*point((bed, .09, 0)), .88, .26, 2.08, 0x583D29, "stone")
        hit((bed, .08, 0), (1, .36, 2.2))

    # Cabbage rosettes with alternating folded leaves.
    for u in (-1.20, -.78):
        for row in range(5):
            v = -.8 + row*.4
            for j in range(14):
                a = j*2.4 + row
                r = .21 - .011*j
                h = .07 + j*.012
                def blade(d, w, rise):
                    return point((u+d*cos(a)-w*sin(a), .215+rise, v+d*sin(a)+w*cos(a)))
                for s in (-1, 1):
                    art.panel("foliage", [blade(0,0,0), blade(r*.72,s*.075,h*.55),
                                          blade(r,s*.045,h), blade(r*.94,0,h+.016)],
                              tint((0x567D3D,0x83A349,0xB0C76A)[j//5]))
    for s in (-1,1):
        rod((.99,.18,s*.95), (.99,1.64,s*.95), .035)
        hit((.99,.93,s*.95), (.07,1.42,.07))
    for h in (.63,1.06,1.48):
        rod((.99,h,-1.03), (.99,h,1.03), .023, ASH)
    for j in range(4):
        v = -.72+j*.48
        rod((.94,.2,v), (.94,1.47,v), .013, 0x557A29, 6, "foliage")
        for i in range(12):
            a = i*2.4+j
            h = .35+i*.09
            tip = (.94+.19*cos(a), h+.09, v+.19*sin(a))
            rod((.94,h,v), tip, .009, 0x4B7726, 4, "foliage")
            for s in (-1,1):
                art.panel("foliage", [point((.94,h,v)), point((tip[0]-.06*s*sin(a),h+.12,tip[2]+.06*s*cos(a))),
                                      point((tip[0]+.09*cos(a),h+.03,tip[2]+.09*sin(a))), point(tip)],
                          tint(0x628529))
            if i%3 == 1:
                u, b, t = tip
                color = (0xDA3D1A,0xED7021,0xB9AA39)[(j+i//3)%3]
                for sign in (-1,1):
                    art.tube(point((u,b-.045,t)), point((u,b-.045+sign*.046,t)),
                             .052,.021,color,8,True,"foliage")

    # Southwest gun cabin. A floor stand and a wall display on solid wall
    # panels, away from both entrances and the firing openings.
    x, z = -64, -56
    y = ground(x, z)+.12
    board((0,.14,3.68), (1.92,.28,.46), OAK, True)
    for u in (-.91,.91):
        board((u,.85,3.72), (.09,1.3,.28), ASH, True)
    board((0,1.08,3.8), (1.8,.11,.14), OAK, True)
    for i in range(8):
        u = (i-3.5)*.216
        stain = (0x9A5730,0x683A22,0xB97440)[i%3]
        board((u,.43,3.64), (.068,.31,.14), stain)
        board((u,.3,3.64), (.073,.035,.15), IRON)
        rod((u,.53,3.64), (u,.72,3.69), .046, stain)
        art.block(*point((u,.77,3.69)), .078,.23,.095,IRON)
        board((u,.98,3.71), (.073,.30,.087), stain)
        for k in range(1+i%2):
            rod((u,.86,3.685+k*.038), (u,1.48+.07*(i%3),3.685+k*.038), .018, IRON, 8, "foliage")
        rod((u,1.06,3.72), (u,1.06,3.81), .022, ASH)
    for t in (1.89,3.18):
        board((4.25,1.58,t), (.11,1.92,.13), OAK)
    for i in range(5):
        h = .82 + i*.37
        for t in (1.89,3.18):
            rod((4.26,h-.055,t), (4.04,h-.055,t), .024, ASH)
        board((4.12,h,1.94), (.075,.155,.38), 0x935531)
        rod((4.12,h,2.1), (4.12,h+.066,2.31), .044, OAK)
        art.block(*point((4.12,h+.06,2.4)), .087,.11,.32,IRON)
        board((4.12,h+.052,2.8), (.078,.088,.49), 0xB97741)
        rod((4.12,h+.10,2.51), (4.12,h+.10,3.49), .025, IRON, 8, "foliage")
        if i%2 == 0:
            rod((4.12,h+.12,2.4), (4.12,h+.19,2.4), .024, IRON)
            rod((4.12,h+.19,2.21), (4.12,h+.19,2.64), .036, IRON)

    # The barbecue cabin has a drinks cupboard against the blank gable.
    x, z = -20, -26
    y = ground(x, z) + .12
    for s in (-1, 1):
        board((s*.96, 1.15, 3.69), (.09, 2.3, .45), OAK)
    for h in (.06, .69, 1.21, 1.73, 2.25):
        board((0,h,3.69), (1.84,.08,.45), ASH)
    hit((0,1.15,3.69), (2,2.3,.45))

    def bottle(u, h, v, style, size):
        # Shared turned profiles, contrasting paper bands and crimped caps.
        beer = style < 2
        key = ("brown-ale", "green-lager", "amber-spirit", "blue-gin", "dark-rum")[style]
        if key not in art.instances:
            art.instances[key] = []
            glass = (0x703311, 0x265626, 0xAC571A, 0x447A7A, 0x4B2118)[style]
            label = (0xE2BB73, 0xE1E0BA, 0x292624, 0xCBD9D3, 0xB34C2C)[style]
            cap = (0xBB3521, 0xC59842, 0x81482B, 0xC1BFAF, 0xEEC358)[style]
            r = .039 if beer else .059
            shoulder, neck, lip = (.178,.231,.304) if beer else (.22,.25,.327)
            with art.scene_object(key):
                def section(a, b, ra, rb, color, closed=False):
                    art.tube((0,a,0), (0,b,0), ra, rb, color, 12, closed, "glass", exact=True)
                section(0,.054,r,r,glass)
                section(.054,.063,r,r,cap)
                section(.063,.145,r,r,glass)
                # Front label wraps around the bottle, with glass at the back.
                for k in range(8):
                    def wrap(t, h):
                        angle = (t-.5)*(1.95 if beer else 1.54)
                        return ((r+.002)*sin(angle),h,-(r+.002)*cos(angle))
                    a,b = k/8,(k+1)/8
                    v0,v1 = (style+.003)/5,(style+.997)/5
                    art.panel("labels", [wrap(a,.063),wrap(a,.145),wrap(b,.145),wrap(b,.063)],
                              tint(0xFFFFFF), [(a,v1),(a,v0),(b,v0),(b,v1)])
                section(.145,.151,r,r,cap)
                section(.151,shoulder,r,r,glass)
                mid = (shoulder+neck)/2
                section(shoulder,mid,r,r*.75,glass)
                section(mid,neck,r*.75,.016,glass)
                section(neck+.007,neck+.028,.017,.017,label)
                section(lip-.008,lip,.019,.019,cap)
                section(neck,lip,.016,.016,glass)
                section(lip,lip+.015,.021,.021,cap,True)
        turn = .19*sin(89*u+7*h)
        art.instances[key].append({"translation": point((u,h,v)), "scale": [size]*3,
                                   "rotation": [0,sin(turn/2),0,cos(turn/2)]})

    for row in range(3):
        for j in range(10):
            kind = (j+row)%2 if row == 0 else 2+(j+row)%3
            bottle((j-4.5)*.177+.014*sin(j*4+row), .73+row*.52, 3.6+.035*sin(j*4), kind, 1+.12*sin(j*3+row))
    # A slatted case of beer on the bottom shelf.
    for s in (-1,1):
        for h in (.15,.26):
            board((-.49,h,3.68+s*.173), (.72,.08,.023), OAK)
            board((-.49+s*.35,h,3.68), (.023,.08,.33), OAK)
    for j in range(6):
        for k in range(3):
            bottle(-.49+(j-2.5)*.107, .1, 3.68+(k-1)*.1, j%2, 1)
    # A hooped cask and brass tap on a short stand beside the cupboard.
    for u in (-.26,.26):
        board((3.75+u,.23,2.82), (.12,.46,.74), OAK)
    hit((3.75,.59,2.82), (.84,1.18,.92))
    for s in (-1,1):
        art.tube(point((3.75,.79,2.82)),point((3.75,.79,2.82+s*.45)),
                 .43,.36,OAK,24,False,"board")
        rod((3.75,.79,2.82+s*.44), (3.75,.79,2.82+s*.46), .36, ASH,24,"end")
        for d in (.14,.39):
            rod((3.75,.79,2.82+s*d), (3.75,.79,2.82+s*(d+.044)), .44-.15*d, IRON,24,"foliage",False)
    rod((3.75,.67,2.38), (3.75,.67,2.17), .032, 0xD4A454, 10, "glass")
    rod((3.75,.60,2.18), (3.75,.76,2.18), .022, 0xD4A454, 10, "glass")
    rod((3.68,.76,2.18), (3.82,.76,2.18), .022, OAK)
