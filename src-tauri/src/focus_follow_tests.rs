//! Part of focus.rs: its follow tests (moved here unchanged).

use super::*;
fn p(pid: u32, parent: u32, path: &str) -> Proc { Proc { pid, parent, path: Some(path.into()) } }
#[test]
fn follows_the_game_not_programs_already_running() {
    let before = vec![p(10, 1, r"C:\Program Files\Discord\discord.exe"), p(11, 1, r"C:\Steam\steam.exe"), p(12, 1, r"C:\EAC\eac.exe")];
    // a Steam game: no process of its own known, its folder known
    let mut f = Follow::new(None, Some(std::path::Path::new(r"C:\Steam\steamapps\common\Game")), &before, 99);
    let mut now = before.clone();
    assert!(!f.step(&now, Some(10)));                                    // Discord in front: not the game
    now.push(p(20, 11, r"C:\Steam\steamapps\common\Game\game.exe"));
    assert!(f.step(&now, Some(20)));
    now.push(p(21, 20, r"C:\Steam\steamapps\common\Game\crashhandler.exe"));
    assert!(f.step(&now, Some(12)));                                     // the anti-cheat in front: not followed
    now.retain(|x| x.pid != 20 && x.pid != 21);
    assert!(!f.step(&now, None));                                        // ended (Steam, EAC, Discord still running)
    // (a folder with a similar name doesn't count)
    let mut g = Follow::new(None, Some(std::path::Path::new(r"C:\Games\Foo")), &[], 99);
    assert!(!g.step(&[p(5, 1, r"C:\Games\Foobar\x.exe")], None));
}
#[test]
fn a_helper_restarting_while_the_game_runs_is_not_the_game() {
    // the touchpad helper was running; it starts again (new process) when the
    // game changes the screen mode, and comes to the front for a moment
    let before = vec![p(10, 1, r"C:\Program Files\Synaptics\SynTP\SynTPEnh.exe")];
    let mut f = Follow::new(None, Some(std::path::Path::new(r"D:\SteamLibrary\steamapps\common\Ambidextro")), &before, 99);
    let mut now = vec![p(40, 1, r"C:\Program Files\Synaptics\SynTP\SynTPEnh.exe"),
                       p(20, 11, r"D:\SteamLibrary\steamapps\common\Ambidextro\Ambidextro.exe")];
    assert!(f.step(&now, Some(20)));                                    // the game runs, in front
    assert!(f.step(&now, Some(40)));                                    // the helper in front for a moment
    now.retain(|x| x.pid != 20);
    assert!(!f.step(&now, Some(40)));                                   // closed: the helper doesn't keep it
    // a program in Windows' own folder isn't the game either
    let mut g = Follow::new(None, Some(std::path::Path::new(r"D:\Games\X")), &[], 99);
    assert!(!g.step(&[p(50, 1, r"C:\Windows\System32\dwm.exe")], Some(50)));
}
#[test]
fn follows_a_launchers_children() {
    let before = vec![p(10, 1, r"C:\x\discord.exe")];
    let mut f = Follow::new(Some(30), None, &before, 99);
    let mut now = before.clone();
    now.push(p(30, 99, r"C:\RPCS3\rpcs3.exe"));
    assert!(f.step(&now, None));
    now.push(p(31, 30, r"C:\RPCS3\helper.exe"));
    now.retain(|x| x.pid != 30);
    assert!(f.step(&now, None));                                         // its child still runs
    now.retain(|x| x.pid != 31);
    assert!(!f.step(&now, Some(10)));
}
