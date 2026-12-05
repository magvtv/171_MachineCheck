//! Start-screen artwork. Plain ASCII on purpose: it renders the same on every
//! console, old Windows included.

pub const TITLE: [&str; 4] = [
    r" __  __            _     _              ___  _              _",
    r"|  \/  | __ _  __ | |_  (_) _ _   ___  / __|| |_   ___  __ | |__",
    r"| |\/| |/ _` |/ _|| ' \ | || ' \ / -_)| (__ | ' \ / -_)/ _|| / /",
    r"|_|  |_|\__,_|\__||_||_||_||_||_|\___| \___||_||_|\___|\__||_\_\",
];

/// A laptop under the magnifying glass. Columns before `SCENE_SPLIT` are the
/// laptop, the rest is the glass (drawn in the accent colour).
pub const SCENE: [&str; 9] = [
    r"  .----------------------------.                   ",
    r"  |  .----------------------.  |        _.--._     ",
    r"  |  | $ machinecheck       |  |      .'      '.   ",
    r"  |  |   [ok] cpu  [ok] ram |  |     /   .--.   \  ",
    r"  |  |   [!!] storage       |  |    |   ( () )   | ",
    r"  |  |   [xx] disk log      |  |     \   '--'   /  ",
    r"  |  '----------------------'  |      '.______.'\\ ",
    r"  '----------------------------'                \\",
    r" /______________________________\                \\",
];
pub const SCENE_SPLIT: usize = 34;

pub const AUTHOR: [&str; 5] = [
    r"   _          _",
    r"  /_\   _  _ | |_  _ __   _  _  __ _",
    r" / _ \ | || ||  _|| '  \ | || |/ _` |",
    r"/_/ \_\ \_,_| \__||_|_|_| \_,_|\__, |",
    r"                               |___/",
];
