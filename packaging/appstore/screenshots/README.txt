App Store screenshots, landscape, RGB PNG without alpha. Five per set, upload in name order.

Pick the folder whose size the App Store Connect slot lists:

Slot in App Store Connect                Folder
iPhone 6.1" or 6.3" displays             iphone-6.3-2622x1206
iPhone 6.5" display                      iphone-6.5-2778x1284
iPhone 6.9" display                      iphone-6.9-2868x1320
Slot listing 2853 x 2007 / 2034 x 1398   iphone-fold-2853x2007 or iphone-fold-2034x1398
iPad 12.9" or 13" displays               ipad-13-2752x2064

Header art (5244 x 2950 and 3840 x 1646) is in ../header.

Each set shows different scenes, so no two device sizes share a screenshot. The file name
says the level, or the menu screen.

To capture again, run the desktop build with STELLINGS_SCALE (3 for iPhone, 2.5 for the
2034 x 1398 set, 2 for iPad), STELLINGS_INSETS=l,t,r,b in pixels, and
--size WxH --touch --quiet with one of:
  gameplay   --level N --screen solve:TICKS:1.35:live   (iPad: zoom 2.2; ticks 300 or 600)
  won        --level N --screen won
  intro      --level N --screen intro
  title      --screen title
  levels     --level 18 --screen levels   (with a save that has 17 levels cleared)
