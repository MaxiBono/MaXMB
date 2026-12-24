//! Part of focus.rs: its watch tests (moved here unchanged).

use super::*;
const OWN: u32 = 99;
#[test]
fn back_in_the_app_while_the_game_still_runs() {
    let mut b = BackWatch::default();
    assert!(!b.look(Some(OWN), OWN, false, true, true));        // the app in front before the game took it: nothing
    assert!(!b.look(Some(20), OWN, true, true, true));         // the game in front
    assert!(!b.look(Some(OWN), OWN, false, true, true));        // Alt+Tab back to the app: first look
    assert!(b.look(Some(OWN), OWN, false, true, true));         // second look: back
}
#[test]
fn not_back_while_the_game_is_loading_or_just_started() {
    let mut b = BackWatch::default();
    assert!(!b.look(Some(20), OWN, true, false, true));        // a launcher in front, the game not seen yet
    assert!(!b.look(Some(OWN), OWN, false, false, true));
    assert!(!b.look(Some(OWN), OWN, false, false, true));       // still loading: stays in game mode
    let mut b = BackWatch::default();
    assert!(!b.look(Some(20), OWN, true, true, false));
    assert!(!b.look(Some(OWN), OWN, false, true, false));
    assert!(!b.look(Some(OWN), OWN, false, true, false));       // the first seconds: stays
}
#[test]
fn a_launchers_window_closing_isnt_the_user_coming_back() {
    // Steam's "launching" box in front (11), the game's program running but its
    // window not shown yet (slow PC); the box closes and Windows hands the front
    // back to the app: game mode stays
    let mut b = BackWatch::default();
    assert!(!b.look(Some(11), OWN, false, true, true));
    for _ in 0..5 { assert!(!b.look(Some(OWN), OWN, false, true, true)); }
    // the game's window at last, then the user back in the app: back
    assert!(!b.look(Some(20), OWN, true, true, true));
    assert!(!b.look(Some(OWN), OWN, false, true, true));
    assert!(b.look(Some(OWN), OWN, false, true, true));
}

#[test]
fn a_short_visit_to_the_app_doesnt_end_the_game() {
    let mut b = BackWatch::default();
    assert!(!b.look(Some(20), OWN, true, true, true));
    assert!(!b.look(Some(OWN), OWN, false, true, true));        // one look only (the game's window closing and opening)
    assert!(!b.look(Some(20), OWN, true, true, true));         // the game in front again
    assert!(!b.look(Some(OWN), OWN, false, true, true));
    assert!(!b.look(None, OWN, false, true, true));             // no window in front: starts over
    assert!(!b.look(Some(OWN), OWN, false, true, true));
    assert!(b.look(Some(OWN), OWN, false, true, true));
}
#[test]
fn the_games_window_gets_the_focus_once() {
    let game = [20, 21];
    assert!(hand_off(Some(40), &game, 7, 0));             // opened while the touchpad helper had the focus
    assert!(hand_off(Some(OWN), &game, 7, 0));            // or the app
    assert!(hand_off(None, &game, 7, 0));                 // or nothing
    assert!(!hand_off(Some(21), &game, 7, 0));            // the game already has it
    assert!(!hand_off(Some(40), &game, 7, 7));            // given already: the user's choice is left alone
    assert!(hand_off(Some(40), &game, 8, 7));             // a new window of the game (a launcher, then the game)
    assert!(!hand_off(Some(40), &game, 0, 0));            // no window yet
}
