App Store screenshots, landscape, RGB PNG without alpha. Five per set, upload in name order.

Pick the folder whose size the App Store Connect slot lists:

Slot in App Store Connect                Folder
iPhone 6.1" or 6.3" displays             iphone-6.3-2622x1206
iPhone 6.5" display                      iphone-6.5-2778x1284
iPhone 6.9" display                      iphone-6.9-2868x1320
Slot listing 2853 x 2007 / 2034 x 1398   iphone-fold-2853x2007 or iphone-fold-2034x1398
iPad 12.9" or 13" displays               ipad-13-2752x2064

Header art (5244 x 2950 and 3840 x 1646) is in ../header.

To capture again, run the desktop build with STELLINGS_SCALE (3 for iPhone, 2 for iPad),
STELLINGS_INSETS=l,t,r,b in pixels, --size WxH --touch and one of:
  1-bridge   --level 13 --screen solve:600:1.35:live
  2-crystal  --level 24 --screen solve:400:1.35:live
  3-stairs   --level 7 --screen solve:450:1.35:live
  4-won      --level 13 --screen won
  5-levels   --level 18 --screen levels   (with a save that has 17 levels cleared)
