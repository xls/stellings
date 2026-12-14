Ambient critters - one atlas page

ambient.png and ambient.json use the same TexturePacker-style format as assets/full. The game loads them
with Game::load_ambient. They are optional: without them the levels have no critters.

Animations (frame order matters, the game picks frames itself):
  worm    0 peek, 1 curious, 2 happy stretch, 3 startled
  bird    0 sitting, 1 wings up, 2 wings down, 3 startled
  snail   0 crawl, 1 crawl scrunched, 2 in its shell
  beetle  0 walk, 1 walk, 2 on its back
  firefly 0 wings up, 1 wings down
  heart, star, glow (glow is a generated soft white disc, tinted in the game)

Art: OpenAI Images API, model gpt-image-2.6-sunburst, size 1536x1024, background transparent.
Rebuild the page from the five sheets with: python tools/pack_ambient.py SHEET_DIR

Shared style suffix (STYLE) for every prompt:
  Cute clean 2D cartoon game sprite art, soft cel shading, bold dark brown outlines, saturated friendly
  colors, chibi proportions, big shiny eyes, consistent with a cozy platformer. Each pose clearly separated
  with lots of empty space between them, all same scale, side view facing right, no text, no labels, no
  ground, no shadows, no glow.
  (The worm sheet used the same suffix without "no glow.")

worm.png:
  Sprite sheet: a single row of 4 poses of the same tiny cute pink earthworm character poking up out of the
  ground (the body is cut off flat at the bottom where it leaves the soil). Pose 1: just peeking, only the
  top of the head and eyes. Pose 2: half out, looking left curiously. Pose 3: fully stretched up, looking
  right with a happy smile. Pose 4: startled with wide eyes, shrinking down. STYLE

bird.png:
  Sprite sheet: a single row of 4 poses of the same tiny round chubby bluebird with an orange belly and a
  tiny yellow beak. Pose 1: perched standing, wings folded, content. Pose 2: flying with wings raised high.
  Pose 3: flying with wings swept down. Pose 4: startled, feathers puffed, wings half open, small
  exclamation lines. STYLE

snail.png:
  Sprite sheet: a single row of 3 poses of the same tiny cute snail with a swirly golden-orange shell and a
  pale green soft body with two eye stalks. Pose 1: crawling stretched out, sleepy happy face. Pose 2:
  crawling slightly scrunched, eye stalks bent. Pose 3: hiding fully inside its shell, only the shell
  visible. STYLE

beetle.png:
  Sprite sheet: a single row of 3 poses of the same tiny round cute ladybug-like beetle with a glossy
  teal-green shell with gold spots and six short legs. Pose 1: walking, legs forward. Pose 2: walking, legs
  back. Pose 3: flipped upside down on its back, legs wiggling in the air, dizzy swirly eyes. STYLE

extras.png:
  Sprite sheet: a single row of 4 separate small game icons. Icon 1: a tiny cute firefly bug with a big
  glowing yellow-green tail, wings up. Icon 2: the same firefly with wings down. Icon 3: a small puffy pink
  heart. Icon 4: a small soft five-pointed golden star twinkle with rounded points. STYLE
