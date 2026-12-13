"""Generates the level files. This script is the source of truth for every level.

Usage: python -I tools/gen_levels.py assets/levels

Old level files in the output folder are removed first. Each level carries a recorded
solution that the sim tests replay (crates/sim/tests/levels.rs).
"""
import glob
import json
import os
import sys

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


def S(job, x, y, dir, tol=2, after=None):
    """Give `job` to the first walker near (x, y) walking in `dir`."""
    d = {"job": job, "x": x, "y": y, "tol": tol, "dir": dir}
    if after is not None:
        d["after"] = after
    return d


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
      spawn_dir=1):
    levels.append({"name": name, "hint": hint, "group": group, "width": w, "height": h, "spawn": list(spawn),
                   "spawn_dir": spawn_dir, "exit": exit, "walker_count": count, "quota": quota,
                   "spawn_interval": interval, "jobs": jobs, "shapes": shapes, "water": list(water),
                   "solution": solution})


# ---------------------------------------------------------------- Meadow
GROUP("Meadow")
G = 230

# 1 Dig: the crowd paces on a shelf above the meadow floor
L("Soft Ground", "A Digger digs straight down through soil.",
  [R(0, G, 480, 40), hill(330, 480, G, 6), hill(-40, 120, G, 5),
   R(20, 160, 380, 12), E(120, 172, 70, 5), E(300, 172, 60, 4),
   R(8, 100, 12, 72, "rock"), R(400, 100, 12, 72, "rock")],
  (40, 130), exit_at(450, G - 2), 10, 7, {"dig": 3}, [S("dig", 290, 159, 1)], interval=60)

# 2 Dig twice, and rock cannot be dug
L("Stony Ground", "Rock will not give way, but soft ground can hide more than one floor.",
  [R(0, G, 480, 40), hill(200, 420, G, 7),
   R(20, 100, 330, 12, "rock"), R(250, 100, 36, 12), E(268, 112, 18, 3),
   R(60, 165, 400, 12, "rock"), R(60, 165, 140, 12), E(130, 177, 60, 4),
   R(8, 50, 12, 62, "rock"), R(350, 50, 12, 62, "rock"), R(48, 130, 12, 47, "rock"), R(460, 130, 12, 47, "rock"),
   R(0, 150, 8, 80, "rock")],
  (30, 70), exit_at(30, G), 10, 8, {"dig": 3}, [S("dig", 268, 99, 1), S("dig", 150, 164, -1)], interval=50)

# 3 Stop: turn the crowd away from the water and back to the gate
L("Hold the Line", "A Stopper stands with arms out and turns back every walker who meets it.",
  [R(0, G, 500, 40), hill(120, 260, G, 6), hill(300, 440, G, 5), R(500, 262, 60, 8, "rock"),
   R(0, 150, 8, 80, "rock")],
  (60, 190), exit_at(26, G), 10, 8, {"stop": 2}, [S("stop", 470, G - 1, 1)],
  water=[W(500, 236, 60, 26)], w=560, interval=60)

# 4 Stop and dig: hold the crowd at the edge, then dig down
L("Over the Edge", "The shelf ends above deep water, so keep the crowd up here until there is a way down.",
  [R(0, 220, 330, 50), hill(40, 200, 220, 5), R(330, 262, 150, 8, "rock"),
   R(20, 150, 380, 12), E(200, 162, 150, 5), E(395, 156, 8, 6),
   R(8, 90, 12, 72, "rock")],
  (30, 120), exit_at(40, 220), 10, 8, {"dig": 2, "stop": 2},
  [S("stop", 370, 149, 1), S("dig", 150, 149, -1)],
  water=[W(330, 226, 150, 36)], interval=60)

# 5 Ramp: a low plateau the crowd cannot step onto
L("Plank Road", "A Ramp builder lays twelve planks, each one a step higher than the last.",
  [R(0, G, 480, 40), hill(60, 220, G, 5), R(300, 222, 180, 48), E(300, 226, 6, 4), hill(330, 480, 222, 4),
   R(0, 150, 8, 80, "rock")],
  (30, 190), exit_at(445, 220), 10, 8, {"ramp": 2}, [S("ramp", 279, G - 1, 1)], interval=50)

# 6 Release: hold the crowd until the bridge is done
L("Steady Now", "Hold the crowd until the bridge is finished, then click the Stopper again to let them go.",
  [R(0, G, 400, 40), R(416, G, 224, 40), hill(60, 240, G, 5), hill(450, 640, G, 6), R(400, 262, 16, 8, "rock"),
   R(0, 150, 8, 80, "rock")],
  (30, 190), exit_at(600, G - 3), 12, 11, {"ramp": 2, "stop": 2},
  [S("ramp", 394, G - 1, 1), S("stop", 350, G - 1, 1), REL(350, G - 1, 700)],
  water=[W(400, 234, 16, 28)], w=640, interval=60)

# 7 Ramp and dig: two low walls in a row, then down into the hill
L("Stairway", "Two steps up and one floor down, the gate waits inside the hill.",
  [R(0, G, 300, 40), hill(40, 200, G, 5),
   R(300, 222, 60, 48), R(360, 214, 120, 56), R(390, 234, 80, 22, "air"), E(430, 234, 40, 6, "air"),
   R(300, 256, 180, 14, "rock"), R(0, 150, 8, 80, "rock")],
  (30, 190), exit_at(445, 256), 10, 8, {"ramp": 3, "dig": 2},
  [S("ramp", 279, G - 1, 1), S("ramp", 339, 221, 1), S("dig", 410, 213, 1)], interval=50)

# 8 Tunnel: a hill too steep to walk over
L("Through the Hill", "A Tunneler drills straight ahead through any soil it walks up to.",
  [R(0, G, 480, 40), E(345, G, 70, 70), E(315, 175, 30, 20), hill(20, 160, G, 5),
   R(0, 150, 8, 80, "rock")],
  (30, 170), exit_at(445, G), 10, 8, {"tunnel": 2}, [S("tunnel", 265, G - 1, 1)], interval=50)

# 9 Dig and tunnel: down to a buried passage, then sideways into the chamber
L("Mine Shaft", "The way home runs underground.",
  [R(0, 130, 480, 140), hill(40, 160, 130, 4),
   R(120, 170, 180, 30, "air"), R(330, 160, 140, 40, "air"), E(400, 160, 70, 10, "air"),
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

# 11 Spring: a rock fang too tall for any ramp
F = 270
L("Spring Loaded", "A Spring pad stays where it is put and throws everyone who walks onto it.",
  [R(0, 0, 720, 340, "rock"), R(20, 120, 680, F - 120, "air"), E(200, 130, 160, 70, "air"), E(520, 125, 170, 80, "air"),
   P([(120, 120), (150, 120), (136, 168)], "rock"), P([(560, 100), (600, 100), (584, 160)], "rock"),
   R(0, F, 720, 70), hill(40, 300, F, 5), hill(430, 700, F, 6),
   R(400, F - 36, 12, 36, "rock"), E(406, F - 36, 6, 3, "rock")],
  (70, 200), exit_at(650, F - 2), 12, 9, {"spring": 2}, [S("spring", 378, F - 1, 1)], w=720, h=340, interval=50)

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

# 13 Glide: a long drop with a pond at the foot of the cliff
L("Leap of Faith", "A Glider opens a leaf cape on long falls and drifts gently down.",
  [R(0, 110, 270, 250), E(90, 110, 60, 5), R(0, 300, 640, 60), hill(340, 640, 300, 6), R(270, 280, 70, 80, "air"),
   R(270, 340, 70, 20, "rock"), R(0, 40, 8, 70, "rock"), E(330, 300, 12, 6, "air")],
  (40, 80), exit_at(560, 298), 10, 6, {"glide": 7}, [S("glide", 200, 109, 1) for _ in range(7)],
  water=[W(270, 290, 70, 50)], w=640, h=360, interval=50)

# 14 Glide and tunnel: float into the valley, then drill out of it
F = 330
L("Canopy", "The valley has only one way out, and it is not over the hill.",
  [R(0, 0, 760, 380, "rock"), R(20, 40, 720, F - 40, "air"), E(380, 60, 360, 50, "air"),
   R(0, 120, 300, 260, "rock"), R(0, 120, 300, 14), E(90, 120, 70, 5), R(0, 40, 8, 80, "rock"),
   R(300, F, 460, 50), hill(300, 470, F, 6), E(560, F, 70, 90), E(540, 250, 40, 30), P([(600, F), (660, F), (620, 230)]),
   P([(450, 40), (480, 40), (466, 110)], "rock")],
  (40, 90), exit_at(710, F), 10, 6, {"glide": 7, "tunnel": 2},
  [S("glide", 230, 119, 1) for _ in range(7)] + [S("tunnel", 482, F - 1, 1)], w=760, h=380, interval=50)

# 15 Climb: a sheer rock face
F = 300
L("Sheer Face", "A Climber scales walls that turn everyone else back.",
  [R(0, 0, 640, 360, "rock"), R(20, 60, 600, F - 60, "air"), E(320, 70, 300, 50, "air"),
   R(0, F, 640, 60), hill(20, 180, F, 4),
   R(370, 200, 270, 100, "rock"),
   P([(150, 60), (180, 60), (166, 120)], "rock")],
  (60, 230), exit_at(590, 200), 10, 6, {"climb": 7}, [S("climb", 250, F - 1, 1) for _ in range(7)],
  w=640, h=360, interval=50)

# 16 Climb and dig: up the face, then into the shelf before the far edge
F = 320
L("High Shelf", "The shelf hides a room, so do not let the climbers walk off the far end.",
  [R(0, 0, 720, 380, "rock"), R(20, 80, 680, F - 80, "air"), E(360, 90, 340, 60, "air"),
   R(0, F, 720, 60), hill(20, 220, F, 4),
   R(300, 250, 20, 70, "rock"), R(320, 250, 320, 14), E(480, 264, 150, 5), R(630, 264, 10, 56, "rock"),
   R(640, 250, 60, 130, "air"), R(640, 350, 60, 30, "rock"), P([(420, 80), (450, 80), (436, 140)], "rock")],
  (60, 260), exit_at(590, F), 10, 6, {"climb": 7, "dig": 2},
  [S("climb", 200, F - 1, 1), S("dig", 420, 249, 1)] + [S("climb", 200, F - 1, 1) for _ in range(6)],
  water=[W(640, 280, 60, 70)], w=720, h=380, interval=50)

# 17 Freeze as a wall: turn the crowd for good at the edge of the chasm
F = 300
L("Crystal Wall", "A Freezer turns into a block of crystal that nobody can walk through.",
  [R(0, 0, 720, 340, "rock"), R(20, 100, 680, F - 100, "air"), E(300, 110, 280, 60, "air"), E(600, 120, 100, 50, "air"),
   R(0, F, 600, 40), hill(30, 160, F, 4), hill(250, 450, F, 5),
   R(600, 200, 100, 140, "air"), R(600, 320, 100, 20, "rock"), P([(380, 100), (410, 100), (396, 160)], "rock")],
  (200, 250), exit_at(50, F), 10, 8, {"freeze": 2}, [S("freeze", 570, F - 1, 1)],
  water=[W(600, 270, 100, 50)], w=720, h=340, interval=50)

# 18 Freeze into pits: fill each trap so the crowd walks over, then dig down
F = 300
L("Ice Steps", "Narrow pits swallow walkers whole, but a crystal block fills one to the brim.",
  [R(0, 0, 760, 360, "rock"), R(20, 100, 720, F - 100, "air"), E(380, 110, 360, 60, "air"),
   R(0, F, 760, 60), hill(20, 180, F, 4),
   R(220, F, 6, 12, "air"), R(330, F, 6, 12, "air"), R(440, F, 6, 12, "air"),
   R(520, F + 22, 200, 24, "air"), E(620, F + 22, 100, 6, "air"), R(500, F + 46, 260, 14, "rock"),
   P([(280, 100), (310, 100), (296, 150)], "rock"), P([(560, 100), (590, 100), (576, 170)], "rock")],
  (60, 250), exit_at(690, F + 46), 12, 8, {"freeze": 4, "dig": 2},
  [S("freeze", 223, F + 11, 1), S("freeze", 333, F + 11, 1), S("freeze", 443, F + 11, 1), S("dig", 600, F - 1, 1)],
  w=760, h=360, interval=50)

# 19 Climb, glide, ramp, dig, tunnel: a scout goes over the wall and bridges the stream while the crowd digs under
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

# 20 Caverns finale: spring, freeze, dig, tunnel on the way down
L("Crystal Depths", "A long way down through the caves, and every obstacle needs its own answer.",
  [R(0, 0, 960, 400, "rock"), R(20, 40, 920, 330, "air"), E(480, 50, 460, 40, "air"),
   R(0, 130, 260, 270, "rock"), R(0, 130, 260, 12), hill(30, 140, 130, 3), R(0, 60, 8, 70, "rock"),
   R(260, 190, 440, 210, "rock"), R(260, 190, 440, 14), R(450, 190, 6, 12, "air"),
   E(480, 300, 170, 45, "air"), E(420, 330, 60, 25, "air"), P([(330, 270), (360, 270), (346, 300)], "rock"),
   R(370, 154, 12, 36, "rock"), E(376, 154, 6, 3, "rock"),
   R(700, 250, 240, 14), R(700, 310, 240, 90), R(700, 264, 240, 46, "air"),
   E(880, 310, 40, 60), E(870, 265, 20, 20), P([(520, 40), (550, 40), (536, 100)], "rock"),
   P([(640, 40), (660, 40), (650, 120)], "rock"), P([(180, 40), (205, 40), (192, 90)], "rock")],
  (50, 90), exit_at(930, 310), 12, 10, {"spring": 2, "freeze": 2, "dig": 2, "tunnel": 2},
  [S("spring", 344, 189, 1), S("freeze", 453, 201, 1), S("dig", 780, 249, 1), S("tunnel", 830, 309, 1)],
  w=960, h=400, interval=50)

# ---------------------------------------------------------------- Stardust
GROUP("Stardust")

# 21 Spring, ramp, stop: island hopping with a crowd that arrives fast
L("Drifting Isles", "The first gap is too wide to bridge, and the crowd is right behind you at the second.",
  [island(20, 260, 200, 40, tip=40), R(10, 170, 10, 40, "rock"),
   island(290, 560, 190, 36, tip=50), R(290, 184, 6, 6, "rock"),
   island(572, 792, 184, 34, tip=30), R(782, 150, 10, 44, "rock")],
  (60, 160), exit_at(740, 184), 20, 15, {"spring": 1, "ramp": 1, "stop": 1},
  [S("spring", 250, 199, 1), S("ramp", 552, 189, 1), S("stop", 480, 189, 1), REL(480, 189, 1100)],
  w=800, h=360, interval=25)

# 22 Climb scout: get ahead of the crowd and bridge the stream before the tunnel opens
F = 300
L("Advance Party", "The crowd will pour out of any tunnel at once, so someone should go ahead first.",
  [R(0, 0, 800, 360, "rock"), R(20, 60, 760, F - 60, "air"), E(400, 70, 380, 40, "air"),
   R(0, F, 800, 60), hill(30, 200, F, 4), hill(470, 700, F, 5),
   R(300, 230, 60, 70), E(330, 232, 30, 8), P([(300, 240), (290, F), (300, F)]), P([(360, 240), (370, F), (360, F)]),
   R(440, F, 16, 60, "air"), R(440, 340, 16, 20, "rock"),
   P([(150, 60), (180, 60), (166, 120)], "rock"), P([(560, 60), (600, 60), (584, 140)], "rock")],
  (60, 250), exit_at(740, F), 20, 16, {"climb": 1, "tunnel": 1, "ramp": 1},
  [S("climb", 200, F - 1, 1), S("ramp", 436, F - 1, 1), S("tunnel", 282, F - 1, 1)],
  water=[W(440, 304, 16, 36)], w=800, h=360, interval=20)

# 23 Choose: each obstacle accepts more than one job, but there is only one of each
F = 290
L("Spare Planks", "Several jobs could clear the first obstacle, so look at all of them before you spend one.",
  [R(0, F, 800, 40), hill(20, 160, F, 4), R(180, F - 10, 30, 10), E(195, F - 10, 15, 3),
   R(400, F, 14, 40, "air"), hill(430, 560, F, 4), R(600, F - 30, 12, 30, "rock"), E(606, F - 30, 6, 3, "rock"),
   hill(640, 800, F, 3), R(0, 200, 8, 90, "rock"), R(792, 200, 8, 90, "rock"),
   P([(240, F), (300, F), (270, F - 6)]), P([(470, F + 8), (520, F + 40), (440, F + 40)], "rock")],
  (40, 240), exit_at(740, F - 1), 20, 15, {"ramp": 1, "spring": 1, "tunnel": 1, "stop": 1},
  [S("tunnel", 170, F - 1, 1), S("ramp", 395, F - 1, 1), S("stop", 360, F - 1, 1), REL(360, F - 1, 1100),
   S("spring", 580, F - 1, 1)],
  water=[W(400, 294, 14, 36)], w=800, h=330, interval=25)

# 24 Crystal terrain: drill and dig through crystal, never through rock
F = 300
L("Glass Garden", "Crystal can be dug and drilled, but rock cannot.",
  [R(0, 0, 840, 360, "rock"), R(20, 70, 800, F - 70, "air"), E(420, 80, 400, 50, "air"),
   R(0, F, 840, 60), hill(20, 160, F, 4), R(200, F, 6, 12, "air"),
   E(360, 250, 40, 60, "crystal"), P([(320, F), (340, 200), (360, F)], "crystal"), P([(380, F), (400, 210), (410, F)], "crystal"),
   E(360, 300, 50, 6, "crystal"),
   R(420, F, 420, 60, "rock"), R(600, F, 60, 12, "crystal"), R(560, F + 12, 160, 26, "air"), E(640, F + 12, 80, 6, "air"),
   R(760, F, 60, 60, "air"), R(760, 340, 60, 20, "rock"),
   P([(250, 70), (270, 70), (262, 130)], "crystal"), P([(520, 70), (560, 70), (544, 150)], "rock"),
   P([(700, 70), (720, 70), (712, 110)], "crystal")],
  (60, 250), exit_at(690, F + 38), 18, 13, {"freeze": 1, "tunnel": 1, "dig": 1},
  [S("freeze", 203, F + 11, 1), S("tunnel", 310, F - 1, 1), S("dig", 630, F - 1, 1)],
  water=[W(760, 310, 60, 30)], w=840, h=360, interval=30)

# 25 Time pressure: a fast crowd and an edge close by
L("Rush Hour", "They come quickly and they do not wait, and neither can you.",
  [R(0, 0, 680, 300, "rock"), R(20, 40, 640, 220, "air"), E(340, 50, 320, 30, "air"),
   R(0, 150, 300, 14), hill(30, 140, 150, 3), E(200, 164, 90, 5),
   R(290, 164, 10, 46, "rock"), R(0, 210, 300, 90), R(80, 164, 40, 46), E(100, 170, 20, 8),
   R(300, 150, 360, 150, "air"), R(300, 270, 360, 30, "rock"), island(380, 600, 200, 30, "rock", tip=20),
   P([(200, 40), (230, 40), (214, 100)], "rock"), P([(480, 40), (500, 40), (490, 90)], "rock")],
  (40, 110), exit_at(50, 210), 30, 27, {"stop": 1, "dig": 1, "tunnel": 1},
  [S("stop", 270, 149, 1), S("dig", 200, 149, -1), S("tunnel", 130, 209, -1)],
  water=[W(300, 240, 360, 30)], w=680, h=300, interval=12)

# 26 Glide scout: the crowd takes the long way down, one walker takes the short way
L("Shortcut", "One cape is enough to be waiting at the bottom while the crowd takes the long way.",
  [R(0, 120, 400, 280, "rock"), R(0, 120, 400, 14), hill(30, 200, 120, 3), R(0, 60, 8, 60, "rock"),
   R(30, 134, 360, 46, "air"), R(360, 180, 30, 20, "air"), R(30, 200, 360, 40, "air"),
   R(30, 240, 30, 20, "air"), R(30, 260, 370, 40, "air"), E(210, 134, 150, 6, "air"), E(200, 240, 140, 5, "rock"),
   R(400, 330, 500, 70), hill(420, 620, 330, 5), hill(680, 900, 330, 6), R(640, 330, 14, 70, "air"),
   R(640, 380, 14, 20, "rock"), R(892, 260, 8, 70, "rock"),
   island(500, 700, 150, 30, "rock", tip=25), island(740, 860, 210, 20, tip=15)],
  (40, 90), exit_at(850, 330), 20, 16, {"glide": 1, "stop": 1, "ramp": 1, "dig": 1},
  [S("glide", 340, 119, 1), S("stop", 330, 119, 1), S("ramp", 634, 329, 1), S("dig", 100, 119, -1)],
  water=[W(640, 334, 14, 46)], w=900, h=400, interval=25)

# 27 Stop or freeze: one gate must open later, the other never
F = 280
L("Gatekeepers", "One gate will have to open again and the other must hold, so choose who stands where.",
  [island(60, 520, F, 50, tip=60), island(534, 760, F, 40, tip=40), R(752, 230, 8, 50, "rock"),
   island(200, 330, 120, 20, "rock", tip=20), island(600, 700, 160, 16, tip=12),
   P([(300, F), (330, F), (316, F - 4)]), P([(400, F), (440, F), (420, F - 3)])],
  (200, 230), exit_at(690, F), 25, 21, {"stop": 1, "freeze": 1, "ramp": 1},
  [S("ramp", 512, F - 1, 1), S("stop", 470, F - 1, 1), S("freeze", 100, F - 1, -1), REL(470, F - 1, 900)],
  w=800, h=360, interval=20)

# 28 Spring, freeze, dig: up onto a high island, over its trap, then down through it
L("Comet Trail", "Up, across and down to the gate on the lowest island.",
  [island(30, 330, 260, 50, tip=40), R(330, 214, 12, 46, "rock"), E(336, 214, 6, 4, "rock"), R(20, 220, 10, 40, "rock"),
   island(342, 700, 220, 14, tip=0, steps=16), R(470, 220, 6, 12, "air"), R(700, 160, 10, 60, "rock"),
   island(560, 860, 290, 40, tip=50), R(852, 240, 8, 50, "rock"), R(562, 272, 8, 18, "rock"),
   island(150, 260, 120, 16, "rock", tip=14), island(760, 900, 150, 14, "rock", tip=10)],
  (60, 210), exit_at(820, 290), 20, 16, {"spring": 1, "freeze": 1, "dig": 1},
  [S("spring", 310, 259, 1), S("freeze", 473, 231, 1), S("dig", 640, 219, 1)],
  w=900, h=380, interval=30)

# 29 Ramp, stop, spring, freeze: bridge a stream, jump past the gate, turn the crowd back to it
F = 300
L("Night Watch", "The gate is easy to fly over, so make sure the crowd comes back for it.",
  [R(0, F, 200, 60), hill(20, 150, F, 4), R(200, F, 14, 60, "air"), R(200, 340, 14, 20, "rock"),
   R(214, F - 8, 30, 68), R(244, F - 2, 156, 62), hill(270, 350, F - 2, 2), R(0, 200, 8, 100, "rock"),
   R(400, 254, 160, 106, "rock"), E(480, 254, 80, 5, "rock"), R(400, 250, 160, 4, "air"),
   R(560, 254, 240, 106, "air"), R(560, 340, 240, 20, "rock"), island(600, 760, 220, 30, "rock", tip=30),
   island(100, 220, 120, 16, tip=12), island(560, 700, 80, 14, "rock", tip=14)],
  (40, 250), exit_at(407, 254), 25, 22, {"ramp": 1, "stop": 1, "spring": 1, "freeze": 1},
  [S("ramp", 195, F - 1, 1), S("stop", 180, F - 1, 1), S("spring", 382, F - 3, 1), S("freeze", 545, 253, 1),
   REL(180, F - 1, 900)],
  water=[W(200, F + 4, 14, 36), W(560, 300, 240, 40)], w=800, h=360, interval=25)

# 30 Finale: every Stardust lesson on one long road home
L("Homeward", "The last gate is far away, and every job you have will matter.",
  [island(20, 312, 140, 40, tip=50), R(20, 140, 292, 20), R(180, 140, 6, 12, "air"), hill(40, 160, 140, 3),
   R(300, 104, 12, 36, "rock"), E(306, 104, 6, 3, "rock"), R(10, 80, 10, 80, "rock"),
   R(312, 140, 208, 20, "rock"), R(450, 140, 40, 20), R(512, 104, 8, 36, "rock"), E(516, 104, 4, 3, "rock"),
   R(320, 205, 640, 195), R(312, 160, 8, 45, "rock"), hill(330, 440, 205, 3),
   E(560, 205, 34, 56), E(575, 160, 18, 16), P([(586, 205), (606, 205), (590, 172)]),
   R(640, 205, 14, 195, "air"), R(640, 380, 14, 20, "rock"),
   hill(660, 800, 205, 5), hill(800, 960, 205, 4), R(952, 150, 8, 55, "rock"),
   island(580, 740, 50, 16, "rock", tip=14), island(780, 900, 110, 14, tip=12), island(330, 420, 50, 10, "rock", tip=10)],
  (50, 100), exit_at(920, 205), 30, 28, {"freeze": 1, "spring": 1, "dig": 1, "stop": 1, "ramp": 1, "tunnel": 1},
  [S("freeze", 183, 151, 1), S("spring", 278, 139, 1), S("dig", 470, 139, 1), S("stop", 440, 139, 1),
   S("tunnel", 518, 204, 1), S("ramp", 635, 204, 1), REL(440, 139, 1600)],
  water=[W(640, 209, 14, 171)], w=960, h=400, interval=40)

level_count = len(levels)


def write():
    for old in glob.glob(os.path.join(OUT, "*.json")):
        os.remove(old)
    for i, lv in enumerate(levels, 1):
        slug = "".join(c if c.isalnum() else "-" for c in lv["name"].lower().replace("'", "")).strip("-")
        text = json.dumps(lv, indent=2) + "\n"
        assert text.isascii(), lv["name"]
        with open(os.path.join(OUT, f"{i:02d}-{slug}.json"), "w", newline="\n", encoding="ascii") as f:
            f.write(text)
    print(len(levels), "levels")


write()
