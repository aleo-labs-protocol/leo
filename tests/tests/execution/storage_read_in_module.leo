/*
[case]
program = "smod_read.aleo"
function = "main"
input = ["3u8"]
*/
// A `final fn` in a module reads its program's storage variable through the
// program-qualified path. Storage lowering used to drop the qualifier, so the
// module was left with an unresolvable `s__` (#29718).
program smod_read.aleo {
    storage s: u8;

    fn main(x: u8) -> Final {
        return final {
            let a: u8 = state::read(x);
            assert_eq(a, x);
            s = a;
            assert_eq(state::read(0u8), x);
        };
    }

    @noupgrade
    constructor() {}
}

// --- Next Module: state.leo --- //

export final fn read(x: u8) -> u8 {
    return smod_read.aleo::s.unwrap_or(x);
}
