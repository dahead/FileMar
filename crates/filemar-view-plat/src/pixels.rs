//! The view's own pixel art as letters, one per pixel (`.` is see-through, the colors are in `art::color`): the
//! character (a small teal round courier with an antenna whose bulb takes the accent color) as a body and leg
//! poses, its backpack, the search dog and the critter of the cleanup mode. Drawn facing right.

/// The body, 16 wide, without legs (rows 0 to 12 of a frame).
pub(super) const BODY: [&str; 13] = [
    "........#.......",
    ".......#a#......",
    "........#.......",
    "........#.......",
    ".....#######....",
    "....#lllbbbb#...",
    "...#llbbbbbbb#..",
    "...#lbbbwwbww#..",
    "...#bbbbwkbwk#..",
    "...#bbbbbbbbb#..",
    "...#bbbbbbmmb#..",
    "...#Bbbbbbbbb#..",
    "....#BBBBBBB#...",
];

/// The eyes' two rows closed (a blink, and the pose of interacting).
pub(super) const BLINK: [&str; 2] = ["...#lbbbbbbbb#..", "...#bbbbkkbkk#.."];

/// Leg poses (rows 13 to 15): standing, striding, passing, in the air.
pub(super) const STAND: [&str; 3] = [".....#f#..#f#...", "....#ff#..#ff#..", "....####..####.."];
pub(super) const STRIDE: [&str; 3] = ["....#f#....#f#..", "...#ff#.....#ff#", "...###......###."];
pub(super) const PASS: [&str; 3] = [".......#f#......", "......#ff#......", "......####......"];
pub(super) const AIR: [&str; 3] = [".....#f#..#f#...", ".....#f#..#f#...", "....##....##...."];

/// The backpack, worn on the back while files are carried.
pub(super) const PACK: [&str; 7] = [".###.", "#pPp#", "#ppp#", "#pPp#", "#ppp#", "#PPP#", ".###."];

/// A critter of the cleanup mode; `c` takes the color of its problem.
pub(super) const CRITTER: [&str; 11] = [
    "......####......",
    "....##cccc##....",
    "...#cccccccc#...",
    "..#cchccccccc#..",
    "..#ccwwccwwcc#..",
    "..#ccwkccwkcc#..",
    "..#cccccccccc#..",
    "..#ccccmmcccc#..",
    "...#cccccccc#...",
    "....#c#cc#c#....",
    "....##.##.##....",
];

/// The search dog sitting, and running with its legs stretched and together.
pub(super) const DOG_SIT: [&str; 11] = [
    ".......##.##....",
    "......#PP#pp#...",
    "......#PPpkpp##.",
    "......#PPppppkk#",
    ".......#pppww##.",
    "......#mmmmm#...",
    "##...#pppwww#...",
    "#p#.#ppppwww#...",
    "#pp##ppPppp#....",
    ".#ppppPPpp#p#...",
    "..##########....",
];
pub(super) const DOG_LEAP: [&str; 11] = [
    ".........##.##..",
    "#.......#PP#pp#.",
    "p#......#PPpkpp#",
    "#p#.....#PPpppk#",
    ".#p######mppww#.",
    "..#pppppppmm##..",
    "..#pppppppww#...",
    ".#ppp####ppp#...",
    "#PP##...#P##P#..",
    "###......##.##..",
    "................",
];
pub(super) const DOG_PASS: [&str; 11] = [
    "................",
    ".........##.##..",
    "..#.....#PP#pp#.",
    ".#p#....#PPpkpp#",
    ".#p#....#PPpppk#",
    "..#p#####mppww#.",
    "..#pppppppmm##..",
    "..#pppppppww#...",
    "...#ppp##ppp#...",
    "....#PP#PP#.....",
    "....##.###......",
];
