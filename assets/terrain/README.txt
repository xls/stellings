Terrain textures

Tileable terrain textures, sampled in world space by the terrain shader
(crates/render/src/shaders.wgsl). The shells load every file below; a missing
file keeps the procedural look for that material.

File          Size      Use
soil.png      512x512   Soil, the main ground. Tiles on all four sides.
rock.png      512x512   Rock. Tiles on all four sides.
plank.png     512x512   Planks laid by ramp builders. Tiles on all four sides.
crystal.png   512x512   Crystal left by freezers. Tiles on all four sides.
grass.png     512x64    Grass cap strip on soil under open air. Tiles left to
                        right. Top row is the surface, transparent below.

Material textures must be square and share one size. Tile size, colour grade
and grass depth are constants at the top of the terrain texture section in
shaders.wgsl.

Source
Generated with the OpenAI Images API, model gpt-image-2.6-sunburst, 1024x1024
(grass: 1536x1024, transparent background). Post-processing: 2x box
downscale; soil, rock, plank and crystal reduced to a 256-colour palette;
grass cropped to its band (rows 444 to 635) and downscaled 3x. The wrap seams
were checked on 2x2 tiled previews and needed no fix.

Prompts

soil.png:
Seamless tileable square texture for a 2D side-view puzzle platformer. Cute,
clean cartoon style like a polished mobile game: hand-painted shapes with
soft cel shading, gentle highlights, and crisp dark brown outlines around
each shape. Flat orthographic view, the pattern fills the whole image edge to
edge, tiles seamlessly on all four sides. Even lighting, no vignette, no
border, no frame, no text, no characters, no perspective, no horizon. Medium
contrast and medium detail density so small characters drawn on top stay easy
to read. Subject: underground dirt cross-section. Warm caramel-brown packed
earth with soft mottled shading, scattered small rounded pebbles and a few
larger smooth stones in tan, ochre and grey-brown, each with a dark outline
and a soft top highlight, a few thin curly roots. Evenly distributed, no
large empty areas, no dominant single object.

rock.png:
Seamless tileable square texture for a 2D side-view puzzle platformer. Cute,
clean cartoon style like a polished mobile game: hand-painted shapes with
soft cel shading, gentle highlights, and crisp dark brown outlines around
each shape. Flat orthographic view, the pattern fills the whole image edge to
edge, tiles seamlessly on all four sides. Even lighting, no vignette, no
border, no frame, no text, no characters, no perspective, no horizon. Medium
contrast and medium detail density so small characters drawn on top stay easy
to read. Subject: solid indestructible stone wall. Cool blue-grey rounded
stone blocks and boulders of varied sizes fitted together like a cartoon
cobblestone cliff, each stone with a thick dark outline, soft rounded bevel
shading, a light top-left highlight and a few small cracks. Slate blue and
lavender-grey palette.

plank.png:
Seamless tileable square texture for a 2D side-view puzzle platformer. Cute,
clean cartoon style like a polished mobile game: hand-painted shapes with
soft cel shading, gentle highlights, and crisp dark brown outlines around
each shape. Flat orthographic view, the pattern fills the whole image edge to
edge, tiles seamlessly on all four sides. Even lighting, no vignette, no
border, no frame, no text, no characters, no perspective, no horizon. Medium
contrast and medium detail density so small characters drawn on top stay easy
to read. Subject: horizontal wooden planks. Golden honey-colored wooden
boards running horizontally, stacked in rows, board ends staggered like
brickwork, visible soft wood grain and a few knots, small round nail heads at
board ends, dark outlines between boards, warm soft highlights along the top
edge of each board.

crystal.png:
Seamless tileable square texture for a 2D side-view puzzle platformer. Cute,
clean cartoon style like a polished mobile game: hand-painted shapes with
soft cel shading, gentle highlights, and crisp dark outlines. Flat
orthographic side view. Even lighting, no text, no characters, no
perspective. The pattern fills the whole image edge to edge and tiles
seamlessly on all four sides, no border, no vignette. Subject: a solid block
of frozen ice crystal. Packed angular icy-blue crystal facets and shards of
varied sizes, light cyan and soft sky blue with white glints on facet edges,
slightly deeper blue in the gaps, dark navy outlines around each facet.
Medium contrast so small characters on top stay readable.

grass.png:
Game asset: a seamless horizontal grass edge band for the top surface of
ground in a 2D side-view platformer. Cute, clean cartoon style like a
polished mobile game: hand-painted shapes with soft cel shading, gentle
highlights, and crisp dark outlines. Flat orthographic side view. Even
lighting, no text, no characters, no perspective. The band spans the full
image width and is cut off by the left and right image borders with no end
caps, so it tiles seamlessly left to right. The band sits in the vertical
middle of the image. Its top edge is flat. Inside: dense short rounded grass
and clover leaves in medium leaf green with lighter green highlights near the
top, darker green toward the bottom. The bottom edge is a scalloped wavy line
of rounded leaf clumps and a few short hanging moss drips, outlined in dark
green. Everything above and below the band is fully transparent.
