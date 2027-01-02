/*
seed = 1

[case]
program = "smith_optfb.aleo"
function = "e0"
input = ["3u8"]

[case]
program = "smith_optfb.aleo"
function = "e1"
input = ["3u8", "4u8"]
*/

program smith_optfa.aleo {
    mapping m: u8 => u8;

    fn put(k: u8) -> Final {
        let o: u8? = k;
        return final {
            m.set(k, o.unwrap_or(0u8));
        };
    }

    fn put_pair(a: u8, b: u8) -> Final {
        let pair: [u8?; 2] = [a, b];
        return final {
            m.set(0u8, pair[0u32].unwrap_or(0u8) + pair[1u32].unwrap_or(0u8));
        };
    }

    @noupgrade
    constructor() {}
}

// --- Next Program --- //
import smith_optfa.aleo;

program smith_optfb.aleo {
    fn e0(k: u8) -> Final {
        let f: Final = smith_optfa.aleo::put(k);
        return final {
            f.run();
        };
    }

    fn e1(a: u8, b: u8) -> Final {
        let f: Final = smith_optfa.aleo::put_pair(a, b);
        return final {
            f.run();
        };
    }

    @noupgrade
    constructor() {}
}
