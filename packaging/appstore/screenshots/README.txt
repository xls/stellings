App Store screenshots, landscape, RGB PNG without alpha.

iphone-6.9  2868 x 1320  iPhone 6.9-inch display. App Store Connect scales these down for smaller iPhones.
ipad-13     2752 x 2064  iPad 13-inch display. App Store Connect scales these down for smaller iPads.

Upload the files in name order. The first three are the most visible in search results.

To capture them again, run the desktop build with these options (scale and safe area in physical pixels):
  STELLINGS_SCALE=3 STELLINGS_INSETS=186,0,186,63  desktop --size 2868x1320 --touch ...
  STELLINGS_SCALE=2 STELLINGS_INSETS=0,0,0,40      desktop --size 2752x2064 --touch ...
  1-bridge   --level 13 --screen solve:600:1.35:live
  2-crystal  --level 24 --screen solve:400:1.35:live
  3-stairs   --level 7 --screen solve:450:1.35:live
  4-won      --level 13 --screen won
  5-levels   --level 18 --screen levels   (with a save that has 17 levels cleared)
