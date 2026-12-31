//! Contract A3 on the host: gesture in, engine commands out. RED until phase 3 implements `touch::Mapper`
//! (today every call panics with "not implemented", which is the failure this test is meant to show).
use cat_engine_android::touch::{Mapper, Out, CANCEL, CAT, DOWN, LONG, MOVE, PLAY, UP, YARN};

fn fast(s: &str) -> Out {
    Out::Fast(s.to_string())
}

/// One A3 row: the events of a gesture (kind, target, x, y) and the commands the LAST event must produce.
struct Row {
    gesture: &'static str,
    events: &'static [(i32, i32, f32, f32)],
    expect: fn() -> Vec<Out>,
}

const TABLE: &[Row] = &[
    Row { gesture: "DOWN on YARN", events: &[(DOWN, YARN, 10.0, 20.0)], expect: || vec![fast("d:0,10,20,2")] },
    Row { gesture: "MOVE", events: &[(DOWN, CAT, 10.0, 20.0), (MOVE, CAT, 30.0, 40.0)], expect: || vec![fast("m:30,40")] },
    Row { gesture: "UP after CAT DOWN", events: &[(DOWN, CAT, 10.0, 20.0), (UP, CAT, 11.0, 21.0)], expect: || vec![fast("u:0,11,21")] },
    Row { gesture: "UP after YARN DOWN", events: &[(DOWN, YARN, 10.0, 20.0), (UP, YARN, 12.0, 22.0)], expect: || vec![fast("u:0,12,22")] },
    Row { gesture: "CANCEL after YARN DOWN", events: &[(DOWN, YARN, 10.0, 20.0), (CANCEL, YARN, 12.0, 22.0)], expect: || vec![fast("u:0,12,22")] },
    Row { gesture: "DOWN on CAT", events: &[(DOWN, CAT, 10.0, 20.0)], expect: || vec![fast("d:0,10,20,0")] },
    Row {
        gesture: "LONG on YARN",
        events: &[(DOWN, YARN, 10.0, 20.0), (LONG, YARN, 10.0, 20.0)],
        expect: || vec![fast("u:0,10,20"), fast("d:1,10,20,2"), fast("u:1,10,20")],
    },
    Row { gesture: "LONG on CAT", events: &[(DOWN, CAT, 10.0, 20.0), (LONG, CAT, 10.0, 20.0)], expect: || vec![Out::Action("purr".into())] },
    Row { gesture: "DOWN on PLAY", events: &[(DOWN, PLAY, 5.0, 6.0)], expect: || vec![fast("d:0,5,6,0")] },
    Row { gesture: "MOVE on PLAY", events: &[(DOWN, PLAY, 5.0, 6.0), (MOVE, PLAY, 7.0, 8.0)], expect: || vec![fast("m:7,8")] },
    Row { gesture: "UP on PLAY", events: &[(DOWN, PLAY, 5.0, 6.0), (UP, PLAY, 7.0, 8.0)], expect: || vec![fast("u:0,7,8")] },
];

/// Run a gesture; `mode "follow"` means the user's mode already is follow, so no override is sent (A3).
fn run(mapper: &mut Mapper, events: &[(i32, i32, f32, f32)], t0: f64) -> Vec<Out> {
    let mut last = Vec::new();
    for (i, &(kind, target, x, y)) in events.iter().enumerate() {
        last = mapper.touch(kind, target, x, y, t0 + i as f64);
    }
    last
}

#[test]
fn a3_table_gesture_to_fast_strings() {
    for row in TABLE {
        let mut m = Mapper::new("follow", 3000.0);
        assert_eq!(run(&mut m, row.events, 0.0), (row.expect)(), "A3 row: {}", row.gesture);
    }
}

#[test]
fn a3_first_down_overrides_mode_then_release_restores_it() {
    let mut m = Mapper::new("roam", 3000.0);
    let down = m.touch(DOWN, CAT, 10.0, 20.0, 1000.0);
    assert_eq!(down, vec![Out::Mode("follow".into()), fast("d:0,10,20,0")], "override comes before the press");
    assert_eq!(m.touch(UP, CAT, 10.0, 20.0, 1100.0), vec![fast("u:0,10,20")]);
    assert_eq!(m.tick(1100.0 + 2999.0), vec![], "still following before followReleaseMs");
    assert_eq!(m.tick(1100.0 + 3000.0), vec![Out::Mode("roam".into())], "user's mode returns after followReleaseMs");
    assert_eq!(m.tick(1100.0 + 9000.0), vec![], "released once");
}
