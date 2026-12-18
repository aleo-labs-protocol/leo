/*
[case]
program = "smod_vec.aleo"
function = "main"
input = ["3u8"]
*/
// As storage_read_in_module, for a storage vector, which is lowered to the mappings
// `v__` and `v__len__` (#29718).
program smod_vec.aleo {
    storage v: [u8];

    fn main(x: u8) -> Final {
        return final {
            v.push(x);
            let n: u32 = state::count();
            assert_eq(n, 1u32);
            assert_eq(state::first(), x);
        };
    }

    @noupgrade
    constructor() {}
}

// --- Next Module: state.leo --- //

export final fn count() -> u32 {
    return smod_vec.aleo::v.len();
}

export final fn first() -> u8 {
    return smod_vec.aleo::v.get(0u32).unwrap();
}
