use super::*;

#[test]
fn a_player_is_described_to_the_game() {
    let me = serde_json::json!({"playerId": "a1", "displayName": "Some\nOne", "avatarImageUrl": "https://x/y"});
    assert_eq!(credentials("t.o.k", "me@example.com", "7", &me), "id_token=t.o.k\nemail=me@example.com\nplayer_id=a1\ndisplay_name=Some One\nicon=https://x/y\n");
}

#[test]
fn an_account_without_a_play_games_profile_can_sign_in() {
    // The game's plugin never finishes if one of these is missing.
    for me in [serde_json::Value::Null, serde_json::json!({"playerId": "", "displayName": " "})] {
        assert_eq!(credentials("t", "m", "7", &me), "id_token=t\nemail=m\nplayer_id=7\ndisplay_name=Player\nicon=https://lh3.googleusercontent.com/a/default-user\n");
    }
}

#[test]
fn each_profile_keeps_its_own_account() {
    assert!(store(None).ends_with("droidbridge/google.json"));
    assert!(store(Some("second")).ends_with("droidbridge/google-second.json"));
}
