"""Generates the level files. This script is the source of truth for every level.

Usage: python -I tools/gen_levels.py assets/levels

Obsolete numbered files are removed after generation. Each level carries a recorded
solution that the sim tests replay (crates/sim/tests/levels.rs).
"""
import glob
import json
import os
import sys
from collections import Counter

OUT = sys.argv[1]


def R(x, y, w, h, m="soil"):
    return {"kind": "rect", "x": x, "y": y, "w": w, "h": h, "material": m}


def E(cx, cy, rx, ry, m="soil"):
    return {"kind": "ellipse", "cx": cx, "cy": cy, "rx": rx, "ry": ry, "material": m}


def P(pts, m="soil"):
    return {"kind": "poly", "points": [list(p) for p in pts], "material": m}


def W(x, y, w, h):
    return {"x": x, "y": y, "w": w, "h": h}


def exit_at(x, ground):
    """Exit gate standing on the ground row `ground`, centred on x."""
    return {"x": x - 8, "y": ground - 14, "w": 16, "h": 14}


def S(job, x, y, dir, tol=2, after=None, spare=False, exact=False):
    """Give `job` to the first walker near (x, y) walking in `dir`. A spare step is not needed to win.
    An exact step only works at this spot, so the level tests do not move it."""
    d = {"job": job, "x": x, "y": y, "tol": tol, "dir": dir}
    if after is not None:
        d["after"] = after
    if spare:
        d["spare"] = True
    if exact:
        d["exact"] = True
    return d


def pit(x, y, w, h, m="air"):
    """A pit cut into the ground: at least 8 px wide, so a crystal block (12 px) still fits only snugly."""
    assert 8 <= w <= 12, ("pit width", x, y, w)
    return R(x, y, w, h, m)


def REL(x, y, after, tol=8):
    """Release the stopper near (x, y), not before tick `after`."""
    return {"release": True, "x": x, "y": y, "tol": tol, "after": after}


def hill(x0, x1, ground, height, m="soil"):
    """Gentle mound from x0 to x1 standing on `ground`, walkable on both sides."""
    return E((x0 + x1) // 2, ground, (x1 - x0) // 2, height, m)


def island(x0, x1, top, depth, m="soil", tip=0, steps=12):
    """Floating island: flat top from x0 to x1 at row `top`, rounded underside `depth` deep,
    with an optional hanging point `tip` pixels deeper in the middle."""
    import math
    cx, rx = (x0 + x1) / 2, (x1 - x0) / 2
    pts = [(x0, top), (x1, top)]
    for i in range(1, steps):
        a = math.pi * i / steps
        d = depth * math.sin(a) + tip * max(0.0, 1 - abs(i - steps / 2) / 2)
        pts.append((round(cx + rx * math.cos(a)), top + round(d)))
    return P(pts, m)


levels = []
group = None


def GROUP(name):
    global group
    group = name


def L(name, hint, shapes, spawn, exit, count, quota, jobs, solution, water=(), w=480, h=270, interval=40,
      spawn_dir=1, tutorial=False):
    lv = {"name": name, "hint": hint, "group": group, "width": w, "height": h, "spawn": list(spawn),
          "spawn_dir": spawn_dir, "exit": exit, "walker_count": count, "quota": quota,
          "spawn_interval": interval, "jobs": jobs, "shapes": shapes, "water": list(water),
          "solution": solution}
    if tutorial:
        lv["tutorial"] = True
    levels.append(lv)


# ---------------------------------------------------------------- Meadow
GROUP("Meadow")
G = 230

# 1 Dig: the crowd paces on a shelf above the meadow floor
L("Soft Ground", "A Digger digs straight down through soil.",
  [R(0, G, 480, 40), hill(330, 480, G, 6), hill(-40, 120, G, 5),
   R(20, 160, 380, 12), E(120, 172, 70, 5), E(300, 172, 60, 4),
   R(5, 139, 15, 33, "rock"), R(400, 139, 15, 33, "rock")],
  (40, 130), exit_at(450, G - 2), 10, 7, {"dig": 3}, [S("dig", 290, 159, 1)], interval=60, tutorial=True)

# 2 Dig twice, and rock cannot be dug
L("Stony Ground", "Rock will not give way, but soft ground can hide more than one floor.",
  [R(0, G, 480, 40), hill(200, 420, G, 7),
   R(20, 100, 330, 12, "rock"), R(250, 100, 36, 12), E(268, 112, 18, 3),
   R(60, 165, 400, 12, "rock"), R(60, 165, 140, 12), E(130, 177, 60, 4),
   R(8, 50, 12, 62, "rock"), R(350, 50, 12, 62, "rock"), R(48, 130, 12, 47, "rock"), R(460, 130, 12, 47, "rock"),
   R(0, 150, 8, 80, "rock")],
  (30, 70), exit_at(30, G), 10, 8, {"dig": 3}, [S("dig", 268, 99, 1), S("dig", 150, 164, -1)], interval=50)

# 3 Stop: turn the crowd away from the water and back to the gate
L("Hold the Line", "A Stopper stands with arms out and turns back every Stellar who meets it.",
  [R(0, G, 500, 40), hill(120, 260, G, 6), hill(300, 440, G, 5), R(500, 262, 60, 8, "rock"),
   R(0, 150, 8, 80, "rock")],
  (60, 190), exit_at(26, G), 10, 8, {"stop": 2}, [S("stop", 470, G - 1, 1)],
  water=[W(500, 236, 60, 26)], w=560, interval=60, tutorial=True)

# 4 Stop and dig: the crowd heads for the edge, and the only soft ground is behind them
L("Over the Edge", "The shelf ends above deep water, so turn the crowd back before they reach it.",
  [R(0, 220, 330, 50), hill(40, 200, 220, 5), R(330, 262, 150, 8, "rock"),
   R(20, 150, 380, 12, "rock"), E(240, 162, 150, 5, "rock"), R(40, 150, 60, 12), E(70, 162, 30, 4), E(395, 156, 8, 6, "rock"),
   R(8, 90, 12, 72, "rock")],
  (120, 120), exit_at(40, 220), 10, 8, {"dig": 2, "stop": 2},
  [S("stop", 380, 149, 1), S("dig", 70, 149, -1)],
  water=[W(330, 226, 150, 36)], interval=60)

# 5 Ramp: a low plateau the crowd cannot step onto, then a ditch to bridge
L("Plank Road", "A Ramp builder lays twelve planks, each one a step higher than the last.",
  [R(0, G, 560, 40), hill(40, 180, G, 4), R(280, 222, 280, 48), E(280, 226, 6, 4),
   R(390, 222, 10, 30, "air"), R(390, 252, 10, 18, "rock"), hill(440, 560, 222, 4),
   R(0, 150, 8, 80, "rock")],
  (30, 190), exit_at(520, 220), 10, 7, {"ramp": 3}, [S("ramp", 259, G - 1, 1), S("ramp", 382, 221, 1)], w=560,
  interval=60)

# 6 Release: hold the crowd until the bridge is done
L("Steady Now", "Hold the crowd until the bridge is finished, then click the Stopper again to let them go.",
  [R(0, G, 422, 40), R(430, G, 210, 40), hill(60, 240, G, 5), hill(470, 640, G, 6), R(422, 262, 8, 8, "rock"),
   R(0, 150, 8, 80, "rock")],
  (30, 190), exit_at(610, G - 3), 12, 10, {"ramp": 2, "stop": 2},
  [S("stop", 362, G - 1, 1, after=354), S("ramp", 413, G - 1, 1), REL(362, G - 1, 720)],
  water=[W(422, 234, 8, 28)], w=640, interval=15)

# 7 Ramp and dig: two low walls in a row, then down into the hill
L("Stairway", "Two steps up and one floor down, the gate waits inside the hill.",
  [R(0, G, 300, 40), hill(40, 200, G, 5),
   R(300, 222, 60, 48), R(360, 214, 120, 56), R(390, 234, 80, 22, "air"), E(430, 234, 40, 6, "air"),
   R(300, 256, 180, 14, "rock"), R(0, 150, 8, 80, "rock")],
  (30, 190), exit_at(445, 256), 10, 8, {"ramp": 3, "dig": 2},
  [S("ramp", 279, G - 1, 1), S("ramp", 339, 221, 1), S("dig", 410, 213, 1)], interval=50)

# 8 Tunnel: two hills too steep to walk over
L("Through the Hill", "A Tunneler drills straight ahead through any soil it walks up to.",
  [R(0, G, 640, 40), E(310, G, 50, 60), E(292, 185, 22, 16), hill(20, 150, G, 5),
   E(510, G, 55, 70), E(530, 175, 26, 20),
   R(0, 150, 8, 80, "rock")],
  (30, 170), exit_at(610, G), 10, 8, {"tunnel": 3}, [S("tunnel", 253, G - 1, 1), S("tunnel", 449, G - 1, 1)],
  w=640, interval=50)

# 9 Dig and tunnel: down to a buried passage, then sideways into the rock-roofed chamber
L("Mine Shaft", "The way home runs underground, under a roof of rock.",
  [R(0, 130, 480, 140), hill(40, 160, 130, 4),
   R(120, 170, 180, 30, "air"), R(330, 160, 140, 40, "air"), E(400, 160, 70, 10, "air"),
   R(300, 126, 180, 14, "rock"), E(390, 140, 90, 6, "rock"),
   R(0, 200, 480, 70, "rock"), R(0, 60, 8, 70, "rock")],
  (30, 100), exit_at(420, 200), 10, 8, {"dig": 2, "tunnel": 2},
  [S("dig", 262, 129, 1), S("tunnel", 290, 199, 1)], interval=50)

# 10 Meadow finale: tunnel, bridge, hold, dig
G2 = 250
L("Meadow's End", "Every obstacle has its own job, so keep the crowd safe while the work is done.",
  [R(0, G2, 520, 70), hill(20, 120, G2, 4), E(290, G2, 55, 75), E(275, 190, 30, 22), E(310, 205, 30, 20),
   R(440, G2, 16, 70, "air"), R(440, 300, 16, 20, "rock"),
   hill(456, 512, G2, 3), R(520, 270, 120, 12), E(580, 282, 50, 5), R(520, 282, 120, 38, "air"),
   R(520, 306, 120, 14, "rock"), R(512, 252, 8, 54, "rock"),
   R(0, 160, 8, 90, "rock")],
  (60, 210), exit_at(610, 306), 14, 12, {"tunnel": 2, "ramp": 2, "stop": 2, "dig": 2},
  [S("tunnel", 228, G2 - 1, 1), S("ramp", 434, G2 - 1, 1), S("stop", 390, G2 - 1, 1), REL(390, G2 - 1, 1500),
   S("dig", 570, 269, 1)],
  water=[W(440, 254, 16, 46)], w=640, h=320, interval=50, spawn_dir=-1)

# ---------------------------------------------------------------- Caverns
GROUP("Caverns")

# 11 Spring: two rock fangs too tall for any ramp, too far apart for one jump
F = 270
L("Spring Loaded", "A Spring pad stays where it is put and throws everyone who walks onto it.",
  [R(0, 0, 720, 340, "rock"), R(20, 120, 680, F - 120, "air"), E(200, 130, 160, 70, "air"), E(520, 125, 170, 80, "air"),
   P([(120, 120), (150, 120), (136, 168)], "rock"), P([(600, 100), (640, 100), (624, 160)], "rock"),
   R(0, F, 720, 70), hill(40, 300, F, 5), hill(610, 700, F, 4),
   R(330, F - 36, 12, 36, "rock"), E(336, F - 36, 6, 3, "rock"),
   R(520, F - 36, 12, 36, "rock"), E(526, F - 36, 6, 3, "rock")],
  (70, 200), exit_at(660, F - 2), 12, 9, {"spring": 3}, [S("spring", 308, F - 1, 1), S("spring", 498, F - 1, 1)],
  w=720, h=340, interval=50)

# 12 Spring and dig: hop onto a high ledge, then dig into the chamber under it
F = 290
L("Ledge Hopper", "A spring can lift the crowd onto the ledge, but mind where the ledge ends.",
  [R(0, 0, 720, 360, "rock"), R(20, 110, 680, F - 110, "air"), E(330, 120, 300, 80, "air"),
   P([(250, 100), (280, 100), (262, 150)], "rock"),
   R(0, F, 680, 70), hill(30, 250, F, 5),
   R(420, 250, 260, 40), R(420, 250, 6, 40, "rock"), hill(440, 660, 250, 3),
   R(500, 268, 170, 22, "air"), E(585, 268, 85, 6, "air"), R(680, 250, 40, 110, "air"), R(680, 330, 40, 30, "rock")],
  (60, 220), exit_at(640, F), 12, 9, {"spring": 2, "dig": 2},
  [S("spring", 395, F - 1, 1), S("dig", 560, 249, 1)], water=[W(680, 260, 40, 70)], w=720, h=360, interval=50)

# 13 Glide: the crowd lands in a pit and takes the long way round, a glider drifts over the pit wall
# and has the stream bridged before they arrive
L("Leap of Faith", "A Glider drifts forward as it falls, so it can land where nobody else can.",
  [R(0, 100, 640, 220), R(200, 100, 16, 70, "air"), R(216, 100, 424, 50, "air"), R(216, 150, 284, 20, "air"),
   R(20, 160, 180, 10, "air"), R(20, 160, 20, 50, "air"), R(20, 200, 480, 10, "air"), R(500, 100, 140, 110, "air"),
   pit(540, 210, 12, 40), R(540, 250, 12, 70, "rock"), R(0, 270, 640, 50, "rock"), R(0, 40, 8, 60, "rock"),
   R(632, 100, 8, 110, "rock"), R(216, 160, 4, 10, "rock"), hill(560, 632, 210, 3),
   E(420, 150, 70, 4, "air"), E(260, 210, 120, 4, "air")],
  (40, 70), exit_at(600, 210), 10, 8, {"glide": 3, "ramp": 2},
  [S("glide", 150, 99, 1), S("ramp", 534, 209, 1)], water=[W(540, 214, 12, 36)], w=640, h=320, interval=25)

# 14 Climb: a rock wall turns the crowd back into a long tunnel, a climber goes straight over it
# and has the ditch bridged before they come up out of the ground
L("Sheer Face", "A Climber scales walls that turn everyone else back.",
  [R(0, 0, 720, 360, "rock"), R(20, 40, 680, 160, "air"), E(360, 50, 340, 30, "air"),
   R(0, 200, 720, 160), hill(40, 200, 200, 3), R(300, 130, 290, 70), R(300, 130, 20, 70, "rock"),
   E(450, 130, 120, 4), R(20, 200, 20, 40, "air"), R(20, 230, 510, 10, "air"), P([(520, 228), (520, 240), (530, 240), (594, 199), (594, 190)], "air"),
   R(0, 300, 720, 60, "rock"), pit(630, 200, 12, 40), R(630, 240, 12, 60, "rock"),
   P([(150, 40), (180, 40), (166, 100)], "rock")],
  (150, 170), exit_at(680, 200), 10, 8, {"climb": 3, "ramp": 2},
  [S("climb", 250, 199, 1), S("ramp", 624, 199, 1)], water=[W(630, 204, 12, 36)], w=720, h=360, interval=20)

# 15 Freeze as a wall: turn the crowd for good at the edge of the chasm, then drill home
F = 300
L("Crystal Wall", "A Freezer turns into a block of crystal that nobody can walk through.",
  [R(0, 0, 720, 340, "rock"), R(20, 100, 680, F - 100, "air"), E(300, 110, 280, 60, "air"), E(600, 120, 100, 50, "air"),
   R(0, F, 600, 40), hill(250, 450, F, 5), E(125, F, 40, 50), E(110, 255, 20, 14),
   R(600, 200, 100, 140, "air"), R(600, 320, 100, 20, "rock"), P([(380, 100), (410, 100), (396, 160)], "rock")],
  (200, 250), exit_at(50, F), 10, 8, {"freeze": 2, "tunnel": 2}, [S("freeze", 570, F - 1, 1), S("tunnel", 176, F - 1, -1)],
  water=[W(600, 270, 100, 50)], w=720, h=340, interval=50)

# 16 Freeze twice: a crystal wall at the chasm, then a crystal block to fill the pit on the way back
F = 300
L("Ice Steps", "A pit swallows Stellars whole, but a crystal block fills it to the brim.",
  [R(0, 0, 720, 340, "rock"), R(20, 100, 680, F - 100, "air"), E(360, 110, 340, 60, "air"),
   R(0, F, 600, 40), hill(30, 150, F, 4), hill(300, 520, F, 5), pit(200, F, 8, 12),
   R(600, 200, 100, 140, "air"), R(600, 320, 100, 20, "rock"),
   P([(280, 100), (310, 100), (296, 150)], "rock"), P([(480, 100), (510, 100), (496, 160)], "rock")],
  (290, 250), exit_at(60, F), 12, 9, {"freeze": 3},
  [S("freeze", 570, F - 1, 1), S("freeze", 204, F + 11, -1, tol=3)],
  water=[W(600, 270, 100, 50)], w=720, h=340, interval=40)

# 17 Glide, dig, freeze: the crowd digs the slow way down and tumbles out of the cave in a bunch,
# so a glider must already stand as a crystal wall at the chasm
L("Canopy", "The crowd will come out of the cave all at once, so have the chasm walled off by then.",
  [R(0, 0, 800, 400, "rock"), R(20, 40, 760, 260, "air"), E(400, 50, 380, 30, "air"),
   R(0, 120, 560, 180), hill(30, 200, 120, 3), R(0, 160, 560, 140, "rock"),
   R(60, 160, 340, 30, "air"), R(400, 160, 140, 80, "air"), R(440, 250, 120, 50, "air"), R(522, 240, 18, 10, "air"),
   R(0, 300, 800, 100), R(740, 300, 60, 100, "air"), R(740, 380, 60, 20, "rock"), hill(600, 720, 300, 3),
   P([(250, 40), (280, 40), (266, 90)], "rock"), P([(640, 40), (680, 40), (662, 120)], "rock")],
  (40, 90), exit_at(470, 300), 14, 11, {"glide": 2, "dig": 1, "freeze": 2},
  [S("glide", 100, 119, 1), S("dig", 120, 119, 1, after=105), S("freeze", 720, 299, 1)],
  water=[W(740, 306, 60, 74)], w=800, h=400, interval=15)

# 18 Freeze, ramp, tunnel: a crystal door holds the crowd while the bridge goes up, then gets drilled open
F = 260
L("Glass Door", "A crystal block can hold the crowd back until someone drills it open.",
  [R(0, 0, 640, 320, "rock"), R(20, 80, 600, F - 80, "air"), E(320, 90, 300, 40, "air"),
   R(0, F, 640, 60), hill(30, 200, F, 4), hill(440, 620, F, 4), R(400, F, 18, 60, "air"), R(400, 300, 18, 20, "rock"),
   P([(200, 80), (230, 80), (216, 130)], "rock"), P([(500, 80), (530, 80), (516, 140)], "rock")],
  (60, 220), exit_at(580, F - 2), 14, 12, {"freeze": 2, "ramp": 1, "tunnel": 1},
  [S("ramp", 396, F - 1, 1), S("freeze", 362, F - 1, 1), S("tunnel", 340, F - 1, 1, after=900)],
  water=[W(400, F + 4, 18, 36)], w=640, h=320, interval=40)

# 19 Spring, freeze, dig, tunnel: over the fang, a crystal wall at the chasm sends the crowd back to the
# only soft ground, which lies under the spring's flight path
L("Crystal Depths", "A long way down through the caves, and every obstacle needs its own answer.",
  [R(0, 0, 800, 400, "rock"), R(20, 40, 760, 150, "air"), E(400, 50, 380, 40, "air"),
   R(0, 130, 260, 12), hill(30, 140, 130, 3), R(0, 60, 8, 70, "rock"),
   R(260, 190, 440, 4), R(384, 190, 18, 15),
   R(370, 154, 12, 36, "rock"), E(376, 154, 6, 3, "rock"),
   R(100, 205, 340, 50, "air"), E(300, 205, 120, 8, "air"), R(100, 205, 30, 50), R(30, 205, 70, 50, "air"),
   R(700, 190, 80, 210, "air"), R(700, 380, 80, 20, "rock"),
   P([(520, 40), (550, 40), (536, 100)], "rock"), P([(640, 40), (660, 40), (650, 120)], "rock"),
   P([(180, 40), (205, 40), (192, 90)], "rock")],
  (50, 90), exit_at(60, 255), 12, 10, {"spring": 2, "freeze": 2, "dig": 2, "tunnel": 2},
  [S("spring", 344, 189, 1), S("freeze", 690, 189, 1), S("dig", 392, 189, -1), S("tunnel", 140, 254, -1)],
  water=[W(700, 340, 80, 40)], w=800, h=400, interval=50)

# 20 Caverns finale. Climb, glide, ramp, dig, tunnel: a scout goes over the wall and bridges the stream while the crowd digs under
F = 300
L("Over the Top", "The crowd has a slow way through, but the stream needs someone who went over the top.",
  [R(0, 0, 760, 380, "rock"), R(20, 60, 720, 300, "air"), E(380, 70, 360, 50, "air"),
   R(0, 250, 300, 50), hill(20, 110, 250, 3), R(0, 160, 8, 90, "rock"),
   R(300, 170, 24, 110, "rock"), E(312, 170, 12, 5, "rock"), R(300, 280, 24, 20),
   R(0, 300, 324, 80, "rock"), R(140, 270, 8, 30, "rock"),
   R(324, F, 436, 80), hill(400, 520, F, 4), R(580, F, 12, 80, "air"), R(580, 360, 12, 20, "rock")],
  (40, 220), exit_at(690, F), 10, 8, {"climb": 1, "glide": 1, "ramp": 1, "dig": 1, "tunnel": 1},
  [S("glide", 150, 249, 1), S("climb", 180, 249, 1), S("dig", 262, 249, 1, after=250), S("tunnel", 262, 299, 1, tol=4, after=570),
   S("ramp", 574, F - 1, 1)],
  water=[W(580, 304, 12, 56)], w=760, h=380, interval=60)

# ---------------------------------------------------------------- Stardust
GROUP("Stardust")

# 21 Spring, ramp, stop: island hopping with a crowd that arrives fast
L("Drifting Isles", "The first gap is too wide to bridge, and the crowd is right behind you at the second.",
  [island(20, 260, 200, 40, tip=40), R(10, 170, 10, 40, "rock"),
   island(290, 560, 190, 36, tip=50), R(290, 184, 6, 6, "rock"),
   island(570, 792, 184, 34, tip=30), R(782, 150, 10, 44, "rock")],
  (60, 160), exit_at(740, 184), 20, 16, {"spring": 1, "ramp": 2, "stop": 1},
  [S("spring", 250, 199, 1), S("ramp", 553, 189, 1), S("stop", 480, 189, 1), REL(480, 189, 1100)],
  w=800, h=360, interval=25)

# 22 Climb scout: get ahead of the crowd and bridge the stream before the tunnel opens
F = 300
L("Advance Party", "The crowd will pour out of any tunnel at once, so someone should go ahead first.",
  [R(0, 0, 800, 360, "rock"), R(20, 60, 760, F - 60, "air"), E(400, 70, 380, 40, "air"),
   R(0, F, 800, 60), hill(30, 200, F, 4), hill(470, 700, F, 5),
   R(300, 230, 60, 70), E(330, 232, 30, 8), P([(300, 240), (290, F), (300, F)]), P([(360, 240), (370, F), (360, F)]),
   R(440, F, 10, 60, "air"), R(440, 340, 10, 20, "rock"),
   P([(150, 60), (180, 60), (166, 120)], "rock"), P([(560, 60), (600, 60), (584, 140)], "rock")],
  (60, 250), exit_at(740, F), 20, 16, {"climb": 1, "tunnel": 1, "ramp": 2},
  [S("climb", 200, F - 1, 1), S("ramp", 433, F - 1, 1), S("tunnel", 282, F - 1, 1)],
  water=[W(440, 304, 10, 36)], w=800, h=360, interval=20)

# 23 Choose: each obstacle accepts more than one job, but there is only one of each
F = 290
L("Spare Planks", "Several jobs could clear the first obstacle, so look at all of them before you spend one.",
  [R(0, F, 800, 40), hill(20, 160, F, 4), R(180, F - 10, 30, 10), E(195, F - 10, 15, 3),
   R(400, F, 10, 40, "air"), hill(430, 560, F, 4), R(600, F - 30, 12, 30, "rock"), E(606, F - 30, 6, 3, "rock"),
   hill(640, 800, F, 3), R(0, 200, 8, 90, "rock"), R(792, 200, 8, 90, "rock"),
   P([(240, F), (300, F), (270, F - 6)]), P([(470, F + 8), (520, F + 40), (440, F + 40)], "rock")],
  (40, 240), exit_at(740, F - 1), 20, 15, {"ramp": 1, "spring": 1, "tunnel": 1, "stop": 2},
  [S("tunnel", 170, F - 1, 1), S("ramp", 393, F - 1, 1), S("stop", 360, F - 1, 1), REL(360, F - 1, 1100),
   S("spring", 580, F - 1, 1)],
  water=[W(400, 294, 10, 36)], w=800, h=330, interval=25)

# 24 Choose, in crystal: the first wall can be jumped or drilled, the plug in the rock corridor only drilled
F = 300
L("Glass Garden", "Crystal can be dug and drilled, but rock cannot, so save the drill for where it is needed.",
  [R(0, 0, 840, 360, "rock"), R(20, 70, 800, F - 70, "air"), E(420, 80, 400, 50, "air"),
   R(0, F, 840, 60, "rock"), hill(20, 160, F, 3, "rock"),
   R(220, F - 16, 22, 16, "crystal"), E(231, F - 16, 11, 4, "crystal"),
   R(380, 70, 100, F - 94, "rock"), E(430, F - 24, 50, 4, "rock"), R(420, F - 24, 40, 24, "crystal"),
   R(600, F, 60, 12, "crystal"), R(560, F + 12, 160, 26, "air"), E(640, F + 12, 80, 6, "air"),
   R(760, F, 60, 60, "air"), R(760, 340, 60, 20, "rock"),
   P([(250, 70), (270, 70), (262, 130)], "crystal"), P([(700, 70), (720, 70), (712, 110)], "crystal")],
  (60, 250), exit_at(690, F + 38), 18, 15, {"spring": 2, "tunnel": 1, "dig": 1},
  [S("spring", 196, F - 1, 1), S("tunnel", 410, F - 1, 1), S("dig", 630, F - 1, 1)],
  water=[W(760, 310, 60, 30)], w=840, h=360, interval=30)

# 25 Time pressure: a fast crowd runs for the edge, the only soft ground is behind them,
# and the gate below sits behind a wall of soil
L("Rush Hour", "They come quickly and they do not wait, and neither can you.",
  [R(0, 0, 720, 300, "rock"), R(20, 40, 680, 220, "air"), E(360, 50, 340, 30, "air"),
   R(0, 150, 360, 14, "rock"), E(250, 164, 100, 5, "rock"), R(90, 150, 50, 14), hill(160, 300, 150, 2, "rock"),
   R(350, 164, 10, 46, "rock"), R(0, 210, 360, 90), R(50, 164, 30, 46), E(65, 170, 15, 8),
   R(360, 150, 340, 150, "air"), R(360, 270, 340, 30, "rock"), island(420, 640, 200, 30, "rock", tip=20),
   P([(200, 40), (230, 40), (214, 100)], "rock"), P([(520, 40), (540, 40), (530, 90)], "rock")],
  (180, 110), exit_at(34, 210), 30, 27, {"stop": 2, "dig": 1, "tunnel": 1},
  [S("stop", 330, 149, 1), S("dig", 115, 149, -1), S("tunnel", 90, 209, -1)],
  water=[W(360, 240, 340, 30)], w=720, h=300, interval=12)

# 26 Glide scout: the crowd takes the long way down, one walker takes the short way
L("Shortcut", "One cape is enough to be waiting at the bottom while the crowd takes the long way.",
  [R(0, 120, 400, 280, "rock"), R(0, 120, 400, 14), hill(30, 200, 120, 3), R(0, 60, 8, 60, "rock"),
   R(30, 134, 360, 46, "air"), R(360, 180, 30, 20, "air"), R(30, 200, 360, 40, "air"),
   R(30, 240, 30, 20, "air"), R(30, 260, 370, 40, "air"), E(210, 134, 150, 6, "air"), E(200, 240, 140, 5, "rock"),
   R(400, 330, 500, 70), hill(420, 620, 330, 5), hill(680, 900, 330, 6), R(640, 330, 10, 70, "air"),
   R(640, 380, 10, 20, "rock"), R(892, 260, 8, 70, "rock"),
   island(500, 700, 150, 30, "rock", tip=25), island(740, 860, 210, 20, tip=15)],
  (40, 90), exit_at(850, 330), 20, 16, {"glide": 2, "stop": 1, "ramp": 1, "dig": 1},
  [S("glide", 340, 119, 1), S("stop", 330, 119, 1), S("ramp", 633, 329, 1), S("dig", 100, 119, -1)],
  water=[W(640, 334, 10, 46)], w=900, h=400, interval=25)

# 27 Stop or freeze: one gate must open later, the other never
F = 280
L("Gatekeepers", "One gate will have to open again and the other must hold, so choose who stands where.",
  [island(60, 520, F, 50, tip=60), island(530, 760, F, 40, tip=40), R(752, 230, 8, 50, "rock"),
   island(200, 330, 120, 20, "rock", tip=20), island(600, 700, 160, 16, tip=12),
   P([(300, F), (330, F), (316, F - 4)]), P([(400, F), (440, F), (420, F - 3)])],
  (200, 230), exit_at(690, F), 25, 21, {"stop": 1, "freeze": 1, "ramp": 2},
  [S("ramp", 513, F - 1, 1), S("stop", 470, F - 1, 1), S("freeze", 100, F - 1, -1), REL(470, F - 1, 900)],
  w=800, h=360, interval=20)

# 28 Choose, between islands: the low wall takes a ramp or a spring, the post and the gap behind it
# only a spring, then dig down to the gate on the island below
L("Comet Trail", "Look at every gap before you choose what to jump with.",
  [island(30, 330, 240, 50, tip=40), R(20, 200, 10, 40, "rock"), R(220, 232, 16, 8, "crystal"),
   R(330, 214, 10, 26, "rock"), island(360, 760, 236, 30, "rock", tip=20, steps=16), R(560, 236, 40, 14),
   R(560, 250, 40, 40, "air"), island(500, 680, 290, 30, tip=30),
   island(150, 260, 120, 16, "rock", tip=14), island(600, 760, 150, 14, "rock", tip=10)],
  (60, 210), exit_at(630, 290), 20, 16, {"ramp": 1, "spring": 1, "dig": 2},
  [S("ramp", 203, 239, 1), S("spring", 312, 239, 1), S("dig", 580, 235, 1)],
  w=820, h=380, interval=30)

# 29 Ramp, stop, spring, freeze: bridge a stream, jump past the gate, turn the crowd back to it
F = 300
L("Night Watch", "The gate is easy to fly over, so make sure the crowd comes back for it.",
  [R(0, F, 200, 60), hill(20, 150, F, 4), R(200, F, 10, 60, "air"), R(200, 340, 10, 20, "rock"),
   R(210, F - 8, 34, 68), R(244, F - 2, 156, 62), hill(270, 350, F - 2, 2), R(0, 200, 8, 100, "rock"),
   R(400, 254, 160, 106, "rock"), E(480, 254, 80, 5, "rock"), R(400, 250, 160, 4, "air"),
   R(560, 254, 240, 106, "air"), R(560, 340, 240, 20, "rock"), island(600, 760, 220, 30, "rock", tip=30),
   island(100, 220, 120, 16, tip=12), island(560, 700, 80, 14, "rock", tip=14)],
  (40, 250), exit_at(407, 254), 25, 22, {"ramp": 2, "stop": 1, "spring": 1, "freeze": 1},
  [S("ramp", 193, F - 1, 1), S("stop", 180, F - 1, 1), S("spring", 382, F - 3, 1), S("freeze", 545, 253, 1),
   REL(180, F - 1, 900)],
  water=[W(200, F + 4, 10, 36), W(560, 300, 240, 40)], w=800, h=360, interval=25)

# 30 Finale: every Stardust lesson on one long road home
L("Homeward", "The last gate is far away, and every job you have will matter.",
  [island(20, 312, 140, 40, tip=50), R(20, 140, 292, 20), pit(179, 140, 8, 12), hill(40, 160, 140, 3),
   R(300, 104, 12, 36, "rock"), E(306, 104, 6, 3, "rock"), R(10, 80, 10, 80, "rock"),
   R(312, 140, 208, 20, "rock"), R(450, 140, 40, 20), R(512, 104, 8, 36, "rock"), E(516, 104, 4, 3, "rock"),
   R(320, 205, 640, 195), R(312, 160, 8, 45, "rock"), hill(330, 440, 205, 3),
   E(560, 205, 34, 56), E(575, 160, 18, 16), P([(586, 205), (606, 205), (590, 172)]),
   R(640, 205, 10, 195, "air"), R(640, 380, 10, 20, "rock"),
   hill(660, 800, 205, 5), hill(800, 960, 205, 4), R(952, 150, 8, 55, "rock"),
   island(580, 740, 50, 16, "rock", tip=14), island(780, 900, 110, 14, tip=12), island(330, 420, 50, 10, "rock", tip=10)],
  (50, 100), exit_at(920, 205), 30, 28, {"freeze": 2, "spring": 1, "dig": 1, "stop": 1, "ramp": 1, "tunnel": 1},
  [S("freeze", 183, 151, 1, exact=True), S("spring", 278, 139, 1), S("dig", 470, 139, 1), S("stop", 440, 139, 1),
   S("tunnel", 518, 204, 1), S("ramp", 633, 204, 1), REL(440, 139, 1600)],
  water=[W(640, 209, 10, 171)], w=960, h=400, interval=40)

# Each route is written from spawn to gate. Spaces separate storeys.
# D opens a trapdoor, V walks off the end, and the catch wall on the
# floor below turns the walkers. Geometry and replay use the same local
# coordinate system, including on right-to-left storeys.

original = levels[:]
levels.clear()


def route(name, plan, hint, width, pace=48, count=14, reverse=False, slack=2):
    floors = plan.split()
    actions = []
    terrain = []
    pools = []
    y = 112 if len(floors) > 1 else 194
    deepest = y
    for row, codes in enumerate(floors):
        leftward = reverse ^ bool(row % 2)
        sign = -1 if leftward else 1

        def x(u):
            return width - 1 - u if leftward else u

        def box(u, top, length, depth, mat="rock"):
            terrain.append(R(min(x(u), x(u + length - 1)), top, length, depth, mat))

        def pool(u, top, length, depth):
            pools.append(W(min(x(u), x(u + length - 1)), top, length, depth))

        def job(what, u, dy=0, direction=1, **kwargs):
            actions.append(S(what, x(u), y - 1 + dy, sign * direction, **kwargs))

        # Preserve a solid core beneath the walking surface. The lowest
        # shelf has room for a skyline of arches, crags or hanging roots.
        last = row == len(floors) - 1
        end = width - 56
        turn = codes[0] in "OF"
        if row == 0:
            spawn = (x(363 if turn else 45), y - 36)
            facing = -sign if turn else sign
        if turn:
            job("stop" if codes[0] == "O" else "freeze", 51, direction=-1)
            codes = codes[1:]
            pool(0, y + 4, 32, 28)
        else:
            box(8, y - 39, 12, 45)
        begin = 32 if turn else 8
        finish = end if codes.endswith("V") else width - 8
        scout = codes.startswith(("C", "G"))
        depth = 24 if last and not scout else 16
        box(begin, y, finish - begin, 6, "soil")
        box(begin, y + 6, finish - begin, depth - 6)
        base = y + depth
        # When either lane rises, keep the launch corridor clear.
        if not last and any(c in codes + floors[row + 1] for c in "AP"):
            for k in range(begin + 45, finish - 45, 102):
                terrain.append(E(x(k), base, 46, 5 + (k + row) % 7, "rock"))
        elif not scout:
            pitch = 68 + width % 31
            for k in range(begin, finish - 32, pitch):
                span = min(pitch, finish - k)
                seed = (k * 23 + row * 13 + width) % 37
                drop = 11 + seed % 24 if last else 4 + seed % 7
                mid = k + span // 2
                if group in ("Clockwork City", "Celestial Citadel"):
                    if last:
                        box(k, base, span, 35)
                        radius = span // 2 - 8
                        terrain.append(E(x(mid), base + 34, radius, 26 + seed % 7, "air"))
                        box(mid - radius, base + 34, radius * 2 + 1, 2, "air")
                    else:
                        box(k + 4, base, span - 8, 4)
                        box(mid - 8, base + 4, 16, 6)
                elif group in ("Frostfall", "Stardust", "Emberforge", "Caverns"):
                    tip = k + span // 4 + seed % (span // 2)
                    terrain.append(P([(x(k), base - 1), (x(tip), base + drop),
                                      (x(k + span), base - 1)], "rock"))
                    if group == "Frostfall":
                        terrain.append(P([(x(mid), base - 1), (x(mid + 6), base + 5 + drop),
                                          (x(mid + 15), base - 1)], "rock"))
                else:
                    terrain.append(E(x(mid), base, span // 2, min(drop, depth - 6), "rock"))
        if codes.endswith("D"):
            box(width - 20, y - 30, 12, 36)
        # An alternate low road delays the crowd. One scout goes over
        # the wall or glides across the shaft to start a bridge in time.
        lead = 368 if turn else (311 if row == 0 and group == "Meadow" else 121)
        if not turn and not row and codes.startswith(("X", "B", "K")):
            lead = 340 if group != "Stardust" else 164
        if codes.startswith(("C", "G")):
            climb = codes[0] == "C"
            job("climb" if climb else "glide", 143)
            if climb:
                box(188, y - 46, 62, 46)
                box(20, y, 20, 46, "air")
                box(8, y, 12, 60)
                box(20, y + 46, 356, 16)
                box(220, y, 90, depth, "air")
                box(220, y, 90, 14)
                box(310, y, 70, 38, "air")
                terrain.append(P([(x(287), y + 46), (x(380), y), (x(380), y + 58),
                                  (x(287), y + 58)], "rock"))
            else:
                box(196, y, finish - 196, depth, "air")
                box(212, y + 64, finish - 212, depth, "soil")
                box(20, y + 64, 192, depth)
                box(20, y + 64, 18, 56, "air")
                box(20, y + 112, 374, 14)
                box(212, y + 54, 6, 38)
                box(316, y + 64, 82, depth, "air")
                terrain.append(P([(x(302), y + 112), (x(398), y + 64), (x(398), y + 118),
                                  (x(302), y + 118)], "rock"))
                box(8, y + 20, 12, 108)
                y += 64
            codes = codes[1:]
            lead = 428
        ending = codes[-1:] in ("D", "V")
        pieces = codes[:-1] if ending else codes
        # Keep space before a drop, and enough landing room after a jump.
        far = end - (106 if ending else 94)
        assert far - lead >= 92 * (len(pieces) - 1), (name, far - lead, pieces)
        for k, piece in enumerate(pieces):
            u = lead + (far - lead) * k // max(1, len(pieces) - 1)
            if len(pieces) == 1:
                u += (far - lead) // 2
            if row and piece in "JPX":
                # Recess the ceiling above launch arcs.
                box(u - 32, y - 57, 94, 24, "air")
            if piece in "TH":
                # A waist of clay or crystal, with a cap that cannot be drilled.
                thick = 24 + (width // 7 + row * 9 + k * 5) % 28
                high = 26 + (width + k * 7) % 19
                mat = "soil" if piece == "T" else "crystal"
                box(u, y - high, thick, high, mat)
                if piece == "T":
                    terrain.append(E(x(u + thick // 2), y - high, thick // 2, 12))
                else:
                    terrain.append(P([(x(u), y-high), (x(u+thick//3), y-high-15),
                                      (x(u+thick), y-high)], mat))
                job("tunnel", u - 8)
            elif piece == "J":
                box(u, y - 32, 11, 32)
                terrain.append(E(x(u+5), y - 32, 5, 4, "rock"))
                job("spring", u - 22)
            elif piece == "I":
                box(u - 6, y + 4, 22, 15)
                box(u, y, 10, 12, "air")
                job("freeze", u + 5, 12, tol=3)
            elif piece == "A":
                box(u, y - 5, finish - u, 5)
                job("ramp", u - 17, tol=1)
                y -= 5
            elif piece == "P":
                box(u, y - 30, finish - u, 30, "soil")
                box(u, y - 30, 8, 30)
                job("spring", u - 19)
                y -= 30
            elif piece in "BXK":
                gap = 32 if piece == "X" else 8
                box(u, y, gap, 70, "air")
                pool(u, y+5, gap, 29)
                if piece == "X":
                    job("spring", u - 12)
                else:
                    job("ramp", u - 8)
                    if piece == "K":
                        job("stop", u - 30)
                        actions.append(REL(x(u - 30), y - 1, 1020))
                if k + 1 < len(pieces):
                    # Drop off the far bank so stragglers cannot turn back into the water.
                    box(u + gap + 34, y, finish - u - gap - 34, 9, "air")
                    y += 9
            else:
                raise ValueError(piece)
        deepest = max(deepest, y)
        if not last:
            if codes.endswith("D"):
                box(end - 24, y, 48, 54, "air")
                box(end - 24, y, 48, 13, "soil")
                job("dig", end)
            else:
                assert codes.endswith("V")
            y += 72
        else:
            gate = exit_at(x(end + 14), y)
    jobs = Counter(a["job"] for a in actions if "job" in a)
    if name != "The Last Constellation":
        jobs[next(j for j in reversed(jobs) if j not in ("climb", "glide"))] += 1
    L(name, hint, terrain, spawn, gate, count, count-slack, dict(jobs), actions,
      water=pools, w=width, h=max(y+60, deepest+64, 274), interval=pace, spawn_dir=facing)


def chapter(title, entries, old=None):
    GROUP(title)
    if old is not None:
        levels.extend(original[old:old+10])
    for line in entries.strip().splitlines():
        title, route_code, params, clue = line.split("|")
        width, pace, count, slack = map(int, params.split())
        route(title, route_code.lstrip("<"), clue, width, pace, count, route_code.startswith("<"), slack)
    assert len(levels) % 15 == 0, title

# Each score gives the width, ticks between spawns, crowd size and allowed losses.
chapter("Meadow", """
Hollow Oak|TD T|560 54 11 2|The roots reach right through the upper shelf.
Orchard Run|<AT|612 54 12 2|Get a little height before cutting through the orchard.
Back to the Barn|OTD A|640 55 12 3|Turn the flock back before opening a way down.
Mill Race|<TK|654 36 15 2|Let a single builder through and hold the others back.
Nightfall|AD TD T|625 60 12 3|Look for a soft patch on both high paths.
""", 0)
chapter("Caverns", """
Chime Shaft|<JD H|578 50 13 2|Jump the tooth before going down to the glass.
Hidden Choir|ITV J|624 55 15 3|Fill the notch and listen for footsteps below.
Return Echo|<FHD B|689 57 15 4|A crystal at the brink will turn the choir around.
Bell Ringer|CBT|733 22 16 2|A climber can get to work while the choir goes underneath.
Under the Bell|<ID HV TD J|566 54 16 3|The hanging passages curl back under one another.
""", 10)
chapter("Stardust", """
Meteor Shower|XH|536 38 18 3|The first crossing is too wide for timber.
Far Orbit|<OJD I|682 41 18 4|Turn away from the void and keep the low road level.
Solar Wind|GBT|732 23 18 2|Send a glider over the lip before the others fall.
Red Shift|<PK|628 40 18 1|Save a pair of hands to hold the line on the high shelf.
Afterglow|AJD TV IH|720 55 18 4|Leave the first shelf through the narrow seam.
""", 20)
chapter("Glowcap Grove", """
Spore Print|IP|510 48 14 3|Make the hollow safe before the big bounce.
Parasol|<PD T|531 47 15 2|Aim for the top of the cap before opening a way down.
Root Cellar|TV HD I|543 50 15 3|There is a way through the glass and down to the roots.
Fern Gully|<FXT|678 41 17 4|One sentry must stay behind to guard the pool.
Night Bloom|JID H|618 50 16 3|The small notch after the jump needs a volunteer.
Dewdrop|<GBJ|755 24 16 2|Glide out in front to build a dry path.
Soft Landing|D V IT|554 54 15 3|The lowest hollow needs a solid floor.
Honeycomb|<HAD T|628 55 16 3|Break the amber seal before taking the step.
Mycelium|OTHV D P|734 50 17 3|Clear the two thick stems before the long descent.
Toadstool Tops|<PJP|624 44 16 2|Three leaps lead to the tallest cap.
Wormwood|ITD IJ|682 58 17 4|Keep the path flat in both hollows.
Foxfire|<CBH|742 24 18 2|A scout can reach the bridge from above.
Sap Well|FD JV D H|654 48 17 4|Seal the wrong turn and work down through the grove.
Fairy Circle|<XTV AD I|674 55 18 4|Loop under the stream and rise again before the last drop.
Heartwood|OITD JTD H|738 54 18 4|Leave a guard behind while the others search the roots.
""")

chapter("Clockwork City", """
Escapement|<TKD H|654 36 16 2|Wait for the last board before releasing the queue.
Minute Hand|OPH|692 40 16 3|Turn back and use the tall step to reach the glass.
Brass Works|ATH|595 43 16 2|Spend the planks on the smallest obstruction.
Winding Key|<JTV I|556 40 16 3|An early leap saves the drill for later.
Tick Tock|K|730 31 17 1|Start the bridge then hold the next arrival back.
Counterweight|<CBI|742 23 18 2|Give the builder a head start over the others.
Clock Face|PTD T|622 49 17 3|A soft patch hides beyond the high wall.
Cuckoo Nest|<FID J|597 47 18 4|The first volunteer turns the others toward a second hollow.
Ratchet|AAA|595 55 16 2|Each step needs a separate set of boards.
Steam Valve|TJV HT|647 46 19 3|Leave the glass until the return trip.
Two Bells|<GBH|774 23 18 2|A glider can prepare the road to the last bell.
Pendulum|OATD I|770 52 18 3|Reverse the swing and keep a volunteer for the bottom lane.
Mainspring|<JPJD T|729 44 20 3|Aim the middle jump onto the raised path.
Overtime|IHD AV T|625 47 19 4|Repair the notch before you break the seal.
Midnight Chimes|<TKD IHD T|730 36 20 3|A short delay on the top floor keeps the lower road busy.
""")
chapter("Frostfall", """
First Snow|HI|520 52 15 2|One crystal breaks and another must take its place.
Crevasse|<IX|599 45 17 3|Fill the narrow crack and fly over the wider one.
Ice Floes|IIH|620 50 16 3|Make two stepping stones before opening the door.
Snow Blind|<FJH|681 43 16 3|Build a permanent guard at the wrong end.
Thin Ice|HD ID T|531 45 17 3|The safe route winds through three layers.
Blue Hollow|<TIP|629 50 17 3|Do not waste a leap on the short hollow.
North Wind|GBI|743 24 18 3|Drift across the chute and prepare the bridge.
Snowdrift|<IAV H|625 54 18 3|Rise above the shelf before going under it.
Split Glacier|JHID T|755 56 17 3|Keep one volunteer for the pit beyond the glass.
Still Water|<FBI|695 60 18 4|Make a wall at one end and a floor at the other.
Cold Storage|THD IT|628 51 17 3|Two barriers guard the upper hatch.
Polar Night|<HTV ID A|591 56 19 3|Keep your timber dry for the last step.
Snow Bridge|CBIT|856 23 18 3|The scout must reach the river before the slower party.
Whiteout|<OIHV TI|784 49 19 4|The narrow cuts need someone to stay behind on each floor.
Crown of Ice|FIJD HTD I|760 52 20 4|The crown has three missing pieces including a guard.
""")
chapter("Emberforge", """
Bellows|JX|579 42 18 3|Jump the tooth and then the cooling channel.
Hot Metal|<BTH|680 53 18 3|Cross the water and open both furnace doors.
Smelter|FTD J|641 50 17 3|A sentry buys time for the work underground.
Casting Pit|<HIT|632 49 18 3|A filled pit lets the drill reach the far wall.
The Anvil|PAH|638 51 18 2|The two steps call for different tools.
Slag Heap|<OTJ|705 39 18 3|Send the crowd away from the open furnace.
Kiln Run|XID A|620 53 17 4|Land past the channel and plug the small hollow.
Copper Rail|<CBJ|775 22 19 2|Race across the top and save the jump for the far spire.
Boiler Room|IJD TH|598 50 18 3|Take the high arc before going underground.
Tempered Glass|<HHD AI|633 53 19 3|There are two glass walls and only one step.
Coal Train|OK|732 42 20 2|Two guards are needed but only one must return.
Spark Gap|<JXT|748 43 19 3|Carry the drill past both launches.
Pouring Line|TPD IV H|636 50 18 3|The casting floor lies below the high lip.
Firebrand|<GBAH|866 24 20 3|Glide ahead and keep some boards for the final step.
Last Crucible|OHTD JID T|784 48 20 4|Turn the workers back and cut down through both seams.
""")
chapter("Celestial Citadel", """
Outer Court|<JTH|630 42 18 2|Keep both drills for the far side of the spire.
Sun Dial|IBT|627 60 18 4|A stepping stone comes before the bridge.
Ivory Stair|<PATD H|678 52 19 3|Rise in two stages to reach the buried way.
Cloudbreak|GBHT|868 23 19 3|The low road gives one scout time to build.
Palace Guard|<FHTD I|784 48 19 4|The guard at the edge cannot leave the post.
Twin Spires|JIJ|666 46 19 3|Set a solid floor between the two leaps.
Vault of Stars|<ITD HD A|676 53 20 3|The way down lies beyond the wall on each tier.
Astral Arcade|CBHI|857 24 20 3|Start with a climber and end with a volunteer.
Dawn Patrol|<OJTD D I|728 47 20 4|Turn the party back before the first leap.
Broken Halo|HXD T|688 48 19 3|Cross the wide break beyond the glass.
Royal Ascent|<APJH|770 55 20 3|Use the boards before either launch.
Night Signal|FIHD JV T|741 47 21 4|Two volunteers must stay on the first floor.
Starfall|<GBIT|912 24 20 4|A scout can leave the slow road safely behind.
Golden Hour|OTJD IH|758 49 21 4|Save a crystal for the hollow on the lower road.
The Last Constellation|<OIJTD HA|856 54 22 4|Turn the march back and keep the last boards for the palace steps.
""")


def write():
    os.makedirs(OUT, exist_ok=True)
    assert len({lv["name"] for lv in levels}) == len(levels)
    outputs = {}
    for i, lv in enumerate(levels, 1):
        slug = "".join(c if c.isalnum() else "-" for c in lv["name"].lower().replace("'", "")).strip("-")
        text = json.dumps(lv, indent=2) + "\n"
        assert text.isascii(), lv["name"]
        outputs[os.path.join(OUT, f"{i:03d}-{slug}.json")] = text
    assert len(outputs) == 8 * 15
    for path, text in outputs.items():
        with open(path, "w", newline="\n", encoding="ascii") as f:
            f.write(text)
    for digits in (2, 3):
        for old in glob.glob(os.path.join(OUT, "[0-9]" * digits + "-*.json")):
            if old not in outputs:
                os.remove(old)
    print(len(levels), "levels")


write()
