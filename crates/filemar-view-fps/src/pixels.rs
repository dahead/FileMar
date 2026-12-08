//! The world's pixel art as letters, one per pixel (the letters' colors are in `art`, `.` is see-through): the
//! file classes' 16-pixel sprites, the weapons the player holds (seen from behind) and the tag marker.

use super::art::SPRITE;

/// A document's sprite.
pub(super) const DOCUMENT: [&str; SPRITE] = [
    "..##########....",
    "..#wwwwwwww##...",
    "..#wkkkkkkw#w#..",
    "..#wwwwwwww####.",
    "..#wkkkkkkkkkw#.",
    "..#wwwwwwwwwww#.",
    "..#wkkkkkkkkkw#.",
    "..#wwwwwwwwwww#.",
    "..#wkkkkkkkkkw#.",
    "..#wwwwwwwwwww#.",
    "..#wkkkkkkwwww#.",
    "..#wwwwwwwwwww#.",
    "..#############.",
    "......#ss#......",
    "....########....",
    "....########....",
];

/// A code file's.
pub(super) const CODE: [&str; SPRITE] = [
    "................",
    ".##############.",
    ".#zzzzzzzzzzzz#.",
    ".#zggzgggzzzzz#.",
    ".#zzzggggggzzz#.",
    ".#zgggzzzzzzzz#.",
    ".#zzzzggggzzzz#.",
    ".#zgggggzzzzzz#.",
    ".#zzzzzzzzzzgz#.",
    ".##############.",
    "......#ss#......",
    "......#ss#......",
    "....########....",
    "...#ssssssss#...",
    "...##########...",
    "................",
];

/// An image's.
pub(super) const IMAGE: [&str; SPRITE] = [
    ".##############.",
    ".#ffffffffffff#.",
    ".#fbbbbbbbyybf#.",
    ".#fbbbbbbbyybf#.",
    ".#fbbbbbbbbbbf#.",
    ".#fbbbggbbbbbf#.",
    ".#fbbggggbbggf#.",
    ".#fggggggggggf#.",
    ".#flllgggglllf#.",
    ".#ffffffffffff#.",
    ".##############.",
    "...#N#....#N#...",
    "...#N#....#N#...",
    "..#N#......#N#..",
    "..#N#......#N#..",
    ".##N#......#N##.",
];

/// An audio file's.
pub(super) const AUDIO: [&str; SPRITE] = [
    "...##########...",
    "...#NNNNNNNN#...",
    "...#NnnnnnnN#...",
    "...#Nn#zz#nN#...",
    "...#N#zSSz#N#...",
    "...#N#zSSz#N#...",
    "...#Nn#zz#nN#...",
    "...#NnnnnnnN#...",
    "...#Nn####nN#...",
    "...#N#zzzz#N#...",
    "...#N#zSSz#N#...",
    "...#N#zSSz#N#...",
    "...#N#zzzz#N#...",
    "...#Nn####nN#...",
    "...#NNNNNNNN#...",
    "...##########...",
];

/// A video's.
pub(super) const VIDEO: [&str; SPRITE] = [
    "....#......#....",
    ".....#....#.....",
    "......#..#......",
    ".##############.",
    ".#mmmmmmmmmmmm#.",
    ".#m#########mm#.",
    ".#m#ckckcckmMm#.",
    ".#m#kcckkckmrm#.",
    ".#m#ckkcckcmMm#.",
    ".#m#kckckkcmMm#.",
    ".#m#########mm#.",
    ".#mmmmmmmmmmmm#.",
    ".##############.",
    "...##......##...",
    "...##......##...",
    "................",
];

/// An archive's.
pub(super) const ARCHIVE: [&str; SPRITE] = [
    "################",
    "#nnnnnnnnnnnnnn#",
    "#n#nnnnnnnnnn#n#",
    "#nn#nnnnnnnn#nn#",
    "#nnn#nnnnnn#nnn#",
    "#NNNN#NNNN#NNNN#",
    "#nnnnn#nn#nnnnn#",
    "#nnnnnn##nnnnnn#",
    "#nnnnnn##nnnnnn#",
    "#nnnnn#nn#nnnnn#",
    "#NNNN#NNNN#NNNN#",
    "#nnn#nnnnnn#nnn#",
    "#nn#nnnnnnnn#nn#",
    "#n#nnnnnnnnnn#n#",
    "#nnnnnnnnnnnnnn#",
    "################",
];

/// A program's.
pub(super) const BINARY: [&str; SPRITE] = [
    "................",
    "...s.s.s.s.s....",
    "..##########....",
    "s.#zzzzzzzz#.s..",
    "..#zSSSSSSz#....",
    "s.#zSccccSz#.s..",
    "..#zSczzcSz#....",
    "s.#zSczzcSz#.s..",
    "..#zSccccSz#....",
    "s.#zSSSSSSz#.s..",
    "..#zzzzzzzz#....",
    "..##########....",
    "...s.s.s.s.s....",
    "......#ss#......",
    "....########....",
    "....#SSSSSS#....",
];

/// The sprite of every other file.
pub(super) const OTHER: [&str; SPRITE] = [
    "....########....",
    "...#NnnnnnnN#...",
    "..#Nnnnnnnnnn#..",
    "..#ssssssssss#..",
    "..#NnnnnnnnnN#..",
    "..#Nnnnnnnnnn#..",
    "..#Nnnnnnnnnn#..",
    "..#ssssssssss#..",
    "..#NnnnnnnnnN#..",
    "..#Nnnnnnnnnn#..",
    "..#Nnnnnnnnnn#..",
    "..#ssssssssss#..",
    "..#NnnnnnnnnN#..",
    "..#Nnnnnnnnnn#..",
    "...#NnnnnnnN#...",
    "....########....",
];

/// The hand, seen from behind: a glove pointing ahead with an accent cuff.
pub(super) const HAND: [&str; 16] = [
    "..........##............",
    ".........#ww#...........",
    ".........#ww#...........",
    ".........#ww#...........",
    ".........#ww#.##........",
    ".........#ww##ww##......",
    "......##.#wwwwwwwww#....",
    ".....#ww##wwwwwwwww#....",
    ".....#wwwwwwwwwwwwk#....",
    "......#wwwwwwwwwwwk#....",
    "......#wwwwwwwwwwkk#....",
    ".......#wwwwwwwwkk#.....",
    ".......#aaaaaaaaaa#.....",
    ".......#SSSSSSSSSS#.....",
    ".......#SmmmmmmmmS#.....",
    ".......#SSSSSSSSSS#.....",
];

/// The beam gun, seen from behind: a long barrel with glowing coils and an accent stripe.
pub(super) const BEAM: [&str; 16] = [
    "...........##...........",
    "..........#cc#..........",
    "..........#hc#..........",
    ".........#mccm#.........",
    ".........#MmmM#.........",
    "........#cMMMMc#........",
    "........#mMMMMm#........",
    ".......#cMMMMMMc#.......",
    ".......#mMMMMMMm#.......",
    "......#cMMMMMMMMc#......",
    "......#mMMaaaaMMm#......",
    ".....#MMMMMMMMMMMM#.....",
    ".....#mmmmmmmmmmmm#.....",
    "......#SSSSSSSSSS#......",
    "......#SmmmmmmmmS#......",
    ".......#SSSSSSSS#.......",
];

/// The grabber, seen from behind: two orange prongs around a glowing core.
pub(super) const GRABBER: [&str; 16] = [
    "....##..........##......",
    "...#oo#........#oo#.....",
    "....#oo#......#oo#......",
    ".....#oo#.##.#oo#.......",
    "......#oo#cc#oo#........",
    ".......#oMchMo#.........",
    "......#MMMccMMM#........",
    ".....#mMMMMMMMMm#.......",
    ".....#mMMaaaaMMm#.......",
    ".....#mMMMMMMMMm#.......",
    "......#mmmmmmmm#........",
    "......#SSSSSSSS#........",
    "......#SmmmmmmS#........",
    "......#SSSSSSSS#........",
    ".......#SmmmmS#.........",
    ".......#SSSSSS#.........",
];

/// The selector, seen from behind: a boxy label gun with a lens on top and an accent stripe.
pub(super) const TAGGER: [&str; 16] = [
    "..........####..........",
    ".........#cccc#.........",
    ".........#chcc#.........",
    "........##cccc##........",
    ".......#mmmmmmmm#.......",
    "......#mMMMMMMMMm#......",
    ".....#mMMaaaaaaMMm#.....",
    ".....#mMMMMMMMMMMm#.....",
    ".....#mMMMMMMMMMMm#.....",
    ".....#mmmmmmmmmmmm#.....",
    "......#SSSSSSSSSS#......",
    "......#SmmmmmmmmS#......",
    ".......#SSSSSSSS#.......",
    ".......#SmmmmmmS#.......",
    "........#SSSSSS#........",
    "........#SSSSSS#........",
];

/// The tag marker floating above a selected item.
pub(super) const MARKER: [&str; 8] =
    ["...##...", "..#aa#..", ".#aaaa#.", "#aaaaaa#", ".#aaaa#.", "..#aa#..", "...##...", "........"];
