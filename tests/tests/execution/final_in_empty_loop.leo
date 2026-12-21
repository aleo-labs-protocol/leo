/*
[case]
program = "parent.aleo"
function = "main"
input = ["3u8"]
*/
program child.aleo {
    mapping values: u8 => u8;

    fn put(k: u8) -> Final {
        return final { values.set(k, k); };
    }

    @noupgrade
    constructor() {}
}

// --- Next Program --- //

import child.aleo;

const EXTRA: u8 = 0u8;

program parent.aleo {
    fn main(k: u8) -> Final {
        let pending: Final = child.aleo::put(k);
        for i: u8 in 0u8..EXTRA {
            let unused: Final = child.aleo::put(k + i + 1u8);
        }
        return final { pending.run(); };
    }

    @noupgrade
    constructor() {}
}
