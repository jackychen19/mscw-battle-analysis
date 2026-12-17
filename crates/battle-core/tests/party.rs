//! Finding the party's HP bars on real captures.

mod common;

use battle_core::parse::count_party_bars;

#[test]
fn counts_the_party_bars_in_a_capture() {
    // Two members, names painted over (2x, windowed).
    let widget = common::load_png(&common::fixtures_dir().join("native-05/party-bars.png"));
    assert_eq!(count_party_bars(&widget), Some(2));
}

#[test]
fn the_status_bar_is_no_party() {
    for name in ["native-01", "native-02", "native-03", "fullscreen-01", "fullscreen-02"] {
        let bar = common::load_png(&common::fixtures_dir().join(name).join("bar.png"));
        assert_eq!(count_party_bars(&bar), None, "{name}");
    }
    let bar = common::load_png(&common::fixtures_dir().join("grinding-01/bar-0465.png"));
    assert_eq!(count_party_bars(&bar), None);
}
