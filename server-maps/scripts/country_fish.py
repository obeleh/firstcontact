"""Trout hung by their tails under the creek cabin's southern eave."""

from math import cos, sin, tau

from kestrel_art import tint, unit


def build(art, ground, solid):
    # The solid 2.4 m gable panel sits between two shooting windows.
    floor = ground(20, 26) + .12
    rail = floor + 2.12
    z = 21.48
    for side in (-1, 1):
        x = 20 + .89 * side
        art.timber(x, rail - .26, 21.87, .108, .71, .18, 0x80552F)
        art.timber(x, rail - .102, 21.68, .11, .11, .68, 0xBC905F)
        art.tube((x, rail-.51, 21.85), (x, rail-.13, z), .043, .043, 0x916039)
        art.block(x, rail-.41, 21.77, .05, .05, .03, 0x4A4138)
    art.tube((18.97, rail, z), (21.03, rail, z), .055, .05, 0x95754C, 12)
    solid("wood", 20, rail, z, 2.06, .105, .105, hide=True)
    for i, size in enumerate((.85, .99, .76, .9, .8, .97)):
        x = 19.35 + i*.26
        neck = rail - (.25 + .037*(i % 3))
        for side in (-1, 1):
            art.tube((x, rail, z + side*.05), (x, neck, z + side*.018),
                     .008, .008, 0xD6B77D, 5, False, "foliage", exact=True)
        for h, r in ((rail, .059), (neck, .032)):
            art.tube((x-.013, h, z), (x+.013, h, z), r, r, 0xDEB97E,
                     10, False, "foliage", exact=True)
        trout(art, x, neck, z, size, (-1)**i)


def trout(art, x, y, z, scale, facing):
    # Local +u points to the dorsal fin. Roll the flank towards the viewer.
    def point(u, h, d=0):
        return x + facing*u*scale, y + h*scale, z + d*scale

    verts, indices = [], []
    palette = [0x454738, 0x656A51, 0xAB986E, 0xDB9A79,
               0xE2C79B, 0xF5DBB0, 0xEDD1A2]
    for row, (h, width) in enumerate(((.04,.016), (0,.025), (-.12,.046),
                                      (-.29,.092), (-.43,.081), (-.54,.064),
                                      (-.61,.036), (-.64,.006))):
        for j in range(12):
            angle = tau*j/12
            u, d = cos(angle), sin(angle)
            color = palette[min(j, 12-j)]
            verts.append((point(u*width, h, .55*d*width),
                          unit((facing*u, -.5 if row>5 else .1, d*1.6)),
                          tint(color, .72 if row>5 else 1), (0,0)))
            if row:
                a = 12*row+j
                b = 12*row+(j+1)%12
                indices.extend([a-12,b-12,a,a,b-12,b][::facing])
    art.add("foliage", verts, indices)

    # Forked caudal fin, dorsal sail and a small amber pectoral fin.
    for sign in (-1, 1):
        art.panel("foliage", [point(0,0), point(sign*.026,.02),
                             point(sign*.091,.137), point(0,.084,.013)], tint(0xB16842))
    art.panel("foliage", [point(.05,-.2), point(.135,-.17), point(.12,-.24),
                         point(.072,-.31)], tint(0x754F36))
    art.panel("foliage", [point(-.04,-.48,-.026), point(-.11,-.365,-.064),
                         point(-.06,-.389,-.057), point(0,-.469,-.041)], tint(0xBC7844))
    for u, h, depth, r, c in ((.021,-.557,.034,.016,0xFEC667),
                               (.021,-.557,.038,.009,0x211A14),
                               (.051,-.32,.046,.006,0x533928),
                               (.035,-.37,.048,.008,0x603826),
                               (.048,-.415,.042,.006,0x533928)):
        art.tube(point(u,h,-depth+.015), point(u,h,-depth), r,r,c,7,True,"foliage",exact=True)
