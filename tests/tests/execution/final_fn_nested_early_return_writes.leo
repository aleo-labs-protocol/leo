/*
seed = 1

[case]
program = "smith_wr.aleo"
function = "e0"
input = ["3u8"]
[case]
program = "smith_wr.aleo"
function = "e0"
input = ["4u8"]
[case]
program = "smith_wr.aleo"
function = "e1"
input = ["0u8"]
[case]
program = "smith_wr.aleo"
function = "e1"
input = ["2u8"]
[case]
program = "smith_wr.aleo"
function = "e1"
input = ["9u8"]
[case]
program = "smith_wr.aleo"
function = "e2"
input = ["0u8"]
[case]
program = "smith_wr.aleo"
function = "e2"
input = ["1u8"]
[case]
program = "smith_wr.aleo"
function = "e2"
input = ["2u8"]
[case]
program = "smith_wr.aleo"
function = "e2"
input = ["3u8"]
[case]
program = "smith_wr.aleo"
function = "e3"
input = ["0u8"]
[case]
program = "smith_wr.aleo"
function = "e3"
input = ["2u8"]
[case]
program = "smith_wr.aleo"
function = "e3"
input = ["5u8"]
*/
program smith_wr.aleo {
    mapping m: u8 => u8;

    // Exact reproducer from #29716: 3-deep nested early return with 11 writes.
    // Previously failed with [ECMP0376015] (33 `set` commands > 32).
    fn e0(k: u8) -> Final {
        return final {
            let x: u8 = f0(k);
        };
    }

    final fn f0(k: u8) -> u8 {
        if k > 1u8 { if k > 2u8 { if k > 3u8 { return 7u8; } } }
        m.set(1u8, k); m.set(2u8, k); m.set(3u8, k); m.set(4u8, k); m.set(5u8, k); m.set(6u8, k);
        m.set(7u8, k); m.set(8u8, k); m.set(9u8, k); m.set(10u8, k); m.set(11u8, k);
        return k;
    }

    // 4-deep nested early return with 11 writes and an observed return value.
    fn e1(k: u8) -> Final {
        return final {
            let res: u8 = f1(k);
            if k > 8u8 {
                assert_eq(res, 99u8);
            } else {
                assert_eq(res, k);
                assert_eq(Mapping::get(m, 11u8), k);
            }
        };
    }

    final fn f1(k: u8) -> u8 {
        if k > 1u8 { if k > 3u8 { if k > 5u8 { if k > 8u8 { return 99u8; } } } }
        m.set(1u8, k); m.set(2u8, k); m.set(3u8, k); m.set(4u8, k); m.set(5u8, k); m.set(6u8, k);
        m.set(7u8, k); m.set(8u8, k); m.set(9u8, k); m.set(10u8, k); m.set(11u8, k);
        return k;
    }

    // Consecutive sequential early-return guards with 11 writes and an observed return value.
    fn e2(k: u8) -> Final {
        return final {
            let res: u8 = f2(k);
            if k == 0u8 {
                assert_eq(res, 10u8);
            } else if k == 1u8 {
                assert_eq(res, 20u8);
            } else if k == 2u8 {
                assert_eq(res, 30u8);
            } else {
                assert_eq(res, k);
                assert_eq(Mapping::get(m, 11u8), k);
            }
        };
    }

    final fn f2(k: u8) -> u8 {
        if k == 0u8 { return 10u8; }
        if k == 1u8 { return 20u8; }
        if k == 2u8 { return 30u8; }
        m.set(1u8, k); m.set(2u8, k); m.set(3u8, k); m.set(4u8, k); m.set(5u8, k); m.set(6u8, k);
        m.set(7u8, k); m.set(8u8, k); m.set(9u8, k); m.set(10u8, k); m.set(11u8, k);
        return k;
    }

    // Soundness check: a potentially-halting inner condition (`10u8 / b > 2u8`) must stay guarded
    // by `b != 0u8` and must never be hoisted or merged speculatively.
    fn e3(b: u8) -> Final {
        return final {
            let res: u8 = f3(b);
            if b == 0u8 {
                assert_eq(res, 0u8);
            } else if b == 2u8 {
                assert_eq(res, 100u8);
            } else if b == 5u8 {
                assert_eq(res, 50u8);
            } else {
                assert_eq(res, b);
            }
        };
    }

    final fn f3(b: u8) -> u8 {
        if b != 0u8 {
            if 10u8 / b > 2u8 {
                return 100u8;
            }
        }
        if b == 5u8 {
            return 50u8;
        }
        m.set(1u8, b);
        return b;
    }

    @noupgrade
    constructor() {}
}
