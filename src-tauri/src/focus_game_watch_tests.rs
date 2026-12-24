//! Part of focus.rs: its game watch tests (moved here unchanged).

use super::*;
use std::time::Duration;
const OWN: u32 = 99;
fn p(pid: u32, parent: u32, path: &str) -> Proc { Proc { pid, parent, path: Some(path.into()) } }
fn shell(pid: u32) -> bool { pid == 5 }   // (Windows' own: explorer)
/// The game's window: the first of its processes that has one (`windows`).
fn win_of(windows: &[(u32, isize)]) -> impl Fn(&[u32]) -> isize + '_ {
    move |pids: &[u32]| windows.iter().find(|w| pids.contains(&w.0)).map(|w| w.1).unwrap_or(0)
}
fn s(secs: u64) -> Duration { Duration::from_secs(secs) }
fn before() -> Vec<Proc> {
    vec![p(5, 1, r"C:\Windows\explorer.exe"), p(10, 1, r"C:\Steam\steam.exe"),
         p(11, 10, r"C:\Steam\bin\cef\steamwebhelper.exe"), p(12, 1, r"C:\Program Files\Synaptics\SynTP\SynTPEnh.exe"),
         p(13, 1, r"C:\Discord\Discord.exe"), p(OWN, 5, r"C:\MaXMB\MaXMB.exe")]
}
fn steam_game() -> GameWatch {
    GameWatch::new(Follow::new(None, Some(std::path::Path::new(r"D:\SteamLibrary\steamapps\common\Ambidextro")), &before(), OWN), OWN)
}

#[test]
fn a_steam_game_from_start_to_end() {
    let mut g = steam_game();
    let mut now = before();
    let none: Vec<(u32, isize)> = vec![];
    // Steam starting it: nothing of the game yet, Steam's window in front
    let l = g.look(&now, Some(11), s(2), shell, win_of(&none));
    assert_eq!(l.step, Step::Wait); assert!(!l.hide_page);
    // the game's program runs (no window yet), the app still in front: the page stays
    now.push(p(20, 10, r"D:\SteamLibrary\steamapps\common\Ambidextro\Ambidextro.exe"));
    let l = g.look(&now, Some(OWN), s(4), shell, win_of(&none));
    assert_eq!(l.step, Step::Wait); assert!(!l.hide_page); assert_eq!(l.hand_to, None);
    // its window opens while the touchpad helper (started again) has the focus: given the focus
    now.retain(|x| x.pid != 12); now.push(p(40, 1, r"C:\Program Files\Synaptics\SynTP\SynTPEnh.exe"));
    let w = vec![(20, 777)];
    let l = g.look(&now, Some(40), s(6), shell, win_of(&w));
    assert_eq!(l.step, Step::Wait); assert_eq!(l.hand_to, Some(777)); assert!(!l.hide_page);
    // playing: the game in front: the page is hidden now, once
    let l = g.look(&now, Some(20), s(8), shell, win_of(&w));
    assert_eq!(l.step, Step::Wait); assert!(l.hide_page);
    for t in [10, 12] {
        let l = g.look(&now, Some(20), s(t), shell, win_of(&w));
        assert_eq!(l.step, Step::Wait); assert_eq!(l.hand_to, None); assert!(!l.hide_page);
    }
    // the player checks Discord for a moment: the game is still followed, its window not taken back
    let l = g.look(&now, Some(13), s(14), shell, win_of(&w));
    assert_eq!(l.step, Step::Wait); assert_eq!(l.hand_to, None);
    // the game is closed (Steam, its helper and Discord keep running)
    now.retain(|x| x.pid != 20);
    let l = g.look(&now, Some(11), s(16), shell, win_of(&none));
    assert_eq!(l.step, Step::Wait);                                  // one look without it
    let l = g.look(&now, Some(11), s(18), shell, win_of(&none));
    assert_eq!(l.step, Step::Ended);                                 // two: ended
}

#[test]
fn back_in_the_app_with_the_game_still_open_in_another_window() {
    let mut g = steam_game();
    let mut now = before();
    now.push(p(20, 10, r"D:\SteamLibrary\steamapps\common\Ambidextro\Ambidextro.exe"));
    let w = vec![(20, 777)];
    assert_eq!(g.look(&now, Some(20), s(3), shell, win_of(&w)).step, Step::Wait);
    assert_eq!(g.look(&now, Some(20), s(9), shell, win_of(&w)).step, Step::Wait);
    // Alt+Tab to the app: after two looks with the app in front, game mode ends
    assert_eq!(g.look(&now, Some(OWN), s(11), shell, win_of(&w)).step, Step::Wait);
    let l = g.look(&now, Some(OWN), s(12), shell, win_of(&w));
    assert_eq!(l.step, Step::Back(vec!["Ambidextro.exe".into()]));
    assert_eq!(l.hand_to, None);                                     // (the game isn't handed the focus back)
}

#[test]
fn the_app_in_front_while_the_game_loads_isnt_coming_back() {
    // a slow game: its program runs for a while before its window shows, the
    // app (black) still in front: game mode stays
    let mut g = steam_game();
    let mut now = before();
    now.push(p(20, 10, r"D:\SteamLibrary\steamapps\common\Ambidextro\Ambidextro.exe"));
    let none: Vec<(u32, isize)> = vec![];
    for t in [2, 3, 5, 6, 8, 9, 11] {
        assert_eq!(g.look(&now, Some(OWN), s(t), shell, win_of(&none)).step, Step::Wait);
    }
    // then its window shows (it takes the focus itself): nothing to hand over
    let w = vec![(20, 777)];
    let l = g.look(&now, Some(20), s(12), shell, win_of(&w));
    assert_eq!(l.step, Step::Wait); assert_eq!(l.hand_to, None);
}

#[test]
fn a_local_game_starting_with_the_app_still_in_front() {
    // (a game or PS3 game started directly: its process runs at once, while the
    // app still has the front: the page isn't hidden then (that would give the
    // window the focus and end game mode before the game began); once the
    // game's window is in front, it is)
    let mut g = GameWatch::new(Follow::new(Some(30), Some(std::path::Path::new(r"C:\RPCS3")), &before(), OWN), OWN);
    let mut now = before();
    now.push(p(30, OWN, r"C:\RPCS3\rpcs3.exe"));
    let none: Vec<(u32, isize)> = vec![];
    for t in [2, 3, 5] {
        let l = g.look(&now, Some(OWN), s(t), shell, win_of(&none));
        assert_eq!(l.step, Step::Wait); assert!(!l.hide_page);
    }
    // its window opens behind the app's focus: handed the focus (the page waits)
    let l = g.look(&now, Some(OWN), s(6), shell, win_of(&[(30, 4)]));
    assert_eq!(l.hand_to, Some(4)); assert!(!l.hide_page); assert_eq!(l.step, Step::Wait);
    // the game in front: the page is hidden
    let l = g.look(&now, Some(30), s(8), shell, win_of(&[(30, 4)]));
    assert!(l.hide_page); assert_eq!(l.step, Step::Wait);
    // playing on: game mode stays
    for t in [9, 11, 12, 14] { assert_eq!(g.look(&now, Some(30), s(t), shell, win_of(&[(30, 4)])).step, Step::Wait); }
}

#[test]
fn a_slow_pc_steam_game_with_the_app_in_front_while_it_loads() {
    let mut g = steam_game();
    let mut now = before();
    let none: Vec<(u32, isize)> = vec![];
    // Steam's launching box in front, the game's program starts
    assert_eq!(g.look(&now, Some(11), s(2), shell, win_of(&none)).step, Step::Wait);
    now.push(p(20, 10, r"D:\SteamLibrary\steamapps\common\Ambidextro\Ambidextro.exe"));
    let l = g.look(&now, Some(11), s(4), shell, win_of(&none));
    assert_eq!(l.step, Step::Wait); assert!(!l.hide_page);            // (Steam's box: the page isn't hidden)
    // the box closes: the app in front again for a long while (the game loading)
    for t in [6, 8, 9, 11, 12, 14, 15, 17, 20, 25] {
        let l = g.look(&now, Some(OWN), s(t), shell, win_of(&none));
        assert_eq!(l.step, Step::Wait); assert!(!l.hide_page);
    }
    // the game's window opens behind the app's focus: given the focus, then hidden page
    let w = vec![(20, 777)];
    assert_eq!(g.look(&now, Some(OWN), s(27), shell, win_of(&w)).hand_to, Some(777));
    let l = g.look(&now, Some(20), s(29), shell, win_of(&w));
    assert!(l.hide_page); assert_eq!(l.step, Step::Wait);
    // quitting the game: back by itself
    now.retain(|x| x.pid != 20);
    assert_eq!(g.look(&now, Some(11), s(31), shell, win_of(&none)).step, Step::Wait);
    assert_eq!(g.look(&now, Some(11), s(32), shell, win_of(&none)).step, Step::Ended);
}

#[test]
fn a_game_that_never_shows_up() {
    let mut g = steam_game();
    let now = before();
    let none: Vec<(u32, isize)> = vec![];
    assert_eq!(g.look(&now, Some(OWN), s(60), shell, win_of(&none)).step, Step::Wait);
    assert_eq!(g.look(&now, Some(11), s(179), shell, win_of(&none)).step, Step::Wait);   // (Steam's window: not the game)
    assert_eq!(g.look(&now, Some(OWN), s(181), shell, win_of(&none)).step, Step::NeverShowed);
}

#[test]
fn a_local_game_and_the_program_it_starts() {
    // a game started directly (its process known) that starts the real game and closes
    let mut g = GameWatch::new(Follow::new(Some(30), Some(std::path::Path::new(r"E:\Games\Foo")), &before(), OWN), OWN);
    let mut now = before();
    now.push(p(30, OWN, r"E:\Games\Foo\launcher.exe"));
    let l = g.look(&now, Some(30), s(2), shell, win_of(&[(30, 5)]));
    assert!(l.hide_page); assert_eq!(l.hand_to, None);
    now.push(p(31, 30, r"C:\Users\x\AppData\Foo\game.exe"));   // (outside the folder: followed as its child)
    now.retain(|x| x.pid != 30);
    let w = vec![(31, 9)];
    let l = g.look(&now, Some(OWN), s(4), shell, win_of(&w));
    assert_eq!(l.step, Step::Wait); assert_eq!(l.hand_to, Some(9));   // the real game's window gets the focus
    now.retain(|x| x.pid != 31);
    assert_eq!(g.look(&now, Some(OWN), s(6), shell, win_of(&[])).step, Step::Wait);
    assert_eq!(g.look(&now, Some(OWN), s(8), shell, win_of(&[])).step, Step::Ended);
}

#[test]
fn explorer_in_front_doesnt_become_the_game() {
    // (a store link opened through Windows: explorer in front for a moment)
    let mut g = GameWatch::new(Follow::new(None, None, &before(), OWN), OWN);
    let mut now = before();
    assert_eq!(g.look(&now, Some(5), s(2), shell, win_of(&[])).step, Step::Wait);
    // the game started by its store shows its window: followed from the front
    now.push(p(50, 10, r"C:\Games\Bar\bar.exe"));
    let l = g.look(&now, Some(50), s(4), shell, win_of(&[(50, 3)]));
    assert!(l.hide_page);
    now.retain(|x| x.pid != 50);
    assert_eq!(g.look(&now, Some(5), s(6), shell, win_of(&[])).step, Step::Wait);
    assert_eq!(g.look(&now, Some(5), s(8), shell, win_of(&[])).step, Step::Ended);
}
