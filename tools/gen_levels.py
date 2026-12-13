import json, sys, os
OUT = sys.argv[1]

def R(x, y, w, h, m="soil"): return {"kind": "rect", "x": x, "y": y, "w": w, "h": h, "material": m}
def E(cx, cy, rx, ry, m="soil"): return {"kind": "ellipse", "cx": cx, "cy": cy, "rx": rx, "ry": ry, "material": m}
def P(pts, m="soil"): return {"kind": "poly", "points": [list(p) for p in pts], "material": m}
def W(x, y, w, h): return {"x": x, "y": y, "w": w, "h": h}
def exit_at(x, ground): return {"x": x - 8, "y": ground - 14, "w": 16, "h": 14}
def S(job, x, y, tol=2, dir=None, after=None):
    d = {"job": job, "x": x, "y": y, "tol": tol}
    if dir is not None: d["dir"] = dir
    if after is not None: d["after"] = after
    return d

levels = []
def L(name, hint, shapes, spawn, exit, count, quota, jobs, solution, water=(), w=480, h=270, interval=40, spawn_dir=1):
    levels.append({"name": name, "hint": hint, "width": w, "height": h, "spawn": list(spawn), "spawn_dir": spawn_dir,
                   "exit": exit, "walker_count": count, "quota": quota, "spawn_interval": interval,
                   "jobs": jobs, "shapes": shapes, "water": list(water), "solution": solution})

G = 230  # common ground line

# 1 First Steps: dig through the shelf
L("First Steps", "Pick the Digger, then click a walker on the shelf.",
  [R(0, 200, 480, 70), R(240, 197, 30, 3), R(20, 140, 280, 16), R(130, 152, 50, 4, "rock"),
   R(8, 90, 12, 66, "rock"), R(300, 90, 12, 66, "rock")],
  (60, 110), exit_at(430, 200), 10, 7, {"dig": 3}, [S("dig", 210, 139)])

# 2 Hold Up: a stopper keeps the crowd from the lake
L("Hold Up", "A Stopper turns everyone who walks into it.",
  [R(0, G, 400, 40), R(400, 258, 80, 12, "rock"), R(0, 150, 14, 80, "rock")],
  (240, 190), exit_at(50, G), 10, 9, {"stop": 2}, [S("stop", 370, G - 1)],
  water=[W(400, 236, 80, 22)])

# 3 Two Floors: dig twice
L("Two Floors", "Diggers stop when they break through. Dig again below.",
  [R(0, G, 480, 40), R(60, 100, 300, 16), R(120, 160, 300, 16), R(48, 50, 12, 66, "rock"), R(360, 50, 12, 66, "rock"),
   R(420, 120, 12, 56, "rock")],
  (100, 70), exit_at(440, G), 12, 9, {"dig": 4}, [S("dig", 200, 99), S("dig", 260, 159)])

# 4 Over the Wall: ramp intro
L("Over the Wall", "A Ramp builder lays planks that climb up and over.",
  [R(0, G, 480, 40), R(300, 220, 24, 10, "rock"), R(0, 150, 14, 80, "rock")],
  (100, 190), exit_at(430, G), 10, 9, {"ramp": 2}, [S("ramp", 274, G - 1, dir=1)])

# 5 Leap of Faith: gliders down a big drop
L("Leap of Faith", "Gliders open a leaf cape and float down safely.",
  [R(0, 90, 200, 180), R(0, G + 20, 480, 20, "rock")],
  (60, 60), exit_at(400, G + 20), 10, 6, {"glide": 7},
  [S("glide", 60, 89, tol=3) for _ in range(7)], interval=50)

# 6 Hill Tunnel: tunnel through a big hill
L("Under the Hill", "Tunnelers drill straight through soil.",
  [R(0, G, 480, 40), E(240, G, 90, 80), R(0, 150, 14, 80, "rock")],
  (60, 190), exit_at(430, G), 10, 9, {"tunnel": 2}, [S("tunnel", 152, G - 1, dir=1, tol=3)])

# 7 Spring Fever: spring over a rock wall
L("Spring Fever", "Spring pads launch walkers high into the air.",
  [R(0, G, 480, 40), R(260, 185, 14, 45, "rock"), R(0, 150, 14, 80, "rock")],
  (60, 190), exit_at(430, G), 10, 8, {"spring": 2}, [S("spring", 228, G - 1, dir=1)])

# 8 Cold Feet: freeze into a pit to bridge it
L("Cold Feet", "A Freezer turns into a crystal block others can walk over.",
  [R(0, G, 480, 40), R(220, G, 6, 10, "air"), R(216, G + 10, 14, 4, "rock"), R(0, 150, 14, 80, "rock")],
  (80, 190), exit_at(430, G), 10, 8, {"freeze": 2}, [S("freeze", 222, G + 9, tol=3)])

# 9 Cliffhanger: climbers
L("Cliffhanger", "Climbers scale walls that block everyone else.",
  [R(0, G, 480, 40), R(260, 150, 220, 80, "rock"), R(0, 150, 14, 80, "rock")],
  (80, 190), exit_at(430, 150), 10, 6, {"climb": 7},
  [S("climb", 80, G - 1, tol=3) for _ in range(7)], interval=50)

# 10 The Moat: ramp across water
L("The Moat", "Planks can bridge water too.",
  [R(0, G, 200, 40), R(222, G, 258, 40), R(200, 258, 22, 12, "rock"), R(0, 150, 14, 80, "rock")],
  (70, 190), exit_at(420, G), 12, 10, {"ramp": 2, "stop": 1},
  [S("ramp", 196, G - 1, dir=1), S("stop", 150, G - 1, dir=1, tol=3), {"release": True, "x": 150, "y": G - 1, "tol": 3, "after": 600}],
  water=[W(200, 236, 22, 22)])

# 11 Stairway: two ramps chained to a high shelf
L("Stairway", "One ramp is not enough. Build another from the top of the first.",
  [R(0, G, 480, 40), R(320, 205, 160, 25, "rock"), R(0, 150, 14, 80, "rock")],
  (60, 190), exit_at(440, 205), 10, 8, {"ramp": 3},
  [S("ramp", 270, G - 1, dir=1), S("ramp", 296, G - 13, dir=1, tol=3)])

# 12 Gatekeeper: freezer as a permanent wall at a cliff
L("Gatekeeper", "A crystal block never moves. It turns walkers like a wall.",
  [R(0, G, 330, 40), R(330, 262, 150, 8, "rock"), R(0, 150, 14, 80, "rock"), R(150, 120, 200, 12, "rock")],
  (200, 190), exit_at(40, G), 10, 8, {"freeze": 1}, [S("freeze", 318, G - 1, dir=1)],
  water=[W(330, 240, 150, 22)])

# 13 Mine Shaft: dig then tunnel
L("Mine Shaft", "Dig down, then drill sideways to the hidden chamber.",
  [R(0, 120, 480, 150), R(260, 175, 200, 45, "air"), R(0, 220, 480, 50, "rock"), R(30, 60, 12, 60, "rock"),
   R(240, 60, 12, 60, "rock")],
  (100, 90), exit_at(420, 220), 10, 8, {"dig": 2, "tunnel": 2},
  [S("dig", 200, 119, dir=1), S("tunnel", 200, 219, tol=6)])

# 14 Rock Bottom: find the soft spot
L("Rock Bottom", "Rock cannot be dug. Look for the soft patch.",
  [R(0, G, 480, 40), R(40, 165, 340, 20, "rock"), R(250, 165, 26, 20, "soil"), R(28, 115, 12, 70, "rock"),
   R(380, 115, 12, 70, "rock")],
  (90, 135), exit_at(430, G), 10, 8, {"dig": 3}, [S("dig", 263, 164, tol=2)])

# 15 Double Spring: two walls, two pads
L("Double Bounce", "Two walls, two pads.",
  [R(0, G, 480, 40), R(150, 190, 12, 40, "rock"), R(320, 190, 12, 40, "rock"), R(0, 150, 14, 80, "rock")],
  (50, 190), exit_at(440, G), 10, 8, {"spring": 3},
  [S("spring", 118, G - 1, dir=1), S("spring", 288, G - 1, dir=1, tol=3)])

# 16 Floating Isles: ellipse islands and gliders
L("Floating Isles", "Glide from island to island.",
  [E(80, 110, 60, 18), E(195, 160, 55, 14), E(315, 215, 65, 16), R(0, 262, 480, 8, "rock")],
  (60, 70), exit_at(330, 200), 10, 6, {"glide": 8},
  [S("glide", 60, 91, tol=4) for _ in range(8)], water=[W(0, 240, 480, 22)], interval=55)

# 17 Hold Everything: stoppers hold the crowd while a ramp goes up
L("Hold Everything", "Keep the crowd safe while the builder works.",
  [R(0, G, 480, 40), R(296, 218, 184, 12, "rock"), R(0, 150, 14, 80, "rock")],
  (150, 190), exit_at(440, 218), 12, 9, {"stop": 2, "ramp": 2},
  [S("ramp", 270, G - 1, dir=1), S("stop", 240, G - 1, dir=1, tol=3), {"release": True, "x": 240, "y": G - 1, "tol": 3, "after": 520}],
  interval=30)

# 18 Crystal Cave: tunnel through a crystal ring
L("Crystal Cave", "Crystal can be drilled too.",
  [R(0, G, 480, 40), E(260, 200, 70, 50, "rock"), E(260, 200, 55, 38, "air"), R(190, 185, 16, 45, "air"),
   R(194, 186, 12, 44, "soil"), R(318, 186, 12, 44, "soil"), R(205, 186, 113, 44, "air"), R(0, 150, 14, 80, "rock")],
  (80, 190), exit_at(430, G), 10, 8, {"tunnel": 3},
  [S("tunnel", 192, G - 1, dir=1, tol=3), S("tunnel", 316, G - 1, dir=1, tol=4)])

# 19 Long Haul: wide level, several tools
L("Long Haul", "A long way home. Plan ahead.",
  [R(0, 300, 640, 60), R(0, 240, 260, 20), R(240, 180, 20, 80, "rock"), R(360, 260, 20, 40, "rock"),
   R(0, 160, 14, 80, "rock")],
  (60, 200), exit_at(600, 300), 12, 9, {"dig": 2, "ramp": 2, "spring": 1, "stop": 1},
  [S("dig", 200, 239, dir=1), S("spring", 330, 299, dir=1, tol=3)], w=640, h=360)

# 20 Starfall: drop from the sky, climb out of a pit
L("Starfall", "Everyone needs a cape, and some need to climb.",
  [R(0, 70, 120, 14), R(0, G, 480, 40), R(330, 190, 150, 40, "rock"), R(108, 30, 12, 40, "rock")],
  (40, 50), exit_at(440, 190), 10, 6, {"glide": 7, "climb": 7},
  [x for _ in range(7) for x in (S("glide", 40, 69, tol=3), S("climb", 40, 69, tol=3))], interval=60)

# 21 Grand Finale
L("Grand Finale", "Everything you have learned.",
  [R(0, 160, 200, 16), R(0, G, 300, 40), R(300, 262, 180, 8, "rock"), R(316, 218, 164, 44, "soil"),
   R(380, 150, 16, 64, "soil"), R(186, 120, 14, 56, "rock"), R(0, 80, 12, 96, "rock")],
  (60, 130), exit_at(440, 218), 14, 10, {"dig": 2, "ramp": 2, "stop": 1, "spring": 1, "glide": 2, "climb": 2, "tunnel": 2, "freeze": 1},
  [S("dig", 150, 159, dir=1), S("ramp", 292, G - 1, dir=1, tol=3), S("stop", 250, G - 1, dir=1, tol=3),
   {"release": True, "x": 250, "y": G - 1, "tol": 3, "after": 700}, S("tunnel", 376, 217, dir=1, tol=4)],
  water=[W(300, 240, 16, 22)])

names = []
for i, lv in enumerate(levels, 1):
    slug = lv["name"].lower().replace(" ", "-")
    fn = f"{i:02d}-{slug}.json"
    with open(os.path.join(OUT, fn), "w", newline="\n") as f:
        json.dump(lv, f, indent=2)
        f.write("\n")
    names.append(fn)
print(len(names), "levels")
